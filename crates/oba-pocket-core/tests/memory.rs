//! Memory budgets for building the schedule index.
//!
//! The core targets an ESP32 with ~520 KB of RAM, so how much the index keeps
//! and how high the heap peaks while building it are requirements, not
//! accidents. A counting global allocator measures both against a synthetic
//! feed shaped like a busy downtown King County Metro stop pair.
//!
//! This file is its own test binary with a single test, so no other test can
//! allocate concurrently and skew the counters.
#![allow(unsafe_code)] // GlobalAlloc is an unsafe trait.

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use oba_pocket_core::{Error, GtfsSource, StopFilter, build_index};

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
            // Count the moment both blocks may exist, as a fresh alloc + copy would.
            let now = CURRENT.fetch_add(new_size, Relaxed) + new_size;
            PEAK.fetch_max(now, Relaxed);
            CURRENT.fetch_sub(layout.size(), Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Runs `f` and returns (its result, peak heap above the starting point,
/// heap still held by the result).
fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let base = CURRENT.load(Relaxed);
    PEAK.store(base, Relaxed);
    let out = f();
    let peak = PEAK.load(Relaxed) - base;
    let retained = CURRENT.load(Relaxed).saturating_sub(base);
    (out, peak, retained)
}

struct MemFeed(BTreeMap<&'static str, Vec<u8>>);

impl GtfsSource for MemFeed {
    type Reader<'a> = &'a [u8];
    fn open(&mut self, file: &'static str) -> Result<Option<&[u8]>, Error> {
        Ok(self.0.get(file).map(Vec::as_slice))
    }
}

const STOPS_PER_TRIP: usize = 20;

/// `matching` trips each visit both configured stops (S1, S2), like the
/// downtown 3rd Avenue stops; `filler` trips never touch them.
fn feed(matching: usize, filler: usize) -> MemFeed {
    use std::fmt::Write;
    let mut f = BTreeMap::new();
    f.insert(
        "agency.txt",
        b"agency_timezone\nAmerica/Los_Angeles\n".to_vec(),
    );
    let mut stops = String::from("stop_id,stop_name\nS1,3rd Ave & Pike St\nS2,3rd Ave & Pine St\n");
    for i in 0..200 {
        writeln!(stops, "X{i},Elsewhere {i}").unwrap();
    }
    f.insert("stops.txt", stops.into_bytes());
    f.insert(
        "routes.txt",
        b"route_id,route_short_name,route_long_name,route_type,route_color\n\
          100,C Line,,3,BE0000\n200,D Line,,3,BE0000\n300,E Line,,3,BE0000\n400,21,,3,FDB71A\n"
            .to_vec(),
    );
    f.insert(
        "calendar.txt",
        b"service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n\
          WK,1,1,1,1,1,0,0,20260101,20261231\nSA,0,0,0,0,0,1,0,20260101,20261231\n\
          SU,0,0,0,0,0,0,1,20260101,20261231\n"
            .to_vec(),
    );
    let routes = ["100", "200", "300", "400"];
    let headsigns = [
        "Downtown Seattle",
        "West Seattle Alaska Junction",
        "Aurora Village Transit Center",
        "Westwood Village Via 35th Ave SW",
    ];
    let services = ["WK", "SA", "SU"];
    let mut trips =
        String::from("route_id,service_id,trip_id,trip_headsign,direction_id,block_id,shape_id\n");
    let mut stop_times = String::from(
        "trip_id,arrival_time,departure_time,stop_id,stop_sequence,stop_headsign,pickup_type,drop_off_type,shape_dist_traveled,timepoint\n",
    );
    for t in 0..matching + filler {
        let trip_id = 849_000_000 + t;
        // Filler trips model the rest of the network: other routes, elsewhere.
        // (A configured route's own trips may be read up front; their cost is
        // bounded by that route's size, not the network's.)
        let r = if t < matching {
            t % routes.len()
        } else {
            [0, 1, 3][t % 3]
        };
        writeln!(
            trips,
            "{},{},{trip_id},\"{}\",{},{},{}",
            routes[r],
            services[t % services.len()],
            headsigns[r],
            t % 2,
            8_000_000 + t / 10,
            20_000_000 + r
        )
        .unwrap();
        let start = 5 * 3600 + (t % 1000) * 60;
        for s in 0..STOPS_PER_TRIP {
            let stop = match (t < matching, s) {
                (true, 5) => "S1".to_string(),
                (true, 6) => "S2".to_string(),
                _ => format!("X{}", (t * 7 + s) % 200),
            };
            let secs = start + s * 90;
            let hms = format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
            writeln!(
                stop_times,
                "{trip_id},{hms},{hms},{stop},{},\"\",0,0,{}.5,1",
                s + 1,
                s * 400
            )
            .unwrap();
        }
    }
    f.insert("trips.txt", trips.into_bytes());
    f.insert("stop_times.txt", stop_times.into_bytes());
    MemFeed(f)
}

fn filter(stop: &str, routes: &[&str]) -> StopFilter {
    StopFilter {
        stop_id: stop.into(),
        routes: routes.iter().map(|r| r.to_string()).collect(),
    }
}

/// Builds the index for `filters` against a feed with little and with 10x
/// more unrelated data, prints the numbers, and checks the budgets.
fn check_budgets(name: &str, matching: usize, filters: &[StopFilter], expected_visits: usize) {
    let mut small = feed(matching, 2_000);
    let mut large = feed(matching, 20_000);

    let (index, peak, retained) = measure(|| build_index(&mut small, filters).unwrap());
    let visits = index.stop_times.len();
    assert_eq!(visits, expected_visits, "{name}: fixture sanity");
    drop(index);
    let (_, peak_large, _) = measure(|| build_index(&mut large, filters).unwrap());

    let per_visit = retained / visits;
    println!(
        "{name}: {visits} visits, retained {retained} B ({per_visit} B/visit), \
         peak {peak} B, peak with 10x filler {peak_large} B"
    );

    // The index keeps a compact record per visit plus shared strings.
    assert!(
        per_visit <= 64,
        "{name}: index keeps {per_visit} bytes per visit (budget 64)"
    );
    // Building never needs much more than the finished index.
    assert!(
        peak <= 2 * retained + 32 * 1024,
        "{name}: build peaked at {peak} B for a {retained} B index (budget 2x + 32 KB)"
    );
    // Streaming: rows for stops we don't care about cost (almost) nothing.
    assert!(
        peak_large <= peak + 8 * 1024,
        "{name}: peak grew from {peak} B to {peak_large} B with 10x more unrelated rows"
    );
}

#[test]
fn index_build_stays_within_memory_budgets() {
    const MATCHING: usize = 1_400;
    // Like 3rd Ave & Pike (all routes) plus 3rd Ave & Pine (one route).
    check_budgets(
        "two busy stops",
        MATCHING,
        &[filter("S1", &[]), filter("S2", &["300"])],
        MATCHING + MATCHING / 4,
    );
    // A very busy stop where the rider wants a single route: the other
    // routes' visits must not be held while building.
    check_budgets(
        "one route at a very busy stop",
        4 * MATCHING,
        &[filter("S1", &["300"])],
        MATCHING,
    );
}
