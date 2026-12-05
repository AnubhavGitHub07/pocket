//! Web requests made by the app instead of the core.
//!
//! On iOS and the Mac the core fetches feeds itself, with ureq and Apple's
//! TLS. Android lets native code use no system TLS, and the alternatives are
//! worse: rustls can't talk to some agency servers (King County Metro's
//! only offers TLS 1.2 CBC suites), and a bundled OpenSSL would need its own
//! security updates and ignore the phone's certificate store. So the
//! Android app hands the core an [`HttpTransport`] backed by Android's own
//! HTTP stack, which Google keeps patched, through [`set_http_transport`].

use std::io::Read;
use std::sync::{Arc, RwLock};

use crate::{Header, PocketError};

/// A GET request for a feed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HttpRequest {
    pub url: String,
    /// The feed's custom headers (API keys): only for the link's own
    /// server, as [`redirect_keeps_headers`] says.
    pub headers: Vec<Header>,
    /// Headers asking whether the file changed (`If-None-Match`): nothing
    /// secret, so sent on every request, redirects included.
    pub conditional_headers: Vec<Header>,
    /// A real-time feed (a rider is waiting: give up after about 20
    /// seconds), not the static zip (big, on a slow connection: no overall
    /// limit, but fail when a read stalls for a minute).
    pub realtime: bool,
}

/// A request couldn't be sent, or its body stopped arriving.
#[derive(Debug, uniffi::Error)]
pub enum TransportError {
    /// Offline, a bad host name, a refused connection, a timeout.
    Offline { detail: String },
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportError::Offline { detail } => write!(f, "offline: {detail}"),
        }
    }
}

impl std::error::Error for TransportError {}

// The app's code threw something other than a `TransportError`.
impl From<uniffi::UnexpectedUniFFICallbackError> for TransportError {
    fn from(e: uniffi::UnexpectedUniFFICallbackError) -> Self {
        TransportError::Offline { detail: e.reason }
    }
}

impl From<TransportError> for PocketError {
    fn from(e: TransportError) -> Self {
        match e {
            TransportError::Offline { detail } => PocketError::Offline { detail },
        }
    }
}

/// Sends requests for the core. Called on the thread doing setup or
/// fetching arrivals, never the main thread: block until the server
/// answers. Follow redirects, sending the request's headers (API keys) to
/// a redirect's target only where [`redirect_keeps_headers`] allows, and
/// undo any `Content-Encoding`.
#[uniffi::export(with_foreign)]
pub trait HttpTransport: Send + Sync {
    fn send(&self, request: HttpRequest) -> Result<Arc<dyn HttpResponse>, TransportError>;
}

/// Whether a request that redirects followed from `start` to `at` may carry
/// the feed's custom headers (API keys): only on `start`'s own server. For
/// a transport that follows redirects itself.
#[uniffi::export]
pub fn redirect_keeps_headers(start: String, at: String) -> bool {
    oba_pocket_core::redirect::keeps_headers(&start, &at)
}

/// A server's answer, with its body still arriving.
#[uniffi::export(with_foreign)]
pub trait HttpResponse: Send + Sync {
    /// The HTTP status code.
    fn status(&self) -> u16;
    /// The body's length (after any decoding), if known.
    fn content_length(&self) -> Option<u64>;
    /// The response header `name` (any case), if the server sent it.
    fn header(&self, name: String) -> Option<String>;
    /// The body's next bytes: at most `max_bytes`, and none at its end.
    fn read(&self, max_bytes: u32) -> Result<Vec<u8>, TransportError>;
}

static TRANSPORT: RwLock<Option<Arc<dyn HttpTransport>>> = RwLock::new(None);

/// Makes the core send its web requests through `transport`. The Android
/// app calls this once, before using a `Pocket`.
#[uniffi::export]
pub fn set_http_transport(transport: Arc<dyn HttpTransport>) {
    *TRANSPORT.write().unwrap_or_else(|e| e.into_inner()) = Some(transport);
}

