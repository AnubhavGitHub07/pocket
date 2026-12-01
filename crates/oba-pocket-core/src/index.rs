//! Builds the filtered, in-memory schedule index from a GTFS bundle.
//!
//! Every file is streamed; only rows related to the configured
//! (stop, routes) pairs are kept. `stop_times.txt` is read twice: once to
//! find the trips serving our stops, and once to learn each of those trips'
//! first and last stop_sequence.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use chrono::NaiveDate;
use chrono_tz::Tz;

use crate::csv::{CsvReader, Record};
use crate::time::{parse_gtfs_date, parse_gtfs_time};
use crate::{ByteSource, Error};

/// Supplies GTFS files by name (`"stops.txt"`). Each call opens the file from
/// the beginning, so a file can be read more than once.
pub trait GtfsSource {
    /// Reader for one file.
    type Reader<'a>: ByteSource
    where
        Self: 'a;
    /// Opens `file`, or returns `None` if the bundle doesn't contain it.
    fn open(&mut self, file: &'static str) -> Result<Option<Self::Reader<'_>>, Error>;
}

/// A stop the rider cares about, optionally restricted to some routes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopFilter {
    /// GTFS `stop_id`.
    pub stop_id: String,
    /// GTFS `route_id`s to keep. Empty means every route at the stop.
    pub routes: Vec<String>,
}

/// A configured stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub id: String,
    pub name: String,
}

/// A route serving one of our stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub id: String,
    pub short_name: String,
    pub long_name: String,
    pub route_type: u16,
    pub color: Option<String>,
    pub text_color: Option<String>,
}

impl Route {
    /// `route_short_name`, falling back to `route_long_name`.
    pub fn display_name(&self) -> &str {
        if self.short_name.is_empty() {
            &self.long_name
        } else {
            &self.short_name
        }
    }
}

/// A service calendar with its exceptions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Service {
    pub id: String,
    /// Bit 0 = Monday … bit 6 = Sunday.
    pub weekdays: u8,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub added: Vec<NaiveDate>,
    pub removed: Vec<NaiveDate>,
}

/// A trip serving one of our stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trip {
    pub id: String,
    /// Index into [`Index::routes`].
    pub route: u32,
    /// Index into [`Index::services`].
    pub service: u32,
    pub headsign: String,
    pub direction_id: Option<u8>,
    pub block_id: Option<String>,
}

/// One scheduled visit of a trip to one of our stops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopTime {
    /// Index into [`Index::stops`].
    pub stop: u32,
    /// Index into [`Index::trips`].
    pub trip: u32,
    /// `stop_headsign`, when it overrides the trip's headsign.
    pub stop_headsign: Option<String>,
    /// Seconds since the start of the service day (may exceed 86 400).
    pub arrival_secs: u32,
    pub departure_secs: u32,
    pub stop_sequence: u32,
    pub flags: u8,
}

impl StopTime {
    pub const FIRST_STOP: u8 = 1 << 0;
    pub const LAST_STOP: u8 = 1 << 1;
    pub const NO_PICKUP: u8 = 1 << 2;
    pub const NO_DROP_OFF: u8 = 1 << 3;

    /// True if `flag` is set.
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// The filtered schedule for the configured stops.
#[derive(Debug, Clone)]
pub struct Index {
    pub timezone: Tz,
    pub stops: Vec<Stop>,
    pub routes: Vec<Route>,
    pub services: Vec<Service>,
    pub trips: Vec<Trip>,
    /// Sorted by stop, then departure time.
    pub stop_times: Vec<StopTime>,
}

impl Index {
    /// Index into [`stops`](Self::stops) of the stop with `stop_id`.
    pub fn stop_index(&self, stop_id: &str) -> Option<u32> {
        self.stops
            .iter()
            .position(|s| s.id == stop_id)
            .map(|i| i as u32)
    }

    /// Stop times for one stop, sorted by departure time.
    pub fn stop_times_for(&self, stop: u32) -> &[StopTime] {
        let start = self.stop_times.partition_point(|st| st.stop < stop);
        let end = self.stop_times.partition_point(|st| st.stop <= stop);
        &self.stop_times[start..end]
    }

    /// The trip with GTFS `trip_id`, if it serves one of our stops.
    pub fn trip_index(&self, trip_id: &str) -> Option<u32> {
        self.trips
            .binary_search_by(|t| t.id.as_str().cmp(trip_id))
            .ok()
            .map(|i| i as u32)
    }

