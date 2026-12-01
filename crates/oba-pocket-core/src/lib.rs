//! Platform-neutral OneBusAway Pocket core: GTFS + GTFS-RT in, arrivals out.
//!
//! `no_std` + `alloc`. No networking, filesystem, threads, or system clock;
//! platforms supply bytes and the current time.
#![no_std]
extern crate alloc;

pub mod csv;
mod error;
mod io;
pub mod time;

pub use error::Error;
pub use io::ByteSource;
