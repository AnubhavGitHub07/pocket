//! Compact indexes for a few stops, built from the database.
//!
//! The core builds an [`Index`] by streaming GTFS files through a
//! [`GtfsSource`]. Here the source is the database: each "file" is a small
//! CSV holding only the rows a build for the requested stops reads (the
//! stops, every trip serving them with all of its stop times, and those
//! trips' routes, services, and frequencies). The core then builds the same
//! index it would from the whole zip, in milliseconds.

use oba_pocket_core::{Error as CoreError, GtfsSource, Index, StopFilter, build_index};
use rusqlite::types::ToSql;
use rusqlite::{Row, params_from_iter};

use crate::{Error, FeedDb};

impl FeedDb {
    /// A compact index for one stop, every route.
    pub fn index_for_stop(&self, stop_id: &str) -> Result<Index, Error> {
        self.index_for_stops(&[StopFilter {
            stop_id: stop_id.into(),
            routes: Vec::new(),
            title: None,
        }])
    }

    /// A compact index for `filters`, as
    /// [`build_index`](oba_pocket_core::build_index) would build from the
    /// whole feed. A stop that isn't in the feed is an
    /// [`UnknownStop`](oba_pocket_core::Error::UnknownStop) error.
    pub fn index_for_stops(&self, filters: &[StopFilter]) -> Result<Index, Error> {
        let mut feed = MiniFeed::default();
        let ids: Vec<&str> = filters.iter().map(|f| f.stop_id.as_str()).collect();
        let ph = (1..=ids.len().max(1))
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(",");
        // Every trip with a visit at one of the stops, and all of those
        // trips' stop times, found through each trip's row range.
        let wanted = format!(
            "WITH wanted (trip) AS (SELECT DISTINCT st.trip FROM stop_times st \
             JOIN stops s ON s.id = st.stop WHERE s.stop_id IN ({ph})), \
             visits AS (SELECT st.rowid AS row, st.* FROM wanted w \
             JOIN trips t ON t.id = w.trip \
             JOIN stop_times st ON st.rowid BETWEEN t.first_row AND t.last_row \
             AND st.trip = t.id) "
        );
        let params: Vec<&dyn ToSql> = if ids.is_empty() {
            vec![&""]
        } else {
            ids.iter().map(|id| id as &dyn ToSql).collect()
        };
        let mut file = |name: &'static str, header: &str, sql: &str, row: RowFn| {
            let mut csv = Csv::new(header);
            let mut stmt = self.conn.prepare(&format!("{wanted}{sql}"))?;
            let mut rows = stmt.query(params_from_iter(&params))?;
            while let Some(r) = rows.next()? {
                row(r, &mut csv)?;
            }
            feed.0.push((name, csv.0));
            Ok::<(), Error>(())
        };

