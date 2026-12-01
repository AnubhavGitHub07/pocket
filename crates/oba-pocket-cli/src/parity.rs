//! `oba-pocket parity`: compare our arrivals with a OneBusAway server's.
//!
//! The core principle is that if OBA Pocket and OneBusAway disagree about a
//! bus, that's a bug. This fetches the same real-time feeds the server uses,
//! asks the server's `arrivals-and-departures-for-stop` for the same time and
//! window, and diffs the two lists by (trip, service date).
//!
//! Expected differences to keep in mind when reading a report:
//! - OneBusAway keeps a vehicle's last prediction for a few minutes after the
//!   trip leaves the feed; a single run of ours only sees the current feed.
//! - OneBusAway sometimes lists one trip twice under two vehicles; those
//!   duplicates are counted and reported, not treated as mismatches.
//! - OneBusAway lists an `exact_times = 1` frequency window once; we list
//!   each instance.

use std::collections::BTreeMap;
use std::fmt::Write;

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use chrono_tz::Tz;
use clap::Args;
use oba_pocket_core::time::local_date;
use oba_pocket_core::{Arrival, Index, StopFilter, TimeKind};
use serde::Deserialize;

use oba_pocket_core::render::clock;

#[derive(Debug, Clone, Args)]
pub struct ParityArgs {
    /// OneBusAway server to compare with.
    #[arg(long, default_value = "https://api.pugetsound.onebusaway.org")]
    pub server: String,
    /// The server's agency ID, which prefixes its stop and trip IDs (`1` for
    /// King County Metro on Puget Sound's server).
    #[arg(long)]
    pub agency_id: String,
    /// API key. Defaults to $OBA_API_KEY, then `TEST`.
    #[arg(long)]
    pub key: Option<String>,
    /// Predicted times further apart than this count as a mismatch.
    #[arg(long, default_value_t = 60, value_name = "SECONDS")]
    pub threshold_secs: i64,
    /// Exit non-zero when more than this share of arrivals mismatch.
    #[arg(long, default_value_t = 10.0, value_name = "PERCENT")]
    pub max_mismatch_percent: f64,
}

/// What we need from OneBusAway's response.
#[derive(Debug, Deserialize)]
struct Response {
    code: i32,
    #[serde(default)]
    text: String,
    data: Option<Data>,
}

#[derive(Debug, Deserialize)]
struct Data {
    entry: Entry,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    #[serde(default)]
    arrivals_and_departures: Vec<ObaArrival>,
}

/// One `ArrivalAndDepartureV2Bean`. Times are unix milliseconds; a missing
/// prediction is 0.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObaArrival {
    pub trip_id: String,
    #[serde(default)]
    pub route_id: String,
    pub service_date: i64,
    pub scheduled_arrival_time: i64,
    pub scheduled_departure_time: i64,
    #[serde(default)]
    pub predicted_arrival_time: i64,
    #[serde(default)]
    pub predicted_departure_time: i64,
    #[serde(default)]
    pub predicted: bool,
}

impl ObaArrival {
    /// The rider-facing time in unix seconds: predicted if known, else
    /// scheduled, of the arrival or departure.
    fn time(&self, kind: TimeKind) -> i64 {
        let (predicted, scheduled) = match kind {
            TimeKind::Arrival => (self.predicted_arrival_time, self.scheduled_arrival_time),
            TimeKind::Departure => (self.predicted_departure_time, self.scheduled_departure_time),
        };
        if self.predicted && predicted > 0 {
            predicted / 1000
        } else {
            scheduled / 1000
        }
    }
}

/// A trip instance: GTFS trip ID (without the server's agency prefix) and
/// service date.
type Key = (String, NaiveDate);

/// How one stop compares.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct StopReport {
    /// Trips both list.
    pub matched: usize,
    /// (trip, time) only OneBusAway lists.
    pub only_oba: Vec<(Key, i64)>,
    /// (trip, time) only we list.
    pub only_ours: Vec<(Key, i64)>,
    /// (trip, our time, OneBusAway's time) more than the threshold apart.
    pub time_diffs: Vec<(Key, i64, i64)>,
    /// Extra copies of a trip in OneBusAway's list.
    pub duplicates: usize,
}

impl StopReport {
    fn mismatches(&self) -> usize {
        self.only_oba.len() + self.only_ours.len() + self.time_diffs.len()
    }

    fn total(&self) -> usize {
        self.matched + self.only_oba.len() + self.only_ours.len()
    }
}

