//! A 16×2 character LCD (HD44780) behind a PCF8574 I²C expander: the common
//! "1602 IIC" module, including Freenove's.
//!
//! The expander's pins drive the LCD's 4-bit bus: P0 RS, P1 RW, P2 E,
//! P3 backlight, P4–P7 D4–D7. Every write to the LCD is a nibble latched by
//! pulsing E, so one character is four expander bytes.

use std::thread::sleep;
use std::time::Duration;

use anyhow::{Result, bail};
use esp_idf_svc::hal::delay::BLOCK;
use esp_idf_svc::hal::gpio::{InputPin, OutputPin};
use esp_idf_svc::hal::i2c::{I2C0, I2cConfig, I2cDriver};
use esp_idf_svc::hal::units::FromValueType;
use log::info;
use oba_pocket_core::lcd::Geometry;

/// The size this driver handles: the 1602. A 20×4 module would also need
/// its row addresses (`0x00, 0x40, 0x14, 0x54`) in `ROW_START`.
pub const SIZE: Geometry = Geometry::LCD_1602;
const COLS: usize = SIZE.cols;
const ROWS: usize = SIZE.rows;

const RS: u8 = 0x01;
const E: u8 = 0x04;
const BACKLIGHT: u8 = 0x08;

const CLEAR: u8 = 0x01;
const ENTRY_LEFT: u8 = 0x06;
const DISPLAY_ON: u8 = 0x0C;
const FUNCTION_4BIT_2LINE: u8 = 0x28;
const SET_CGRAM: u8 = 0x40;
const SET_DDRAM: u8 = 0x80;
/// Where each row starts in display RAM.
const ROW_START: [u8; ROWS] = [0x00, 0x40];

/// The PCF8574's addresses (0x20–0x27) and the PCF8574A's (0x38–0x3F).
/// Modules usually ship at 0x27 or 0x3F, so those go first.
const ADDRESSES: [u8; 16] = [
    0x27, 0x3F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E,
];

/// Opens the I²C bus on `sda` and `scl` and finds the LCD on it.
pub fn open(
    i2c0: I2C0<'static>,
    sda: impl InputPin + OutputPin + 'static,
    scl: impl InputPin + OutputPin + 'static,
) -> Result<Lcd<'static>> {
    // The module pulls the lines up itself, to its 5 V supply.
    let config = I2cConfig::new()
        .baudrate(100.kHz().into())
        .sda_enable_pullup(false)
        .scl_enable_pullup(false);
    Lcd::new(I2cDriver::new(i2c0, sda, scl, &config)?)
}

/// Whether a device acknowledges `addr`. An absent one NACKs at once; only
/// a stuck bus waits out the 10 ticks.
fn responds(i2c: &mut I2cDriver<'_>, addr: u8) -> bool {
    i2c.write(addr, &[], 10).is_ok()
}

pub struct Lcd<'d> {
    i2c: I2cDriver<'d>,
    addr: u8,
    /// What's on screen, so unchanged rows aren't rewritten.
    shown: [[u8; COLS]; ROWS],
}

impl<'d> Lcd<'d> {
    /// Finds the LCD's expander on the bus and sets the LCD up.
    fn new(mut i2c: I2cDriver<'d>) -> Result<Self> {
        // The expander's own addresses first: a full scan, only to say what
        // else is there, could take seconds on a bus with nothing on it.
        let Some(addr) = ADDRESSES.into_iter().find(|&a| responds(&mut i2c, a)) else {
            let found: Vec<u8> = (0x08..0x78).filter(|&a| responds(&mut i2c, a)).collect();
            bail!("no LCD on the I2C bus (found {found:02x?})");
        };
        info!("LCD at {addr:#04x}");
        let mut lcd = Lcd {
            i2c,
            addr,
            shown: [[b' '; COLS]; ROWS],
        };
        lcd.init()?;
        Ok(lcd)
    }

    fn expander(&mut self, bytes: &[u8]) -> Result<()> {
        Ok(self.i2c.write(self.addr, bytes, BLOCK)?)
    }

    /// Latches the high nibble of `value` with RS set to `rs`.
    fn nibble(&mut self, value: u8, rs: u8) -> Result<()> {
        let b = (value & 0xF0) | BACKLIGHT | rs;
        self.expander(&[b | E, b])
    }

    fn send(&mut self, value: u8, rs: u8) -> Result<()> {
        let hi = (value & 0xF0) | BACKLIGHT | rs;
        let lo = (value << 4) | BACKLIGHT | rs;
        // Each byte takes ~90 µs at 100 kHz: longer than the E pulse and the
        // 37 µs most commands need.
        self.expander(&[hi | E, hi, lo | E, lo])
    }

    fn command(&mut self, cmd: u8) -> Result<()> {
        self.send(cmd, 0)
    }

    /// The HD44780's initialization by instruction, which works whatever
    /// state it powered up in (8-bit, or halfway through a 4-bit byte).
    fn init(&mut self) -> Result<()> {
        sleep(Duration::from_millis(50));
        self.expander(&[BACKLIGHT])?;
        for wait in [4500, 150, 150] {
            self.nibble(0x30, 0)?;
            sleep(Duration::from_micros(wait));
        }
        self.nibble(0x20, 0)?;
        self.command(FUNCTION_4BIT_2LINE)?;
        self.command(DISPLAY_ON)?;
        self.command(ENTRY_LEFT)?;
        self.define(0, &TILDE)?;
        self.command(CLEAR)?;
        sleep(Duration::from_millis(2));
        Ok(())
    }

    /// Sets the LCD up again, after a failed write may have left it out of
    /// step, and forgets what was on screen.
    pub fn reset(&mut self) -> Result<()> {
        self.shown = [[b' '; COLS]; ROWS];
        self.init()
    }

    /// Stores a 5×8 glyph in character slot `slot` (0–7).
    fn define(&mut self, slot: u8, rows: &[u8; 8]) -> Result<()> {
        self.command(SET_CGRAM | (slot << 3))?;
        for &r in rows {
            self.send(r, RS)?;
        }
        Ok(())
    }

    /// Shows `lines`, cut or padded to 16 columns. Only changed rows are
    /// written.
    pub fn show(&mut self, lines: [&str; ROWS]) -> Result<()> {
        for (row, text) in lines.into_iter().enumerate() {
            let cells = cells(text);
            if cells == self.shown[row] {
                continue;
            }
            self.command(SET_DDRAM | ROW_START[row])?;
            for c in cells {
                self.send(c, RS)?;
            }
            self.shown[row] = cells;
        }
        Ok(())
    }
}

/// A tilde: the LCD's ROM has an arrow at `~`.
const TILDE: [u8; 8] = [0, 0, 0b01000, 0b10101, 0b00010, 0, 0, 0];

/// `text` in the LCD's character ROM (Hitachi A00), 16 columns wide. ASCII
/// maps to itself except `\` (a yen sign in ROM) and `~` (an arrow, so a
/// custom glyph). Anything else, which ROM lacks, shows as `?`.
pub fn cells(text: &str) -> [u8; COLS] {
    let mut out = [b' '; COLS];
    for (cell, ch) in out.iter_mut().zip(text.chars()) {
        *cell = match ch {
            '~' => 0,
            '\\' => b'/',
            ' '..='}' => ch as u8,
            _ => b'?',
        };
    }
    out
}
