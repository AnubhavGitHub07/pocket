//! Opening feed links: `https://` (and `http://`) through ureq, or the
//! app's [`HttpTransport`](crate::HttpTransport) if it set one (Android
//! must), and local files (`file://` or an absolute path) for testing and
//! development.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
#[cfg(not(target_os = "android"))]
use std::sync::OnceLock;
#[cfg(not(target_os = "android"))]
use std::time::{Duration, Instant};

#[cfg(not(target_os = "android"))]
use oba_pocket_core::redirect::{Redirects, is_redirect};

use crate::transport::{self, HttpRequest};
use crate::{Header, PocketError};

/// Where a feed link points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Http(String),
    File(PathBuf),
}

impl Source {
    pub fn parse(link: &str) -> Result<Source, PocketError> {
        let link = link.trim();
        let lower = link.to_ascii_lowercase();
        if lower.starts_with("file://") {
            // A file URL (Swift's `URL.absoluteString`) percent-encodes
            // spaces and the like, and may name the host `localhost`.
            let path = &link["file://".len()..];
            let path = if path
                .get(.."localhost/".len())
                .is_some_and(|host| host.eq_ignore_ascii_case("localhost/"))
            {
                &path["localhost".len()..]
            } else {
                path
            };
            if !path.starts_with('/') {
                return Err(PocketError::InvalidUrl { url: link.into() });
            }
            return Ok(Source::File(PathBuf::from(percent_decode(path))));
        }
        if link.starts_with('/') {
            return Ok(Source::File(PathBuf::from(link)));
        }
        let host = ["https://", "http://"]
            .iter()
            .find_map(|scheme| lower.strip_prefix(scheme));
        match host {
            Some(rest) if !rest.is_empty() && !rest.starts_with('/') => {
                Ok(Source::Http(link.to_owned()))
            }
            _ => Err(PocketError::InvalidUrl { url: link.into() }),
        }
    }
}

/// `s` with each `%XX` escape decoded; malformed escapes are kept as is.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(&h), Some(&l)) = (bytes.get(i + 1), bytes.get(i + 2))
            && let (Some(h), Some(l)) = (hex(h), hex(l))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A response body being read, and its length if the server said.
pub struct Body {
    pub reader: Box<dyn Read + Send>,
    pub len: Option<u64>,
    /// What to ask the server, next time, whether the body has changed.
    pub validators: Validators,
}

/// A response's `ETag` and `Last-Modified`: sent back (as `If-None-Match`
/// and `If-Modified-Since`), they let the server answer 304 Not Modified
/// instead of sending an unchanged file again.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Validators {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
}

impl Validators {
    /// From a response's headers, `get` giving each one's value.
    pub fn from_headers(get: impl Fn(&str) -> Option<String>) -> Validators {
        let get = |name| get(name).filter(|v| !v.trim().is_empty());
        Validators {
            etag: get("ETag"),
            last_modified: get("Last-Modified"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.etag.is_none() && self.last_modified.is_none()
    }

    /// The request headers asking whether the body changed since. With an
    /// `ETag`, only `If-None-Match`: a date alone can call a different,
    /// older file (a rollback, or a redirect now leading elsewhere)
    /// unchanged, and servers ignore it beside `If-None-Match` anyway.
    pub fn conditional_headers(&self) -> Vec<Header> {
        let header = |name: &str, value: &Option<String>| {
            value.clone().map(|value| Header {
                name: name.into(),
                value,
            })
        };
        header("If-None-Match", &self.etag)
            .or_else(|| header("If-Modified-Since", &self.last_modified))
            .into_iter()
            .collect()
    }
}

impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Body").field("len", &self.len).finish()
    }
}

/// How long a request may take.
#[derive(Debug, Clone, Copy)]
pub enum Timeout {
    /// The static zip: big, on a slow connection.
    Download,
    /// Real-time feeds: a rider is waiting on the board.
    Realtime,
}

/// Fails with [`PocketError::InvalidHeader`] for the first of `headers`
/// that HTTP can't carry (a space in its name, a pasted line break in its
/// value), which would otherwise be reported as a connection failure.
pub fn check_headers(headers: &[Header]) -> Result<(), PocketError> {
    use http::{HeaderName, HeaderValue};
    match headers.iter().find(|h| {
        HeaderName::from_bytes(h.name.as_bytes()).is_err()
            || HeaderValue::from_str(&h.value).is_err()
    }) {
        Some(h) => Err(PocketError::InvalidHeader {
            name: h.name.clone(),
        }),
        None => Ok(()),
    }
}

