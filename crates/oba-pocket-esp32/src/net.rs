//! Wi-Fi, clock sync, and streaming GTFS-RT downloads.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{Configuration as HttpConfig, EspHttpConnection};
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sntp::{EspSntp, SyncStatus};
use esp_idf_svc::wifi::{BlockingWifi, ClientConfiguration, Configuration, EspWifi};
use log::{info, warn};
use oba_pocket_core::{ByteSource, Error, Index, Realtime};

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

/// Starts SNTP and waits up to `timeout` for the first sync. Returns the
/// client (keep it alive to stay in sync) and whether the clock is set.
pub fn sync_clock(timeout: Duration) -> Result<(EspSntp<'static>, bool)> {
    let sntp = EspSntp::new_default()?;
    let start = std::time::Instant::now();
    while sntp.get_sync_status() != SyncStatus::Completed {
        if start.elapsed() > timeout {
            return Ok((sntp, false));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok((sntp, true))
}

struct Body<'a>(&'a mut EspHttpConnection);

impl ByteSource for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        self.0
            .read(buf)
            .map_err(|e| Error::Source(format!("download: {e}")))
    }
}

/// Downloads `url` and decodes it into `rt` as it arrives.
fn fetch_into(url: &str, feeds: &Feeds, index: &Index, rt: &mut Realtime) -> Result<()> {
    let mut conn = EspHttpConnection::new(&HttpConfig {
        timeout: Some(Duration::from_secs(20)),
        crt_bundle_attach: Some(esp_idf_svc::sys::esp_crt_bundle_attach),
        ..Default::default()
    })?;
    let headers: Vec<(&str, &str)> = feeds
        .headers
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    conn.initiate_request(Method::Get, url, &headers)?;
    conn.initiate_response()?;
    let status = conn.status();
    if status != 200 {
        bail!("HTTP {status}");
    }
    rt.decode_feed_for(Body(&mut conn), index)?;
    Ok(())
}

/// Fetches the configured real-time feeds. A feed that fails contributes
/// nothing (not a partial set of trips), and the board falls back to the
/// schedule for it.
pub fn fetch_realtime(feeds: &Feeds, index: &Index) -> Realtime {
    let mut rt = Realtime::default();
    for url in [&feeds.trip_updates, &feeds.vehicle_positions]
        .into_iter()
        .flatten()
    {
        let mut feed = Realtime::default();
        match fetch_into(url, feeds, index, &mut feed).with_context(|| url.clone()) {
            Ok(()) => {
                rt.trip_updates.extend(feed.trip_updates);
                rt.vehicles.extend(feed.vehicles);
            }
            Err(e) => warn!("no real-time data, showing schedule: {e:#}"),
        }
    }
    rt
}