    /// Largest scheduled time of day in the index, in seconds.
    pub fn max_secs(&self) -> u32 {
        self.stop_times
            .iter()
            .map(|st| st.arrival_secs.max(st.departure_secs))
            .max()
            .unwrap_or(0)
    }
}

/// A trimmed field, or `""` when the column is absent.
fn field(rec: &Record, col: Option<usize>) -> &str {
    col.map_or("", |c| rec.get(c).trim())
}

fn invalid(file: &'static str, line: u64, column: &'static str) -> Error {
    Error::InvalidField { file, line, column }
}

/// Opens `file` as CSV. Errors if `required` and absent.
fn open_csv<'a, G: GtfsSource>(
    src: &'a mut G,
    file: &'static str,
    required: bool,
) -> Result<Option<CsvReader<G::Reader<'a>>>, Error> {
    match src.open(file)? {
        Some(r) => Ok(Some(CsvReader::new(r, file)?)),
        None if required => Err(Error::MissingFile(file)),
        None => Ok(None),
    }
}

/// A stop_times row at one of our stops, before trips are resolved.
struct RawStopTime {
    stop: u32,
    trip_id: String,
    stop_headsign: Option<String>,
    arrival_secs: u32,
    departure_secs: u32,
    stop_sequence: u32,
    flags: u8,
}

struct RawTrip {
    route_id: String,
    service_id: String,
    headsign: String,
    direction_id: Option<u8>,
    block_id: Option<String>,
}