/// Opens `source` for reading, with `headers` (API keys: sent only to the
/// link's own server) and `conditional` (asking whether the file changed:
/// nothing secret, so sent wherever a redirect leads).
pub fn open(
    source: &Source,
    headers: &[Header],
    conditional: &[Header],
    timeout: Timeout,
) -> Result<Body, PocketError> {
    match source {
        Source::File(path) => {
            let file = File::open(path).map_err(|e| PocketError::Storage {
                detail: format!("{}: {e}", path.display()),
            })?;
            let len = file.metadata().ok().map(|m| m.len());
            Ok(Body {
                reader: Box::new(std::io::BufReader::new(file)),
                len,
                validators: Validators::default(),
            })
        }
        Source::Http(url) => {
            // A link HTTP can't carry (a space in it, say) is the rider's
            // typo, not a connection problem.
            if url.parse::<http::Uri>().is_err() {
                return Err(PocketError::InvalidUrl { url: url.clone() });
            }
            check_headers(headers)?;
            if let Some(transport) = transport::installed() {
                let request = HttpRequest {
                    url: url.clone(),
                    headers: headers.to_vec(),
                    conditional_headers: conditional.to_vec(),
                    realtime: matches!(timeout, Timeout::Realtime),
                };
                return transport::open(transport.as_ref(), request);
            }
            open_with_ureq(url, headers, conditional, timeout)
        }
    }
}

#[cfg(target_os = "android")]
fn open_with_ureq(
    _url: &str,
    _headers: &[Header],
    _conditional: &[Header],
    _timeout: Timeout,
) -> Result<Body, PocketError> {
    Err(PocketError::Offline {
        detail: "the app set no HTTP transport (set_http_transport)".into(),
    })
}

#[cfg(not(target_os = "android"))]
fn open_with_ureq(
    url: &str,
    headers: &[Header],
    conditional: &[Header],
    timeout: Timeout,
) -> Result<Body, PocketError> {
    let invalid = || PocketError::InvalidUrl {
        url: url.to_owned(),
    };
    let (agent, budget) = match timeout {
        Timeout::Download => (download_agent(), None),
        Timeout::Realtime => (realtime_agent(), Some(REALTIME_BUDGET)),
    };
    // Followed here, not by ureq, which would send the API key to whatever
    // host a redirect names. The overall time limit covers every hop, as
    // it did when ureq followed them.
    let began = Instant::now();
    let mut hops = Redirects::new(url);
    let mut last_redirect = None;
    let res = loop {
        let req = agent.get(hops.url());
        let req = match budget {
            Some(budget) if last_redirect.is_some() => {
                let left = Some(budget.saturating_sub(began.elapsed()));
                req.config()
                    .timeout_global(left)
                    .timeout_recv_body(left)
                    .build()
            }
            _ => req,
        };
        let secret = headers.iter().filter(|_| hops.send_headers());
        let req = secret
            .chain(conditional)
            .fold(req, |req, h| req.header(&h.name, &h.value));
        let res = req.call().map_err(|e| match (e, last_redirect) {
            // A redirect to a URL ureq won't take is the server's fault,
            // not the link's.
            (ureq::Error::BadUri(_) | ureq::Error::Http(_), Some(status)) => {
                PocketError::ServerError { status }
            }
            (ureq::Error::BadUri(_), None) => invalid(),
            (e, _) => e.into(),
        })?;
        let status = res.status().as_u16();
        if !is_redirect(status) {
            // Another 3xx (304, say) has no feed in it, as the app's own
            // transport is told too.
            if !(200..300).contains(&status) {
                return Err(PocketError::ServerError { status });
            }
            break res;
        }
        last_redirect = Some(status);
        let location = res
            .headers()
            .get(http::header::LOCATION)
            // Not `to_str`, which refuses the raw UTF-8 some servers send:
            // `follow` percent-encodes it.
            .and_then(|l| std::str::from_utf8(l.as_bytes()).ok())
            .unwrap_or_default();
        hops.follow(location)
            .map_err(|_| PocketError::ServerError { status })?;
    };
    // Content-Length counts the encoded bytes; the reader yields
    // decoded ones, so with an encoding the length is unknown.
    let encoded = res.headers().contains_key("content-encoding");
    let validators = Validators::from_headers(|name| {
        let value = res.headers().get(name)?;
        value.to_str().ok().map(str::to_owned)
    });
    let body = res.into_body();
    let len = body.content_length().filter(|_| !encoded);
    Ok(Body {
        reader: Box::new(body.into_reader()),
        len,
        validators,
    })
}

