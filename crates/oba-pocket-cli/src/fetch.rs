//! Getting feed bytes from URLs or local paths, with a cache for the static zip.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

/// Re-download the static GTFS zip after this long.
pub const STATIC_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub fn is_url(src: &str) -> bool {
    src.starts_with("http://") || src.starts_with("https://")
}

fn local_path(src: &str) -> &Path {
    Path::new(src.strip_prefix("file://").unwrap_or(src))
}

fn agent() -> ureq::Agent {
    // The platform TLS stack, not rustls: some agency servers (King County
    // Metro's static GTFS host, for one) only offer TLS 1.2 CBC cipher suites,
    // which rustls deliberately doesn't implement.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent(concat!("oba-pocket/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get(url: &str, headers: &BTreeMap<String, String>) -> Result<impl Read + use<>> {
    let mut req = agent().get(url);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let res = req.call().with_context(|| format!("GET {url} failed"))?;
    Ok(res.into_body().into_reader())
}

/// The whole body of a URL or local file.
pub fn bytes(src: &str, headers: &BTreeMap<String, String>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    if is_url(src) {
        get(src, headers)?
            .read_to_end(&mut out)
            .with_context(|| format!("reading {src}"))?;
    } else {
        let path = local_path(src);
        File::open(path)
            .and_then(|mut f| f.read_to_end(&mut out))
            .with_context(|| format!("couldn't read {}", path.display()))?;
    }
    Ok(out)
}

/// Cache file for a URL: a stable name derived from the URL.
pub fn cache_path(cache_dir: &Path, url: &str) -> PathBuf {
    // FNV-1a: stable across runs and Rust versions, unlike `DefaultHasher`.
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    cache_dir.join(format!("static-{hash:016x}.zip"))
}

/// A local path to the static GTFS zip, downloading it into `cache_dir` when
/// `src` is a URL and the cached copy is missing, stale, or `refresh` is set.
pub fn static_zip(
    src: &str,
    headers: &BTreeMap<String, String>,
    cache_dir: &Path,
    refresh: bool,
) -> Result<PathBuf> {
    if !is_url(src) {
        return Ok(local_path(src).to_path_buf());
    }
    let path = cache_path(cache_dir, src);
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < STATIC_MAX_AGE);
    if fresh && !refresh {
        return Ok(path);
    }
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("couldn't create cache dir {}", cache_dir.display()))?;
    eprintln!("Downloading {src} …");
    // Download to a temp file and rename, so an interrupted download never
    // leaves a truncated zip behind.
    let tmp = path.with_extension("zip.part");
    let mut out =
        File::create(&tmp).with_context(|| format!("couldn't write {}", tmp.display()))?;
    std::io::copy(&mut get(src, headers)?, &mut out)
        .with_context(|| format!("downloading {src}"))?;
    out.sync_all()?;
    std::fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_urls() {
        assert!(is_url(
            "https://metro.kingcounty.gov/GTFS/google_transit.zip"
        ));
        assert!(!is_url("/tmp/gtfs.zip"));
        assert!(!is_url("file:///tmp/gtfs.zip"));
    }

    #[test]
    fn local_paths_and_file_urls_are_used_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let p = static_zip("/data/gtfs.zip", &BTreeMap::new(), dir.path(), false).unwrap();
        assert_eq!(p, Path::new("/data/gtfs.zip"));
        let p = static_zip("file:///data/gtfs.zip", &BTreeMap::new(), dir.path(), true).unwrap();
        assert_eq!(p, Path::new("/data/gtfs.zip"));
    }

    #[test]
    fn reads_local_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.pb");
        std::fs::write(&p, [1, 2, 3]).unwrap();
        assert_eq!(
            bytes(p.to_str().unwrap(), &BTreeMap::new()).unwrap(),
            [1, 2, 3]
        );
        assert!(bytes("/nonexistent/x.pb", &BTreeMap::new()).is_err());
    }

    #[test]
    fn a_fresh_cached_download_is_reused() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.invalid/gtfs.zip";
        let cached = cache_path(dir.path(), url);
        std::fs::write(&cached, b"zip").unwrap();
        // No network access happens: the cached copy is fresh.
        assert_eq!(
            static_zip(url, &BTreeMap::new(), dir.path(), false).unwrap(),
            cached
        );
    }

    #[test]
    fn cache_names_are_stable_and_distinct() {
        let d = Path::new("/c");
        assert_eq!(
            cache_path(d, "https://a/x.zip"),
            cache_path(d, "https://a/x.zip")
        );
        assert_ne!(
            cache_path(d, "https://a/x.zip"),
            cache_path(d, "https://b/x.zip")
        );
    }
}
