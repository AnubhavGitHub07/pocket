//! Freenove ESP32-WROVER with a 1602 I²C character LCD on SDA 13 / SCL 14.
//! There's no SD card: the index built into the firmware is loaded
//! directly.
//!
//! Wired differently? The pins are named once, in `setup`. Any HD44780 +
//! PCF8574 module works; the driver finds its address.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use esp_idf_svc::hal::gpio::Pins;
use esp_idf_svc::hal::i2c::I2C0;
use esp_idf_svc::hal::spi::SPI2;
use log::{info, warn};
use oba_pocket_core::display::{KEEP_PER_ROUTE, Snapshot};
use oba_pocket_core::lcd::screens;
use oba_pocket_core::{Arrival, Index, IndexHeader};

use crate::display::Display;
use crate::{INDEX, lcd, unix_now};

/// How long each bus stays on the bottom row.
const ROTATE: Duration = Duration::from_secs(3);

/// What the LCD shows.
enum Content {
    /// Before the first poll: what the board is doing.
    Status(String),
    Buses(Snapshot),
}

pub struct Lcd {
    content: Arc<Mutex<Content>>,
}

/// Starts the LCD and loads the index.
pub fn setup(
    pins: Pins,
    _spi2: SPI2<'static>,
    i2c0: I2C0<'static>,
) -> Result<(Index, IndexHeader, impl Display)> {
    let (index, header) = Index::from_bytes(INDEX).context("the built-in schedule index")?;
    let content = Arc::new(Mutex::new(Content::Status("Starting".into())));
    // Without an LCD the board still prints arrivals on the serial port.
    // The LCD's SDA and SCL.
    match lcd::open(i2c0, pins.gpio13, pins.gpio14) {
        Ok(lcd) => {
            let content = content.clone();
            if let Err(e) = std::thread::Builder::new()
                .name("lcd".into())
                .stack_size(8192)
                .spawn(move || run(lcd, &content))
            {
                warn!("LCD: couldn't start its thread: {e}");
            }
        }
        Err(e) => warn!("LCD: {e:#}"),
    }
    Ok((index, header, Lcd { content }))
}

/// Shows the content, stepping through the pages: on its own thread, so
/// the countdowns and rotation carry on through a poll's download.
fn run(mut lcd: lcd::Lcd<'static>, content: &Mutex<Content>) {
    let mut step = 0usize;
    let mut failing = false;
    loop {
        let (rows, wait) = match &*content.lock().unwrap_or_else(|e| e.into_inner()) {
            Content::Status(s) => {
                step = 0;
                (
                    vec!["OneBusAway".into(), s.clone()],
                    Duration::from_millis(250),
                )
            }
            Content::Buses(snapshot) => {
                let mut screens = screens(snapshot, unix_now(), lcd::SIZE);
                let screen = screens.swap_remove(step % screens.len());
                step = step.wrapping_add(1);
                (screen, ROTATE)
            }
        };
        // A failed write can leave the LCD halfway through a byte, so set
        // it up again before the next one.
        if failing && lcd.reset().is_err() {
            std::thread::sleep(wait);
            continue;
        }
        // As many rows as the driver has (`lcd::SIZE`), blank past the end.
        match lcd.show(std::array::from_fn(|i| {
            rows.get(i).map_or("", String::as_str)
        })) {
            Ok(()) => failing = false,
            Err(e) if !failing => {
                warn!("LCD: {e:#}");
                failing = true;
            }
            Err(_) => {}
        }
        std::thread::sleep(wait);
    }
}

impl Display for Lcd {
    type Pending = Snapshot;

    /// Shows what the board is doing, until the first arrivals.
    fn status(&mut self, text: &str) {
        *self.content.lock().unwrap_or_else(|e| e.into_inner()) = Content::Status(text.into());
    }

    fn prepare(
        &mut self,
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Snapshot {
        Snapshot::for_index(index, per_stop, now, minutes_after, KEEP_PER_ROUTE)
    }

    fn show(&mut self, snapshot: Snapshot, now: i64) {
        for screen in screens(&snapshot, now, lcd::SIZE) {
            info!("LCD: [{}]", screen.join("] ["));
        }
        *self.content.lock().unwrap_or_else(|e| e.into_inner()) = Content::Buses(snapshot);
    }
}
