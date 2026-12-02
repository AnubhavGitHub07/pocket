//! Parity on a real feed: arrivals from the database match arrivals from the
//! index built straight from the zip, for a sample of stops across the feed.
//!
//! Needs a GTFS zip, so it only runs when asked:
//!
//! ```sh
//! OBA_POCKET_PARITY_ZIP=~/Library/Caches/oba-pocket/static-….zip \
//!     cargo test --release -p oba-pocket-db --test real_feed -- --ignored --nocapture
//! ```

use std::fs::File;
use std::io::{BufReader, Read};
use std::time::Instant;

use oba_pocket_core::{
    ByteSource, Error, GtfsSource, Query, Realtime, StopFilter, arrivals, build_index,
};
use oba_pocket_db::{FeedDb, import};
use zip::ZipArchive;
use zip::read::ZipFile;

struct Entry<'a>(ZipFile<'a, BufReader<File>>);

impl ByteSource for Entry<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.0.read(buf).map_err(|e| Error::Source(e.to_string()))
    }
}

struct Zip(ZipArchive<BufReader<File>>);

impl GtfsSource for Zip {
    type Reader<'a> = Entry<'a>;

    fn open(&mut self, file: &'static str) -> Result<Option<Entry<'_>>, Error> {
        let nested = format!("/{file}");
        let found = (0..self.0.len()).find(|&i| {
            self.0
                .name_for_index(i)
                .is_some_and(|n| n.is_ok_and(|n| n == file || n.ends_with(&nested)))
        });
        match found {
            Some(i) => Ok(Some(Entry(
                self.0
                    .by_index(i)
                    .map_err(|e| Error::Source(e.to_string()))?,
            ))),
            None => Ok(None),
        }
    }
}

#[test]
#[ignore = "needs OBA_POCKET_PARITY_ZIP"]
fn arrivals_match_the_zip_on_a_real_feed() {
    let path = std::env::var("OBA_POCKET_PARITY_ZIP").expect("set OBA_POCKET_PARITY_ZIP");
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("feed.sqlite");
    let started = Instant::now();
    let meta = import(BufReader::new(File::open(&path).unwrap()), &db_path, |_| {}).unwrap();
    println!(
        "imported {} stop times in {:.1}s, {:.1} MB",
        meta.stop_times,
        started.elapsed().as_secs_f64(),
        std::fs::metadata(&db_path).unwrap().len() as f64 / 1e6
    );
    let db = FeedDb::open(&db_path).unwrap();

    // A stable sample of stops spread over the whole feed.
    let sample = db.stops_in_bounds(meta.bounds.unwrap(), 40).unwrap();
    let filters: Vec<StopFilter> = sample
        .stops
        .iter()
        .map(|s| StopFilter {
            stop_id: s.id.clone(),
            routes: Vec::new(),
            title: None,
        })
        .collect();

    let started = Instant::now();
    let from_zip = build_index(
        &mut Zip(ZipArchive::new(BufReader::new(File::open(&path).unwrap())).unwrap()),
        &filters,
    )
    .unwrap();
    println!(
        "built from the zip in {:.1}s",
        started.elapsed().as_secs_f64()
    );
    let started = Instant::now();
    let from_db = db.index_for_stops(&filters).unwrap();
    println!(
        "built from the database in {:.3}s",
        started.elapsed().as_secs_f64()
    );
    let started = Instant::now();
    db.index_for_stop(&filters[0].stop_id).unwrap();
    println!(
        "one stop from the database in {:.3}s",
        started.elapsed().as_secs_f64()
    );

    // Today and the next week, morning to after midnight, in the feed's zone.
    let tz: chrono_tz::Tz = meta.timezone.parse().unwrap();
    let today = oba_pocket_core::time::local_date(meta.imported_at, tz);
    let rt = Realtime::default();
    let mut compared = 0;
    for day in 0..7 {
        let start =
            oba_pocket_core::time::service_day_start(today + chrono::Duration::days(day), tz);
        for hour in [5, 8, 12, 17, 23, 25] {
            let now = start + hour * 3600 + 17 * 60;
            for f in &filters {
                let q = Query {
                    stop_id: &f.stop_id,
                    now,
                    minutes_before: 5,
                    minutes_after: 120,
                };
                let want = arrivals(&from_zip, &rt, &q);
                assert_eq!(
                    arrivals(&from_db, &rt, &q),
                    want,
                    "stop {} at {now}",
                    f.stop_id
                );
                compared += want.len();
            }
        }
    }
    println!("{compared} arrivals matched across {} stops", filters.len());
    assert!(compared > 0);
}
