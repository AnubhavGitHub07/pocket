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

/// Bumped whenever the tables change, so an old database is re-imported
/// rather than misread.
const SCHEMA_VERSION: i64 = 1;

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
    pub fn open(path: &Path) -> Result<FeedDb, Error> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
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
    })
}

/// A date as the database stores it: a `YYYYMMDD` integer.
fn date_key(date: NaiveDate) -> i64 {
    i64::from(date.year()) * 10_000 + i64::from(date.month()) * 100 + i64::from(date.day())
}

#[cfg(test)]
mod tests {
    use crate::testutil::{FILES, db_of, fixture_db};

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
