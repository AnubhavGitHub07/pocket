//! Finding stops: on the map, near a point, and by name or number.
//!
//! [`FeedDb::stops_for_location`] ports the core of OneBusAway's
//! `stops-for-location` (as maglev implements it): the search box, the stop
//! code lookup, the result cap, and dropping stops nothing serves that day.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use chrono::Datelike;
use oba_pocket_core::time::local_date;
use rusqlite::{Row, params, params_from_iter};

use crate::{Error, FeedDb, date_key};

/// OneBusAway's default search radius.
const DEFAULT_RADIUS_M: f64 = 600.0;
/// The wider default radius of a stop code lookup.
const CODE_QUERY_RADIUS_M: f64 = 10_000.0;
/// OneBusAway's `RADIUS_OF_EARTH_IN_KM`, in meters.
const EARTH_RADIUS_M: f64 = 6_371_010.0;

/// A rectangle of latitude and longitude, edges included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min_lat: f64,
    pub max_lat: f64,
    pub min_lon: f64,
    pub max_lon: f64,
}

impl Bounds {
    /// The box `radius` meters around a point, like OneBusAway's
    /// `CalculateBounds`.
    pub fn around(lat: f64, lon: f64, radius: f64) -> Bounds {
        // Clamped so the box stays finite at the poles.
        let cos_lat = lat.to_radians().cos().abs().max(1e-10);
        let lat_offset = (radius / EARTH_RADIUS_M).to_degrees();
        let lon_offset = (radius / (cos_lat * EARTH_RADIUS_M)).to_degrees();
        Bounds::centered(lat, lon, 2.0 * lat_offset, 2.0 * lon_offset)
    }

    /// The box `lat_span` by `lon_span` degrees centered on a point.
    pub fn centered(lat: f64, lon: f64, lat_span: f64, lon_span: f64) -> Bounds {
        Bounds {
            min_lat: lat - lat_span / 2.0,
            max_lat: lat + lat_span / 2.0,
            min_lon: lon - lon_span / 2.0,
            max_lon: lon + lon_span / 2.0,
        }
    }

    fn contains(&self, lat: f64, lon: f64) -> bool {
        (self.min_lat..=self.max_lat).contains(&lat) && (self.min_lon..=self.max_lon).contains(&lon)
    }

    fn overlaps(&self, other: &Bounds) -> bool {
        self.min_lat <= other.max_lat
            && other.min_lat <= self.max_lat
            && self.min_lon <= other.max_lon
            && other.min_lon <= self.max_lon
    }
}

/// A stop to show on the map or in search results.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    /// GTFS `stop_id`.
    pub id: String,
    /// GTFS `stop_code`: the number riders see on the sign.
    pub code: Option<String>,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// Which way buses go at the stop (`N`, `NE`, … `NW`): the feed's own, or
    /// worked out from its trips' headings when they agree.
    pub direction: Option<String>,
    /// Names of the routes serving the stop, in rider order (`7`, `40`,
    /// `E Line`).
    pub routes: Vec<String>,
}

/// Stops found near a place.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StopsForLocation {
    /// Sorted by stop ID.
    pub stops: Vec<Stop>,
    /// True when more stops matched than were asked for.
    pub limit_exceeded: bool,
}

/// A `stops-for-location` search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocationQuery<'a> {
    pub lat: f64,
    pub lon: f64,
    /// Search this many meters around the point. Takes precedence over
    /// `span`; with neither, 600 m.
    pub radius: Option<f64>,
    /// Search a box this many degrees tall and wide (`latSpan`, `lonSpan`),
    /// centered on the point.
    pub span: Option<(f64, f64)>,
    /// A stop code to look up instead of listing every stop in the area.
    pub query: Option<&'a str>,
    /// Return at most this many stops.
    pub max_count: usize,
    /// Unix time; stops count as served if a route runs there on this day.
    pub time: i64,
}

