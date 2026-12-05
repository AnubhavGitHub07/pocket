//! Files, for platforms with `std` (the CLI and the ESP32's SD card).

use alloc::format;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use crate::{ByteSource, Error, IndexStore};

/// An [`IndexStore`] in one file. A save writes `<path>.part`, syncs it, and
/// renames it over `path`, so a crash never leaves a torn index.
///
/// FAT can't rename over an existing file, so there ([`for_fat`]) a commit
/// deletes the live copy first. A power cut between the two leaves only the
/// temp file, which was fully written and synced, so [`open`] finishes the
/// commit. (A power cut during the very first write can also leave a lone,
/// torn temp file; [`open`] promotes it too, loading then rejects it as
/// corrupt, and [`install_and_load`](crate::install_and_load) replaces it.)
///
/// [`for_fat`]: FileStore::for_fat
/// [`open`]: IndexStore::open
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
    delete_first: bool,
    read_buffer: usize,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        FileStore {
            path: path.into(),
            delete_first: false,
            read_buffer: 8 * 1024,
        }
    }

    /// Commits by deleting the live copy and then renaming, for FAT.
    pub fn for_fat(self) -> Self {
        FileStore {
            delete_first: true,
            ..self
        }
    }

    /// Reads through a buffer of `bytes` (8 KB by default), for a device
    /// short of memory.
    pub fn read_buffer(self, bytes: usize) -> Self {
        FileStore {
            read_buffer: bytes,
            ..self
        }
    }

    fn temp(&self) -> PathBuf {
        let mut name = std::ffi::OsString::from(self.path.file_name().unwrap_or_default());
        name.push(".part");
        self.path.with_file_name(name)
    }
}

fn io_err(what: &str, path: &Path, e: std::io::Error) -> Error {
    Error::Source(format!("{what} {}: {e}", path.display()))
}

impl IndexStore for FileStore {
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
        if self.delete_first {
            match std::fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err("removing", &self.path, e)),
            }
        }
        std::fs::rename(self.temp(), &self.path).map_err(|e| io_err("replacing", &self.path, e))
    }

    type Reader = ReadSource<BufReader<File>>;

    fn open(&mut self) -> Result<Option<Self::Reader>, Error> {
        // `try_exists`, not `exists`: a failed stat of the live copy must not
        // look like a missing one, or a commit would delete it.
        if self.delete_first && matches!(self.path.try_exists(), Ok(false)) && self.temp().exists()
        {
            self.commit()?;
        }
        match File::open(&self.path) {
            Ok(f) => Ok(Some(ReadSource(BufReader::with_capacity(
                self.read_buffer,
                f,
            )))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err("reading", &self.path, e)),
        }
    }
}

/// A [`std::io::Read`] (a file, a ZIP entry, an HTTP body) as a
/// [`ByteSource`].
#[derive(Debug)]
pub struct ReadSource<R>(pub R);

impl<R: Read> ByteSource for ReadSource<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        // Retry interrupted reads, as `read_to_end` and `io::copy` do.
        loop {
            match self.0.read(buf) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                r => return r.map_err(|e| Error::Source(format!("{e}"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{IndexHeader, load_index, save_index};
    use crate::testutil::{feed, stop};
    use crate::{ByteSource, Error, IndexStore, build_index};

    const HEADER: IndexHeader = IndexHeader {
        feed_hash: [3; 16],
        built_at: 1_700_000_000,
    };

    fn index(stop_id: &str) -> crate::Index {
        build_index(&mut feed(), &[stop(stop_id, &[])]).unwrap()
    }

    #[test]
    fn saves_and_replaces_through_either_kind_of_commit() {
        for fat in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("cache/index.obax");
            let new = || {
                let store = FileStore::new(&path);
                if fat { store.for_fat() } else { store }
            };
            assert_eq!(load_index(&mut new()).unwrap(), None);
            save_index(&mut new(), &index("S1"), HEADER).unwrap();
            save_index(&mut new(), &index("S2"), HEADER).unwrap();
            let (ix, _) = load_index(&mut new().read_buffer(64)).unwrap().unwrap();
            assert_eq!(ix, index("S2"), "fat: {fat}");
            assert!(!path.with_extension("obax.part").exists());
        }
    }

    #[test]
    fn a_fat_commit_cut_between_its_delete_and_rename_is_finished_on_open() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.obax");
        let mut store = FileStore::new(&path).for_fat();
        store.write_temp(&index("S1").to_bytes(HEADER)).unwrap();
        // The live copy was deleted; the power went before the rename.
        assert!(!path.exists());
        let (ix, _) = load_index(&mut store).unwrap().unwrap();
        assert_eq!(ix, index("S1"));
        assert!(path.exists());
    }

    #[test]
    fn a_leftover_temp_file_does_not_replace_the_live_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.obax");
        let mut store = FileStore::new(&path).for_fat();
        save_index(&mut store, &index("S1"), HEADER).unwrap();
        store.write_temp(b"torn").unwrap();
        assert_eq!(load_index(&mut store).unwrap().unwrap().0, index("S1"));
    }

    #[test]
    fn read_source_retries_interrupted_reads() {
        struct Flaky(bool);
        impl std::io::Read for Flaky {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if core::mem::replace(&mut self.0, false) {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                buf[0] = 7;
                Ok(1)
            }
        }
        let mut buf = [0; 4];
        assert_eq!(ReadSource(Flaky(true)).read(&mut buf), Ok(1));
        assert_eq!(buf[0], 7);

        struct Broken;
        impl std::io::Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("unplugged"))
            }
        }
        assert!(
            matches!(ReadSource(Broken).read(&mut buf), Err(Error::Source(e)) if e.contains("unplugged"))
        );
    }
}
