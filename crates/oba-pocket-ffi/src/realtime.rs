//! Trip Updates, fetched at most every [`CACHE_FOR`] across calls.
//!
//! The raw feed is cached, not a decoded [`Realtime`]: decoding keeps only
//! the trips serving the stops asked about, so each call decodes the bytes
//! for its own stops (a few milliseconds even for a large agency).

use std::io::Read;
use std::sync::Arc;
use std::time::{Duration, Instant};

use oba_pocket_core::{Index, Realtime};

use crate::net::{self, Source, Timeout};
use crate::{Header, RealtimeProblem, RealtimeStatus};

/// How long one fetch (or failure) serves later calls.
pub const CACHE_FOR: Duration = Duration::from_secs(30);

/// The largest Trip Updates feed accepted (King County Metro's is ~2 MB).
const MAX_FEED_BYTES: u64 = 64 * 1024 * 1024;

/// A fetched feed, or why there isn't one.
pub type Fetched = Result<Arc<[u8]>, RealtimeProblem>;

/// The last fetch, shared by every arrivals call.
#[derive(Debug, Default)]
pub struct Cache {
    last: Option<(Instant, String, Fetched)>,
}

impl Cache {
    /// The feed at `link`, fetched with `fetch` unless the cached copy for
    /// the same link is under [`CACHE_FOR`] old at `now`.
    pub fn get(&mut self, link: &str, now: Instant, fetch: impl FnOnce() -> Fetched) -> Fetched {
        if let Some((at, cached_link, fetched)) = &self.last
            && cached_link == link
            && now.saturating_duration_since(*at) < CACHE_FOR
        {
            return fetched.clone();
        }
        let fetched = fetch();
        self.last = Some((now, link.to_owned(), fetched.clone()));
        fetched
    }

    /// Caches `fetched` for `link` as of `now`, e.g. setup's check.
    pub fn put(&mut self, link: &str, now: Instant, fetched: Fetched) {
        self.last = Some((now, link.to_owned(), fetched));
    }

    /// Forgets the cached feed, e.g. after the agency changes.
    pub fn clear(&mut self) {
        self.last = None;
    }
}

/// Downloads the feed at `link` whole, or says why not (for riders).
pub fn fetch(link: &str, headers: &[Header]) -> Fetched {
    fetch_capped(link, headers, MAX_FEED_BYTES)
}

/// [`fetch`], refusing a feed over `max` bytes.
fn fetch_capped(link: &str, headers: &[Header], max: u64) -> Fetched {
    let source = Source::parse(link)?;
    let mut body = net::open(&source, headers, &[], Timeout::Realtime)?;
    read_capped(&mut body.reader, max).map(Arc::from)
}

/// All of `reader`, unless it has more than `max` bytes: then the feed
/// downloaded (the rider is online) but is no feed this app can use.
fn read_capped(reader: &mut dyn Read, max: u64) -> Result<Vec<u8>, RealtimeProblem> {
    let mut bytes = Vec::new();
    // One byte over the limit, to tell a feed that's too big from one that
    // just fits: a truncated feed must not pass as a whole one.
    reader
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| RealtimeProblem::Offline)?;
    if bytes.len() as u64 > max {
        return Err(RealtimeProblem::Unreadable);
    }
    Ok(bytes)
}

/// Checks that `bytes` is a GTFS-RT feed, keeping none of it.
pub fn validate(bytes: &[u8]) -> Result<(), RealtimeProblem> {
    // A feed always has a header, so an empty body (an empty file on the
    // server, say) isn't one, though it decodes as an empty message.
    if bytes.is_empty() {
        return Err(RealtimeProblem::Unreadable);
    }
    Realtime::default()
        .decode_feed(bytes, |_| false)
        .map_err(|_| RealtimeProblem::Unreadable)
}

/// The trip updates in `bytes` for the stops in `index`.
pub fn decode_for(bytes: &[u8], index: &Index) -> Result<Realtime, RealtimeProblem> {
    if bytes.is_empty() {
        return Err(RealtimeProblem::Unreadable);
    }
    let mut rt = Realtime::default();
    rt.decode_feed_for(bytes, index)
        .map_err(|_| RealtimeProblem::Unreadable)?;
    Ok(rt)
}

/// Whether a fetch (or decode) gave real-time data, and if not, why.
pub fn status<T>(result: &Result<T, RealtimeProblem>) -> RealtimeStatus {
    match result {
        Ok(_) => RealtimeStatus::Available,
        Err(reason) => RealtimeStatus::Unavailable {
            reason: reason.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{Reply, Server, trip_updates};

    #[test]
    fn a_feed_over_the_limit_is_unreadable_not_offline() {
        let read = |n: usize| read_capped(&mut std::io::Cursor::new(vec![0u8; n]), 4);
        assert_eq!(read(4).unwrap().len(), 4);
        assert_eq!(read(5).unwrap_err(), RealtimeProblem::Unreadable);
        // A download over the limit tells riders the same, not Offline.
        let server = Server::start();
        server.reply("/big", Reply::ok(vec![0u8; 5]));
        let fetched = fetch_capped(&server.url("/big"), &[], 4);
        assert_eq!(
            status(&fetched),
            RealtimeStatus::Unavailable {
                reason: RealtimeProblem::Unreadable
            }
        );
    }

    #[test]
    fn reuses_a_fetch_for_thirty_seconds() {
        let mut cache = Cache::default();
        let start = Instant::now();
        let mut fetches = 0;
        let mut get = |cache: &mut Cache, link: &str, at: Duration| {
            cache.get(link, start + at, || {
                fetches += 1;
                Ok(Arc::from(vec![fetches]))
            })
        };
        assert_eq!(get(&mut cache, "a", Duration::ZERO).unwrap()[..], [1]);
        assert_eq!(
            get(&mut cache, "a", Duration::from_secs(29)).unwrap()[..],
            [1]
        );
        assert_eq!(
            get(&mut cache, "a", Duration::from_secs(30)).unwrap()[..],
            [2]
        );
        // Another link (the agency changed) fetches again.
        assert_eq!(
            get(&mut cache, "b", Duration::from_secs(31)).unwrap()[..],
            [3]
        );
        cache.clear();
        assert_eq!(
            get(&mut cache, "b", Duration::from_secs(32)).unwrap()[..],
            [4]
        );
    }

    #[test]
    fn caches_failures_too_so_a_dead_feed_is_not_hammered() {
        let mut cache = Cache::default();
        let now = Instant::now();
        let err = cache
            .get("a", now, || {
                Err(RealtimeProblem::ServerError { status: 503 })
            })
            .unwrap_err();
        assert_eq!(err, RealtimeProblem::ServerError { status: 503 });
        let again = cache.get("a", now + Duration::from_secs(5), || {
            Ok(Arc::from(vec![1u8]))
        });
        assert!(again.is_err());
    }

    #[test]
    fn fetches_and_validates_a_feed() {
        let server = Server::start();
        server.reply("/tu.pb", Reply::ok(trip_updates()));
        server.reply("/junk", Reply::ok(b"<html>".to_vec()));
        let bytes = fetch(&server.url("/tu.pb"), &[]).unwrap();
        assert_eq!(bytes[..], trip_updates()[..]);
        assert_eq!(validate(&bytes), Ok(()));
        let junk = fetch(&server.url("/junk"), &[]).unwrap();
        assert!(validate(&junk).is_err());
        assert!(validate(&[]).is_err());
    }
}
