//! `oba-pocket`: OneBusAway-style arrivals for your stops, straight from an
//! agency's GTFS and GTFS-RT feeds. No OneBusAway server required.

mod config;
mod fetch;
mod gtfs_zip;
mod index_cache;
mod render;
mod schedule;

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use clap::Parser;
use oba_pocket_core::{Index, Query, Realtime, StopFilter, arrivals};

use crate::config::Config;
use crate::schedule::Schedule;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Config file listing your feeds and stops.
    #[arg(short, long, default_value = "pocket.toml")]
    config: PathBuf,
    /// Where to cache the downloaded static GTFS zip.
    #[arg(long)]
    cache_dir: Option<PathBuf>,
    /// Re-download the static GTFS zip even if the cached copy is fresh.
    #[arg(long)]
    refresh: bool,
    /// Keep running, refreshing real-time data every N seconds.
    #[arg(long, value_name = "SECONDS", num_args = 0..=1, default_missing_value = "30")]
    watch: Option<u64>,
    /// Pretend it is this unix time (for testing and comparisons).
    #[arg(long, value_name = "UNIX_TIME", hide = true)]
    now: Option<i64>,
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    let config = Config::load(&cli.config)?;
    let cache_dir = match cli.cache_dir {
        Some(dir) => dir,
        None => dirs::cache_dir()
            .context("no cache directory on this system; pass --cache-dir")?
            .join("oba-pocket"),
    };

    let filters: Vec<StopFilter> = config
        .stops
        .iter()
        .map(|s| StopFilter {
            stop_id: s.stop_id.clone(),
            routes: s.routes.clone(),
        })
        .collect();
    let started = Instant::now();
    let source = schedule::Source {
        static_gtfs: config.feeds.static_gtfs.clone(),
        headers: config.feeds.headers.clone(),
        cache_dir,
        filters,
    };
    let mut schedule = Schedule::open(source, cli.refresh, SystemTime::now())?;
    if started.elapsed() > Duration::from_secs(2) {
        eprintln!(
            "Loaded the schedule in {:.1}s",
            started.elapsed().as_secs_f64()
        );
    }

    let mut previous = Realtime::default();
    loop {
        if cli.watch.is_some() {
            match schedule.refresh_if_due(SystemTime::now()) {
                Ok(true) => eprintln!("Loaded a new schedule."),
                Ok(false) => {}
                Err(e) => eprintln!("warning: keeping the current schedule: {e:#}"),
            }
        }
        let index = &schedule.index;
        let now = cli.now.unwrap_or_else(unix_now);
        let mut realtime = fetch_realtime(&config, index);
        // Like OneBusAway, keep predicting a trip for a few minutes after it
        // drops out of the feed.
        realtime.merge_previous(std::mem::take(&mut previous), now);
        let mut out = String::new();
        if cli.watch.is_some() {
            out.push_str("\x1b[2J\x1b[H");
        }
        for (i, stop) in index.stops.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            let query = Query {
                stop_id: &stop.id,
                now,
                minutes_before: config.window.minutes_before,
                minutes_after: config.window.minutes_after,
            };
            let list = arrivals(index, &realtime, &query);
            out += &render::board(
                &stop.name,
                &stop.id,
                &list,
                now,
                index.timezone,
                query.minutes_after,
            );
        }
        print!("{out}");
        std::io::stdout().flush()?;

        previous = realtime;
        match cli.watch {
            Some(secs) => std::thread::sleep(Duration::from_secs(secs.max(5))),
            None => return Ok(()),
        }
    }
}

/// Fetches and decodes the configured real-time feeds. Failures are reported
/// and the board falls back to the schedule.
fn fetch_realtime(config: &Config, index: &Index) -> Realtime {
    let mut rt = Realtime::default();
    let feeds = [&config.feeds.trip_updates, &config.feeds.vehicle_positions];
    for src in feeds.into_iter().flatten() {
        // Decode while downloading: the body is never held in memory whole.
        let result = fetch::open(src, &config.feeds.headers).and_then(|body| {
            rt.decode_feed_for(gtfs_zip::ReadSource(body), index)
                .with_context(|| format!("decoding {src}"))
        });
        if let Err(e) = result {
            eprintln!("warning: no real-time data, showing schedule: {e:#}");
        }
    }
    rt
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
