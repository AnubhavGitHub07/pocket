//! Adafruit's 2.13" HD tricolor e-ink FeatherWing (product 4814): a 250×122
//! SSD1680 panel on the Feather's SPI bus.
//!
//! The commands and their order follow Adafruit_EPD's `ThinkInk_213_Tricolor_RW`.
//! The wing ties the panel's reset to the Feather's and leaves BUSY on a
//! solder pad, so, like Adafruit_EPD without those pins, this resets the
//! controller with a command and waits fixed times for it.

use std::thread::sleep;
use std::time::Duration;

use anyhow::Result;
use esp_idf_svc::hal::gpio::{Output, OutputPin, PinDriver};
use esp_idf_svc::hal::spi::config::Config;
use esp_idf_svc::hal::spi::{SpiDeviceDriver, SpiDriver};
use esp_idf_svc::hal::units::FromValueType;
use oba_pocket_core::screen::{Frame, HEIGHT, WIDTH};

const SW_RESET: u8 = 0x12;
const DRIVER_CONTROL: u8 = 0x01;
const GATE_VOLTAGE: u8 = 0x03;
const SOURCE_VOLTAGE: u8 = 0x04;
const DATA_MODE: u8 = 0x11;
const MASTER_ACTIVATE: u8 = 0x20;
const DISP_CTRL2: u8 = 0x22;
const WRITE_RAM_BW: u8 = 0x24;
const WRITE_RAM_RED: u8 = 0x26;
const WRITE_VCOM: u8 = 0x2C;
const WRITE_BORDER: u8 = 0x3C;
const SET_RAMXPOS: u8 = 0x44;
const SET_RAMYPOS: u8 = 0x45;
const SET_RAMXCOUNT: u8 = 0x4E;
const SET_RAMYCOUNT: u8 = 0x4F;

/// This panel's first source byte in the controller's RAM. Adafruit_EPD
/// uses 1, but on the FPC-A002 panel that draws everything 8 px low, over 8
/// rows of uninitialized RAM.
const XRAM_OFFSET: u8 = 0;

/// How long Adafruit_EPD waits for BUSY when it isn't connected.
const BUSY_WAIT: Duration = Duration::from_millis(500);
/// And how long a tricolor refresh can take beyond that.
const REFRESH: Duration = Duration::from_millis(13_000);

pub struct Epd<'d> {
    spi: SpiDeviceDriver<'d, &'d SpiDriver<'d>>,
    dc: PinDriver<'d, Output>,
}

impl<'d> Epd<'d> {
    pub fn new(
        bus: &'d SpiDriver<'d>,
        cs: impl OutputPin + 'd,
        dc: impl OutputPin + 'd,
    ) -> Result<Self> {
        // SPI mode 0, the default.
        let config = Config::new().baudrate(4.MHz().into());
        Ok(Epd {
            spi: SpiDeviceDriver::new(bus, Some(cs), &config)?,
            dc: PinDriver::output(dc)?,
        })
    }

    fn command(&mut self, cmd: u8, data: &[u8]) -> Result<()> {
        self.dc.set_low()?;
        self.spi.write(&[cmd])?;
        if !data.is_empty() {
            self.dc.set_high()?;
            self.spi.write(data)?;
        }
        Ok(())
    }

    fn ram_start(&mut self) -> Result<()> {
        self.command(SET_RAMXCOUNT, &[XRAM_OFFSET])?;
        self.command(SET_RAMYCOUNT, &[0, 0])
    }

    /// Draws `frame`: about 15 seconds, all of it spent waiting.
    pub fn show(&mut self, frame: &Frame) -> Result<()> {
        let last_gate = (WIDTH - 1) as u16;
        let last_byte = HEIGHT.div_ceil(8) as u8 - 1 + XRAM_OFFSET;

        self.command(SW_RESET, &[])?;
        sleep(BUSY_WAIT + Duration::from_millis(20));
        self.command(DATA_MODE, &[0x03])?; // X then Y, both increasing
        self.command(WRITE_BORDER, &[0x05])?;
        self.command(WRITE_VCOM, &[0x36])?;
        self.command(GATE_VOLTAGE, &[0x17])?;
        self.command(SOURCE_VOLTAGE, &[0x41, 0x00, 0x32])?;
        self.command(SET_RAMXPOS, &[XRAM_OFFSET, last_byte])?;
        let [lo, hi] = last_gate.to_le_bytes();
        self.command(SET_RAMYPOS, &[0, 0, lo, hi])?;
        self.command(DRIVER_CONTROL, &[lo, hi, 0])?;

        self.ram_start()?;
        self.command(WRITE_RAM_BW, frame.black_plane())?;
        self.ram_start()?;
        self.command(WRITE_RAM_RED, frame.red_plane())?;

        // Load the temperature and the panel's own waveform, then refresh.
        self.command(DISP_CTRL2, &[0xF4])?;
        self.command(MASTER_ACTIVATE, &[])?;
        sleep(BUSY_WAIT + REFRESH);

        // Without a reset line there's no waking from deep sleep, so park
        // the controller with a reset instead.
        self.command(SW_RESET, &[])?;
        sleep(BUSY_WAIT);
        Ok(())
    }
}