impl LocationQuery<'_> {
    /// The search box: the radius if set, else the span if both sides are
    /// set, else `default_radius`.
    fn bounds(&self, default_radius: f64) -> Bounds {
        match (self.radius, self.span) {
            (Some(r), _) if r > 0.0 => Bounds::around(self.lat, self.lon, r),
            (_, Some((lat, lon))) if lat > 0.0 && lon > 0.0 => {
                Bounds::centered(self.lat, self.lon, lat, lon)
            }
            _ => Bounds::around(self.lat, self.lon, default_radius),
        }
    }

    /// A search around `(lat, lon)` with OneBusAway's defaults: 600 m and up
    /// to 100 stops.
    pub fn new(lat: f64, lon: f64, time: i64) -> Self {
        LocationQuery {
            lat,
            lon,
            radius: None,
            span: None,
            query: None,
            max_count: 100,
            time,
        }
    }
}

impl FeedDb {
    /// Stops near a point, like OneBusAway's `stops-for-location`.
    ///
    /// Lists the stops in the search area that a route serves on the day of
    /// `query.time`. When more than `max_count` stops are in the area, a
    /// stable sample of them is kept (by `sample_key`, as OneBusAway
    /// shuffles; map viewports use a spread sample instead) and
    /// `limit_exceeded` is set.
    ///
    /// With `query.query`, looks up stops by that stop code instead: ones in
    /// a wider area (10 km unless a radius or span is given), the closest
    /// first, or else the closest anywhere in the feed. They come with every
    /// route serving them, even on days with no service.
    ///
    /// An area outside the feed's finds nothing, not even a code's closest
    /// stop.
    pub fn stops_for_location(&self, query: &LocationQuery<'_>) -> Result<StopsForLocation, Error> {
        let code = query.query.map(str::trim).filter(|q| !q.is_empty());
        let area = query.bounds(if code.is_some() {
            CODE_QUERY_RADIUS_M
        } else {
            DEFAULT_RADIUS_M
        });
        if !self.meta.bounds.is_some_and(|feed| feed.overlaps(&area)) {
            return Ok(StopsForLocation::default());
        }
        let (mut stops, limit_exceeded) = match code {
            Some(code) => {
                let candidates = self.select_stops("code = ?1", params![code])?;
                let (within, outside): (Vec<_>, Vec<_>) = candidates
                    .into_iter()
                    .partition(|s| area.contains(s.lat, s.lon));
                let away = |s: &Stop| distance((query.lat, query.lon), (s.lat, s.lon));
                let (mut stops, exceeded) = if within.is_empty() {
                    let closest = outside
                        .into_iter()
                        .min_by(|a, b| away(a).total_cmp(&away(b)));
                    (closest.into_iter().collect(), false)
                } else if within.len() > query.max_count {
                    let mut v = within;
                    v.sort_by(|a, b| away(a).total_cmp(&away(b)));
                    v.truncate(query.max_count);
                    (v, true)
                } else {
                    (within, false)
                };
                self.add_routes(&mut stops, None)?;
                (stops, exceeded)
            }
            None => {
                let (mut stops, exceeded) = self.served_stops_in(area, query.max_count)?;
                let date = local_date(query.time, self.timezone);
                self.add_routes(&mut stops, Some(&self.services_on(date)?))?;
                stops.retain(|s| !s.routes.is_empty());
                (stops, exceeded)
            }
        };
        stops.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(StopsForLocation {
            stops,
            limit_exceeded,
        })
    }

    /// Up to `max_count` stops inside `bounds` (a map's viewport) that any
    /// route serves, with every route serving them. When more are inside, a
    /// stable sample spread across the area is kept and `limit_exceeded` is
    /// set, so panning doesn't reshuffle the markers.
    pub fn stops_in_bounds(
        &self,
        bounds: Bounds,
        max_count: usize,
    ) -> Result<StopsForLocation, Error> {
        let (mut stops, limit_exceeded) = self.spread_stops_in(bounds, max_count)?;
        self.add_routes(&mut stops, None)?;
        stops.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(StopsForLocation {
            stops,
            limit_exceeded,
        })
    }