/// The transport the app set, if any.
pub(crate) fn installed() -> Option<Arc<dyn HttpTransport>> {
    TRANSPORT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Sends `request` through `transport`: the body's reader and length, or
/// [`PocketError::ServerError`] for a status other than 2xx.
pub(crate) fn open(
    transport: &dyn HttpTransport,
    request: HttpRequest,
) -> Result<crate::net::Body, PocketError> {
    let response = transport.send(request)?;
    let status = response.status();
    if !(200..300).contains(&status) {
        return Err(PocketError::ServerError { status });
    }
    Ok(crate::net::Body {
        len: response.content_length(),
        validators: crate::net::Validators::from_headers(|name| response.header(name.into())),
        reader: Box::new(ResponseReader {
            response,
            chunk: Vec::new(),
            pos: 0,
        }),
    })
}

/// Reads a response's body in chunks, so each crossing into the app's code
/// moves a useful amount.
struct ResponseReader {
    response: Arc<dyn HttpResponse>,
    chunk: Vec<u8>,
    pos: usize,
}

impl ResponseReader {
    const CHUNK: u32 = 64 * 1024;
}

impl Read for ResponseReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.pos == self.chunk.len() {
            self.chunk = self
                .response
                .read(Self::CHUNK)
                .map_err(std::io::Error::other)?;
            self.pos = 0;
            if self.chunk.is_empty() {
                return Ok(0);
            }
        }
        let n = buf.len().min(self.chunk.len() - self.pos);
        buf[..n].copy_from_slice(&self.chunk[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Answers with `status` and `body`, handed out `step` bytes per read,
    /// failing after `fail_after` reads if set; remembers the request.
    struct Fake {
        status: u16,
        body: Vec<u8>,
        step: usize,
        fail_after: Option<usize>,
        sent: Mutex<Option<HttpRequest>>,
        offline: bool,
    }

    impl Fake {
        fn new(status: u16, body: &[u8]) -> Fake {
            Fake {
                status,
                body: body.to_vec(),
                step: 3,
                fail_after: None,
                sent: Mutex::new(None),
                offline: false,
            }
        }
    }

    struct FakeResponse {
        status: u16,
        body: Vec<u8>,
        step: usize,
        fail_after: Option<usize>,
        state: Mutex<(usize, usize)>,
    }

    impl HttpTransport for Fake {
        fn send(&self, request: HttpRequest) -> Result<Arc<dyn HttpResponse>, TransportError> {
            *self.sent.lock().unwrap() = Some(request);
            if self.offline {
                return Err(TransportError::Offline {
                    detail: "no route".into(),
                });
            }
            Ok(Arc::new(FakeResponse {
                status: self.status,
                body: self.body.clone(),
                step: self.step,
                fail_after: self.fail_after,
                state: Mutex::new((0, 0)),
            }))
        }
    }

    impl HttpResponse for FakeResponse {
        fn status(&self) -> u16 {
            self.status
        }
        fn content_length(&self) -> Option<u64> {
            Some(self.body.len() as u64)
        }
        fn header(&self, name: String) -> Option<String> {
            name.eq_ignore_ascii_case("etag").then(|| "\"fake\"".into())
        }
        fn read(&self, max_bytes: u32) -> Result<Vec<u8>, TransportError> {
            let mut state = self.state.lock().unwrap();
            let (pos, reads) = &mut *state;
            if self.fail_after == Some(*reads) {
                return Err(TransportError::Offline {
                    detail: "reset".into(),
                });
            }
            *reads += 1;
            let n = self
                .step
                .min(max_bytes as usize)
                .min(self.body.len() - *pos);
            let out = self.body[*pos..*pos + n].to_vec();
            *pos += n;
            Ok(out)
        }
    }

    fn request() -> HttpRequest {
        HttpRequest {
            url: "https://example.com/gtfs.zip".into(),
            headers: vec![Header {
                name: "X-Api-Key".into(),
                value: "k".into(),
            }],
            conditional_headers: Vec::new(),
            realtime: false,
        }
    }

    #[test]
    fn reads_the_whole_body_across_chunks() {
        let fake = Fake::new(200, b"hello, world");
        let mut body = open(&fake, request()).unwrap();
        assert_eq!(body.len, Some(12));
        assert_eq!(body.validators.etag.as_deref(), Some("\"fake\""));
        assert_eq!(body.validators.last_modified, None);
        let mut text = String::new();
        body.reader.read_to_string(&mut text).unwrap();
        assert_eq!(text, "hello, world");
        assert_eq!(fake.sent.lock().unwrap().clone(), Some(request()));
    }

    #[test]
    fn error_statuses_are_server_errors() {
        let fake = Fake::new(404, b"");
        assert!(matches!(
            open(&fake, request()),
            Err(PocketError::ServerError { status: 404 })
        ));
    }

    #[test]
    fn a_failed_send_is_offline() {
        let mut fake = Fake::new(200, b"");
        fake.offline = true;
        assert!(matches!(
            open(&fake, request()),
            Err(PocketError::Offline { detail }) if detail == "no route"
        ));
    }

    #[test]
    fn a_body_that_stops_arriving_is_a_read_error() {
        let mut fake = Fake::new(200, b"hello, world");
        fake.fail_after = Some(2);
        let mut body = open(&fake, request()).unwrap();
        let mut bytes = Vec::new();
        assert!(body.reader.read_to_end(&mut bytes).is_err());
        assert_eq!(bytes, b"hello,");
    }
}
