//! Shared test fixtures: the feed in `tests/fixtures/gtfs`, zipped in memory.

use std::io::{Cursor, Write};

use tempfile::TempDir;

use crate::source::MiniFeed;
use crate::{FeedDb, import};

/// The fixture feed's files, by name.
pub const FILES: [(&str, &str); 9] = [
    (
        "agency.txt",
        include_str!("../tests/fixtures/gtfs/agency.txt"),
    ),
    (
        "stops.txt",
        include_str!("../tests/fixtures/gtfs/stops.txt"),
    ),
    (
        "routes.txt",
        include_str!("../tests/fixtures/gtfs/routes.txt"),
    ),
    (
        "trips.txt",
        include_str!("../tests/fixtures/gtfs/trips.txt"),
    ),
    (
        "stop_times.txt",
        include_str!("../tests/fixtures/gtfs/stop_times.txt"),
    ),
    (
        "calendar.txt",
        include_str!("../tests/fixtures/gtfs/calendar.txt"),
    ),
    (
        "calendar_dates.txt",
        include_str!("../tests/fixtures/gtfs/calendar_dates.txt"),
    ),
    (
        "frequencies.txt",
        include_str!("../tests/fixtures/gtfs/frequencies.txt"),
    ),
    // Not read by the import; only hashed.
    ("feed_info.txt", "feed_publisher_name\nMetro\n"),
];

/// 2026-11-30 (a Monday) 14:00 PST.
pub const MONDAY_2PM: i64 = 1_796_076_000;

/// Zips `files` in memory.
pub fn zip_of(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    let mut cursor = zip.finish().unwrap();
    cursor.set_position(0);
    cursor
}

/// The fixture feed, imported into a fresh database.
pub fn fixture_db() -> (TempDir, FeedDb) {
    db_of(&FILES)
}

/// `files`, imported into a fresh database.
pub fn db_of(files: &[(&str, &str)]) -> (TempDir, FeedDb) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("feed.sqlite");
    import(zip_of(files), &path, |_| {}).unwrap();
    let db = FeedDb::open(&path).unwrap();
    (dir, db)
}

/// The fixture feed with `stop_times.txt`'s rows reordered by `order`, so
/// trips' rows aren't together.
pub fn with_stop_times_reordered(
    mut order: impl FnMut(&mut Vec<&str>),
) -> Vec<(&'static str, &'static str)> {
    FILES
        .iter()
        .map(|&(name, body)| {
            if name != "stop_times.txt" {
                return (name, body);
            }
            let mut lines: Vec<&str> = body.lines().collect();
            let header = lines.remove(0);
            order(&mut lines);
            let text = format!("{header}\n{}\n", lines.join("\n"));
            (name, &*text.leak())
        })
        .collect()
}

/// A feed in memory, as `build_index` reads it straight from the zip.
pub fn mem_gtfs(files: &[(&'static str, &str)]) -> MiniFeed {
    MiniFeed(files.iter().map(|&(n, b)| (n, b.to_owned())).collect())
}
