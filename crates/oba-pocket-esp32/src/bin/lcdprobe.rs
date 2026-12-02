//! Checks a 1602 I²C LCD's wiring: looks for it on the bus on SDA 13 /
//! SCL 14 (the Freenove WROVER layout), listing what else answers if it
//! isn't there, then writes two lines to the LCD.

#[path = "../lcd.rs"]
#[allow(dead_code)] // The probe doesn't need `reset`.
mod lcd;

use esp_idf_svc::hal::peripherals::Peripherals;
use log::{info, warn};

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let p = Peripherals::take()?;
    match lcd::open(p.i2c0, p.pins.gpio13, p.pins.gpio14) {
        Ok(mut lcd) => match lcd.show(["OneBusAway", "Pocket LCD ok ~"]) {
            Ok(()) => info!("RESULT: wrote to the LCD"),
            Err(e) => warn!("RESULT: found the LCD but couldn't write to it: {e:#}"),
        },
        Err(e) => warn!("RESULT: {e:#}"),
    }
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}