/// Diffs our arrivals for a stop with OneBusAway's. OneBusAway's list gets
/// the same route filter as ours. A trip only one
/// side lists is ignored if its time is within `threshold` of the window's
/// edges (`show`), where the two can legitimately disagree by a few seconds.
pub fn compare(
    ours: &[Arrival<'_>],
    oba: &[ObaArrival],
    agency_id: &str,
    filter: &StopFilter,
    tz: Tz,
    show: (i64, i64),
    threshold: i64,
) -> StopReport {
    let prefix = format!("{agency_id}_");
    let mut report = StopReport::default();
    let mut theirs: BTreeMap<Key, &ObaArrival> = BTreeMap::new();
    for a in oba {
        if !filter.allows(a.route_id.strip_prefix(&prefix).unwrap_or(&a.route_id)) {
            continue;
        }
        let trip = a.trip_id.strip_prefix(&prefix).unwrap_or(&a.trip_id);
        // OneBusAway's serviceDate is the service day's start; noon is
        // safely inside the right local date even across DST.
        let date = local_date(a.service_date / 1000 + 12 * 3600, tz);
        if theirs.insert((trip.to_string(), date), a).is_some() {
            report.duplicates += 1;
        }
    }
    let inside = |t: i64| show.0 + threshold <= t && t <= show.1 - threshold;
    let key_of = |a: &Arrival<'_>| (a.trip_id.to_string(), a.service_date);
    // OneBusAway lists an exact_times frequency window once, and keeps one
    // entry per (trip, date) for a trip that visits the stop twice. Of our
    // entries for a trip it lists, compare the one closest to its time; the
    // others aren't mismatches.
    let mut best: BTreeMap<Key, usize> = BTreeMap::new();
    for (i, a) in ours.iter().enumerate() {
        let key = key_of(a);
        let Some(o) = theirs.get(&key) else {
            continue;
        };
        let gap = |a: &Arrival<'_>| (a.effective_time() - o.time(a.kind)).abs();
        match best.get_mut(&key) {
            Some(j) if gap(a) < gap(&ours[*j]) => *j = i,
            Some(_) => {}
            None => {
                best.insert(key, i);
            }
        }
    }
    for (i, a) in ours.iter().enumerate() {
        let key = key_of(a);
        match best.get(&key) {
            Some(&j) if j == i => {
                let o = theirs.remove(&key).expect("best keys come from theirs");
                report.matched += 1;
                let (mine, other) = (a.effective_time(), o.time(a.kind));
                if (mine - other).abs() > threshold {
                    report.time_diffs.push((key, mine, other));
                }
            }
            Some(_) => {}
            None if inside(a.effective_time()) => report.only_ours.push((key, a.effective_time())),
            None => {}
        }
    }
    for (key, o) in theirs {
        let t = o.time(TimeKind::Departure);
        if inside(t) {
            report.only_oba.push((key, t));
        }
    }
    report
}

/// Percent-encodes a query parameter value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn fetch_oba(
    args: &ParityArgs,
    stop_id: &str,
    now: i64,
    window: (u32, u32),
) -> Result<Vec<ObaArrival>> {
    let key = args
        .key
        .clone()
        .filter(|k| !k.is_empty())
        .or_else(|| std::env::var("OBA_API_KEY").ok().filter(|k| !k.is_empty()))
        .unwrap_or_else(|| "TEST".into());
    let path = format!(
        "{}/api/where/arrivals-and-departures-for-stop/{}_{}.json",
        args.server.trim_end_matches('/'),
        encode(&args.agency_id),
        encode(stop_id),
    );
    let url = format!(
        "{path}?key={}&time={}&minutesBefore={}&minutesAfter={}",
        encode(&key),
        now * 1000,
        window.0,
        window.1
    );
    // Name the endpoint, not the URL, in errors: the URL holds the key.
    let res: Response = crate::fetch::json(&url).with_context(|| format!("asking {path}"))?;
    if res.code != 200 {
        bail!("{path} answered {}: {}", res.code, res.text);
    }
    Ok(res
        .data
        .map(|d| d.entry.arrivals_and_departures)
        .unwrap_or_default())
}

fn trip(key: &Key) -> String {
    format!("{} ({})", key.0, key.1.format("%Y-%m-%d"))
}

