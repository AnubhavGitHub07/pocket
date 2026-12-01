//! Measures the core's heap use on a real feed, phase by phase.
//!
//! ```sh
//! cargo run --release --example memprobe -- google_transit.zip 431 575:102615 \
//!     [tripupdates.pb] [vehiclepositions.pb]
//! ```
//!
//! Stops are `stop_id` or `stop_id:route_id,route_id`. Feed files are local
//! paths (download them first). Numbers are heap bytes counted by a wrapping
//! global allocator; they exclude the binary, stacks, and OS overhead.
#![allow(unsafe_code)] // GlobalAlloc is an unsafe trait.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fs::File;
use std::io::{BufReader, Read};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{SystemTime, UNIX_EPOCH};

use oba_pocket_core::{
    ByteSource, Error, GtfsSource, Query, Realtime, StopFilter, arrivals, build_index,
};

struct Counting;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

// SAFETY: forwards to the system allocator unchanged and only updates counters.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        CURRENT.fetch_sub(layout.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, layout, new_size) };
        if !q.is_null() {
            let now = CURRENT.fetch_add(new_size, Relaxed) + new_size;
            PEAK.fetch_max(now, Relaxed);
            CURRENT.fetch_sub(layout.size(), Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

fn kb(n: usize) -> String {
    format!("{:>8.1} KB", n as f64 / 1024.0)
}

/// Runs `f`, printing its peak heap and what it left allocated.
fn phase<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let base = CURRENT.load(Relaxed);
    PEAK.store(base, Relaxed);
    let out = f();
    let peak = PEAK.load(Relaxed) - base;
    let held = CURRENT.load(Relaxed) as isize - base as isize;
    println!(
        "{name:<34} peak {}   held {:+.1} KB",
        kb(peak),
        held as f64 / 1024.0
    );
    out
}

struct ReadSource<R>(R);
impl<R: Read> ByteSource for ReadSource<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.0.read(buf).map_err(|e| Error::Source(e.to_string()))
    }
}

struct ZipGtfs(zip::ZipArchive<BufReader<File>>);
impl GtfsSource for ZipGtfs {
    type Reader<'a> = ReadSource<zip::read::ZipFile<'a, BufReader<File>>>;
    fn open(&mut self, file: &'static str) -> Result<Option<Self::Reader<'_>>, Error> {
        match self.0.by_name(file) {
            Ok(entry) => Ok(Some(ReadSource(entry))),
            Err(zip::result::ZipError::FileNotFound) => Ok(None),
            Err(e) => Err(Error::Source(e.to_string())),
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(zip_path) = args.first() else {
        eprintln!("usage: memprobe GTFS.zip STOP[:ROUTE,...]... [FEED.pb]...");
        std::process::exit(2);
    };
    let (feeds, stops): (Vec<&String>, Vec<&String>) =
        args[1..].iter().partition(|a| a.ends_with(".pb"));
    let filters: Vec<StopFilter> = stops
        .iter()
        .map(|s| {
            let (id, routes) = s.split_once(':').unwrap_or((s, ""));
            StopFilter {
                stop_id: id.into(),
                routes: routes
                    .split(',')
                    .filter(|r| !r.is_empty())
                    .map(Into::into)
                    .collect(),
            }
        })
        .collect();

    let index = phase("build index", || {
        let file = BufReader::new(File::open(zip_path).expect("open zip"));
        let mut gtfs = ZipGtfs(zip::ZipArchive::new(file).expect("valid zip"));
        build_index(&mut gtfs, &filters).expect("build index")
    });
    println!(
        "  {} visits, {} trips ({} schedule patterns, {} B), {} routes, {} services, {} strings",
        index.stop_times.len(),
        index.trips.len(),
        index.patterns.len(),
        index.patterns.heap_bytes(),
        index.routes.len(),
        index.services.len(),
        index.strings.len()
    );

    let mut realtime = Realtime::default();
    for feed in &feeds {
        let name = feed.rsplit('/').next().unwrap_or(feed);
        phase(&format!("stream + decode {name}"), || {
            let file = BufReader::new(File::open(feed).expect("open feed"));
            realtime
                .decode_feed_for(ReadSource(file), &index)
                .expect("decode feed")
        });
    }
    println!(
        "  kept {} trip updates, {} vehicles",
        realtime.trip_updates.len(),
        realtime.vehicles.len()
    );

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    phase("arrivals for every stop", || {
        for stop in &index.stops {
            std::hint::black_box(arrivals(&index, &realtime, &Query::new(&stop.id, now)));
        }
    });
    println!(
        "{:<34} {}",
        "steady state (index + realtime)",
        kb(CURRENT.load(Relaxed))
    );
}