        file(
            "stops.txt",
            "stop_id,stop_name,stop_lat,stop_lon",
            // The stops, and every stop of the trips: the core needs their
            // coordinates to interpolate untimed visits.
            &format!(
                "SELECT stop_id, name, lat, lon FROM stops WHERE name IS NOT NULL \
                 AND (stop_id IN ({ph}) OR id IN (SELECT stop FROM visits))"
            ),
            |r, csv| {
                csv.row([text(r, 0)?, text(r, 1)?, num(r, 2)?, num(r, 3)?]);
                Ok(())
            },
        )?;
        file(
            "trips.txt",
            "route_id,service_id,trip_id,trip_headsign,direction_id",
            "SELECT route_id, service_id, trip_id, headsign, direction_id FROM trips \
             WHERE id IN (SELECT trip FROM wanted)",
            |r, csv| {
                csv.row([
                    text(r, 0)?,
                    text(r, 1)?,
                    text(r, 2)?,
                    text(r, 3)?,
                    num(r, 4)?,
                ]);
                Ok(())
            },
        )?;
        file(
            "stop_times.txt",
            "trip_id,arrival_time,departure_time,stop_id,stop_sequence,stop_headsign,\
             pickup_type,drop_off_type,shape_dist_traveled",
            "SELECT t.trip_id, v.arrival, v.departure, s.stop_id, v.seq, v.headsign, \
             v.no_pickup, v.no_drop_off, v.dist FROM visits v \
             JOIN trips t ON t.id = v.trip JOIN stops s ON s.id = v.stop \
             ORDER BY v.trip, v.row",
            |r, csv| {
                csv.row([
                    text(r, 0)?,
                    time(r, 1)?,
                    time(r, 2)?,
                    text(r, 3)?,
                    num(r, 4)?,
                    text(r, 5)?,
                    flag(r, 6)?,
                    flag(r, 7)?,
                    num(r, 8)?,
                ]);
                Ok(())
            },
        )?;
        let services = "(SELECT service_id FROM trips WHERE id IN (SELECT trip FROM wanted))";
        file(
            "routes.txt",
            "route_id,route_short_name,route_long_name,route_type,route_color,route_text_color",
            "SELECT route_id, short_name, long_name, route_type, color, text_color FROM routes \
             WHERE route_id IN (SELECT route_id FROM trips WHERE id IN (SELECT trip FROM wanted))",
            |r, csv| {
                csv.row([
                    text(r, 0)?,
                    text(r, 1)?,
                    text(r, 2)?,
                    num(r, 3)?,
                    text(r, 4)?,
                    text(r, 5)?,
                ]);
                Ok(())
            },
        )?;
        file(
            "calendar.txt",
            "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,\
             start_date,end_date",
            &format!(
                "SELECT service_id, days, start_date, end_date FROM calendar \
                 WHERE service_id IN {services}"
            ),
            |r, csv| {
                let days: u8 = r.get(1)?;
                let day = |i: u8| if days & (1 << i) != 0 { "1" } else { "0" }.to_owned();
                csv.row([
                    text(r, 0)?,
                    day(0),
                    day(1),
                    day(2),
                    day(3),
                    day(4),
                    day(5),
                    day(6),
                    num(r, 2)?,
                    num(r, 3)?,
                ]);
                Ok(())
            },
        )?;
        file(
            "calendar_dates.txt",
            "service_id,date,exception_type",
            &format!(
                "SELECT service_id, date, exception_type FROM calendar_dates \
                 WHERE service_id IN {services} ORDER BY rowid"
            ),
            |r, csv| {
                csv.row([text(r, 0)?, num(r, 1)?, num(r, 2)?]);
                Ok(())
            },
        )?;
        file(
            "frequencies.txt",
            "trip_id,start_time,end_time,headway_secs,exact_times",
            "SELECT t.trip_id, f.start, f.end, f.headway, f.exact FROM frequencies f \
             JOIN trips t ON t.id = f.trip WHERE f.trip IN (SELECT trip FROM wanted) \
             ORDER BY f.rowid",
            |r, csv| {
                csv.row([
                    text(r, 0)?,
                    time(r, 1)?,
                    time(r, 2)?,
                    num(r, 3)?,
                    num(r, 4)?,
                ]);
                Ok(())
            },
        )?;
        let mut agency = Csv::new("agency_timezone");
        agency.row([self.meta.timezone.clone()]);
        feed.0.push(("agency.txt", agency.0));

        Ok(build_index(&mut feed, filters)?)
    }
}

