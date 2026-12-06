//! Adafruit ESP32 Feather V2 under the 2.13" tricolor e-ink FeatherWing,
//! whose microSD slot holds the index.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use esp_idf_svc::hal::gpio::{Output, OutputPin, PinDriver, Pins};
use esp_idf_svc::hal::i2c::I2C0;
use esp_idf_svc::hal::spi::config::DriverConfig;
use esp_idf_svc::hal::spi::{Dma, SPI2, SpiDriver};
use log::{info, warn};
use oba_pocket_core::screen::{Board, Panel};
use oba_pocket_core::store::read_header;
use oba_pocket_core::text::fold;
use oba_pocket_core::{Arrival, Index, IndexHeader, install_and_load, load_index};

use crate::display::Display;
use crate::{INDEX, epd, heap, sd};

/// The least time between e-ink refreshes. A tricolor panel takes about 15 s
/// to refresh, and Adafruit advises against refreshing it more often than
/// every 3 minutes. The board shows clock times, so it stays right between
/// refreshes; it's redrawn when what it shows changes.
const MIN_REFRESH: Duration = Duration::from_secs(180);

/// Draw the board upside down, for a display mounted the other way up.
const FLIP_DISPLAY: bool = false;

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
    let mut store = sd::index_store();
    heap("card mounted");
    match install_and_load(&mut store, INDEX) {
        Ok(loaded) => {
            if loaded.installed {
                info!("Installed the schedule index on the SD card");
            }
            Ok((loaded.index, loaded.header))
        }
        // A card that can't take or load the new copy (full, read-only)
        // holds a different schedule (older, or for other stops): the
        // firmware's wins. Only a bad built-in index leaves the card's copy
        // to load.
        Err(e) if read_header(INDEX).is_ok() => {
            bail!("couldn't install or load the schedule index on the SD card: {e}")
        }
        Err(e) => {
            warn!("the built-in schedule index is bad ({e}); loading the SD card's");
            load_index(&mut store)
                .context("loading the schedule index from the SD card")?
                .context("no index on the SD card")
        }
    }
}

pub struct Eink {
    epd: epd::Epd<'static>,
    /// What's on the panel (None after a failed refresh), and when it was
    /// last refreshed. None until the first arrivals.
    shown: Option<(Option<Board>, Instant)>,
    /// The stops with a note in place of arrivals, drawn at boot (until then
    /// the panel keeps whatever it showed before power-off, which could pass
    /// for real times), and again with the reason if setup fails. Dropped
    /// once arrivals are shown.
    waiting: Option<Board>,
    /// The SRAM's and SD card's chip selects, kept deselected.
    _held_high: [PinDriver<'static, Output>; 2],
}

/// Sets up the wing and loads the index.
pub fn setup(
    pins: Pins,
    spi2: SPI2<'static>,
    _i2c0: I2C0<'static>,
) -> Result<(Index, IndexHeader, impl Display)> {
    // The bus outlives everything (the display borrows it), so it's leaked.
    // The wing's display, microSD slot and SRAM share the Feather's SPI bus
    // (SCK 5, MOSI 19, MISO 21). Its chip selects: display 15, SD 14,
    // SRAM 32. The SRAM is unused, so it's deselected for good.
    let bus: &'static SpiDriver<'static> = Box::leak(Box::new(SpiDriver::new(
        spi2,
        pins.gpio5,
        pins.gpio19,
        Some(pins.gpio21),
        &DriverConfig::default().dma(Dma::Auto(4096)),
    )?));
    let mut sram_cs = PinDriver::output(pins.gpio32)?;
    sram_cs.set_high()?;
    let mut sd_cs = pins.gpio14;
    // Adding the display to the bus parks its CS high, so it ignores the
    // card's traffic.
    let mut epd = epd::Epd::new(bus, pins.gpio15, pins.gpio33)?;

    // A missing or unreadable card shouldn't stop the board: the index is
    // also built into the firmware.
    // SAFETY: the SD driver that borrows the pin is dropped, never forgotten,
    // before `sd_cs` is used again.
    let loaded = load_from_card(bus, unsafe { sd_cs.reborrow() });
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
    // About 15 s before Wi-Fi starts, and the first arrivals take another
    // refresh: the cost of never showing the last session's times as live.
    let waiting = Board::waiting(
        &index,
        "Waiting for real-time data",
        &Panel::FEATHERWING_213,
    );
    draw_unstamped(&mut epd, &waiting);
    Ok((
        index,
        header,
        Eink {
            epd,
            shown: None,
            waiting: Some(waiting),
            _held_high: [sram_cs, sd_cs],
        },
    ))
}

/// Draws a board with no "updated" time (the clock may not be set), not
/// counted toward [`MIN_REFRESH`]: the first arrivals follow as soon as
/// they're ready.
fn draw_unstamped(epd: &mut epd::Epd<'static>, board: &Board) {
    match epd.show(&board.draw(None, FLIP_DISPLAY)) {
        Ok(()) => info!("Display refreshed"),
        Err(e) => warn!("Display: {e:#}"),
    }
}

impl Display for Eink {
    /// The board to draw, if it's time for a refresh and the board has
    /// changed.
    type Pending = Option<Board>;

    /// Nothing: a refresh takes 15 s. Setup drew the waiting board.
    fn status(&mut self, _text: &str) {}

    /// Draws the stops with `text` under each, unless arrivals were shown.
    fn failed(&mut self, text: &str) {
        if let Some(board) = &mut self.waiting {
            // Folded like the note Board::waiting put there.
            let text = fold(text, Panel::FEATHERWING_213.layout.charset);
            for section in &mut board.sections {
                section.empty = Some(text.clone());
            }
            draw_unstamped(&mut self.epd, board);
        }
    }

    /// Builds nothing during the cooldown, so a poll then takes no more
    /// memory than the arrivals.
    fn prepare(
        &mut self,
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Option<Board> {
        let may_refresh = self
            .shown
            .as_ref()
            .is_none_or(|(_, at)| at.elapsed() >= MIN_REFRESH);
        may_refresh
            .then(|| Board::for_index(index, per_stop, now, minutes_after, &Panel::FEATHERWING_213))
            .filter(|b| {
                self.shown
                    .as_ref()
                    .is_none_or(|(on_screen, _)| on_screen.as_ref() != Some(b))
            })
    }

    /// Draws what [`prepare`](Self::prepare) returned: about 15 s.
    fn show(&mut self, board: Option<Board>, now: i64) {
        let Some(board) = board else { return };
        self.waiting = None;
        let on_screen = match self.epd.show(&board.draw(Some(now), FLIP_DISPLAY)) {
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
        self.shown = Some((on_screen, Instant::now()));
    }
}
