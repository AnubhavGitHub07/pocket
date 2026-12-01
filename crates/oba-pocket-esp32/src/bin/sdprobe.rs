//! Finds how this board's built-in microSD slot is wired: tries the common
//! SDMMC and SPI pin sets for classic-ESP32 boards in turn and reports the
//! first that mounts a card.

use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::gpio::AnyIOPin;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::sd::mmc::{SdMmcHostConfiguration, SdMmcHostDriver};
use esp_idf_svc::hal::sd::spi::SdSpiHostDriver;
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::hal::spi::{Dma, SpiDriver, config::DriverConfig};
use esp_idf_svc::io::vfs::MountedFatfs;
use log::{info, warn};

fn list(name: &str) {
    info!("MOUNTED with {name}. Root directory:");
    match std::fs::read_dir("/sdcard") {
        Ok(entries) => {
            for e in entries.flatten() {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                info!("  {:?} ({size} bytes)", e.file_name());
            }
        }
        Err(e) => warn!("  read_dir failed: {e}"),
    }
    let probe = "/sdcard/probe.txt";
    match std::fs::write(probe, b"oba-pocket")
        .and_then(|()| std::fs::read(probe))
        .and_then(|b| std::fs::remove_file(probe).map(|()| b))
    {
        Ok(b) if b == b"oba-pocket" => info!("  write/read/delete OK"),
        Ok(_) => warn!("  read back different bytes"),
        Err(e) => warn!("  write test failed: {e}"),
    }
}

/// Lends a peripheral to one attempt's driver.
///
/// SAFETY: each attempt's driver is dropped before the next attempt reuses
/// the peripheral, so no two live drivers ever share one.
macro_rules! rb {
    ($x:expr) => {
        unsafe { $x.reborrow() }
    };
}

macro_rules! attempt {
    ($name:expr, $card:expr) => {{
        info!("Trying {} ...", $name);
        let result = (|| -> anyhow::Result<()> {
            let card = $card?;
            let fs = Fatfs::new_sdcard(0, card)?;
            let _mounted = MountedFatfs::mount(fs, "/sdcard", 4)?;
            list($name);
            Ok(())
        })();
        match result {
            Ok(()) => {
                info!("RESULT: {}", $name);
                true
            }
            Err(e) => {
                warn!("  no card: {e}");
                false
            }
        }
    }};
}

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut p = Peripherals::take()?;
    let pins = &mut p.pins;

    // 1. SDMMC slot 1, 1-bit (CLK 14, CMD 15, D0 2): ESP32-CAM and most
    //    boards with a native SD slot. Also works when D1–D3 are wired.
    let found = attempt!(
        "SDMMC 1-bit (CLK14 CMD15 D0=2)",
        SdMmcHostDriver::new_slot1_1bit(
            rb!(p.sdmmc1),
            rb!(pins.gpio15),
            rb!(pins.gpio14),
            rb!(pins.gpio2),
            None::<AnyIOPin>,
            None::<AnyIOPin>,
            &SdMmcHostConfiguration::new(),
        )
        .and_then(|host| SdCardDriver::new_mmc(host, &SdCardConfiguration::new()))
    );

    // SPI pin sets: (name, sck, mosi, miso, cs).
    macro_rules! spi {
        ($name:expr, $spi:expr, $sck:expr, $mosi:expr, $miso:expr, $cs:expr) => {
            attempt!(
                $name,
                SpiDriver::new(
                    $spi,
                    $sck,
                    $mosi,
                    Some($miso),
                    &DriverConfig::default().dma(Dma::Auto(4096)),
                )
                .and_then(|spi| SdSpiHostDriver::new(
                    spi,
                    Some($cs),
                    AnyIOPin::none(),
                    AnyIOPin::none(),
                    AnyIOPin::none(),
                    None,
                ))
                .and_then(|host| SdCardDriver::new_spi(host, &SdCardConfiguration::new()))
            )
        };
    }

    // 2. SPI on the SD pins (SCK 14, MOSI 15, MISO 2, CS 13): TTGO T8,
    //    LilyGO LoRa32 / T-Beam.
    let found = found
        || spi!(
            "SPI SCK14 MOSI15 MISO2 CS13",
            rb!(p.spi2),
            rb!(pins.gpio14),
            rb!(pins.gpio15),
            rb!(pins.gpio2),
            rb!(pins.gpio13)
        );
    // 3. VSPI defaults (SCK 18, MOSI 23, MISO 19, CS 5).
    let found = found
        || spi!(
            "SPI SCK18 MOSI23 MISO19 CS5",
            rb!(p.spi3),
            rb!(pins.gpio18),
            rb!(pins.gpio23),
            rb!(pins.gpio19),
            rb!(pins.gpio5)
        );
    // 4. VSPI pins with CS 4 (Wemos/LOLIN D32 Pro).
    let found = found
        || spi!(
            "SPI SCK18 MOSI23 MISO19 CS4",
            rb!(p.spi3),
            rb!(pins.gpio18),
            rb!(pins.gpio23),
            rb!(pins.gpio19),
            rb!(pins.gpio4)
        );
    // 5. HSPI defaults (SCK 14, MOSI 13, MISO 12, CS 15).
    let found = found
        || spi!(
            "SPI SCK14 MOSI13 MISO12 CS15",
            rb!(p.spi2),
            rb!(pins.gpio14),
            rb!(pins.gpio13),
            rb!(pins.gpio12),
            rb!(pins.gpio15)
        );

    if !found {
        warn!("RESULT: no card found on any known wiring");
    }
    Ok(())
}
