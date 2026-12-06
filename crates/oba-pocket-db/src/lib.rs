//! The whole GTFS feed in SQLite, for the stop map on phones and desktops.
//!
//! The core's compact [`Index`](oba_pocket_core::Index) holds only the
//! configured stops. A map needs every stop, and arrivals for whichever one
//! the rider taps, so this crate imports the feed into a database once
//! ([`import`]) and then answers from it:
//!
//! - [`FeedDb::stops_for_location`] and [`FeedDb::stops_in_bounds`]: stops
//!   on the map, like OneBusAway's `stops-for-location`.
//! - [`FeedDb::search_stops`]: stops by name or number.
//! - [`FeedDb::index_for_stop`]: a compact index for one tapped stop, built
//!   by the core from just the rows it needs, so
//!   [`arrivals`](oba_pocket_core::arrivals()) runs unchanged.
//!
//! `std` only. The core never depends on it.
#![forbid(unsafe_code)]

mod error;
mod import;
mod location;
mod source;
#[cfg(test)]
mod testutil;

use std::collections::HashMap;
use std::path::Path;

use chrono::{Datelike, NaiveDate};
use chrono_tz::Tz;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, OptionalExtension};

pub use error::Error;
pub use import::{ImportProgress, ImportStage, import};
pub use location::{Bounds, LocationQuery, Stop, StopsForLocation};
pub use source::StopLabel;

/// Bumped whenever the tables change, so an old database is re-imported
/// rather than misread.
const SCHEMA_VERSION: i64 = 1;

/// Bumped whenever [`import`] writes the same feed differently (a fix to
/// how stops or trips are read), so a caller that skips re-importing an
/// unchanged feed knows to import it again.
pub const IMPORT_VERSION: i64 = 2;

/// What an import recorded about the feed.
#[derive(Debug, Clone, PartialEq)]
pub struct FeedMeta {
    /// Unix time the import finished.
    pub imported_at: i64,
    /// Identifies the zip's contents (its files' names, sizes, and CRCs), so
    /// a caller can skip re-importing an unchanged download.
    pub source_hash: String,
    /// The agency's timezone (`agency_timezone`).
    pub timezone: String,
    /// The area the feed's served stops cover, if any have coordinates.
    pub bounds: Option<Bounds>,
    pub stops: u64,
    pub routes: u64,
    pub trips: u64,
    pub stop_times: u64,
    /// The [`IMPORT_VERSION`] that wrote the database (0 from before
    /// versions were recorded).
    pub import_version: i64,
}

/// An imported feed, open for reading.
#[derive(Debug)]
pub struct FeedDb {
    conn: Connection,
    meta: FeedMeta,
    timezone: Tz,
}

impl FeedDb {
    /// Opens a database written by [`import`], read-only.
    ///
    /// Opened as immutable: SQLite takes no file locks, so the file can sit
    /// in an iOS App Group container shared with a widget (a suspended app
    /// holding a lock there is killed). That's safe because nothing changes
    /// a database in place: [`import`] renames a new file over it, and this
    /// connection keeps reading the file it opened.
    pub fn open(path: &Path) -> Result<FeedDb, Error> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI;
        let conn = Connection::open_with_flags(immutable_uri(path), flags)?;
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .map_err(|e| match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt) => {
                    Error::NotAFeedDb
                }
                _ => e.into(),
            })?;
        if version != SCHEMA_VERSION {
            return Err(Error::NotAFeedDb);
        }
        // Room for every query's statement.
        conn.set_prepared_statement_cache_capacity(32);
        let meta = read_meta(&conn)?;
        let timezone = meta
            .timezone
            .parse()
            .map_err(|_| oba_pocket_core::Error::UnknownTimezone(meta.timezone.clone()))?;
        Ok(FeedDb {
            conn,
            meta,
            timezone,
        })
    }

    /// What the import recorded.
    pub fn meta(&self) -> &FeedMeta {
        &self.meta
    }

    /// The first agency's `agency_name`, if it has one: what a rider would
    /// call the feed.
    pub fn agency_name(&self) -> Result<Option<String>, Error> {
        let name: Option<String> = self
            .conn
            .prepare_cached("SELECT name FROM agency ORDER BY rowid LIMIT 1")?
            .query_row([], |r| r.get(0))
            .optional()?;
        Ok(name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()))
    }

    /// The schedule's last day of service, as `YYYYMMDD` (`20261231`): the
    /// latest `calendar` end date (of a service that runs on some weekday:
    /// an all-zero row only anchors `calendar_dates`, often with a far-off
    /// end date) or `calendar_dates` addition. `None` if
    /// the feed has neither. Past it, the schedule has no trips, so the
    /// agency has surely published a newer one.
    pub fn last_service_date(&self) -> Result<Option<i64>, Error> {
        Ok(self
            .conn
            .prepare_cached(
                "SELECT MAX(d) FROM (SELECT MAX(end_date) AS d FROM calendar WHERE days != 0 \
                 UNION ALL SELECT MAX(date) FROM calendar_dates WHERE exception_type = 1)",
            )?
            .query_row([], |r| r.get(0))?)
    }
}

