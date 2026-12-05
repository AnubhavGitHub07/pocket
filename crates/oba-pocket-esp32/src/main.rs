//! OneBusAway Pocket on an ESP32: arrivals for your stops on an e-ink or
//! character LCD display (and the serial port), straight from the agency's
//! GTFS-RT feeds.
//!
//! Milestones 2 and 3 of the ESP32 design doc: SD card, Wi-Fi, SNTP, index
//! load, real-time polling, display. Two boards are supported, chosen with
//! a Cargo feature:
//!
//! - `feather-eink` (the default): an Adafruit ESP32 Feather V2 under
//!   Adafruit's 2.13" tricolor e-ink FeatherWing, whose microSD slot holds
//!   the index.
//! - `wrover-lcd`: a Freenove ESP32-WROVER with a 16×2 I²C character LCD.
//!
//! The schedule index is built on a desktop (`oba-pocket export-index`) and
//! compiled in; building it on the device is milestone 4.

#[cfg(all(feature = "feather-eink", feature = "wrover-lcd"))]
compile_error!("pick one board: `feather-eink` or `wrover-lcd` (with --no-default-features)");
#[cfg(not(any(feature = "feather-eink", feature = "wrover-lcd")))]
compile_error!("pick a board: `--features feather-eink` or `--features wrover-lcd`");

#[cfg_attr(feature = "feather-eink", path = "board_feather.rs")]
#[cfg_attr(feature = "wrover-lcd", path = "board_wrover.rs")]
mod board;
mod config;
mod display;
#[cfg(feature = "feather-eink")]
mod epd;
#[cfg(feature = "wrover-lcd")]
mod lcd;
mod net;
#[cfg(feature = "feather-eink")]
mod sd;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use log::{info, warn};
use oba_pocket_core::{Realtime, arrivals, render};

use crate::config::Config;
use crate::display::Display;

/// The index built by `oba-pocket export-index`.
static INDEX: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/index.obax"));

/// How often to poll the real-time feeds.
const POLL: Duration = Duration::from_secs(30);

/// Whether the board has PSRAM. Without it there's no room to keep the last
/// poll's data for carry-forward (OneBusAway keeps predicting a trip for a few
/// minutes after it drops out of the feed): holding it through the next
/// download and TLS session needs about 20 KB more than a classic ESP32 has
/// once the index and Wi-Fi are up, so there such trips show their schedule.
fn has_psram() -> bool {
    use esp_idf_svc::sys::*;
    // SAFETY: read-only query of the allocator.
    unsafe { heap_caps_get_total_size(MALLOC_CAP_SPIRAM) > 0 }
}

fn heap(stage: &str) {
    use esp_idf_svc::sys::*;
    // SAFETY: read-only queries of the allocator's statistics.
    let (free, min, largest) = unsafe {
        (
            esp_get_free_heap_size(),
            esp_get_minimum_free_heap_size(),
            heap_caps_get_largest_free_block(MALLOC_CAP_8BIT),
        )
    };
    info!(
        "heap [{stage}]: free {} KB, lowest {} KB, largest block {} KB",
        free / 1024,
        min / 1024,
        largest / 1024
    );
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn main() -> Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    heap("boot");

    let config = Config::load()?;
    let Peripherals {
        modem,
        pins,
        spi2,
        i2c0,
        ..
    } = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    heap("services");

    let (index, header, mut display) = board::setup(pins, spi2, i2c0)?;
    info!(
        "Loaded the schedule for {} stops (built {}), {} trips",
        index.stops.len(),
        header.built_at,
        index.trips.len()
    );
    heap("index loaded");

    display.status("Joining Wi-Fi");
    // A setup error ends `main`; say so on the display, which would otherwise
    // keep showing the last step.
    let mut wifi = net::wifi(modem, sys_loop, nvs, &config.wifi)
        .inspect_err(|_| display.failed("Wi-Fi setup fail"))?;
    while let Err(e) = net::ensure_connected(&mut wifi) {
        warn!("Wi-Fi: {e:#}; retrying in 10 s");
        std::thread::sleep(Duration::from_secs(10));
    }
    heap("wifi up");

    // Don't show predictions until the clock is right (design doc §9).
    display.status("Setting clock");
    let _sntp = net::sync_clock(&mut wifi).inspect_err(|_| display.failed("Clock failed"))?;
    info!("Clock synced");

    display.status("Getting buses");

    let window = config.window;
    // The last poll's data, kept for carry-forward when there's room.
    let mut previous = has_psram().then(Realtime::default);
    if previous.is_none() {
        info!("No PSRAM: trips that drop out of the feed will show their schedule");
    }
    loop {
        let started = Instant::now();
        if let Err(e) = net::ensure_connected(&mut wifi) {
            warn!("Wi-Fi: {e:#}");
        }
        // The last poll's records go as the new poll replaces them, so the
        // two polls' records are never both held in full.
        let mut realtime = net::fetch_realtime(&config.feeds, &index, previous.as_mut());
        // After the download, which can take ~20 s, so the board's countdowns
        // are measured from when it's printed.
        let now = unix_now();
        if let Some(previous) = &mut previous {
            realtime.merge_previous(std::mem::take(previous), now);
        }
        info!(
            "{} trip updates, {} vehicles",
            realtime.trip_updates.len(),
            realtime.vehicles.len()
        );
        let per_stop = arrivals::for_stops(
            &index,
            &realtime,
            now,
            window.minutes_before,
            window.minutes_after,
        );

        let mut out = String::new();
        for (stop, list) in index.stops.iter().zip(&per_stop) {
            out.push('\n');
            out += &render::board(
                &stop.name,
                &stop.id,
                list,
                now,
                index.timezone,
                window.minutes_after,
            );
        }
        println!("{out}");

        let pending = display.prepare(&index, &per_stop, now, window.minutes_after);
        // What's shown owns its text; free the arrivals before drawing.
        drop(per_stop);
        match &mut previous {
            Some(previous) => *previous = realtime,
            None => drop(realtime),
        }
        display.show(pending, now);
        heap("after poll");
        // An e-ink refresh blocks for ~15 s; count it toward the poll interval.
        std::thread::sleep(POLL.saturating_sub(started.elapsed()));
    }
}
