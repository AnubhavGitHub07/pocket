//! Caching the built schedule index next to the GTFS zip, so the CLI only
//! rebuilds it when the zip or the configured stops change.

use std::fs::File;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use oba_pocket_core::{
    Error, Index, IndexHeader, IndexStore, StopFilter, build_index, load_index_if, save_index,
};

use crate::gtfs_zip::{ReadSource, ZipGtfs};

/// An [`IndexStore`] backed by one file. Saves write `<path>.part`, fsync
/// it, and rename it over `path`, so a crash never leaves a torn index.
#[derive(Debug)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        FileStore { path }
    }

    fn temp(&self) -> PathBuf {
        self.path.with_extension("obax.part")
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
        std::fs::rename(self.temp(), &self.path).map_err(|e| io_err("replacing", &self.path, e))
    }

    type Reader = ReadSource<BufReader<File>>;

    fn open(&mut self) -> Result<Option<Self::Reader>, Error> {
        match File::open(&self.path) {
            Ok(f) => Ok(Some(ReadSource(BufReader::new(f)))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_err("reading", &self.path, e)),
        }
    }
}

/// FNV-1a, 128-bit.
fn fnv128(parts: &[&[u8]]) -> [u8; 16] {
    let h = parts
        .iter()
        .flat_map(|p| p.iter())
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58du128, |h, &b| {
            (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        });
    h.to_le_bytes()
}

/// Identifies what an index is built from: the zip (by size and modification
/// time, which change whenever it's re-downloaded or edited), the stops and
/// routes, and the core's build rules.
pub fn fingerprint(zip: &Path, filters: &[StopFilter]) -> Result<[u8; 16]> {
    let meta =
        std::fs::metadata(zip).with_context(|| format!("couldn't read {}", zip.display()))?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut config = String::new();
    for f in filters {
        config += &format!("{}\u{1f}{}\u{1e}", f.stop_id, f.routes.join("\u{1f}"));
        // Only when set, so adding the field didn't invalidate caches.
        // Hashed as the index uses it: trimmed, and ignored when blank.
        if let Some(title) = f.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            config += &format!("\u{1d}{title}\u{1e}");
        }
    }
    Ok(fnv128(&[
        &meta.len().to_le_bytes(),
        &modified.to_le_bytes(),
        config.as_bytes(),
        &oba_pocket_core::index::BUILD_RULES_VERSION.to_le_bytes(),
    ]))
}

/// Where the index for `static_src` is cached in `cache_dir`.
pub fn index_path(cache_dir: &Path, static_src: &str) -> PathBuf {
    let hash = crate::fetch::fnv64(static_src.as_bytes());
    cache_dir.join(format!("index-{hash:016x}.obax"))
}

/// How [`load_or_build`] got its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cache,
    Built,
}

/// The index for `zip` and `filters`: the cached copy at `cache` if it was
/// built from the same inputs, else a fresh build, which is then cached. A
/// cache that can't be read or written only costs a rebuild.
pub fn load_or_build(
    zip: &Path,
    filters: &[StopFilter],
    cache: &Path,
) -> Result<(Index, IndexHeader, Source)> {
    let feed_hash = fingerprint(zip, filters)?;
    let mut store = FileStore::new(cache.to_path_buf());
    // Only a current index is decoded; a stale one costs a header check.
    match load_index_if(&mut store, |h| h.feed_hash == feed_hash) {
        Ok(Some((index, header))) => return Ok((index, header, Source::Cache)),
        Ok(None) => {}
        Err(e) => eprintln!("warning: rebuilding schedule index: {e}"),
    }
    let index = build_index(&mut ZipGtfs::open(zip)?, filters)
        .with_context(|| format!("couldn't build schedule from {}", zip.display()))?;
    let built_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as u32);
    let header = IndexHeader {
        feed_hash,
        built_at,
    };
    if let Err(e) = save_index(&mut store, &index, header) {
        eprintln!("warning: couldn't cache the schedule index: {e}");
    }
    Ok((index, header, Source::Built))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Zips the CLI's fixture GTFS feed into `path`, with `stops.txt`
    /// optionally replaced.
    pub fn write_fixture_zip(path: &Path, stops_txt: Option<&str>) {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gtfs");
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for entry in std::fs::read_dir(fixtures).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
                .unwrap();
            let body = match (name.as_str(), stops_txt) {
                ("stops.txt", Some(s)) => s.as_bytes().to_vec(),
                _ => std::fs::read(entry.path()).unwrap(),
            };
            zip.write_all(&body).unwrap();
        }
        zip.finish().unwrap();
    }

    fn filters() -> Vec<StopFilter> {
        vec![StopFilter {
            stop_id: "1000".into(),
            routes: vec![],
            title: None,
        }]
    }

    #[test]
    fn builds_once_then_loads_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("gtfs.zip");
        write_fixture_zip(&zip, None);
        let cache = dir.path().join("cache/index.obax");

        let (built, _, how) = load_or_build(&zip, &filters(), &cache).unwrap();
        assert_eq!(how, Source::Built);
        assert!(cache.exists());
        assert!(!cache.with_extension("obax.part").exists());

        let (loaded, _, how) = load_or_build(&zip, &filters(), &cache).unwrap();
        assert_eq!(how, Source::Cache);
        assert_eq!(loaded, built);
    }

    #[test]
    fn rebuilds_when_the_zip_or_the_stops_change() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("gtfs.zip");
        write_fixture_zip(&zip, None);
        let cache = dir.path().join("index.obax");
        load_or_build(&zip, &filters(), &cache).unwrap();

        let other = vec![StopFilter {
            stop_id: "1001".into(),
            routes: vec![],
            title: None,
        }];
        let (ix, _, how) = load_or_build(&zip, &other, &cache).unwrap();
        assert_eq!((how, ix.stops[0].id.as_str()), (Source::Built, "1001"));

        write_fixture_zip(
            &zip,
            Some("stop_id,stop_name\n1000,Renamed Stop\n1001,x\n999,y\n"),
        );
        let (ix, _, how) = load_or_build(&zip, &other, &cache).unwrap();
        assert_eq!((how, ix.stops[0].name.as_str()), (Source::Built, "x"));
        let (ix, _, how) = load_or_build(&zip, &filters(), &cache).unwrap();
        assert_eq!(
            (how, ix.stops[0].name.as_str()),
            (Source::Built, "Renamed Stop")
        );

        // A new title alone rebuilds too, so the exported index changes.
        let mut titled = filters();
        titled[0].title = Some("Northbound".into());
        let (ix, _, how) = load_or_build(&zip, &titled, &cache).unwrap();
        assert_eq!(
            (how, ix.stops[0].name.as_str()),
            (Source::Built, "Northbound")
        );
    }

    #[test]
    fn a_corrupt_cache_is_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("gtfs.zip");
        write_fixture_zip(&zip, None);
        let cache = dir.path().join("index.obax");
        std::fs::write(&cache, b"OBAX garbage").unwrap();
        let (_, _, how) = load_or_build(&zip, &filters(), &cache).unwrap();
        assert_eq!(how, Source::Built);
        let (_, _, how) = load_or_build(&zip, &filters(), &cache).unwrap();
        assert_eq!(how, Source::Cache);
    }

    #[test]
    fn index_paths_are_stable_per_feed() {
        let d = Path::new("/c");
        assert_eq!(
            index_path(d, "https://a/x.zip"),
            index_path(d, "https://a/x.zip")
        );
        assert_ne!(
            index_path(d, "https://a/x.zip"),
            index_path(d, "https://b/x.zip")
        );
    }
}