    /// Up to `max` stops inside `area` that some route serves, and whether
    /// there are more, spread across it: the area is cut into about `max`
    /// cells, and each cell's stops take turns (by `sample_key`), so a
    /// crowded downtown doesn't crowd out the rest. The cells are fixed
    /// sizes (powers of two of a degree) on a grid from 90°S 180°W, so
    /// panning keeps the stops it had (until a north–south pan stretches
    /// the latitude span past a power of two).
    fn spread_stops_in(&self, area: Bounds, max: usize) -> Result<(Vec<Stop>, bool), Error> {
        let served = "lat BETWEEN ?1 AND ?2 AND lon BETWEEN ?3 AND ?4 \
             AND name IS NOT NULL AND lat IS NOT NULL AND lon IS NOT NULL \
             AND EXISTS (SELECT 1 FROM stop_routes WHERE stop = stops.id)";
        let found: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM (SELECT 1 FROM stops WHERE {served} LIMIT ?5)"),
            params![
                area.min_lat,
                area.max_lat,
                area.min_lon,
                area.max_lon,
                max.saturating_add(1).min(i64::MAX as usize) as i64
            ],
            |r| r.get(0),
        )?;
        let more = found as u64 > max as u64;
        let per_side = (max as f64).sqrt().floor().max(1.0);
        // Rounded up, so there are at most about `max` cells and each one
        // that has stops gets a turn before any gets a second.
        let cell = |span: f64| {
            let size = span / per_side;
            if size.is_finite() && size > 0.0 {
                2f64.powf(size.log2().ceil())
            } else {
                1.0
            }
        };
        let stops = self.select_stops(
            &format!(
                "id IN (SELECT id FROM (SELECT id, sample_key, ROW_NUMBER() OVER ( \
                     PARTITION BY CAST((lat + 90.0) / ?5 AS INTEGER), CAST((lon + 180.0) / ?6 AS INTEGER) \
                     ORDER BY sample_key) AS turn \
                 FROM stops WHERE {served}) ORDER BY turn, sample_key LIMIT ?7)"
            ),
            params![
                area.min_lat,
                area.max_lat,
                area.min_lon,
                area.max_lon,
                cell(area.max_lat - area.min_lat),
                cell(area.max_lon - area.min_lon),
                max.min(i64::MAX as usize) as i64
            ],
        )?;
        Ok((stops, more))
    }

    /// Stops whose name contains `query` (ignoring case), or whose stop code
    /// or ID starts with it: exact code or ID matches first, then other
    /// number matches, then names. Only stops a route serves. At most
    /// `limit` stops.
    pub fn search_stops(&self, query: &str, limit: usize) -> Result<Vec<Stop>, Error> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let escaped = query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let prefix = format!("{escaped}%");
        let anywhere = format!("%{escaped}%");
        let rank = "CASE WHEN stop_id = ?1 OR code = ?1 THEN 0 \
                    WHEN stop_id LIKE ?2 ESCAPE '\\' OR code LIKE ?2 ESCAPE '\\' THEN 1 ELSE 2 END";
        let mut stops = self.select_stops(
            &format!(
                "EXISTS (SELECT 1 FROM stop_routes WHERE stop = stops.id) \
                 AND (stop_id LIKE ?2 ESCAPE '\\' OR code LIKE ?2 ESCAPE '\\' \
                      OR name LIKE ?3 ESCAPE '\\') \
                 ORDER BY {rank}, CASE WHEN {rank} = 2 THEN name ELSE stop_id END, stop_id \
                 LIMIT ?4"
            ),
            params![query, prefix, anywhere, limit as i64],
        )?;
        self.add_routes(&mut stops, None)?;
        Ok(stops)
    }

    /// One stop by GTFS `stop_id`, with every route serving it.
    pub fn stop(&self, stop_id: &str) -> Result<Option<Stop>, Error> {
        let mut stops = self.select_stops("stop_id = ?1", params![stop_id])?;
        self.add_routes(&mut stops, None)?;
        Ok(stops.pop())
    }

    /// Stops (with coordinates, and in `stops.txt`) matching `filter`, a
    /// `WHERE` clause and anything after it. Routes are left empty.
    fn select_stops(
        &self,
        filter: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<Stop>, Error> {
        let sql = format!(
            "SELECT stop_id, code, name, lat, lon, direction FROM stops \
             WHERE name IS NOT NULL AND lat IS NOT NULL AND lon IS NOT NULL AND {filter}"
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params, |r: &Row<'_>| {
            Ok(Stop {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                lat: r.get(3)?,
                lon: r.get(4)?,
                direction: r.get(5)?,
                routes: Vec::new(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Up to `max` stops inside `area` that some route serves, and whether
    /// there are more. The ones kept are a sample, like OneBusAway's shuffle,
    /// but chosen by a hash of the stop ID, so the same area always gives the
    /// same stops.
    fn served_stops_in(&self, area: Bounds, max: usize) -> Result<(Vec<Stop>, bool), Error> {
        let mut stops = self.select_stops(
            "lat BETWEEN ?1 AND ?2 AND lon BETWEEN ?3 AND ?4 \
             AND EXISTS (SELECT 1 FROM stop_routes WHERE stop = stops.id) \
             ORDER BY sample_key LIMIT ?5",
            params![
                area.min_lat,
                area.max_lat,
                area.min_lon,
                area.max_lon,
                max.saturating_add(1).min(i64::MAX as usize) as i64
            ],
        )?;
        let exceeded = stops.len() > max;
        stops.truncate(max);
        Ok((stops, exceeded))
    }

    /// Services running on `date`, as the arrivals engine decides it:
    /// `calendar.txt`'s days and range, plus added dates, minus removed ones.
    fn services_on(&self, date: chrono::NaiveDate) -> Result<HashSet<String>, Error> {
        let day = date_key(date);
        let weekday = 1 << date.weekday().num_days_from_monday();
        let mut stmt = self.conn.prepare_cached(
            "SELECT service_id FROM calendar
                 WHERE start_date <= ?1 AND end_date >= ?1 AND days & ?2 != 0
             UNION SELECT service_id FROM calendar_dates WHERE date = ?1 AND exception_type = 1
             EXCEPT SELECT service_id FROM calendar_dates WHERE date = ?1 AND exception_type = 2",
        )?;
        let rows = stmt.query_map(params![day, weekday], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Fills in each stop's route names: routes running one of `services`,
    /// or every route serving it.
    fn add_routes(
        &self,
        stops: &mut [Stop],
        services: Option<&HashSet<String>>,
    ) -> Result<(), Error> {
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        // Well under SQLite's limit on parameters.
        for chunk in stops.chunks(500) {
            let ph = vec!["?"; chunk.len()].join(",");
            // Without a set of services, one row per route is enough.
            let service = if services.is_some() {
                "sr.service_id"
            } else {
                "NULL"
            };
            let mut stmt = self.conn.prepare(&format!(
                "SELECT DISTINCT s.stop_id, {service}, r.short_name, r.long_name \
                 FROM stops s JOIN stop_routes sr ON sr.stop = s.id \
                 JOIN routes r ON r.id = sr.route WHERE s.stop_id IN ({ph})"
            ))?;
            let mut rows = stmt.query(params_from_iter(chunk.iter().map(|s| &s.id)))?;
            while let Some(r) = rows.next()? {
                if let Some(set) = services
                    && !set.contains(r.get_ref(1)?.as_str().map_err(rusqlite::Error::from)?)
                {
                    continue;
                }
                let (short, long): (String, String) = (r.get(2)?, r.get(3)?);
                let name = if short.is_empty() { long } else { short };
                names.entry(r.get(0)?).or_default().push(name);
            }
        }
        for stop in stops {
            let mut routes = names.remove(&stop.id).unwrap_or_default();
            routes.sort_by(|a, b| route_order(a, b));
            routes.dedup();
            stop.routes = routes;
        }
        Ok(())
    }
}

/// Great-circle distance in meters.
fn distance((lat1, lon1): (f64, f64), (lat2, lon2): (f64, f64)) -> f64 {
    let (lat1, lat2) = (lat1.to_radians(), lat2.to_radians());
    let (dlat, dlon) = (lat2 - lat1, (lon2 - lon1).to_radians());
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

/// Orders route names as riders read them: numbers by value (`7` before
/// `40`), then names.
fn route_order(a: &str, b: &str) -> Ordering {
    fn split(s: &str) -> (Option<u64>, &str) {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        (s[..digits].parse().ok(), &s[digits..])
    }
    let by_number = match (split(a), split(b)) {
        ((Some(x), rest_a), (Some(y), rest_b)) => x.cmp(&y).then_with(|| rest_a.cmp(rest_b)),
        ((Some(_), _), (None, _)) => Ordering::Less,
        ((None, _), (Some(_), _)) => Ordering::Greater,
        _ => Ordering::Equal,
    };
    by_number.then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{MONDAY_2PM, fixture_db};

    const PIKE: (f64, f64) = (47.6097, -122.3378);
    const SATURDAY: i64 = MONDAY_2PM - 2 * 86_400;

    fn ids(found: &StopsForLocation) -> Vec<&str> {
        found.stops.iter().map(|s| s.id.as_str()).collect()
    }

    fn near(db: &FeedDb, q: LocationQuery<'_>) -> StopsForLocation {
        db.stops_for_location(&q).unwrap()
    }

    #[test]
    fn lists_stops_served_that_day_with_their_routes() {
        let (_dir, db) = fixture_db();
        let found = near(&db, LocationQuery::new(PIKE.0, PIKE.1, MONDAY_2PM));
        // 1002 only has Saturday service; the station has none.
        assert_eq!(ids(&found), ["1000", "1001"]);
        assert!(!found.limit_exceeded);
        let pike = &found.stops[0];
        assert_eq!(pike.name, "3rd Ave & Pike St");
        assert_eq!(pike.code.as_deref(), Some("1000"));
        assert_eq!((pike.lat, pike.lon), PIKE);
        assert_eq!(pike.direction.as_deref(), Some("N"));
        // Only routes running on Monday, in rider order.
        assert_eq!(pike.routes, ["7", "40", "E Line"]);

        let found = near(&db, LocationQuery::new(PIKE.0, PIKE.1, SATURDAY));
        assert_eq!(ids(&found), ["1000", "1002"]);
        assert_eq!(found.stops[0].routes, ["Galaxy Express"]);
        // A bearing in degrees becomes a compass point.
        assert_eq!(found.stops[1].direction.as_deref(), Some("S"));
    }

    #[test]
    fn radius_and_span_set_the_area() {
        let (_dir, db) = fixture_db();
        let mut q = LocationQuery::new(PIKE.0, PIKE.1, MONDAY_2PM);
        q.radius = Some(50.0);
        assert_eq!(ids(&near(&db, q)), ["1000"]);
        q.radius = Some(20_000.0);
        assert_eq!(
            ids(&near(&db, q)),
            ["1000", "1001", "1500", "2000", "3000", "3001"]
        );
        // Radius wins over span.
        q.span = Some((0.001, 0.001));
        assert_eq!(near(&db, q).stops.len(), 6);
        q.radius = None;
        assert_eq!(ids(&near(&db, q)), ["1000"]);
        // A span needs both dimensions; otherwise the default radius applies.
        q.span = Some((0.001, 0.0));
        assert_eq!(ids(&near(&db, q)), ["1000", "1001"]);
    }

    #[test]
    fn caps_the_count_with_a_stable_sample() {
        let (_dir, db) = fixture_db();
        let mut q = LocationQuery::new(PIKE.0, PIKE.1, MONDAY_2PM);
        q.radius = Some(20_000.0);
        q.max_count = 3;
        let a = near(&db, q);
        assert!(a.limit_exceeded);
        assert!(a.stops.len() <= 3);
        assert_eq!(a, near(&db, q));
        // Like OneBusAway, the cap applies before stops with no service that
        // day are dropped: Saturday-only 1002 counts toward it, and may be
        // sampled and then dropped.
        q.max_count = 6;
        let capped = near(&db, q);
        assert!(capped.limit_exceeded);
        assert!(capped.stops.len() <= 6);
        q.max_count = 7;
        assert!(!near(&db, q).limit_exceeded);
    }

    /// A 1° square split 4 × 4: 400 stops crowded into one corner piece,
    /// and one lone stop in each of the other 15, all on one route.
    fn crowded_corner_db() -> (tempfile::TempDir, FeedDb) {
        let mut stops = String::from("stop_id,stop_name,stop_lat,stop_lon\n");
        let mut times = String::from("trip_id,arrival_time,departure_time,stop_id,stop_sequence\n");
        let mut seq = 0;
        let mut add = |id: String, lat: f64, lon: f64| {
            stops.push_str(&format!("{id},Stop {id},{lat},{lon}\n"));
            times.push_str(&format!("t,10:00:00,10:00:00,{id},{seq}\n"));
            seq += 1;
        };
        for i in 0..400 {
            let (row, col) = (i / 20, i % 20);
            add(
                (5000 + i).to_string(),
                47.05 + row as f64 * 0.001,
                -122.95 + col as f64 * 0.001,
            );
        }
        for piece in 1..16 {
            let (row, col) = (piece / 4, piece % 4);
            add(
                (1000 + piece).to_string(),
                47.125 + row as f64 * 0.25,
                -122.875 + col as f64 * 0.25,
            );
        }
        crate::testutil::db_of(&[
            (
                "agency.txt",
                "agency_name,agency_url,agency_timezone\nA,https://a.example,America/Los_Angeles\n",
            ),
            (
                "routes.txt",
                "route_id,route_short_name,route_type\nr,1,3\n",
            ),
            ("trips.txt", "route_id,service_id,trip_id\nr,s,t\n"),
            (
                "calendar.txt",
                "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\ns,1,1,1,1,1,1,1,20260101,20261231\n",
            ),
            ("stops.txt", &stops),
            ("stop_times.txt", &times),
        ])
    }

    #[test]
    fn a_crowded_viewport_shows_stops_spread_across_it() {
        let (_dir, db) = crowded_corner_db();
        let square = Bounds {
            min_lat: 47.0,
            max_lat: 48.0,
            min_lon: -123.0,
            max_lon: -122.0,
        };
        let found = db.stops_in_bounds(square, 20).unwrap();
        assert!(found.limit_exceeded);
        assert_eq!(found.stops.len(), 20);
        // Not mostly the crowded corner: every lone stop is shown, and the
        // rest come from the corner.
        let shown = ids(&found);
        for piece in 1..16 {
            let lone = (1000 + piece).to_string();
            assert!(shown.contains(&lone.as_str()), "{lone} missing: {shown:?}");
        }
        // The same view always shows the same stops.
        assert_eq!(found, db.stops_in_bounds(square, 20).unwrap());
    }

    #[test]
    fn a_stop_code_query_finds_matches_nearby_or_the_closest() {
        let (_dir, db) = fixture_db();
        let mut q = LocationQuery::new(PIKE.0, PIKE.1, SATURDAY);
        q.query = Some("1000");
        let found = near(&db, q);
        // 3001 shares the code, 10 km away. Every route, not just Saturday's.
        assert_eq!(ids(&found), ["1000", "3001"]);
        assert_eq!(
            found.stops[0].routes,
            ["7", "40", "E Line", "Galaxy Express"]
        );
        assert_eq!(found.stops[1].routes, ["40"]);

        q.max_count = 1;
        let found = near(&db, q);
        assert_eq!(ids(&found), ["1000"]);
        assert!(found.limit_exceeded);

        // Neither is within 10 km of Aurora: the closest one still is found.
        let mut q = LocationQuery::new(47.7245, -122.3448, SATURDAY);
        q.query = Some("1000");
        assert_eq!(ids(&near(&db, q)), ["1000"]);
        q.query = Some("nope");
        assert_eq!(near(&db, q), StopsForLocation::default());
    }

    #[test]
    fn nothing_outside_the_feed_area() {
        let (_dir, db) = fixture_db();
        let mut q = LocationQuery::new(40.0, -100.0, MONDAY_2PM);
        assert_eq!(near(&db, q), StopsForLocation::default());
        // Not even the closest stop for a code.
        q.query = Some("1000");
        assert_eq!(near(&db, q), StopsForLocation::default());
    }

    #[test]
    fn bounds_list_every_served_stop_with_all_routes() {
        let (_dir, db) = fixture_db();
        let downtown = Bounds {
            min_lat: 47.60,
            max_lat: 47.62,
            min_lon: -122.35,
            max_lon: -122.33,
        };
        let found = db.stops_in_bounds(downtown, 100).unwrap();
        assert_eq!(ids(&found), ["1000", "1001", "1002"]);
        assert_eq!(found.stops[2].routes, ["Galaxy Express"]);
        let capped = db.stops_in_bounds(downtown, 2).unwrap();
        assert_eq!(capped.stops.len(), 2);
        assert!(capped.limit_exceeded);
        let empty = Bounds {
            min_lat: 10.0,
            max_lat: 10.1,
            min_lon: 10.0,
            max_lon: 10.1,
        };
        assert_eq!(
            db.stops_in_bounds(empty, 100).unwrap(),
            StopsForLocation::default()
        );
    }

    #[test]
    fn search_by_name_or_number() {
        let (_dir, db) = fixture_db();
        let search = |q: &str, limit| -> Vec<String> {
            db.search_stops(q, limit)
                .unwrap()
                .into_iter()
                .map(|s| s.id)
                .collect()
        };
        assert_eq!(search("pike", 10), ["1000"]);
        assert_eq!(search("  PINE ", 10), ["1001"]);
        assert_eq!(search("3rd ave", 10), ["1000", "1001", "1002"]);
        // Exact code or ID matches come first.
        assert_eq!(search("1000", 10), ["1000", "3001"]);
        assert_eq!(search("100", 10), ["1000", "1001", "1002", "3001"]);
        assert_eq!(search("100", 2).len(), 2);
        // Wildcards are literal, and unserved stops never match.
        assert!(search("%", 10).is_empty());
        assert!(search("_", 10).is_empty());
        assert!(search("Westlake", 10).is_empty());
        assert!(search("", 10).is_empty());
        let found = db.search_stops("rainier beach", 1).unwrap();
        assert_eq!(found[0].routes, ["7", "40"]);
    }

    #[test]
    fn one_stop_by_id() {
        let (_dir, db) = fixture_db();
        let stop = db.stop("1002").unwrap().unwrap();
        assert_eq!(stop.name, "3rd Ave & Union St");
        assert_eq!(stop.routes, ["Galaxy Express"]);
        assert_eq!(db.stop("9999").unwrap(), None);
        assert_eq!(db.stop("nope").unwrap(), None);
    }

    #[test]
    fn routes_sort_like_riders_read_them() {
        let mut names = vec!["E Line", "40", "7", "Galaxy", "101", "7X", "A Line"];
        names.sort_by(|a, b| route_order(a, b));
        assert_eq!(
            names,
            ["7", "7X", "40", "101", "A Line", "E Line", "Galaxy"]
        );
    }
}
