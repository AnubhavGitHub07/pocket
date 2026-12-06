//! Wi-Fi, clock sync, and streaming GTFS-RT downloads.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{
    Configuration as HttpConfig, EspHttpConnection, FollowRedirectsPolicy,
};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SyncStatus};
use esp_idf_svc::wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use log::{info, warn};
use oba_pocket_core::{ByteSource, Error, Index, Realtime, redirect};

use crate::config::{Feeds, Wifi};

pub type Radio = BlockingWifi<EspWifi<'static>>;

pub fn wifi(
    modem: Modem<'static>,
    sys_loop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    cfg: &Wifi,
) -> Result<Radio> {
    if cfg.ssid.is_empty() {
        bail!("cfg.toml: set [wifi] ssid and password, then reflash");
    }
    let mut wifi = BlockingWifi::wrap(EspWifi::new(modem, sys_loop.clone(), Some(nvs))?, sys_loop)?;
    wifi.set_configuration(&Configuration::Client(ClientConfiguration {
        ssid: cfg
            .ssid
            .as_str()
            .try_into()
            .map_err(|_| anyhow::anyhow!("Wi-Fi SSID is too long"))?,
        password: cfg
            .password
            .as_str()
            .try_into()
            .map_err(|_| anyhow::anyhow!("Wi-Fi password is too long"))?,
        // The default (WPA2) rejects open networks, which have no password.
        auth_method: if cfg.password.is_empty() {
            AuthMethod::None
        } else {
            AuthMethod::WPA2Personal
        },
        ..Default::default()
    }))?;
    wifi.start()?;
    Ok(wifi)
}

/// Connects (or reconnects) if not connected. Errors are for the caller to
/// log and retry later.
pub fn ensure_connected(wifi: &mut Radio) -> Result<()> {
    if wifi.is_connected()? {
        return Ok(());
    }
    info!("Connecting to Wi-Fi...");
    wifi.connect()?;
    wifi.wait_netif_up()?;
    let ip = wifi.wifi().sta_netif().get_ip_info()?;
    info!("Wi-Fi up: {}", ip.ip);
    Ok(())
}

/// Starts SNTP and waits for the first sync, warning every 30 s it takes and
/// reconnecting Wi-Fi if it drops meanwhile. Keep the returned client alive
/// to stay in sync.
pub fn sync_clock(wifi: &mut Radio) -> Result<EspSntp<'static>> {
    const WARN_EVERY: Duration = Duration::from_secs(30);
    let sntp = EspSntp::new_default()?;
    let mut next_warning = std::time::Instant::now() + WARN_EVERY;
    while sntp.get_sync_status() != SyncStatus::Completed {
        std::thread::sleep(Duration::from_millis(250));
        if let Err(e) = ensure_connected(wifi) {
            warn!("Wi-Fi: {e:#}");
        }
        if std::time::Instant::now() >= next_warning {
            warn!("Still waiting for the clock to sync...");
            next_warning += WARN_EVERY;
        }
    }
    Ok(sntp)
}

struct Body<'a>(&'a mut EspHttpConnection);

impl ByteSource for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let n = self
            .0
            .read(buf)
            .map_err(|e| Error::Source(format!("download: {e}")))?;
        // ESP-IDF reports a connection closed partway as a clean end. Cut
        // between two entities, the feed would still decode, missing trips.
        // Only a chunked body or one with a Content-Length can be checked;
        // a body that ends at connection close has no known end, and with
        // PSRAM carry-forward fills in the trips it lost (README: "Feeds
        // cut off partway").
        if n == 0 && !buf.is_empty() {
            use esp_idf_svc::sys::*;
            let h = self.0.handle();
            // SAFETY: read-only queries of the live client's state.
            let (known_end, complete) = unsafe {
                (
                    esp_http_client_is_chunked_response(h)
                        || esp_http_client_get_content_length(h) >= 0,
                    esp_http_client_is_complete_data_received(h),
                )
            };
            if known_end && !complete {
                return Err(Error::Source("download: connection closed early".into()));
            }
        }
        Ok(n)
    }
}

/// Downloads `url` and decodes it into `rt` as it arrives, following up to
/// [`redirect::MAX_REDIRECTS`] redirects. Records replaced from `prev` (the
/// last poll, kept for carry-forward) are dropped as the new ones arrive.
fn fetch_into(
    url: &str,
    feeds: &Feeds,
    index: &Index,
    rt: &mut Realtime,
    prev: Option<&mut Realtime>,
) -> Result<()> {
    let all_headers: Vec<(&str, &str)> = feeds
        .headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let mut hops = redirect::Redirects::new(url);
    loop {
        let mut conn = EspHttpConnection::new(&HttpConfig {
            timeout: Some(Duration::from_secs(20)),
            crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
            // Followed below instead: in a streaming read, ESP-IDF follows
            // redirects with no limit and sends the feed's headers (API
            // keys) to whatever host it's sent to.
            follow_redirects_policy: FollowRedirectsPolicy::FollowNone,
            ..Default::default()
        })?;
        let headers: &[(&str, &str)] = if hops.send_headers() {
            &all_headers
        } else {
            &[]
        };
        conn.initiate_request(Method::Get, hops.url(), headers)?;
        conn.initiate_response()?;
        let status = conn.status();
        if redirect::is_redirect(status) {
            let location = conn.header("Location").unwrap_or_default();
            hops.follow(location)
                .map_err(|e| anyhow::anyhow!("HTTP {status} to {location:?}: {e}"))?;
            info!("HTTP {status}: following to {}", hops.url());
            continue;
        }
        if status != 200 {
            bail!("HTTP {status}");
        }
        match prev {
            Some(prev) => rt.decode_feed_for_superseding(Body(&mut conn), index, prev)?,
            None => rt.decode_feed_for(Body(&mut conn), index)?,
        }
        return Ok(());
    }
}

/// Fetches the configured real-time feeds. Without `prev`, a feed that fails
/// contributes nothing (the core rolls it back), and the board falls back
/// to the schedule for it. With `prev`, the last poll kept for
/// carry-forward, each new record drops `prev`'s for the same trip as it
/// arrives; a feed that fails keeps what it decoded, and the caller merges
/// what's left of `prev`.
pub fn fetch_realtime(feeds: &Feeds, index: &Index, mut prev: Option<&mut Realtime>) -> Realtime {
    let mut rt = Realtime::default();
    for url in [&feeds.trip_updates, &feeds.vehicle_positions]
        .into_iter()
        .flatten()
    {
        if let Err(e) =
            fetch_into(url, feeds, index, &mut rt, prev.as_deref_mut()).with_context(|| url.clone())
        {
            if prev.is_some() {
                warn!("real-time feed failed, keeping what arrived and the last poll: {e:#}");
            } else {
                warn!("no real-time data, showing schedule: {e:#}");
            }
        }
    }
    rt
}
