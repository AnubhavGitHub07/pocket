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

use std::path::Path;

use chrono_tz::Tz;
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
        let meta = read_meta(&conn).map_err(|e| match e {
            // No meta table: some other SQLite file.
            Error::Sqlite(rusqlite::Error::SqliteFailure(..)) => Error::NotAFeedDb,
            e => e,
        })?;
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
}

fn read_meta(conn: &Connection) -> Result<FeedMeta, Error> {
    let get_int = |key: &str| -> Result<Option<i64>, Error> {
        Ok(conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    };
    if get_int("schema_version")? != Some(SCHEMA_VERSION) {
        return Err(Error::NotAFeedDb);
    }
    let int = |key: &str| -> Result<i64, Error> { get_int(key)?.ok_or(Error::NotAFeedDb) };
    let text = |key: &str| -> Result<String, Error> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?
            .ok_or(Error::NotAFeedDb)
    };
    let count = |key: &str| int(key).map(|n| n as u64);
    let bounds = conn
        .query_row(
            "SELECT min(lat), max(lat), min(lon), max(lon) FROM stops \
             WHERE id IN (SELECT stop FROM stop_routes)",
            [],
            |r| {
                Ok(Some(Bounds {
                    min_lat: r.get::<_, Option<f64>>(0)?.unwrap_or(f64::NAN),
                    max_lat: r.get::<_, Option<f64>>(1)?.unwrap_or(f64::NAN),
                    min_lon: r.get::<_, Option<f64>>(2)?.unwrap_or(f64::NAN),
                    max_lon: r.get::<_, Option<f64>>(3)?.unwrap_or(f64::NAN),
                }))
            },
        )?
        .filter(|b| !b.min_lat.is_nan());
    Ok(FeedMeta {
        imported_at: int("imported_at")?,
        source_hash: text("source_hash")?,
        timezone: text("timezone")?,
        bounds,
        stops: count("stops")?,
        routes: count("routes")?,
        trips: count("trips")?,
        stop_times: count("stop_times")?,
    })
}
