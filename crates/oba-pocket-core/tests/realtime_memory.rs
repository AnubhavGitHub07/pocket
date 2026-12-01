//! Memory budget for decoding GTFS-RT.
//!
//! King County Metro's TripUpdates feed is ~600 KB, more than an ESP32's RAM.
//! Decoding streams it, so the heap needed is a few KB no matter how big the
//! feed is. Its own test binary with a single test, so nothing else allocates
//! concurrently.

use oba_pocket_core::{ByteSource, Error, Realtime};

mod common;
use common::{Counting, measure};

#[global_allocator]
static ALLOC: Counting = Counting;

/// A network body: hands out at most 1460 bytes (one TCP segment) per read.
struct Segments<'a>(&'a [u8]);

impl ByteSource for Segments<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let n = buf.len().min(self.0.len()).min(1460);
        buf[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Ok(n)
    }
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn len_field(out: &mut Vec<u8>, field: u64, body: &[u8]) {
    varint(out, field << 3 | 2);
    varint(out, body.len() as u64);
    out.extend_from_slice(body);
}

fn varint_field(out: &mut Vec<u8>, field: u64, v: u64) {
    varint(out, field << 3);
    varint(out, v);
}

/// A TripUpdates feed shaped like King County Metro's: `trips` entities, each
/// listing `stops` remaining stops with a delay and an absolute time.
fn feed(trips: usize, stops: u32) -> Vec<u8> {
    let mut msg = Vec::new();
    let mut header = Vec::new();
    len_field(&mut header, 1, b"2.0");
    varint_field(&mut header, 3, 1_796_099_892);
    len_field(&mut msg, 1, &header);
    for t in 0..trips {
        let mut trip = Vec::new();
        len_field(&mut trip, 1, format!("{}", 600_000_000 + t).as_bytes());
        len_field(&mut trip, 3, b"20261130");
        let mut tu = Vec::new();
        len_field(&mut tu, 1, &trip);
        for s in 1..=stops {
            let mut ev = Vec::new();
            varint_field(&mut ev, 1, 120);
            varint_field(&mut ev, 2, 1_796_099_892 + u64::from(s) * 90);
            let mut stu = Vec::new();
            varint_field(&mut stu, 1, u64::from(s));
            len_field(&mut stu, 2, &ev);
            len_field(&mut stu, 3, &ev);
            len_field(&mut stu, 4, format!("{}", 10_000 + s).as_bytes());
            len_field(&mut tu, 2, &stu);
        }
        let mut vehicle = Vec::new();
        len_field(&mut vehicle, 1, format!("{}", 7000 + t).as_bytes());
        len_field(&mut tu, 3, &vehicle);
        varint_field(&mut tu, 4, 1_796_099_860);
        let mut entity = Vec::new();
        len_field(&mut entity, 1, format!("e{t}").as_bytes());
        len_field(&mut entity, 3, &tu);
        len_field(&mut msg, 2, &entity);
    }
    msg
}

#[test]
fn decoding_streams_instead_of_buffering_the_feed() {
    let small = feed(300, 30);
    let large = feed(3_000, 30);
    assert!(large.len() > 1_000_000, "fixture is {} B", large.len());
    // We care about a handful of trips, as a desk display does.
    let wanted = |id: &str| id.ends_with("17");

    let decode = |buf: &[u8]| {
        let mut rt = Realtime::default();
        rt.decode_feed(Segments(buf), wanted).unwrap();
        rt
    };
    let (rt_small, peak_small, _) = measure(|| decode(&small));
    let (rt_large, peak_large, kept) = measure(|| decode(&large));
    println!(
        "decoded {} B: kept {} trips ({kept} B), peak {peak_large} B; {} B feed peaked at {peak_small} B",
        large.len(),
        rt_large.trip_updates.len(),
        small.len()
    );
    assert_eq!(rt_small.trip_updates.len(), 3);
    assert_eq!(rt_large.trip_updates.len(), 30);
    assert!(
        peak_large <= kept + 32 * 1024,
        "decoding peaked at {peak_large} B to keep {kept} B (budget kept + 32 KB)"
    );
    // A 10x bigger feed costs only the extra trips it keeps.
    assert!(
        peak_large <= peak_small + kept,
        "{peak_small} B -> {peak_large} B"
    );
}
