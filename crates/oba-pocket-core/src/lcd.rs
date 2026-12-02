//! Arrivals on a 16×2 character LCD: the stop's name on the top row, and a
//! route with its next few times on the bottom one, taking turns.
//!
//! There's no room for destinations; a stop's `title` (say, "SLU
//! northbound") carries the direction. An LCD redraws instantly, so it
//! counts down minutes (`3m`, `now`) like the OneBusAway apps. [`Pages`]
//! holds a poll's arrivals; the screens are worked out from it at the moment
//! they're shown, so the countdowns stay current between polls.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::{Arrival, ArrivalStatus, Index};

/// Characters per row.
pub const COLS: usize = 16;

/// The most arrivals kept per route at a stop: more than a row of times
/// (at most four fit), with room for the ones that leave before the next
/// poll. Counted per route, so frequent routes can't crowd out the rest.
const KEEP: usize = 6;

/// One screen: the two rows, each exactly [`COLS`] characters.
pub type Screen = [String; 2];

/// A poll's arrivals, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pages {
    stops: Vec<Stop>,
    minutes_after: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stop {
    title: String,
    buses: Vec<Bus>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bus {
    route: String,
    at: i64,
    status: ArrivalStatus,
    /// A headway-based time with no prediction: only an estimate.
    estimate: bool,
}

impl Pages {
    /// The pages for `index`'s stops, given their arrivals at `now` as
    /// [`arrivals::for_stops`](crate::arrivals::for_stops) returns them.
    /// Buses that have already left don't count toward the ones kept.
    /// Up to [`KEEP`] are kept for each route.
    pub fn for_index(
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Pages {
        let stops = index
            .stops
            .iter()
            .zip(per_stop)
            .map(|(s, list)| Stop {
                title: s.name.clone(),
                buses: kept(list, now),
            })
            .collect();
        Pages {
            stops,
            minutes_after,
        }
    }

    /// Every screen in one cycle at `now`: each stop with each of its routes
    /// in turn, soonest first, or with a note when nothing's coming. Never
    /// empty.
    pub fn screens(&self, now: i64) -> Vec<Screen> {
        let mut out = Vec::new();
        for stop in &self.stops {
            let title = fit(&stop.title, COLS);
            let upcoming: Vec<&Bus> = stop
                .buses
                .iter()
                .filter(|b| b.minutes_away(now) >= 0)
                .collect();
            if upcoming.is_empty() {
                let note = format!("No buses in {}m", self.minutes_after);
                out.push([title, fit(&note, COLS)]);
                continue;
            }
            // Routes in the order of their next bus.
            let mut routes: Vec<&str> = Vec::new();
            for b in &upcoming {
                if !routes.contains(&b.route.as_str()) {
                    routes.push(&b.route);
                }
            }
            for route in routes {
                let times = upcoming
                    .iter()
                    .filter(|b| b.route == route)
                    .map(|b| b.time(now));
                out.push([title.clone(), line(route, times)]);
            }
        }
        if out.is_empty() {
            out.push([fit("OneBusAway", COLS), fit("No stops set up", COLS)]);
        }
        out
    }
}

/// The buses in `list` still to come at `now`, up to [`KEEP`] per route.
fn kept(list: &[Arrival<'_>], now: i64) -> Vec<Bus> {
    let mut buses: Vec<Bus> = Vec::new();
    for b in list.iter().map(bus).filter(|b| b.minutes_away(now) >= 0) {
        if buses.iter().filter(|k| k.route == b.route).count() < KEEP {
            buses.push(b);
        }
    }
    buses
}

fn bus(a: &Arrival<'_>) -> Bus {
    Bus {
        route: a.route_name.into(),
        at: a.effective_time(),
        status: a.status,
        estimate: a.is_estimate(),
    }
}

impl Bus {
    fn minutes_away(&self, now: i64) -> i64 {
        crate::arrivals::round_minutes(self.at - now)
    }

    /// `8m`, `now`, `~5m` (estimate), `canc` or `skip`.
    fn time(&self, now: i64) -> String {
        match self.status {
            ArrivalStatus::Canceled => "canc".into(),
            ArrivalStatus::Skipped => "skip".into(),
            ArrivalStatus::Scheduled => {
                let tilde = if self.estimate { "~" } else { "" };
                match self.minutes_away(now) {
                    m if m <= 0 => format!("{tilde}now"),
                    m => format!("{tilde}{m}m"),
                }
            }
        }
    }
}

/// `C  8m 13m 23m`: the route, then as many of its times as fit whole.
fn line(route: &str, times: impl Iterator<Item = String>) -> String {
    let route = short_route(route);
    // A short route still lines up with two-character ones.
    let mut out = format!("{route:<2}");
    for t in times {
        if out.chars().count() + 1 + t.len() > COLS {
            break;
        }
        out.push(' ');
        out += &t;
    }
    fit(&out, COLS)
}

/// A route name in at most 4 characters: `C Line` becomes `C`, since its
/// first word is what riders call it; longer names are cut.
fn short_route(name: &str) -> String {
    let first = name.split_whitespace().next().unwrap_or("");
    let name = if name.chars().count() > 4 && first.chars().count() <= 4 {
        first
    } else {
        name
    };
    name.chars().take(4).collect()
}

/// `s` cut or padded with spaces to exactly `width` characters.
fn fit(s: &str, width: usize) -> String {
    let mut out: String = s.chars().take(width).collect();
    let n = out.chars().count();
    out.extend(core::iter::repeat_n(' ', width - n));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArrivalFrequency, TimeKind};
    use chrono::NaiveDate;

    const NOW: i64 = 1_796_076_000;

    fn arrival(route: &str, min: i64) -> Arrival<'_> {
        let t = NOW + min * 60;
        Arrival {
            stop_id: "1000",
            trip_id: "t",
            route_id: "r",
            route_name: route,
            route_color: None,
            route_text_color: None,
            headsign: "Downtown Seattle",
            service_date: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
            stop_sequence: 1,
            scheduled_arrival: t,
            scheduled_departure: t,
            predicted_arrival: None,
            predicted_departure: None,
            vehicle_id: None,
            stops_away: None,
            status: ArrivalStatus::Scheduled,
            kind: TimeKind::Departure,
            frequency: None,
        }
    }

    fn pages(stops: &[(&str, &[Arrival<'_>])]) -> Pages {
        Pages {
            stops: stops
                .iter()
                .map(|(t, list)| Stop {
                    title: (*t).into(),
                    buses: list.iter().map(bus).collect(),
                })
                .collect(),
            minutes_after: 35,
        }
    }

    fn rows(p: &Pages, now: i64) -> Vec<String> {
        p.screens(now)
            .into_iter()
            .map(|[a, b]| format!("{a}|{b}"))
            .collect()
    }

    #[test]
    fn each_route_shows_its_next_times_under_the_stop() {
        let slu = [
            arrival("C Line", 8),
            arrival("40", 10),
            arrival("C Line", 13),
            arrival("C Line", 23),
            arrival("C Line", 33),
        ];
        let westwood = [
            arrival("C Line", 2),
            arrival("C Line", 5),
            arrival("C Line", 18),
            arrival("C Line", 29),
        ];
        let p = pages(&[
            ("South Lake Union (NB)", &slu),
            ("Westwood Village", &westwood),
        ]);
        assert_eq!(
            rows(&p, NOW),
            [
                "South Lake Union|C  8m 13m 23m   ",
                "South Lake Union|40 10m          ",
                "Westwood Village|C  2m 5m 18m 29m",
            ]
        );
        assert!(
            p.screens(NOW)
                .iter()
                .flatten()
                .all(|r| r.chars().count() == COLS)
        );
        assert_eq!(
            ["C Line", "RapidRide", "1 Line", "545"].map(short_route),
            ["C", "Rapi", "1", "545"]
        );
    }

    #[test]
    fn counts_down_and_drops_departed_buses() {
        let a = [arrival("8", 1), arrival("8", 12)];
        let p = pages(&[("Stop", &a)]);
        assert_eq!(p.screens(NOW)[0][1], fit("8  1m 12m", COLS));
        // Two minutes on, the first bus has gone and the next is closer.
        assert_eq!(p.screens(NOW + 120)[0][1], fit("8  10m", COLS));
        assert_eq!(p.screens(NOW + 60)[0][1], fit("8  now 11m", COLS));
    }

    #[test]
    fn marks_estimates_cancellations_and_skips() {
        let mut h = arrival("70", 5);
        h.frequency = Some(ArrivalFrequency {
            headway_secs: 600,
            exact_times: false,
            start_secs: 0,
        });
        let mut c = arrival("70", 9);
        c.status = ArrivalStatus::Canceled;
        let mut s = arrival("70", 9);
        s.status = ArrivalStatus::Skipped;
        let p = pages(&[("Stop", &[h, c, s])]);
        assert_eq!(p.screens(NOW)[0][1], fit("70 ~5m canc skip", COLS));
    }

    #[test]
    fn a_frequent_route_does_not_crowd_out_the_others() {
        let mut list: Vec<Arrival<'_>> = (0..14).map(|m| arrival("C Line", m * 2 + 1)).collect();
        list.push(arrival("40", 30));
        let p = Pages {
            stops: alloc::vec![Stop {
                title: "Stop".into(),
                buses: kept(&list, NOW),
            }],
            minutes_after: 35,
        };
        let s = p.screens(NOW);
        assert_eq!(s.len(), 2);
        assert_eq!(s[1][1], fit("40 30m", COLS));
    }

    #[test]
    fn notes_empty_stops() {
        let p = pages(&[("One", &[arrival("1", 3)]), ("Two", &[])]);
        let s = p.screens(NOW);
        assert_eq!(s[1], [fit("Two", COLS), fit("No buses in 35m", COLS)]);
        assert_eq!(pages(&[]).screens(NOW).len(), 1);
    }
}