/// Writes one database row as one CSV row.
type RowFn = fn(&Row<'_>, &mut Csv) -> rusqlite::Result<()>;

/// A text column, `""` for NULL.
fn text(r: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(r.get::<_, Option<String>>(i)?.unwrap_or_default())
}

/// A numeric column as the feed would write it, `""` for NULL.
fn num(r: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    use rusqlite::types::ValueRef;
    Ok(match r.get_ref(i)? {
        ValueRef::Integer(n) => n.to_string(),
        // Shortest text that parses back to the same value.
        ValueRef::Real(x) => x.to_string(),
        _ => String::new(),
    })
}

/// Seconds since the start of the service day as `HH:MM:SS`, `""` for NULL.
fn time(r: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(r.get::<_, Option<u32>>(i)?.map_or_else(String::new, |t| {
        format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    }))
}

/// A `pickup_type` or `drop_off_type`: `1` (none) or blank (regular), all
/// the core distinguishes.
fn flag(r: &Row<'_>, i: usize) -> rusqlite::Result<String> {
    Ok(if r.get::<_, bool>(i)? { "1" } else { "" }.to_owned())
}

/// A CSV file being written.
struct Csv(String);

impl Csv {
    fn new(header: &str) -> Self {
        Csv(format!("{header}\n"))
    }

    fn row<const N: usize>(&mut self, fields: [String; N]) {
        for (i, f) in fields.iter().enumerate() {
            if i > 0 {
                self.0.push(',');
            }
            if f.contains([',', '"', '\n', '\r']) {
                self.0.push('"');
                self.0.push_str(&f.replace('"', "\"\""));
                self.0.push('"');
            } else {
                self.0.push_str(f);
            }
        }
        self.0.push('\n');
    }
}

/// GTFS files written from the database, by name.
#[derive(Debug, Default)]
struct MiniFeed(Vec<(&'static str, String)>);

impl GtfsSource for MiniFeed {
    type Reader<'a> = &'a [u8];

    fn open(&mut self, file: &'static str) -> Result<Option<&[u8]>, CoreError> {
        Ok(self
            .0
            .iter()
            .find(|(name, _)| *name == file)
            .map(|(_, body)| body.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;
    use oba_pocket_core::realtime::{
        StopRelationship, StopTimeEvent, StopTimeUpdate, TripRelationship, TripUpdate,
        VehiclePosition,
    };
    use oba_pocket_core::{Query, Realtime, arrivals, build_index};

    use super::*;
    use crate::testutil::{
        FILES, MONDAY_2PM, MemGtfs, db_of, fixture_db, with_stop_times_reordered,
    };

    fn filter(stop_id: &str, routes: &[&str]) -> StopFilter {
        StopFilter {
            stop_id: stop_id.into(),
            routes: routes.iter().map(|r| r.to_string()).collect(),
            title: None,
        }
    }

    const HOUR: i64 = 3600;
    const DAY: i64 = 86_400;

    /// Times that exercise every kind of trip in the fixture: frequencies in
    /// the morning, untimed stops in the afternoon, after midnight,
    /// Saturday, Thanksgiving (Saturday service), and Christmas (a service
    /// only in calendar_dates).
    fn times() -> Vec<i64> {
        let monday = MONDAY_2PM - 14 * HOUR;
        let mut out = vec![
            monday + 6 * HOUR + 10 * 60,
            monday + 8 * HOUR + 59 * 60,
            MONDAY_2PM,
            MONDAY_2PM + 15 * 60,
            MONDAY_2PM + HOUR + 10 * 60,
            monday + 25 * HOUR,
            MONDAY_2PM - 2 * DAY - 4 * HOUR,
            MONDAY_2PM - 4 * DAY - 4 * HOUR + 5 * 60,
            MONDAY_2PM + 25 * DAY - 2 * HOUR,
        ];
        out.sort_unstable();
        out
    }

    fn date(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(y, m, d)
    }

    /// Delays, an absolute time elsewhere on a trip, a cancellation, a
    /// skipped stop, and a vehicle position.
    fn realtime() -> Realtime {
        let monday = date(2026, 11, 30);
        Realtime {
            trip_updates: vec![
                TripUpdate {
                    trip_id: "7-1".into(),
                    start_date: monday,
                    timestamp: Some(MONDAY_2PM),
                    stop_time_updates: vec![StopTimeUpdate {
                        stop_sequence: Some(3),
                        arrival: Some(StopTimeEvent {
                            delay: None,
                            time: Some(MONDAY_2PM + 23 * 60),
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TripUpdate {
                    trip_id: "E-1".into(),
                    start_date: monday,
                    relationship: TripRelationship::Canceled,
                    timestamp: Some(MONDAY_2PM),
                    ..Default::default()
                },
                TripUpdate {
                    trip_id: "7-2".into(),
                    start_date: monday,
                    timestamp: Some(MONDAY_2PM + HOUR),
                    delay: Some(240),
                    stop_time_updates: vec![StopTimeUpdate {
                        stop_id: Some("1001".into()),
                        relationship: StopRelationship::Skipped,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TripUpdate {
                    trip_id: "F-2".into(),
                    start_date: monday,
                    start_time: Some(6 * 3600 + 15 * 60),
                    timestamp: Some(MONDAY_2PM - 8 * HOUR),
                    delay: Some(120),
                    ..Default::default()
                },
            ],
            vehicles: vec![VehiclePosition {
                trip_id: "7-1".into(),
                start_date: monday,
                vehicle_id: Some("bus 42".into()),
                current_stop_sequence: Some(2),
                timestamp: Some(MONDAY_2PM),
                ..Default::default()
            }],
        }
    }

    /// Arrivals from `index_for_stops` match arrivals from the index built
    /// straight from the zip, for every stop, time, and window.
    fn assert_parity(filters: &[StopFilter]) {
        assert_parity_in(&FILES, filters);
    }

    fn assert_parity_in(files: &[(&'static str, &'static str)], filters: &[StopFilter]) {
        let (_dir, db) = db_of(files);
        let from_zip = build_index(&mut MemGtfs::of(files), filters).unwrap();
        let from_db = db.index_for_stops(filters).unwrap();
        assert_eq!(from_db.stops, from_zip.stops);
        let mut compared = 0;
        for rt in [Realtime::default(), realtime()] {
            for now in times() {
                for (before, after) in [(5, 35), (60, 600)] {
                    for f in filters {
                        let q = Query {
                            stop_id: &f.stop_id,
                            now,
                            minutes_before: before,
                            minutes_after: after,
                        };
                        let want = arrivals(&from_zip, &rt, &q);
                        let got = arrivals(&from_db, &rt, &q);
                        assert_eq!(got, want, "stop {} at {now}", f.stop_id);
                        compared += want.len();
                    }
                }
            }
        }
        assert!(compared > 0, "the times should find some arrivals");
    }

    #[test]
    fn arrivals_match_the_zip_for_each_stop() {
        for stop in ["1000", "1001", "1002", "1500", "2000", "3000", "3001"] {
            assert_parity(&[filter(stop, &[])]);
        }
    }

    #[test]
    fn arrivals_match_the_zip_for_several_stops_with_route_filters() {
        let mut titled = filter("1001", &[]);
        titled.title = Some("Pine (NB)".into());
        assert_parity(&[
            filter("1000", &["100", "400"]),
            titled,
            filter("3000", &["400"]),
        ]);
    }

    #[test]
    fn arrivals_match_when_trips_rows_are_not_together() {
        let all: Vec<StopFilter> = ["1000", "1001", "1002", "3000"]
            .into_iter()
            .map(|s| filter(s, &[]))
            .collect();
        // One trip split in two: its row range spans other trips' rows.
        let split = with_stop_times_reordered(|rows| {
            let first = rows.remove(0);
            rows.push(first);
        });
        assert_parity_in(&split, &all);
        // Every trip scattered.
        let scattered = with_stop_times_reordered(|rows| {
            rows.sort_by_key(|r| r.split(',').nth(3).unwrap_or(""));
        });
        assert_parity_in(&scattered, &all);
    }

    #[test]
    fn the_index_holds_only_what_the_stop_needs() {
        let (_dir, db) = fixture_db();
        let ix = db.index_for_stop("1002").unwrap();
        assert_eq!(ix.stops.len(), 1);
        assert_eq!(ix.trips.len(), 1);
        assert_eq!(ix.routes[0].long_name, "Galaxy Express");
        let q = Query::new("1002", MONDAY_2PM - 2 * DAY - 4 * HOUR);
        let rt = Realtime::default();
        let found = arrivals(&ix, &rt, &q);
        assert_eq!(found[0].headsign, "Galaxy via 3rd");
    }

    #[test]
    fn unknown_stops_are_reported() {
        let (_dir, db) = fixture_db();
        for id in ["nope", "9999"] {
            assert!(matches!(
                db.index_for_stop(id),
                Err(Error::Gtfs(oba_pocket_core::Error::UnknownStop(s))) if s == id
            ));
        }
    }
}
