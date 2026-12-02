//! Freenove ESP32-WROVER with a 1602 I²C character LCD on SDA 13 / SCL 14.
//! There's no SD card: the index built into the firmware is loaded
//! directly.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use esp_idf_svc::hal::gpio::Pins;
use esp_idf_svc::hal::i2c::I2C0;
use esp_idf_svc::hal::spi::SPI2;
use log::{info, warn};
use oba_pocket_core::lcd::Pages;
use oba_pocket_core::{Arrival, Index, IndexHeader};

use crate::{INDEX, lcd, unix_now};

/// How long each bus stays on the bottom row.
const ROTATE: Duration = Duration::from_secs(3);

/// What the LCD shows.
enum Content {
    /// Before the first poll: what the board is doing.
    Status(String),
    Pages(Pages),
}

pub struct Display {
    content: Arc<Mutex<Content>>,
}

/// Starts the LCD and loads the index.
pub fn setup(
    pins: Pins,
    _spi2: SPI2<'static>,
    i2c0: I2C0<'static>,
) -> Result<(Index, IndexHeader, Display)> {
    let (index, header) = Index::from_bytes(INDEX).context("the built-in schedule index")?;
    let content = Arc::new(Mutex::new(Content::Status("Starting".into())));
    // Without an LCD the board still prints arrivals on the serial port.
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
    Ok((index, header, Display { content }))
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
                (["OneBusAway".into(), s.clone()], Duration::from_millis(250))
            }
            Content::Pages(p) => {
                let screens = p.screens(unix_now());
                let screen = screens[step % screens.len()].clone();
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
        match lcd.show([&rows[0], &rows[1]]) {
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

impl Display {
    /// Shows what the board is doing, until the first arrivals.
    pub fn status(&mut self, text: &str) {
        *self.content.lock().unwrap_or_else(|e| e.into_inner()) = Content::Status(text.into());
    }

    pub fn prepare(
        &mut self,
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Pages {
        Pages::for_index(index, per_stop, now, minutes_after)
    }

    pub fn show(&mut self, pages: Pages, now: i64) {
        for [top, bottom] in pages.screens(now) {
            info!("LCD: [{top}] [{bottom}]");
        }
        *self.content.lock().unwrap_or_else(|e| e.into_inner()) = Content::Pages(pages);
    }
}
