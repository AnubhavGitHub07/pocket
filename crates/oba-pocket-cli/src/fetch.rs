//! Getting feed bytes from URLs or local paths, with a cache for the static zip.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};

/// Re-download the static GTFS zip after this long.
pub const STATIC_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub fn is_url(src: &str) -> bool {
    src.starts_with("http://") || src.starts_with("https://")
}

fn local_path(src: &str) -> &Path {
    Path::new(src.strip_prefix("file://").unwrap_or(src))
}

/// One HTTP agent for the whole run, so `--watch` reuses connections.
fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(build_agent)
}

fn build_agent() -> ureq::Agent {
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

/// A GET for `url` with the configured extra headers.
fn request(
    url: &str,
    headers: &BTreeMap<String, String>,
) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    headers
        .iter()
        .fold(agent().get(url), |req, (k, v)| req.header(k, v))
}

fn get(url: &str, headers: &BTreeMap<String, String>) -> Result<impl Read + use<>> {
    let res = request(url, headers)
        .call()
        .with_context(|| format!("GET {url} failed"))?;
    Ok(res.into_body().into_reader())
}

/// GETs `url` and parses the body as JSON. Errors don't repeat the URL,
/// which may hold an API key.
pub fn json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    let res = agent().get(url).call().context("request failed")?;
    let body = std::io::BufReader::new(res.into_body().into_reader());
    serde_json::from_reader(body).context("unexpected response")
}

/// A reader over the body of a URL or local file, so it can be decoded as it
/// arrives instead of buffered whole.
pub fn open(src: &str, headers: &BTreeMap<String, String>) -> Result<Box<dyn Read>> {
    if is_url(src) {
        return Ok(Box::new(get(src, headers)?));
    }
    let path = local_path(src);
    let file = File::open(path).with_context(|| format!("couldn't read {}", path.display()))?;
    Ok(Box::new(std::io::BufReader::new(file)))
}

/// FNV-1a, 64-bit: stable across runs and Rust versions, unlike
/// `DefaultHasher`, so it can name cache files.
pub fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Cache file for a URL: a stable name derived from the URL.
pub fn cache_path(cache_dir: &Path, url: &str) -> PathBuf {
    cache_dir.join(format!("static-{:016x}.zip", fnv64(url.as_bytes())))
}

/// What we know about a cached download: when it was last confirmed
/// current, and the validators for a conditional GET.
#[derive(Debug, Default, PartialEq, Eq)]
struct CacheMeta {
    checked_at: Option<u64>,
    etag: Option<String>,
    last_modified: Option<String>,
}

impl CacheMeta {
    fn path(zip: &Path) -> PathBuf {
        zip.with_extension("zip.meta")
    }

    fn read(zip: &Path) -> CacheMeta {
        let mut meta = CacheMeta::default();
        let text = std::fs::read_to_string(Self::path(zip)).unwrap_or_default();
        for line in text.lines() {
            match line.split_once('=') {
                Some(("checked_at", v)) => meta.checked_at = v.parse().ok(),
                Some(("etag", v)) => meta.etag = Some(v.into()),
                Some(("last_modified", v)) => meta.last_modified = Some(v.into()),
                _ => {}
            }
        }
        meta
    }

    fn write(&self, zip: &Path) -> Result<()> {
        let mut text = String::new();
        if let Some(t) = self.checked_at {
            text += &format!("checked_at={t}\n");
        }
        if let Some(e) = &self.etag {
            text += &format!("etag={e}\n");
        }
        if let Some(m) = &self.last_modified {
            text += &format!("last_modified={m}\n");
        }
        let path = Self::path(zip);
        std::fs::write(&path, text).with_context(|| format!("couldn't write {}", path.display()))
    }
}

