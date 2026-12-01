//! OneBusAway Pocket on an ESP32: arrivals for your stops, printed to the
//! serial port, straight from the agency's GTFS-RT feeds.
//!
//! Milestone 2 of the ESP32 design doc: SD card, Wi-Fi, SNTP, index load,
//! real-time polling. The schedule index is built on a desktop
//! (`oba-pocket export-index`), compiled in, and installed on the card on
//! first boot; building it on the device is milestone 4.

mod config;
mod net;
mod sd;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::gpio::{Gpio2, Gpio14, Gpio15};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::sd::mmc::SDMMC1;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use log::{info, warn};
use oba_pocket_core::store::read_header;
use oba_pocket_core::{Index, IndexHeader, Realtime, arrivals, install_index, load_index, render};

use crate::config::Config;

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

/// Mounts the SD card, installs the built-in index on it if the card's copy
/// differs (older or newer: the firmware's index wins) or is corrupt, and
/// loads the index from it. The card is unmounted on return: nothing else
/// reads it until the next schedule update, so its driver's memory goes to
/// Wi-Fi and TLS.
fn load_from_card(
    slot: SDMMC1<'static>,
    cmd: Gpio15<'static>,
    clk: Gpio14<'static>,
    d0: Gpio2<'static>,
) -> Result<(Index, IndexHeader)> {
    let _card = sd::mount(slot, cmd, clk, d0).context("mounting the SD card")?;
    let mut store = sd::SdStore::new(format!("{}/pocket/index.obax", sd::MOUNT));
    match install_index(&mut store, INDEX) {
        Ok(true) => info!("Installed the schedule index on the SD card"),
        Ok(false) => {}
        // A card that can't take the new copy (full, read-only) holds a
        // different schedule (older, or for other stops): the firmware's
        // wins. Only a bad built-in index leaves the card's copy to load.
        Err(e) if read_header(INDEX).is_ok() => {
            bail!("couldn't install the schedule index on the SD card: {e}")
        }
        Err(e) => warn!("couldn't install the schedule index on the SD card: {e}"),
    }
    heap("card mounted");
    load_index(&mut store)
        .context("loading the schedule index from the SD card")?
        .context("no index on the SD card")
}

fn main() -> Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    heap("boot");

    let config = Config::load()?;
    let p = Peripherals::take()?;
    let sys_loop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    heap("services");

    // A missing or unreadable card shouldn't stop the board: the index is
    // also built into the firmware.
    let (index, header) = match load_from_card(p.sdmmc1, p.pins.gpio15, p.pins.gpio14, p.pins.gpio2)
    {
        Ok(loaded) => loaded,
        Err(e) => {
            warn!("{e:#}; using the schedule index built into the firmware");
            Index::from_bytes(INDEX).context("the built-in schedule index")?
        }
    };
    info!(
        "Loaded the schedule for {} stops (built {}), {} trips",
        index.stops.len(),
        header.built_at,
        index.trips.len()
    );
    heap("index loaded");

    let mut wifi = net::wifi(p.modem, sys_loop, nvs, &config.wifi)?;
    while let Err(e) = net::ensure_connected(&mut wifi) {
        warn!("Wi-Fi: {e:#}; retrying in 10 s");
        std::thread::sleep(Duration::from_secs(10));
    }
    heap("wifi up");

    // Don't show predictions until the clock is right (design doc §9).
    let _sntp = net::sync_clock(&mut wifi)?;
    info!("Clock synced");

    let window = config.window;
    // The last poll's data, kept for carry-forward when there's room.
    let mut previous = has_psram().then(Realtime::default);
    if previous.is_none() {
        info!("No PSRAM: trips that drop out of the feed will show their schedule");
    }
    loop {
        if let Err(e) = net::ensure_connected(&mut wifi) {
            warn!("Wi-Fi: {e:#}");
        }
        let mut realtime = net::fetch_realtime(&config.feeds, &index);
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
        heap("after poll");
        drop(per_stop);
        if let Some(previous) = &mut previous {
            *previous = realtime;
        }
        std::thread::sleep(POLL);
    }
}