fn read_meta(conn: &Connection) -> Result<FeedMeta, Error> {
    let mut values: HashMap<String, Value> = conn
        .prepare("SELECT key, value FROM meta")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut take = |key: &str| values.remove(key).unwrap_or(Value::Null);
    let int = |v: Value| match v {
        Value::Integer(n) => Ok(n),
        _ => Err(Error::NotAFeedDb),
    };
    let text = |v: Value| match v {
        Value::Text(s) => Ok(s),
        _ => Err(Error::NotAFeedDb),
    };
    let real = |v: Value| match v {
        Value::Real(x) => Some(x),
        Value::Integer(n) => Some(n as f64),
        _ => None,
    };
    let bounds = match [
        take("min_lat"),
        take("max_lat"),
        take("min_lon"),
        take("max_lon"),
    ]
    .map(real)
    {
        [Some(min_lat), Some(max_lat), Some(min_lon), Some(max_lon)] => Some(Bounds {
            min_lat,
            max_lat,
            min_lon,
            max_lon,
        }),
        _ => None,
    };
    Ok(FeedMeta {
        imported_at: int(take("imported_at"))?,
        source_hash: text(take("source_hash"))?,
        timezone: text(take("timezone"))?,
        bounds,
        stops: int(take("stops"))? as u64,
        routes: int(take("routes"))? as u64,
        trips: int(take("trips"))? as u64,
        stop_times: int(take("stop_times"))? as u64,
        import_version: int(take("import_version")).unwrap_or(0),
    })
}

/// A date as the database stores it: a `YYYYMMDD` integer.
fn date_key(date: NaiveDate) -> i64 {
    i64::from(date.year()) * 10_000 + i64::from(date.month()) * 100 + i64::from(date.day())
}

/// `path` as a SQLite URI that opens it immutable (no locking, no
/// journal). `%`, `?` and `#` are escaped; SQLite reads the rest as is.
fn immutable_uri(path: &Path) -> String {
    let mut uri = String::from("file:");
    for c in path.to_string_lossy().chars() {
        match c {
            '%' => uri.push_str("%25"),
            '?' => uri.push_str("%3f"),
            '#' => uri.push_str("%23"),
            c => uri.push(c),
        }
    }
    uri.push_str("?immutable=1");
    uri
}

#[cfg(test)]
mod tests {
    use crate::testutil::{FILES, db_of, fixture_db};

    /// Reading takes no file locks: iOS kills a suspended app holding one
    /// in an App Group container (0xdead10cc), and the database is shared
    /// with the widget. Here another connection holds an exclusive lock,
    /// which would make an ordinary reader fail with "database is locked".
    #[test]
    fn reads_without_taking_locks() {
        let (dir, _) = fixture_db();
        let path = dir.path().join("feed.sqlite");
        let writer = rusqlite::Connection::open(&path).unwrap();
        writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let db = crate::FeedDb::open(&path).unwrap();
        assert_eq!(db.agency_name().unwrap().as_deref(), Some("Metro Transit"));
        assert!(db.stop("1000").unwrap().is_some());
    }

    /// Paths with characters a SQLite URI treats specially still open.
    #[test]
    fn opens_paths_with_uri_characters() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir
            .path()
            .join("Application Support %20 #1 ?x")
            .join("feed.sqlite");
        crate::import(crate::testutil::zip_of(&FILES), &path, |_| {}).unwrap();
        assert!(crate::FeedDb::open(&path).is_ok());
    }

    #[test]
    fn last_service_date_is_the_latest_calendar_end_or_added_date() {
        let (_dir, db) = fixture_db();
        // calendar ends 20261231; calendar_dates adds 20261225.
        assert_eq!(db.last_service_date().unwrap(), Some(20261231));
    }

    #[test]
    fn last_service_date_counts_added_dates_only() {
        let files: Vec<_> = FILES
            .iter()
            .map(|&(n, b)| match n {
                "calendar.txt" => (n, "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n"),
                "calendar_dates.txt" => (n, "service_id,date,exception_type\nWK,20270105,2\nWK,20261130,1\n"),
                _ => (n, b),
            })
            .collect();
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("feed.sqlite");
        crate::import(crate::testutil::zip_of(&files), &path, |_| {}).unwrap();
        let db = crate::FeedDb::open(&path).unwrap();
        // A removed date isn't service.
        assert_eq!(db.last_service_date().unwrap(), Some(20261130));
    }

    #[test]
    fn last_service_date_skips_calendar_rows_that_run_on_no_weekday() {
        let files: Vec<_> = FILES
            .iter()
            .map(|&(n, b)| match n {
                "calendar.txt" => (n, "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\nWK,0,0,0,0,0,0,0,20260101,20991231\n"),
                "calendar_dates.txt" => (n, "service_id,date,exception_type\nWK,20261130,1\n"),
                _ => (n, b),
            })
            .collect();
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("feed.sqlite");
        crate::import(crate::testutil::zip_of(&files), &path, |_| {}).unwrap();
        let db = crate::FeedDb::open(&path).unwrap();
        // The all-zero row only anchors calendar_dates.
        assert_eq!(db.last_service_date().unwrap(), Some(20261130));
    }

    #[test]
    fn agency_name_is_the_first_agencys() {
        let (_dir, db) = fixture_db();
        assert_eq!(db.agency_name().unwrap().as_deref(), Some("Metro Transit"));
    }

    #[test]
    fn agency_name_is_none_without_one() {
        let files: Vec<_> = FILES
            .iter()
            .map(|&(n, b)| {
                if n == "agency.txt" {
                    (n, "agency_timezone\nAmerica/Los_Angeles\n")
                } else {
                    (n, b)
                }
            })
            .collect();
        let (_dir, db) = db_of(&files);
        assert_eq!(db.agency_name().unwrap(), None);
    }
}
