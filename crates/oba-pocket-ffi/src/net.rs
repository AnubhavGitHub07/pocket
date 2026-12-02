//! Opening feed links: `https://` (and `http://`) through ureq, and local
//! files (`file://` or an absolute path) for testing and development.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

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
        if let Some(path) = link.strip_prefix("file://") {
            return Ok(Source::File(PathBuf::from(path)));
        }
        if link.starts_with('/') {
            return Ok(Source::File(PathBuf::from(link)));
        }
        let lower = link.to_ascii_lowercase();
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

/// A response body being read, and its length if the server said.
pub struct Body {
    pub reader: Box<dyn Read + Send>,
    pub len: Option<u64>,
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

/// Opens `source` with `headers` for reading.
pub fn open(source: &Source, headers: &[Header], timeout: Timeout) -> Result<Body, PocketError> {
    match source {
        Source::File(path) => {
            let file = File::open(path).map_err(|e| PocketError::Storage {
                detail: format!("{}: {e}", path.display()),
            })?;
            let len = file.metadata().ok().map(|m| m.len());
            Ok(Body {
                reader: Box::new(std::io::BufReader::new(file)),
                len,
            })
        }
        Source::Http(url) => {
            let agent = match timeout {
                Timeout::Download => download_agent(),
                Timeout::Realtime => realtime_agent(),
            };
            let req = headers
                .iter()
                .fold(agent.get(url), |req, h| req.header(&h.name, &h.value));
            let res = req.call()?;
            let body = res.into_body();
            let len = body.content_length();
            Ok(Body {
                reader: Box::new(body.into_reader()),
                len,
            })
        }
    }
}

fn download_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    // A large feed on a slow phone connection can take many minutes, so no
    // overall limit; a stalled connection still fails.
    AGENT.get_or_init(|| build_agent(None, Duration::from_secs(60)))
}

fn realtime_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| build_agent(Some(Duration::from_secs(20)), Duration::from_secs(20)))
}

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
        .timeout_recv_body(global.or(Some(Duration::from_secs(60 * 60))))
        .user_agent(concat!("oba-pocket-ios/", env!("CARGO_PKG_VERSION")))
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
            Source::parse("/tmp/gtfs.zip").unwrap(),
            Source::File("/tmp/gtfs.zip".into())
        );
        for bad in [
            "",
            "example.com/gtfs.zip",
            "https://",
            "ftp://x/y",
            "https:///x",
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
        let mut body = open(&Source::File(path), &[], Timeout::Download).unwrap();
        assert_eq!(body.len, Some(5));
        let mut text = String::new();
        body.reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "hello");
    }

    #[test]
    fn a_missing_file_is_a_storage_error() {
        let missing = Source::File("/nonexistent/gtfs.zip".into());
        assert!(matches!(
            open(&missing, &[], Timeout::Download),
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
        let mut body = open(&source, &headers, Timeout::Realtime).unwrap();
        assert_eq!(body.len, Some(3));
        let mut bytes = Vec::new();
        body.reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"abc");
        let requests = server.requests.lock().unwrap();
        assert!(requests[0].1.contains(&"x-api-key: k".to_string()));
    }

    #[test]
    fn error_statuses_are_server_errors() {
        let server = Server::start();
        let source = Source::parse(&server.url("/missing")).unwrap();
        assert!(matches!(
            open(&source, &[], Timeout::Realtime),
            Err(PocketError::ServerError { status: 404 })
        ));
    }

    #[test]
    fn unreachable_hosts_are_offline() {
        // Nothing listens on port 9 (discard) of localhost.
        let source = Source::parse("http://127.0.0.1:9/feed").unwrap();
        assert!(matches!(
            open(&source, &[], Timeout::Realtime),
            Err(PocketError::Offline { .. })
        ));
    }
}
