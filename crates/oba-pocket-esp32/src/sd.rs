//! The microSD card and the schedule index saved on it.

use anyhow::Result;
use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::gpio::{AnyIOPin, OutputPin};
use esp_idf_svc::hal::sd::spi::SdSpiHostDriver;
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::hal::spi::SpiDriver;
use esp_idf_svc::io::vfs::MountedFatfs;
use oba_pocket_core::file::FileStore;

pub const MOUNT: &str = "/sdcard";

pub type Mounted<'d> = MountedFatfs<Fatfs<SdCardDriver<SdSpiHostDriver<'d, &'d SpiDriver<'d>>>>>;

/// Mounts the card in the e-ink FeatherWing's slot, which shares the SPI bus
/// with the display. Keep the result alive; dropping it unmounts the card.
pub fn mount<'d>(bus: &'d SpiDriver<'d>, cs: impl OutputPin + 'd) -> Result<Mounted<'d>> {
    let host = SdSpiHostDriver::new(
        bus,
        Some(cs),
        AnyIOPin::none(),
        AnyIOPin::none(),
        AnyIOPin::none(),
        None,
    )?;
    let card = SdCardDriver::new_spi(host, &SdCardConfiguration::new())?;
    Ok(MountedFatfs::mount(Fatfs::new_sdcard(0, card)?, MOUNT, 4)?)
}

/// The schedule index on the card: FAT can't rename over a file, and the
/// index is read through a small buffer, so it decodes without ever being
/// in memory whole.
pub fn index_store() -> FileStore {
    FileStore::new(format!("{MOUNT}/pocket/index.obax"))
        .for_fat()
        .read_buffer(1024)
}
