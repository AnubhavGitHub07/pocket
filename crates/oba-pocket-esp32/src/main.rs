//! OneBusAway Pocket on an ESP32: arrivals for your stops on a tricolor
//! e-ink display (and the serial port), straight from the agency's GTFS-RT
//! feeds.
//!
//! Milestones 2 and 3 of the ESP32 design doc: SD card, Wi-Fi, SNTP, index
//! load, real-time polling, display. The board is an Adafruit ESP32 Feather
//! V2 under Adafruit's 2.13" tricolor e-ink FeatherWing, whose microSD slot
//! holds the index. The schedule index is built on a desktop
//! (`oba-pocket export-index`), compiled in, and installed on the card on
//! first boot; building it on the device is milestone 4.

mod config;
mod epd;
mod net;
mod sd;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::gpio::{OutputPin, PinDriver};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::spi::Dma;
use esp_idf_svc::hal::spi::SpiDriver;
use esp_idf_svc::hal::spi::config::DriverConfig;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use log::{info, warn};
use oba_pocket_core::screen::Board;
use oba_pocket_core::store::read_header;
use oba_pocket_core::{Index, IndexHeader, Realtime, arrivals, install_index, load_index, render};

use crate::config::Config;

/// The index built by `oba-pocket export-index`.
static INDEX: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/index.obax"));

/// How often to poll the real-time feeds.
const POLL: Duration = Duration::from_secs(30);

/// The least time between e-ink refreshes. A tricolor panel takes about 15 s
/// to refresh, and Adafruit advises against refreshing it more often than
/// every 3 minutes. The board shows clock times, so it stays right between
/// refreshes; it's redrawn when what it shows changes.
const MIN_REFRESH: Duration = Duration::from_secs(180);

/// Draw the board upside down, for a display mounted the other way up.
const FLIP_DISPLAY: bool = false;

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
fn load_from_card<'d>(
    bus: &'d SpiDriver<'d>,
    cs: impl OutputPin + 'd,
) -> Result<(Index, IndexHeader)> {
    let _card = sd::mount(bus, cs).context("mounting the SD card")?;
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

    // The FeatherWing's display, microSD slot and SRAM share the Feather's
    // SPI bus (SCK 5, MOSI 19, MISO 21). Its chip selects: display 15, SD 14,
    // SRAM 32. The SRAM is unused, so it's deselected for good.
    let bus = SpiDriver::new(
        p.spi2,
        p.pins.gpio5,
        p.pins.gpio19,
        Some(p.pins.gpio21),
        &DriverConfig::default().dma(Dma::Auto(4096)),
    )?;
    let mut sram_cs = PinDriver::output(p.pins.gpio32)?;
    sram_cs.set_high()?;
    let mut sd_cs = p.pins.gpio14;
    // Adding the display to the bus parks its CS high, so it ignores the
    // card's traffic.
    let mut display = epd::Epd::new(&bus, p.pins.gpio15, p.pins.gpio33)?;

    // A missing or unreadable card shouldn't stop the board: the index is
    // also built into the firmware.
    // SAFETY: the SD driver that borrows the pin is dropped, never forgotten,
    // before `sd_cs` is used again.
    let loaded = load_from_card(&bus, unsafe { sd_cs.reborrow() });
    // Keep the unmounted card off the bus while the display talks.
    let mut sd_cs = PinDriver::output(sd_cs)?;
    sd_cs.set_high()?;
    let (index, header) = match loaded {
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

    // What's on the display (None after a failed refresh), and when it was
    // last refreshed.
    let mut shown: Option<(Option<Board>, Instant)> = None;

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

        let may_refresh = shown
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() >= MIN_REFRESH);
        let board = may_refresh
            .then(|| Board::for_index(&index, &per_stop, now, window.minutes_after))
            .filter(|b| {
                shown
                    .as_ref()
                    .is_none_or(|(on_screen, _)| on_screen.as_ref() != Some(b))
            });
        // The board owns its text; free the arrivals before drawing.
        drop(per_stop);
        match &mut previous {
            Some(previous) => *previous = realtime,
            None => drop(realtime),
        }
        if let Some(board) = board {
            let on_screen = match display.show(&board.draw(now, FLIP_DISPLAY)) {
                Ok(()) => {
                    info!("Display refreshed");
                    Some(board)
                }
                Err(e) => {
                    warn!("Display: {e:#}");
                    None
                }
            };
            // Even after a failure, wait out MIN_REFRESH: retrying sooner
            // wouldn't help a panel. Then redraw, changed or not.
            shown = Some((on_screen, Instant::now()));
        }
        heap("after poll");
        // A refresh blocks for ~15 s; count it toward the poll interval.
        std::thread::sleep(POLL.saturating_sub(started.elapsed()));
    }
}
