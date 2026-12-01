//! The microSD card and the schedule index saved on it.

use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::Result;
use esp_idf_svc::fs::fatfs::Fatfs;
use esp_idf_svc::hal::gpio::{AnyIOPin, Gpio2, Gpio14, Gpio15};
use esp_idf_svc::hal::sd::mmc::{SDMMC1, SdMmcHostConfiguration, SdMmcHostDriver};
use esp_idf_svc::hal::sd::{SdCardConfiguration, SdCardDriver};
use esp_idf_svc::io::vfs::MountedFatfs;
use oba_pocket_core::{ByteSource, Error, IndexStore};

pub const MOUNT: &str = "/sdcard";

pub type Mounted = MountedFatfs<Fatfs<SdCardDriver<SdMmcHostDriver<'static>>>>;

/// Mounts the board's built-in slot: SDMMC slot 1, 1-bit (CMD 15, CLK 14,
/// D0 2). Keep the result alive; dropping it unmounts the card.
pub fn mount(
    slot: SDMMC1<'static>,
    cmd: Gpio15<'static>,
    clk: Gpio14<'static>,
    d0: Gpio2<'static>,
) -> Result<Mounted> {
    let host = SdMmcHostDriver::new_slot1_1bit(
        slot,
        cmd,
        clk,
        d0,
        None::<AnyIOPin>,
        None::<AnyIOPin>,
        &SdMmcHostConfiguration::new(),
    )?;
    let card = SdCardDriver::new_mmc(host, &SdCardConfiguration::new())?;
    Ok(MountedFatfs::mount(Fatfs::new_sdcard(0, card)?, MOUNT, 4)?)
}

/// An [`IndexStore`] in one file on the card.
///
/// FAT can't rename over an existing file, so a commit deletes the live copy
/// and then renames the temp file. A power cut between the two leaves only
/// the temp file, which was fully written and synced, so [`open`] finishes
/// the commit. (A power cut during the very first write can also leave a
/// lone, torn temp file; [`open`] promotes it too, and loading then rejects
/// it as corrupt, so `install_index` replaces it.)
///
/// [`open`]: IndexStore::open
#[derive(Debug)]
pub struct SdStore {
    path: PathBuf,
}

impl SdStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        SdStore { path: path.into() }
    }

    fn temp(&self) -> PathBuf {
        self.path.with_extension("part")
    }
}

fn io_err(what: &str, path: &Path, e: std::io::Error) -> Error {
    Error::Source(format!("{what} {}: {e}", path.display()))
}

impl IndexStore for SdStore {
    fn write_temp(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let tmp = self.temp();
        if let Some(dir) = tmp.parent() {
            std::fs::create_dir_all(dir).map_err(|e| io_err("creating", dir, e))?;
        }
        let mut f = File::create(&tmp).map_err(|e| io_err("creating", &tmp, e))?;
        f.write_all(bytes)
            .and_then(|()| f.sync_all())
            .map_err(|e| io_err("writing", &tmp, e))
    }

    fn commit(&mut self) -> Result<(), Error> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("removing", &self.path, e)),
        }
        std::fs::rename(self.temp(), &self.path).map_err(|e| io_err("replacing", &self.path, e))
    }

    type Reader = FileSource;

    fn open(&mut self) -> Result<Option<FileSource>, Error> {
        // `try_exists`, not `exists`: a failed stat of the live copy must not
        // look like a missing one, or a commit would delete it.
        if matches!(self.path.try_exists(), Ok(false)) && self.temp().exists() {
            self.commit()?;
        }
        match File::open(&self.path) {
            Ok(f) => Ok(Some(FileSource(BufReader::with_capacity(1024, f)))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err("reading", &self.path, e)),
        }
    }
}

/// A file on the card, read in small buffered chunks so the index decodes
/// without ever being in memory whole.
#[derive(Debug)]
pub struct FileSource(BufReader<File>);

impl ByteSource for FileSource {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.0
            .read(buf)
            .map_err(|e| Error::Source(format!("reading the index: {e}")))
    }
}