/// Builds an [`Index`] for `filters` by streaming `src`.
pub fn build_index<G: GtfsSource>(src: &mut G, filters: &[StopFilter]) -> Result<Index, Error> {
    let timezone = read_timezone(src)?;
    let stops = read_stops(src, filters)?;
    let raw = read_stop_times_at_stops(src, &stops)?;

    let wanted: BTreeSet<&str> = raw.iter().map(|r| r.trip_id.as_str()).collect();
    let raw_trips = read_trips(src, &wanted)?;

    // Apply route filters; drop rows whose trip isn't in trips.txt.
    let raw: Vec<RawStopTime> = raw
        .into_iter()
        .filter(|r| {
            raw_trips.get(&r.trip_id).is_some_and(|t| {
                let routes = &filters[r.stop as usize].routes;
                routes.is_empty() || routes.contains(&t.route_id)
            })
        })
        .collect();

    let kept: BTreeSet<&str> = raw.iter().map(|r| r.trip_id.as_str()).collect();
    let extents = read_trip_extents(src, &kept)?;

    let route_ids: BTreeSet<&str> = kept
        .iter()
        .map(|t| raw_trips[*t].route_id.as_str())
        .collect();
    let service_ids: BTreeSet<&str> = kept
        .iter()
        .map(|t| raw_trips[*t].service_id.as_str())
        .collect();
    let routes = read_routes(src, &route_ids)?;
    let services = read_services(src, &service_ids)?;

    let pos = |list: &[&str], id: &str| list.binary_search(&id).map(|i| i as u32);
    let route_list: Vec<&str> = routes.iter().map(|r| r.id.as_str()).collect();
    let service_list: Vec<&str> = services.iter().map(|s| s.id.as_str()).collect();
    let trip_list: Vec<&str> = kept.iter().copied().collect();

    let trips = trip_list
        .iter()
        .map(|id| {
            let t = &raw_trips[*id];
            Ok(Trip {
                id: String::from(*id),
                route: pos(&route_list, &t.route_id)
                    .map_err(|_| invalid("trips.txt", 0, "route_id"))?,
                service: pos(&service_list, &t.service_id)
                    .map_err(|_| invalid("trips.txt", 0, "service_id"))?,
                headsign: t.headsign.clone(),
                direction_id: t.direction_id,
                block_id: t.block_id.clone(),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;

    let mut stop_times: Vec<StopTime> = raw
        .iter()
        .map(|r| {
            let mut flags = r.flags;
            if let Some(&(min, max)) = extents.get(r.trip_id.as_str()) {
                if r.stop_sequence == min {
                    flags |= StopTime::FIRST_STOP;
                }
                if r.stop_sequence == max {
                    flags |= StopTime::LAST_STOP;
                }
            }
            StopTime {
                stop: r.stop,
                trip: pos(&trip_list, &r.trip_id).unwrap_or(0),
                stop_headsign: r.stop_headsign.clone(),
                arrival_secs: r.arrival_secs,
                departure_secs: r.departure_secs,
                stop_sequence: r.stop_sequence,
                flags,
            }
        })
        .collect();
    stop_times.sort_by_key(|st| (st.stop, st.departure_secs, st.trip));

    Ok(Index {
        timezone,
        stops,
        routes,
        services,
        trips,
        stop_times,
    })
}

fn read_timezone<G: GtfsSource>(src: &mut G) -> Result<Tz, Error> {
    let mut csv = open_csv(src, "agency.txt", true)?.expect("required");
    let col = csv.require("agency_timezone")?;
    let mut rec = Record::default();
    if !csv.next_record(&mut rec)? {
        return Err(invalid("agency.txt", 2, "agency_timezone"));
    }
    let name = rec.get(col).trim();
    name.parse()
        .map_err(|_| Error::UnknownTimezone(String::from(name)))
}

fn read_stops<G: GtfsSource>(src: &mut G, filters: &[StopFilter]) -> Result<Vec<Stop>, Error> {
    let mut csv = open_csv(src, "stops.txt", true)?.expect("required");
    let id_col = csv.require("stop_id")?;
    let name_col = csv.column("stop_name");
    let mut names: Vec<Option<String>> = alloc::vec![None; filters.len()];
    let mut rec = Record::default();
    while csv.next_record(&mut rec)? {
        let id = rec.get(id_col).trim();
        for (i, f) in filters.iter().enumerate() {
            if f.stop_id == id {
                names[i] = Some(String::from(field(&rec, name_col)));
            }
        }
    }
    filters
        .iter()
        .zip(names)
        .map(|(f, name)| match name {
            Some(name) => Ok(Stop {
                id: f.stop_id.clone(),
                name,
            }),
            None => Err(Error::UnknownStop(f.stop_id.clone())),
        })
        .collect()
}

fn read_stop_times_at_stops<G: GtfsSource>(
    src: &mut G,
    stops: &[Stop],
) -> Result<Vec<RawStopTime>, Error> {
    const F: &str = "stop_times.txt";
    let mut csv = open_csv(src, F, true)?.expect("required");
    let trip_col = csv.require("trip_id")?;
    let arr_col = csv.require("arrival_time")?;
    let dep_col = csv.require("departure_time")?;
    let stop_col = csv.require("stop_id")?;
    let seq_col = csv.require("stop_sequence")?;
    let headsign_col = csv.column("stop_headsign");
    let pickup_col = csv.column("pickup_type");
    let drop_col = csv.column("drop_off_type");

    let mut out = Vec::new();
    let mut rec = Record::default();
    while csv.next_record(&mut rec)? {
        let stop_id = rec.get(stop_col).trim();
        let Some(stop) = stops.iter().position(|s| s.id == stop_id) else {
            continue;
        };
        let line = csv.line();
        let parse_time = |col: usize, name: &'static str| {
            let s = rec.get(col).trim();
            if s.is_empty() {
                Ok(None)
            } else {
                parse_gtfs_time(s).map(Some).ok_or(invalid(F, line, name))
            }
        };
        let arr = parse_time(arr_col, "arrival_time")?;
        let dep = parse_time(dep_col, "departure_time")?;
        // Untimed stops need interpolation, which the MVP doesn't do yet.
        let (arrival_secs, departure_secs) = match (arr, dep) {
            (Some(a), Some(d)) => (a, d),
            (Some(a), None) => (a, a),
            (None, Some(d)) => (d, d),
            (None, None) => continue,
        };
        let stop_sequence = rec
            .get(seq_col)
            .trim()
            .parse()
            .map_err(|_| invalid(F, line, "stop_sequence"))?;
        let mut flags = 0;
        if field(&rec, pickup_col) == "1" {
            flags |= StopTime::NO_PICKUP;
        }
        if field(&rec, drop_col) == "1" {
            flags |= StopTime::NO_DROP_OFF;
        }
        let headsign = field(&rec, headsign_col);
        out.push(RawStopTime {
            stop: stop as u32,
            trip_id: String::from(rec.get(trip_col).trim()),
            stop_headsign: (!headsign.is_empty()).then(|| String::from(headsign)),
            arrival_secs,
            departure_secs,
            stop_sequence,
            flags,
        });
    }
    Ok(out)
}

fn read_trips<G: GtfsSource>(
    src: &mut G,
    wanted: &BTreeSet<&str>,
) -> Result<BTreeMap<String, RawTrip>, Error> {
    let mut csv = open_csv(src, "trips.txt", true)?.expect("required");
    let trip_col = csv.require("trip_id")?;
    let route_col = csv.require("route_id")?;
    let service_col = csv.require("service_id")?;
    let headsign_col = csv.column("trip_headsign");
    let dir_col = csv.column("direction_id");
    let block_col = csv.column("block_id");
    let mut out = BTreeMap::new();
    let mut rec = Record::default();
    while csv.next_record(&mut rec)? {
        let id = rec.get(trip_col).trim();
        if !wanted.contains(id) {
            continue;
        }
        let block = field(&rec, block_col);
        out.insert(
            String::from(id),
            RawTrip {
                route_id: String::from(rec.get(route_col).trim()),
                service_id: String::from(rec.get(service_col).trim()),
                headsign: String::from(field(&rec, headsign_col)),
                direction_id: field(&rec, dir_col).parse().ok(),
                block_id: (!block.is_empty()).then(|| String::from(block)),
            },
        );
    }
    Ok(out)
}

/// Min and max stop_sequence of each wanted trip, across all of its stops.
fn read_trip_extents<'w, G: GtfsSource>(
    src: &mut G,
    wanted: &BTreeSet<&'w str>,
) -> Result<BTreeMap<&'w str, (u32, u32)>, Error> {
    const F: &str = "stop_times.txt";
    let mut csv = open_csv(src, F, true)?.expect("required");
    let trip_col = csv.require("trip_id")?;
    let seq_col = csv.require("stop_sequence")?;
    let mut out: BTreeMap<&'w str, (u32, u32)> = BTreeMap::new();
    let mut rec = Record::default();
    while csv.next_record(&mut rec)? {
        let Some(&trip) = wanted.get(rec.get(trip_col).trim()) else {
            continue;
        };
        let seq: u32 = rec
            .get(seq_col)
            .trim()
            .parse()
            .map_err(|_| invalid(F, csv.line(), "stop_sequence"))?;
        let e = out.entry(trip).or_insert((seq, seq));
        e.0 = e.0.min(seq);
        e.1 = e.1.max(seq);
    }
    Ok(out)
}

fn read_routes<G: GtfsSource>(src: &mut G, wanted: &BTreeSet<&str>) -> Result<Vec<Route>, Error> {
    let mut csv = open_csv(src, "routes.txt", true)?.expect("required");
    let id_col = csv.require("route_id")?;
    let short_col = csv.column("route_short_name");
    let long_col = csv.column("route_long_name");
    let type_col = csv.column("route_type");
    let color_col = csv.column("route_color");
    let text_col = csv.column("route_text_color");
    let opt = |s: &str| (!s.is_empty()).then(|| String::from(s));
    let mut out = BTreeMap::new();
    let mut rec = Record::default();
    while csv.next_record(&mut rec)? {
        let id = rec.get(id_col).trim();
        if !wanted.contains(id) {
            continue;
        }
        out.insert(
            String::from(id),
            Route {
                id: String::from(id),
                short_name: String::from(field(&rec, short_col)),
                long_name: String::from(field(&rec, long_col)),
                route_type: field(&rec, type_col).parse().unwrap_or(3),
                color: opt(field(&rec, color_col)),
                text_color: opt(field(&rec, text_col)),
            },
        );
    }
    Ok(out.into_values().collect())
}

fn read_services<G: GtfsSource>(
    src: &mut G,
    wanted: &BTreeSet<&str>,
) -> Result<Vec<Service>, Error> {
    let mut out: BTreeMap<String, Service> = BTreeMap::new();
    let mut found_any = false;
    let mut rec = Record::default();

    if let Some(mut csv) = open_csv(src, "calendar.txt", false)? {
        found_any = true;
        const F: &str = "calendar.txt";
        const DAYS: [&str; 7] = [
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
        ];
        let id_col = csv.require("service_id")?;
        let day_cols = DAYS
            .iter()
            .map(|d| csv.require(d))
            .collect::<Result<Vec<_>, _>>()?;
        let start_col = csv.require("start_date")?;
        let end_col = csv.require("end_date")?;
        while csv.next_record(&mut rec)? {
            let id = rec.get(id_col).trim();
            if !wanted.contains(id) {
                continue;
            }
            let line = csv.line();
            let weekdays = day_cols
                .iter()
                .enumerate()
                .filter(|(_, c)| rec.get(**c).trim() == "1")
                .fold(0u8, |m, (i, _)| m | (1 << i));
            let start =
                parse_gtfs_date(rec.get(start_col)).ok_or(invalid(F, line, "start_date"))?;
            let end = parse_gtfs_date(rec.get(end_col)).ok_or(invalid(F, line, "end_date"))?;
            let s = out.entry(String::from(id)).or_default();
            s.id = String::from(id);
            s.weekdays = weekdays;
            s.start_date = Some(start);
            s.end_date = Some(end);
        }
    }

    if let Some(mut csv) = open_csv(src, "calendar_dates.txt", false)? {
        found_any = true;
        const F: &str = "calendar_dates.txt";
        let id_col = csv.require("service_id")?;
        let date_col = csv.require("date")?;
        let type_col = csv.require("exception_type")?;
        while csv.next_record(&mut rec)? {
            let id = rec.get(id_col).trim();
            if !wanted.contains(id) {
                continue;
            }
            let line = csv.line();
            let date = parse_gtfs_date(rec.get(date_col)).ok_or(invalid(F, line, "date"))?;
            let s = out.entry(String::from(id)).or_default();
            s.id = String::from(id);
            match rec.get(type_col).trim() {
                "1" => s.added.push(date),
                "2" => s.removed.push(date),
                _ => return Err(invalid(F, line, "exception_type")),
            }
        }
    }

    if !found_any {
        return Err(Error::MissingFile("calendar.txt"));
    }
    Ok(out.into_values().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{feed, stop};
    use alloc::vec;

    fn build(filters: &[StopFilter]) -> Index {
        build_index(&mut feed(), filters).unwrap()
    }

    fn trip_ids_at(ix: &Index, stop_id: &str) -> Vec<String> {
        let s = ix.stop_index(stop_id).unwrap();
        ix.stop_times_for(s)
            .iter()
            .map(|st| ix.trips[st.trip as usize].id.clone())
            .collect()
    }

    #[test]
    fn reads_agency_timezone_and_stop_names() {
        let ix = build(&[stop("S1", &[])]);
        assert_eq!(ix.timezone, chrono_tz::America::Los_Angeles);
        assert_eq!(
            ix.stops,
            vec![Stop {
                id: "S1".into(),
                name: "1st Ave & Pike St".into()
            }]
        );
    }

    #[test]
    fn keeps_only_configured_stops_sorted_by_departure() {
        let ix = build(&[stop("S1", &[])]);
        assert_eq!(trip_ids_at(&ix, "S1"), vec!["T1", "T3", "T2", "T4", "T5"]);
        assert_eq!(ix.stop_index("S2"), None);
        assert!(ix.stop_times.iter().all(|st| st.stop == 0));
    }

    #[test]
    fn supports_several_stops() {
        let ix = build(&[stop("S2", &[]), stop("S1", &["R3"])]);
        assert_eq!(trip_ids_at(&ix, "S1"), vec!["T4"]);
        assert_eq!(trip_ids_at(&ix, "S2"), vec!["T1", "T3", "T2", "T4"]);
    }

    #[test]
    fn route_filter_drops_other_routes_and_their_trips() {
        let ix = build(&[stop("S1", &["R2"])]);
        assert_eq!(trip_ids_at(&ix, "S1"), vec!["T3"]);
        assert_eq!(ix.trips.len(), 1);
        assert_eq!(ix.routes.len(), 1);
        assert_eq!(ix.routes[0].display_name(), "Galaxy Express");
        assert_eq!(ix.services.len(), 1);
    }

    #[test]
    fn captures_trip_and_stop_details() {
        let ix = build(&[stop("S1", &[])]);
        let s = ix.stop_index("S1").unwrap();
        let t3 = &ix.stop_times_for(s)[1];
        let trip = &ix.trips[t3.trip as usize];
        assert_eq!(trip.id, "T3");
        assert_eq!(trip.headsign, "Galaxy");
        assert_eq!(trip.direction_id, Some(1));
        assert_eq!(trip.block_id.as_deref(), Some("B2"));
        assert_eq!(t3.stop_headsign.as_deref(), Some("Galaxy via 1st"));
        assert_eq!(t3.arrival_secs, 8 * 3600 + 14 * 60);
        assert_eq!(t3.departure_secs, 8 * 3600 + 15 * 60);
        assert_eq!(t3.stop_sequence, 6);
        let r1 = &ix.routes[ix.trips[ix.stop_times_for(s)[0].trip as usize].route as usize];
        assert_eq!(r1.short_name, "1");
        assert_eq!(r1.color.as_deref(), Some("FDB71A"));
    }

    #[test]
    fn flags_first_last_and_pickup_rules_from_whole_trip() {
        let ix = build(&[stop("S1", &[])]);
        let at = |trip: &str| {
            ix.stop_times
                .iter()
                .find(|st| ix.trips[st.trip as usize].id == trip)
                .unwrap()
                .clone()
        };
        let t1 = at("T1");
        assert!(!t1.has(StopTime::FIRST_STOP) && !t1.has(StopTime::LAST_STOP));
        let t2 = at("T2");
        assert!(t2.has(StopTime::FIRST_STOP) && !t2.has(StopTime::LAST_STOP));
        assert!(t2.has(StopTime::NO_DROP_OFF) && !t2.has(StopTime::NO_PICKUP));
        let t5 = at("T5");
        assert!(t5.has(StopTime::LAST_STOP) && t5.has(StopTime::NO_PICKUP));
        assert_eq!(t5.departure_secs, 25 * 3600 + 5 * 60);
        assert_eq!(ix.max_secs(), 25 * 3600 + 5 * 60);
    }

    #[test]
    fn reads_calendars_and_exceptions() {
        let ix = build(&[stop("S1", &[])]);
        let wk = ix.services.iter().find(|s| s.id == "WK").unwrap();
        assert_eq!(wk.weekdays, 0b0011111);
        assert_eq!(wk.start_date, NaiveDate::from_ymd_opt(2026, 1, 1));
        assert_eq!(
            wk.removed,
            vec![NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()]
        );
        let sat = ix.services.iter().find(|s| s.id == "SAT").unwrap();
        assert_eq!(sat.weekdays, 0b0100000);
        assert_eq!(
            sat.added,
            vec![NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()]
        );
    }

    #[test]
    fn calendar_dates_alone_is_enough() {
        let mut g = feed();
        g.0.remove("calendar.txt");
        let ix = build_index(&mut g, &[stop("S1", &["R3"])]).unwrap();
        assert_eq!(ix.services[0].weekdays, 0);
        assert_eq!(ix.services[0].added.len(), 1);
    }

    #[test]
    fn looks_up_trips() {
        let ix = build(&[stop("S1", &[])]);
        assert_eq!(ix.trips[ix.trip_index("T4").unwrap() as usize].id, "T4");
        assert_eq!(ix.trip_index("nope"), None);
    }

    #[test]
    fn unknown_stop_is_an_error() {
        let err = build_index(&mut feed(), &[stop("NOPE", &[])]).unwrap_err();
        assert_eq!(err, Error::UnknownStop("NOPE".into()));
    }

    #[test]
    fn missing_required_file_is_an_error() {
        let mut g = feed();
        g.0.remove("stop_times.txt");
        assert_eq!(
            build_index(&mut g, &[stop("S1", &[])]).unwrap_err(),
            Error::MissingFile("stop_times.txt")
        );
    }

    #[test]
    fn unknown_timezone_is_an_error() {
        let mut g = feed();
        g.0.insert("agency.txt", b"agency_timezone\nMars/Olympus_Mons\n");
        assert_eq!(
            build_index(&mut g, &[stop("S1", &[])]).unwrap_err(),
            Error::UnknownTimezone("Mars/Olympus_Mons".into())
        );
    }

    #[test]
    fn bad_times_are_reported_with_line_numbers() {
        let mut g = feed();
        g.0.insert(
            "stop_times.txt",
            b"trip_id,arrival_time,departure_time,stop_id,stop_sequence\nT1,8am,08:00:00,S1,1\n",
        );
        assert_eq!(
            build_index(&mut g, &[stop("S1", &[])]).unwrap_err(),
            Error::InvalidField {
                file: "stop_times.txt",
                line: 2,
                column: "arrival_time"
            }
        );
    }
}