/// Compares every stop and prints a report. Fails when the overall mismatch
/// rate is above the limit.
pub fn run(
    args: &ParityArgs,
    index: &Index,
    filters: &[StopFilter],
    per_stop: &[Vec<Arrival<'_>>],
    now: i64,
    window: (u32, u32),
) -> Result<()> {
    let show = (
        now - i64::from(window.0) * 60,
        now + i64::from(window.1) * 60,
    );
    let tz = index.timezone;
    let (mut mismatches, mut total) = (0, 0);
    let mut out = String::new();
    for ((stop, ours), filter) in index.stops.iter().zip(per_stop).zip(filters) {
        let oba = fetch_oba(args, &stop.id, now, window)?;
        let r = compare(
            ours,
            &oba,
            &args.agency_id,
            filter,
            tz,
            show,
            args.threshold_secs,
        );
        let _ = write!(
            out,
            "Stop {} ({}): {} matched, {} only in OneBusAway, {} only in OBA Pocket, \
             {} time differences over {} s",
            stop.id,
            stop.name,
            r.matched,
            r.only_oba.len(),
            r.only_ours.len(),
            r.time_diffs.len(),
            args.threshold_secs
        );
        if r.duplicates > 0 {
            let _ = write!(out, ", {} duplicate(s) in OneBusAway", r.duplicates);
        }
        out.push('\n');
        for (key, t) in &r.only_oba {
            let _ = writeln!(
                out,
                "  only in OneBusAway: {} at {}",
                trip(key),
                clock(*t, tz)
            );
        }
        for (key, t) in &r.only_ours {
            let _ = writeln!(
                out,
                "  only in OBA Pocket: {} at {}",
                trip(key),
                clock(*t, tz)
            );
        }
        for (key, mine, theirs) in &r.time_diffs {
            let _ = writeln!(
                out,
                "  {}: OBA Pocket {}, OneBusAway {} ({:+} s)",
                trip(key),
                clock(*mine, tz),
                clock(*theirs, tz),
                theirs - mine
            );
        }
        mismatches += r.mismatches();
        total += r.total();
    }
    let rate = if total == 0 {
        0.0
    } else {
        100.0 * mismatches as f64 / total as f64
    };
    let _ = writeln!(
        out,
        "Mismatch rate {rate:.1}% ({mismatches} of {total}); limit {:.1}%",
        args.max_mismatch_percent
    );
    print!("{out}");
    if rate > args.max_mismatch_percent {
        bail!(
            "mismatch rate {rate:.1}% is above the {:.1}% limit",
            args.max_mismatch_percent
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::America::Los_Angeles;

    #[test]
    fn encodes_query_values() {
        assert_eq!(encode("abc-123_.~"), "abc-123_.~");
        assert_eq!(encode("a b&c=d"), "a%20b%26c%3Dd");
    }

    #[test]
    fn oba_times_prefer_predictions_of_the_right_kind() {
        let a = ObaArrival {
            trip_id: "1_x".into(),
            route_id: "1_r".into(),
            service_date: 0,
            scheduled_arrival_time: 1_000_000,
            scheduled_departure_time: 1_060_000,
            predicted_arrival_time: 1_120_000,
            predicted_departure_time: 0,
            predicted: true,
        };
        assert_eq!(a.time(TimeKind::Arrival), 1120);
        // Predicted, but no departure prediction: scheduled.
        assert_eq!(a.time(TimeKind::Departure), 1060);
    }

    fn all() -> StopFilter {
        StopFilter {
            stop_id: "575".into(),
            routes: vec![],
            title: None,
        }
    }

    fn oba(trip: &str, route: &str) -> ObaArrival {
        ObaArrival {
            trip_id: format!("1_{trip}"),
            route_id: format!("1_{route}"),
            service_date: 1_796_025_600_000,
            scheduled_arrival_time: 1_796_076_600_000,
            scheduled_departure_time: 1_796_076_600_000,
            predicted_arrival_time: 0,
            predicted_departure_time: 0,
            predicted: false,
        }
    }

    #[test]
    fn oba_arrivals_get_the_same_route_filter_as_ours() {
        // The config shows only route 102615 at this stop; OneBusAway lists
        // every route there.
        let list = [oba("t1", "102615"), oba("t2", "100340")];
        let only = StopFilter {
            stop_id: "575".into(),
            routes: vec!["102615".into()],
            title: None,
        };
        let r = compare(&[], &list, "1", &only, Los_Angeles, (0, i64::MAX), 0);
        let trips: Vec<&str> = r.only_oba.iter().map(|(k, _)| k.0.as_str()).collect();
        assert_eq!(trips, vec!["t1"]);
        let r = compare(&[], &list, "1", &all(), Los_Angeles, (0, i64::MAX), 0);
        assert_eq!(r.only_oba.len(), 2);
    }

    #[test]
    fn service_dates_are_read_in_the_agency_timezone() {
        // 2026-11-01, the fall-back day, starts at 01:00 PDT (08:00 UTC).
        let a = ObaArrival {
            service_date: 1_793_520_000_000,
            ..oba("x", "r")
        };
        let r = compare(&[], &[a], "1", &all(), Los_Angeles, (0, i64::MAX), 0);
        assert_eq!(
            r.only_oba[0].0.1,
            NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
        );
    }
}
