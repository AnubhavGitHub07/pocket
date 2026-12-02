//! The feed database: importing the whole static feed, finding stops in it,
//! and arrivals for any stop, as the phone app's stop map will.

use std::fs::File;
use std::io::{BufReader, IsTerminal};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use oba_pocket_db::{FeedDb, ImportStage, LocationQuery, Stop};

use crate::config::Config;
use crate::{fetch, json};

/// The feed database commands.
#[derive(Debug, Subcommand)]
pub enum DbCommand {
    /// Import the whole static feed into a database, for stops-near,
    /// search-stops, and arrivals.
    ImportDb {
        #[command(flatten)]
        db: DbArg,
    },
    /// List stops near a point, like OneBusAway's stops-for-location.
    StopsNear(StopsNearArgs),
    /// Find stops by name or stop number.
    SearchStops {
        /// Part of a stop's name, or the start of its number.
        query: String,
        /// List at most this many stops.
        #[arg(long, default_value = "20")]
        limit: usize,
        #[command(flatten)]
        db: DbArg,
    },
    /// Show arrivals for any stops, from the feed database.
    Arrivals {
        /// A GTFS stop_id; repeat for more stops.
        #[arg(long = "stop", value_name = "STOP_ID", required = true)]
        stops: Vec<String>,
        #[command(flatten)]
        db: DbArg,
    },
}

/// Where a feed database command reads or writes.
#[derive(Debug, Args)]
pub struct DbArg {
    /// The feed database (default: in the cache directory, named for the
    /// static feed).
    #[arg(long, value_name = "PATH")]
    db: Option<PathBuf>,
}

impl DbArg {
    pub fn path(&self, cache_dir: &Path, static_gtfs: &str) -> PathBuf {
        self.db.clone().unwrap_or_else(|| {
            cache_dir.join(format!(
                "feed-{:016x}.sqlite",
                fetch::fnv64(static_gtfs.as_bytes())
            ))
        })
    }
}

#[derive(Debug, Args)]
pub struct StopsNearArgs {
    #[arg(long, allow_negative_numbers = true)]
    lat: f64,
    #[arg(long, allow_negative_numbers = true)]
    lon: f64,
    /// Search this many meters around the point [default: 600].
    #[arg(long)]
    radius: Option<f64>,
    /// Search a box this many degrees tall (with --lon-span).
    #[arg(long, requires = "lon_span")]
    lat_span: Option<f64>,
    /// Search a box this many degrees wide (with --lat-span).
    #[arg(long, requires = "lat_span")]
    lon_span: Option<f64>,
    /// Look up this stop code instead of listing every stop.
    #[arg(long)]
    query: Option<String>,
    /// List at most this many stops.
    #[arg(long, default_value = "100")]
    max_count: usize,
    #[command(flatten)]
    pub db: DbArg,
}

/// Fetches (or reuses) the static zip and imports it into `db`.
pub fn import(config: &Config, cache_dir: &Path, db: &Path, refresh: bool) -> Result<()> {
    let feeds = &config.feeds;
    let zip = fetch::static_zip(
        &feeds.static_gtfs,
        &feeds.headers,
        cache_dir,
        refresh,
        SystemTime::now(),
    )?;
    let file = File::open(&zip).with_context(|| format!("couldn't open {}", zip.display()))?;
    let started = Instant::now();
    let live = std::io::stderr().is_terminal();
    let meta = oba_pocket_db::import(BufReader::new(file), db, |p| {
        if live {
            let doing = match p.stage {
                ImportStage::Reading { file } => file,
                ImportStage::Indexing => "indexes",
            };
            eprint!("\r\x1b[KImporting {doing} … {:.0}%", p.fraction() * 100.0);
        }
    });
    // Clear the progress line, even when the import failed.
    if live {
        eprint!("\r\x1b[K");
    }
    let meta = meta.with_context(|| format!("couldn't import {}", zip.display()))?;
    let size = std::fs::metadata(db).map_or(0, |m| m.len());
    eprintln!(
        "Imported {} stops, {} routes, {} trips, and {} stop times into {} ({:.1} MB) in {:.1}s",
        meta.stops,
        meta.routes,
        meta.trips,
        meta.stop_times,
        db.display(),
        size as f64 / 1e6,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Opens the feed database, explaining how to make one if there isn't one.
pub fn open(db: &Path) -> Result<FeedDb> {
    if !db.exists() {
        bail!(
            "no feed database at {}; run `oba-pocket import-db` first",
            db.display()
        );
    }
    FeedDb::open(db).with_context(|| format!("couldn't open {}", db.display()))
}

pub fn stops_near(db: &FeedDb, args: &StopsNearArgs, now: i64, as_json: bool) -> Result<()> {
    let query = LocationQuery {
        radius: args.radius,
        span: args.lat_span.zip(args.lon_span),
        query: args.query.as_deref(),
        max_count: args.max_count,
        ..LocationQuery::new(args.lat, args.lon, now)
    };
    let found = db.stops_for_location(&query)?;
    print_stops(&found.stops, Some(found.limit_exceeded), as_json)
}

pub fn search(db: &FeedDb, query: &str, limit: usize, as_json: bool) -> Result<()> {
    print_stops(&db.search_stops(query, limit)?, None, as_json)
}

fn print_stops(stops: &[Stop], limit_exceeded: Option<bool>, as_json: bool) -> Result<()> {
    if as_json {
        let out = json::Stops {
            stops: stops.iter().map(json::JsonStop::from).collect(),
            limit_exceeded,
        };
        println!("{}", serde_json::to_string(&out)?);
        return Ok(());
    }
    if stops.is_empty() {
        println!("No stops found.");
        return Ok(());
    }
    let width = |f: fn(&Stop) -> usize, title: &str| {
        stops.iter().map(f).max().unwrap_or(0).max(title.len())
    };
    let id_w = width(|s| s.id.chars().count(), "Stop");
    let code_w = width(
        |s| s.code.as_deref().map_or(0, |c| c.chars().count()),
        "Code",
    );
    let name_w = width(|s| s.name.chars().count(), "Name");
    println!(
        "{:id_w$}  {:code_w$}  Dir  {:name_w$}  Routes",
        "Stop", "Code", "Name"
    );
    for s in stops {
        println!(
            "{:id_w$}  {:code_w$}  {:3}  {:name_w$}  {}",
            s.id,
            s.code.as_deref().unwrap_or(""),
            s.direction.as_deref().unwrap_or(""),
            s.name,
            s.routes.join(", ")
        );
    }
    if limit_exceeded == Some(true) {
        println!("More stops are in this area than shown; narrow it or raise --max-count.");
    }
    Ok(())
}