fn unix_secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A local path to the static GTFS zip, downloading it into `cache_dir` when
/// `src` is a URL and the cached copy is missing, older than
/// [`STATIC_MAX_AGE`] at `now`, or `refresh` is set.
///
/// A stale copy is revalidated with a conditional GET (`If-None-Match`,
/// `If-Modified-Since`), so an unchanged bundle isn't downloaded again.
pub fn static_zip(
    src: &str,
    headers: &BTreeMap<String, String>,
    cache_dir: &Path,
    refresh: bool,
    now: SystemTime,
) -> Result<PathBuf> {
    if !is_url(src) {
        return Ok(local_path(src).to_path_buf());
    }
    let path = cache_path(cache_dir, src);
    let exists = path.exists();
    let meta = if exists {
        CacheMeta::read(&path)
    } else {
        CacheMeta::default()
    };
    let checked_at = meta
        .checked_at
        .map(|t| UNIX_EPOCH + Duration::from_secs(t))
        .or_else(|| std::fs::metadata(&path).and_then(|m| m.modified()).ok());
    let fresh = checked_at
        .and_then(|t| now.duration_since(t).ok())
        .is_some_and(|age| age < STATIC_MAX_AGE);
    if exists && fresh && !refresh {
        return Ok(path);
    }
    std::fs::create_dir_all(cache_dir)
        .with_context(|| format!("couldn't create cache dir {}", cache_dir.display()))?;

    let mut req = request(src, headers);
    if exists && !refresh {
        if let Some(etag) = &meta.etag {
            req = req.header("If-None-Match", etag);
        }
        if let Some(modified) = &meta.last_modified {
            req = req.header("If-Modified-Since", modified);
        }
    }
    let res = match req.call() {
        Ok(res) => res,
        // Offline or the server is down: a stale schedule beats none. The
        // metadata is left alone, so the next run checks again.
        Err(e) if exists && !refresh => {
            eprintln!(
                "warning: couldn't check {src} for a new schedule, using the cached copy: {e}"
            );
            return Ok(path);
        }
        Err(e) => return Err(e).with_context(|| format!("GET {src} failed")),
    };
    if res.status() == 304 {
        CacheMeta {
            checked_at: Some(unix_secs(now)),
            ..meta
        }
        .write(&path)
        .unwrap_or_else(|e| eprintln!("warning: {e:#}"));
        return Ok(path);
    }
    let header = |name: &str| {
        res.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(String::from)
    };
    let fresh_meta = CacheMeta {
        checked_at: Some(unix_secs(now)),
        etag: header("etag"),
        last_modified: header("last-modified"),
    };
    eprintln!("Downloading {src} …");
    // Download to a temp file and rename, so an interrupted download never
    // leaves a truncated zip behind.
    let tmp = path.with_extension("zip.part");
    let mut out =
        File::create(&tmp).with_context(|| format!("couldn't write {}", tmp.display()))?;
    std::io::copy(&mut res.into_body().into_reader(), &mut out)
        .with_context(|| format!("downloading {src}"))?;
    out.sync_all()?;
    drop(out);
    // An error page served as 200, or a truncated body, must not replace a
    // good cached zip.
    // A zip missing the files the index needs can't be built either, and
    // once cached it would count as fresh for a whole day.
    let checked =
        crate::gtfs_zip::ZipGtfs::open(&tmp).and_then(|zip| match crate::gtfs_zip::REQUIRED_FILES
            .iter()
            .find(|f| !zip.contains(f))
        {
            Some(f) => anyhow::bail!("{f} is missing"),
            None => Ok(()),
        });
    if let Err(e) = checked {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("{src} didn't return a GTFS zip"));
    }
    std::fs::rename(&tmp, &path)?;
    // The new zip is in place; failing to record its validators only costs
    // a full download next time.
    if let Err(e) = fresh_meta.write(&path) {
        eprintln!("warning: {e:#}");
    }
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
        let p = static_zip(
            "/data/gtfs.zip",
            &BTreeMap::new(),
            dir.path(),
            false,
            SystemTime::now(),
        )
        .unwrap();
        assert_eq!(p, Path::new("/data/gtfs.zip"));
        let p = static_zip(
            "file:///data/gtfs.zip",
            &BTreeMap::new(),
            dir.path(),
            true,
            SystemTime::now(),
        )
        .unwrap();
        assert_eq!(p, Path::new("/data/gtfs.zip"));
    }

    #[test]
    fn opens_local_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.pb");
        std::fs::write(&p, [1, 2, 3]).unwrap();
        let mut out = Vec::new();
        open(p.to_str().unwrap(), &BTreeMap::new())
            .unwrap()
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, [1, 2, 3]);
        assert!(open("/nonexistent/x.pb", &BTreeMap::new()).is_err());
    }

    #[test]
    fn a_fresh_cached_download_is_reused() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://example.invalid/gtfs.zip";
        let cached = cache_path(dir.path(), url);
        std::fs::write(&cached, b"zip").unwrap();
        // No network access happens: the cached copy is fresh.
        assert_eq!(
            static_zip(url, &BTreeMap::new(), dir.path(), false, SystemTime::now()).unwrap(),
            cached
        );
    }

    /// A one-thread HTTP server that answers each connection with the next
    /// canned response and records the request heads it received.
    fn serve(responses: Vec<Vec<u8>>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/gtfs.zip", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    head += &line.to_ascii_lowercase();
                }
                requests.push(head);
                stream.write_all(&response).unwrap();
            }
            requests
        });
        (url, handle)
    }

    /// A zip holding `version.txt`, with `version` in it, and empty copies
    /// of the GTFS files a download must contain.
    fn zip_of(version: &str) -> Vec<u8> {
        use std::io::Write;
        let opts = zip::write::SimpleFileOptions::default();
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("version.txt", opts).unwrap();
        zip.write_all(version.as_bytes()).unwrap();
        for f in crate::gtfs_zip::REQUIRED_FILES {
            zip.start_file(f, opts).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn a_zip_without_gtfs_files_never_replaces_the_cached_zip() {
        let dir = tempfile::tempdir().unwrap();
        let mut bare = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        bare.start_file("readme.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        let bare = bare.finish().unwrap().into_inner();
        let (url, server) = serve(vec![ok(&zip_of("v1"), "\"v1\""), ok(&bare, "\"v2\"")]);
        let h = BTreeMap::new();
        let t0 = SystemTime::now();
        let path = static_zip(&url, &h, dir.path(), false, t0).unwrap();
        assert!(static_zip(&url, &h, dir.path(), false, t0 + STATIC_MAX_AGE).is_err());
        assert_eq!(version_of(&path), "v1");
        server.join().unwrap();
    }

    /// The `version.txt` of the zip at `path`.
    fn version_of(path: &Path) -> String {
        let mut archive = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
        let mut out = String::new();
        archive
            .by_name("version.txt")
            .unwrap()
            .read_to_string(&mut out)
            .unwrap();
        out
    }

    fn ok(body: &[u8], etag: &str) -> Vec<u8> {
        let mut out = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        out.extend_from_slice(body);
        out
    }

    const NOT_MODIFIED: &str = "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n";

    #[test]
    fn stale_downloads_are_revalidated_with_a_conditional_get() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = serve(vec![ok(&zip_of("v1"), "\"v1\""), NOT_MODIFIED.into()]);
        let h = BTreeMap::new();
        let t0 = SystemTime::now();

        let path = static_zip(&url, &h, dir.path(), false, t0).unwrap();
        assert_eq!(version_of(&path), "v1");
        let mtime = std::fs::metadata(&path).unwrap().modified().unwrap();

        // Fresh: no request at all.
        static_zip(&url, &h, dir.path(), false, t0 + STATIC_MAX_AGE / 2).unwrap();
        // Stale: revalidated, and the server says it hasn't changed.
        let later = t0 + STATIC_MAX_AGE;
        assert_eq!(
            static_zip(&url, &h, dir.path(), false, later).unwrap(),
            path
        );
        // Fresh again from the 304: no third request (the server would panic).
        static_zip(&url, &h, dir.path(), false, later + STATIC_MAX_AGE / 2).unwrap();

        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(!requests[0].contains("if-none-match"), "{}", requests[0]);
        assert!(
            requests[1].contains("if-none-match: \"v1\""),
            "{}",
            requests[1]
        );
        assert_eq!(version_of(&path), "v1");
        // The zip itself is untouched, so its index stays cached.
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), mtime);
    }

    #[test]
    fn a_changed_bundle_is_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = serve(vec![
            ok(&zip_of("v1"), "\"v1\""),
            ok(&zip_of("v2"), "\"v2\""),
        ]);
        let h = BTreeMap::new();
        let t0 = SystemTime::now();
        static_zip(&url, &h, dir.path(), false, t0).unwrap();
        let path = static_zip(&url, &h, dir.path(), false, t0 + STATIC_MAX_AGE).unwrap();
        assert_eq!(version_of(&path), "v2");
        server.join().unwrap();
    }

    #[test]
    fn an_error_page_never_replaces_the_cached_zip() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = serve(vec![
            ok(&zip_of("v1"), "\"v1\""),
            ok(b"<html>503</html>", "\"oops\""),
        ]);
        let h = BTreeMap::new();
        let t0 = SystemTime::now();
        let path = static_zip(&url, &h, dir.path(), false, t0).unwrap();
        assert!(static_zip(&url, &h, dir.path(), false, t0 + STATIC_MAX_AGE).is_err());
        assert_eq!(version_of(&path), "v1");
        server.join().unwrap();
    }

    #[test]
    fn a_stale_copy_is_used_when_the_server_is_unreachable() {
        let dir = tempfile::tempdir().unwrap();
        let (url, server) = serve(vec![ok(&zip_of("v1"), "\"v1\"")]);
        let h = BTreeMap::new();
        let t0 = SystemTime::now();
        let path = static_zip(&url, &h, dir.path(), false, t0).unwrap();
        server.join().unwrap();
        // The server is gone now.
        let later = t0 + STATIC_MAX_AGE;
        assert_eq!(
            static_zip(&url, &h, dir.path(), false, later).unwrap(),
            path
        );
        // An explicit refresh still fails loudly.
        assert!(static_zip(&url, &h, dir.path(), true, later).is_err());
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