#[cfg(not(target_os = "android"))]
fn download_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    // A large feed on a slow phone connection can take many minutes, so no
    // overall limit; a stalled connection still fails.
    AGENT.get_or_init(|| build_agent(None, Duration::from_secs(60)))
}

#[cfg(not(target_os = "android"))]
fn realtime_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build_agent(Some(REALTIME_BUDGET), Duration::from_secs(20)))
}

/// A real-time fetch's overall time limit, redirects included.
#[cfg(not(target_os = "android"))]
const REALTIME_BUDGET: Duration = Duration::from_secs(20);

#[cfg(not(target_os = "android"))]
fn build_agent(global: Option<Duration>, stall: Duration) -> ureq::Agent {
    // The platform TLS stack, as the CLI uses: some agency servers (King
    // County Metro's static GTFS host, for one) only offer TLS 1.2 CBC
    // cipher suites, which rustls doesn't implement.
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(global)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(stall))
        // `recv_body` caps the whole body, so it's only the overall limit;
        // a stall is caught per read, which also lets a cancel take effect.
        .timeout_recv_body(global)
        .timeout_per_read(Some(stall))
        .user_agent(concat!("oba-pocket-ios/", env!("CARGO_PKG_VERSION")))
        // `open_with_ureq` follows them, keeping API keys to the feed's host.
        .max_redirects(0)
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Reply, Server};

    #[test]
    fn parses_links() {
        assert_eq!(
            Source::parse(" https://example.com/gtfs.zip ").unwrap(),
            Source::Http("https://example.com/gtfs.zip".into())
        );
        assert_eq!(
            Source::parse("HTTP://example.com/x").unwrap(),
            Source::Http("HTTP://example.com/x".into())
        );
        assert_eq!(
            Source::parse("file:///tmp/gtfs.zip").unwrap(),
            Source::File("/tmp/gtfs.zip".into())
        );
        assert_eq!(
            Source::parse("file:///tmp/My%20Feeds/gtfs.zip").unwrap(),
            Source::File("/tmp/My Feeds/gtfs.zip".into())
        );
        assert_eq!(
            Source::parse("FILE://localhost/tmp/gtfs.zip").unwrap(),
            Source::File("/tmp/gtfs.zip".into())
        );
        assert_eq!(
            Source::parse("/tmp/gtfs.zip").unwrap(),
            Source::File("/tmp/gtfs.zip".into())
        );
        for bad in [
            "",
            "example.com/gtfs.zip",
            "https://",
            "ftp://x/y",
            "https:///x",
            "file://host/x",
        ] {
            assert!(
                matches!(Source::parse(bad), Err(PocketError::InvalidUrl { .. })),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn opens_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, b"hello").unwrap();
        let mut body = open(&Source::File(path), &[], &[], Timeout::Download).unwrap();
        assert_eq!(body.len, Some(5));
        let mut text = String::new();
        body.reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "hello");
    }

    #[test]
    fn a_missing_file_is_a_storage_error() {
        let missing = Source::File("/nonexistent/gtfs.zip".into());
        assert!(matches!(
            open(&missing, &[], &[], Timeout::Download),
            Err(PocketError::Storage { .. })
        ));
    }

    #[test]
    fn sends_headers_and_reports_length() {
        let server = Server::start();
        server.reply("/feed", Reply::ok(b"abc".to_vec()));
        let headers = [Header {
            name: "X-Api-Key".into(),
            value: "k".into(),
        }];
        let source = Source::parse(&server.url("/feed")).unwrap();
        let mut body = open(&source, &headers, &[], Timeout::Realtime).unwrap();
        assert_eq!(body.len, Some(3));
        let mut bytes = Vec::new();
        body.reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"abc");
        let requests = server.requests.lock().unwrap();
        assert!(requests[0].1.contains(&"x-api-key: k".to_string()));
    }

    fn key() -> [Header; 1] {
        [Header {
            name: "X-Api-Key".into(),
            value: "k".into(),
        }]
    }

    fn read(source: &Source) -> Result<Vec<u8>, PocketError> {
        let mut body = open(source, &key(), &[], Timeout::Realtime)?;
        let mut bytes = Vec::new();
        body.reader.read_to_end(&mut bytes).unwrap();
        Ok(bytes)
    }

    fn sent_key(server: &Server) -> Vec<bool> {
        let requests = server.requests.lock().unwrap();
        requests
            .iter()
            .map(|(_, h)| h.contains(&"x-api-key: k".to_string()))
            .collect()
    }

    #[test]
    fn redirects_keep_the_key_only_on_the_feeds_own_server() {
        let (feed, cdn) = (Server::start(), Server::start());
        feed.reply("/a", Reply::redirect(301, "/b"));
        feed.reply("/b", Reply::redirect(302, &cdn.url("/c")));
        cdn.reply("/c", Reply::ok(b"abc".to_vec()));
        let source = Source::parse(&feed.url("/a")).unwrap();
        assert_eq!(read(&source).unwrap(), b"abc");
        assert_eq!(sent_key(&feed), [true, true]);
        assert_eq!(sent_key(&cdn), [false]);
    }

    #[test]
    fn redirects_keep_the_conditional_headers_on_every_server() {
        let (feed, cdn) = (Server::start(), Server::start());
        feed.reply("/a", Reply::redirect(302, &cdn.url("/c")));
        cdn.reply(
            "/c",
            Reply {
                etag: Some("\"v1\"".into()),
                ..Reply::ok(b"abc".to_vec())
            },
        );
        let source = Source::parse(&feed.url("/a")).unwrap();
        let tag = Validators {
            etag: Some("\"v1\"".into()),
            last_modified: None,
        };
        let not_modified = open(
            &source,
            &key(),
            &tag.conditional_headers(),
            Timeout::Download,
        );
        assert!(matches!(
            not_modified,
            Err(PocketError::ServerError { status: 304 })
        ));
        assert_eq!(sent_key(&cdn), [false]);
    }

    #[test]
    fn a_raw_utf8_location_is_followed() {
        let server = Server::start();
        server.reply("/a", Reply::redirect(302, "/caf\u{e9}.pb"));
        server.reply("/caf%C3%A9.pb", Reply::ok(b"abc".to_vec()));
        let source = Source::parse(&server.url("/a")).unwrap();
        assert_eq!(read(&source).unwrap(), b"abc");
    }

    #[test]
    fn endless_or_unusable_redirects_are_server_errors() {
        let server = Server::start();
        server.reply("/loop", Reply::redirect(302, "/loop"));
        server.reply("/nowhere", Reply::status(302));
        server.reply("/ftp", Reply::redirect(307, "ftp://example.com/x"));
        for (path, status) in [("/loop", 302), ("/nowhere", 302), ("/ftp", 307)] {
            let source = Source::parse(&server.url(path)).unwrap();
            assert!(
                matches!(read(&source), Err(PocketError::ServerError { status: s }) if s == status),
                "{path}"
            );
        }
        // The first request and at most MAX_REDIRECTS more.
        let loops = server.hits("/loop");
        assert_eq!(loops, oba_pocket_core::redirect::MAX_REDIRECTS + 1);
    }

    #[test]
    fn error_statuses_are_server_errors() {
        let server = Server::start();
        let source = Source::parse(&server.url("/missing")).unwrap();
        assert!(matches!(
            open(&source, &[], &[], Timeout::Realtime),
            Err(PocketError::ServerError { status: 404 })
        ));
    }

    #[test]
    fn links_ureq_cannot_send_are_invalid() {
        let source = Source::parse("https://example.com/my feed.zip").unwrap();
        assert!(matches!(
            open(&source, &[], &[], Timeout::Realtime),
            Err(PocketError::InvalidUrl { url }) if url == "https://example.com/my feed.zip"
        ));
    }

    #[test]
    fn headers_http_cannot_carry_are_invalid() {
        let source = Source::parse("http://127.0.0.1:9/feed").unwrap();
        for (name, value) in [("X Api Key", "k"), ("X-Api-Key", "k\n")] {
            let headers = [Header {
                name: name.into(),
                value: value.into(),
            }];
            assert!(
                matches!(
                    open(&source, &headers, &[], Timeout::Realtime),
                    Err(PocketError::InvalidHeader { name: n }) if n == name
                ),
                "{name:?}: {value:?}"
            );
        }
    }

    #[test]
    fn unreachable_hosts_are_offline() {
        // Nothing listens on port 9 (discard) of localhost.
        let source = Source::parse("http://127.0.0.1:9/feed").unwrap();
        assert!(matches!(
            open(&source, &[], &[], Timeout::Realtime),
            Err(PocketError::Offline { .. })
        ));
    }
}
