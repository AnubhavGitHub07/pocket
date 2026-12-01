//! Reads GTFS files straight out of the zip, without extracting to disk.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use anyhow::{Context, Result};
use oba_pocket_core::{ByteSource, Error, GtfsSource};
use zip::ZipArchive;
use zip::read::ZipFile;

/// Adapts any `std::io::Read` to the core's `ByteSource`.
#[derive(Debug)]
pub struct ReadSource<R>(pub R);

impl<R: Read> ByteSource for ReadSource<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        // Retry interrupted reads, as `read_to_end` and `io::copy` do.
        loop {
            match self.0.read(buf) {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                r => return r.map_err(|e| Error::Source(e.to_string())),
            }
        }
    }
}

/// Files `build_index` can't do without.
pub const REQUIRED_FILES: [&str; 5] = [
    "agency.txt",
    "stops.txt",
    "routes.txt",
    "trips.txt",
    "stop_times.txt",
];

/// A GTFS zip on disk. Files may sit at the root or inside one folder.
#[derive(Debug)]
pub struct ZipGtfs {
    archive: ZipArchive<BufReader<File>>,
}

impl ZipGtfs {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("couldn't open {}", path.display()))?;
        let archive = ZipArchive::new(BufReader::new(file))
            .with_context(|| format!("{} is not a valid zip file", path.display()))?;
        Ok(ZipGtfs { archive })
    }

    /// True if the zip holds `file`, at the root or inside one folder.
    pub fn contains(&self, file: &str) -> bool {
        self.entry_index(file).is_some()
    }

    fn entry_index(&self, file: &str) -> Option<usize> {
        let nested = format!("/{file}");
        (0..self.archive.len()).find(|&i| {
            self.archive
                .name_for_index(i)
                .is_some_and(|n| n.is_ok_and(|n| n == file || n.ends_with(&nested)))
        })
    }
}

impl GtfsSource for ZipGtfs {
    type Reader<'a> = ReadSource<ZipFile<'a, BufReader<File>>>;

    fn open(&mut self, file: &'static str) -> Result<Option<Self::Reader<'_>>, Error> {
        let Some(i) = self.entry_index(file) else {
            return Ok(None);
        };
        let entry = self
            .archive
            .by_index(i)
            .map_err(|e| Error::Source(format!("{file}: {e}")))?;
        Ok(Some(ReadSource(entry)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zip(dir: &Path, files: &[(&str, &str)]) -> std::path::PathBuf {
        let path = dir.join("g.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for (name, body) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    fn read_all(g: &mut ZipGtfs, file: &'static str) -> Option<String> {
        let mut src = g.open(file).unwrap()?;
        let mut out = Vec::new();
        let mut buf = [0u8; 3];
        loop {
            let n = src.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        Some(String::from_utf8(out).unwrap())
    }

    #[test]
    fn opens_root_and_nested_entries_repeatedly() {
        let dir = tempfile::tempdir().unwrap();
        let path = make_zip(
            dir.path(),
            &[("stops.txt", "a\n1\n"), ("feed/trips.txt", "b\n2\n")],
        );
        let mut g = ZipGtfs::open(&path).unwrap();
        assert_eq!(read_all(&mut g, "stops.txt").as_deref(), Some("a\n1\n"));
        assert_eq!(read_all(&mut g, "stops.txt").as_deref(), Some("a\n1\n"));
        assert_eq!(read_all(&mut g, "trips.txt").as_deref(), Some("b\n2\n"));
        assert_eq!(read_all(&mut g, "routes.txt"), None);
    }

    #[test]
    fn does_not_confuse_similar_names() {
        let dir = tempfile::tempdir().unwrap();
        let path = make_zip(dir.path(), &[("old_stops.txt", "x\n")]);
        let mut g = ZipGtfs::open(&path).unwrap();
        assert_eq!(read_all(&mut g, "stops.txt"), None);
    }

    #[test]
    fn rejects_non_zip_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.zip");
        std::fs::write(&path, "<html>not found</html>").unwrap();
        assert!(ZipGtfs::open(&path).is_err());
    }
}
