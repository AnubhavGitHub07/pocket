//! Shared test fixtures: a tiny GTFS feed in memory.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::Error;
use crate::index::{GtfsSource, StopFilter};

/// A GTFS bundle held in memory, keyed by file name.
#[derive(Debug, Default)]
pub struct MemGtfs(pub BTreeMap<&'static str, &'static [u8]>);

impl GtfsSource for MemGtfs {
    type Reader<'a> = &'static [u8];
    fn open(&mut self, file: &'static str) -> Result<Option<&'static [u8]>, Error> {
        Ok(self.0.get(file).copied())
    }
}

pub const AGENCY: &[u8] = b"agency_id,agency_name,agency_url,agency_timezone\n\
1,Metro,https://example.com,America/Los_Angeles\n";

pub const STOPS: &[u8] = b"stop_id,stop_name\n\
S1,\"1st Ave & Pike St\"\n\
S2,3rd Ave & Pine St\n\
S3,Far Away\n";

pub const ROUTES: &[u8] = b"route_id,agency_id,route_short_name,route_long_name,route_type,route_color,route_text_color\n\
R1,1,1,,3,FDB71A,000000\n\
R2,1,,Galaxy Express,3,,\n\
R3,1,3,,3,,\n";

/// WK: weekdays all of 2026, removed on Thanksgiving. SAT: Saturdays, added on Thanksgiving.
pub const CALENDAR: &[u8] =
    b"service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n\
WK,1,1,1,1,1,0,0,20260101,20261231\n\
SAT,0,0,0,0,0,1,0,20260101,20261231\n";

pub const CALENDAR_DATES: &[u8] = b"service_id,date,exception_type\n\
WK,20261126,2\n\
SAT,20261126,1\n";

pub const TRIPS: &[u8] = b"route_id,service_id,trip_id,trip_headsign,direction_id,block_id\n\
R1,WK,T1,Downtown,0,B1\n\
R1,WK,T2,Downtown,0,B1\n\
R2,WK,T3,Galaxy,1,B2\n\
R3,SAT,T4,Uptown,0,B3\n\
R1,WK,T5,Downtown,0,B1\n";

/// T1 passes S1 mid-trip; T2 starts at S1; T3 has a stop_headsign and distinct
/// arrival/departure at S1; T4 runs Saturdays; T5 runs past midnight and ends at S1.
pub const STOP_TIMES: &[u8] = b"trip_id,arrival_time,departure_time,stop_id,stop_sequence,stop_headsign,pickup_type,drop_off_type\n\
T1,08:00:00,08:00:00,S3,1,,,\n\
T1,08:10:00,08:10:00,S1,2,,,\n\
T1,08:20:00,08:20:00,S2,3,,,\n\
T2,09:00:00,09:00:00,S1,1,,0,1\n\
T2,09:10:00,09:10:00,S2,2,,,\n\
T3,08:00:00,08:00:00,S3,5,,,\n\
T3,08:14:00,08:15:00,S1,6,Galaxy via 1st,,\n\
T3,08:30:00,08:30:00,S2,7,,,\n\
T4,10:00:00,10:00:00,S1,1,,,\n\
T4,10:10:00,10:10:00,S2,2,,,\n\
T5,24:50:00,24:50:00,S3,1,,,\n\
T5,25:05:00,25:05:00,S1,2,,1,0\n";

pub fn feed() -> MemGtfs {
    let mut m = BTreeMap::new();
    m.insert("agency.txt", AGENCY);
    m.insert("stops.txt", STOPS);
    m.insert("routes.txt", ROUTES);
    m.insert("calendar.txt", CALENDAR);
    m.insert("calendar_dates.txt", CALENDAR_DATES);
    m.insert("trips.txt", TRIPS);
    m.insert("stop_times.txt", STOP_TIMES);
    MemGtfs(m)
}

pub fn stop(id: &str, routes: &[&str]) -> StopFilter {
    StopFilter {
        stop_id: id.into(),
        routes: routes.iter().map(|r| String::from(*r)).collect::<Vec<_>>(),
    }
}
