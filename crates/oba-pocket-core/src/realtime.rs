//! GTFS-RT decoding.
//!
//! A small hand-written protobuf reader walks the `FeedMessage`, peeks at each
//! entity's trip ID without allocating, and fully decodes only the entities
//! whose trip serves one of our stops. Everything else is skipped by its
//! length prefix, so a multi-megabyte feed costs almost nothing to filter.

use alloc::string::String;
use alloc::vec::Vec;

use chrono::NaiveDate;

use crate::Error;
use crate::time::parse_gtfs_date;

/// `TripDescriptor.schedule_relationship`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TripRelationship {
    #[default]
    Scheduled,
    Added,
    Unscheduled,
    Canceled,
    Replacement,
    Duplicated,
    Deleted,
    New,
    Unknown(i32),
}

/// `StopTimeUpdate.schedule_relationship`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopRelationship {
    #[default]
    Scheduled,
    Skipped,
    NoData,
    Unscheduled,
    Unknown(i32),
}

/// `StopTimeEvent`: a delay, an absolute time, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StopTimeEvent {
    pub delay: Option<i32>,
    pub time: Option<i64>,
}

/// One `StopTimeUpdate`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StopTimeUpdate {
    pub stop_sequence: Option<u32>,
    pub stop_id: Option<String>,
    pub arrival: Option<StopTimeEvent>,
    pub departure: Option<StopTimeEvent>,
    pub relationship: StopRelationship,
}

/// A `TripUpdate` for a trip serving one of our stops.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TripUpdate {
    pub trip_id: String,
    pub start_date: Option<NaiveDate>,
    pub relationship: TripRelationship,
    pub vehicle_id: Option<String>,
    /// The update's own timestamp, else the feed header's.
    pub timestamp: Option<i64>,
    pub delay: Option<i32>,
    pub stop_time_updates: Vec<StopTimeUpdate>,
}

/// A `VehiclePosition` for a trip serving one of our stops.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VehiclePosition {
    pub trip_id: String,
    pub start_date: Option<NaiveDate>,
    pub vehicle_id: Option<String>,
    pub current_stop_sequence: Option<u32>,
    pub stop_id: Option<String>,
    /// The position's own timestamp, else the feed header's.
    pub timestamp: Option<i64>,
}

/// Real-time state for the trips we care about, merged from one or more feeds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Realtime {
    pub trip_updates: Vec<TripUpdate>,
    pub vehicles: Vec<VehiclePosition>,
}

impl Realtime {
    /// Decodes a GTFS-RT `FeedMessage` and keeps entities whose trip ID
    /// satisfies `wanted`. Call once per feed (trip updates, vehicle
    /// positions) to merge them.
    pub fn decode_feed(&mut self, buf: &[u8], wanted: impl Fn(&str) -> bool) -> Result<(), Error> {
        self.decode_feed_with(buf, wanted, |_| {})
    }

    /// Like [`decode_feed`](Self::decode_feed), calling `refine` on each kept
    /// trip update as soon as it is decoded (to prune it before the next one).
    pub fn decode_feed_with(
        &mut self,
        buf: &[u8],
        wanted: impl Fn(&str) -> bool,
        refine: impl Fn(&mut TripUpdate),
    ) -> Result<(), Error> {
        // The header may come after the entities on the wire, so find it first.
        let mut header_ts = None;
        let mut r = Pb::new(buf);
        while let Some((field, wire)) = r.key()? {
            match (field, wire) {
                (1, LEN) => header_ts = decode_header(r.bytes()?)?,
                _ => r.skip(wire)?,
            }
        }

        let mut r = Pb::new(buf);
        while let Some((field, wire)) = r.key()? {
            match (field, wire) {
                (2, LEN) => self.decode_entity(r.bytes()?, header_ts, &wanted, &refine)?,
                _ => r.skip(wire)?,
            }
        }
        Ok(())
    }

    fn decode_entity(
        &mut self,
        buf: &[u8],
        header_ts: Option<i64>,
        wanted: &impl Fn(&str) -> bool,
        refine: &impl Fn(&mut TripUpdate),
    ) -> Result<(), Error> {
        let mut r = Pb::new(buf);
        while let Some((field, wire)) = r.key()? {
            match (field, wire) {
                (3, LEN) => {
                    let body = r.bytes()?;
                    if peek_trip_id(body)?.is_some_and(wanted) {
                        let mut tu = decode_trip_update(body)?;
                        refine(&mut tu);
                        tu.timestamp = tu.timestamp.or(header_ts);
                        self.trip_updates.push(tu);
                    }
                }
                (4, LEN) => {
                    let body = r.bytes()?;
                    if peek_trip_id(body)?.is_some_and(wanted) {
                        let mut vp = decode_vehicle(body)?;
                        vp.timestamp = vp.timestamp.or(header_ts);
                        self.vehicles.push(vp);
                    }
                }
                _ => r.skip(wire)?,
            }
        }
        Ok(())
    }
}

const VARINT: u8 = 0;
const I64: u8 = 1;
const LEN: u8 = 2;
const I32: u8 = 5;

/// Minimal protobuf wire-format reader over a byte slice.
struct Pb<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Pb<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Pb { buf, pos: 0 }
    }

    fn varint(&mut self) -> Result<u64, Error> {
        let mut v: u64 = 0;
        for shift in (0..64).step_by(7) {
            let b = *self
                .buf
                .get(self.pos)
                .ok_or(Error::Protobuf("truncated varint"))?;
            self.pos += 1;
            v |= u64::from(b & 0x7F) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(Error::Protobuf("varint too long"))
    }

    /// Next field key, or `None` at the end of the message.
    fn key(&mut self) -> Result<Option<(u32, u8)>, Error> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let k = self.varint()?;
        let field = u32::try_from(k >> 3).map_err(|_| Error::Protobuf("field number too large"))?;
        let wire = (k & 7) as u8;
        if field == 0 {
            return Err(Error::Protobuf("field number 0"));
        }
        Ok(Some((field, wire)))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let end = end.ok_or(Error::Protobuf("truncated field"))?;
        let out = &self.buf[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn bytes(&mut self) -> Result<&'a [u8], Error> {
        let n = usize::try_from(self.varint()?).map_err(|_| Error::Protobuf("length too large"))?;
        self.take(n)
    }

    fn str(&mut self) -> Result<&'a str, Error> {
        core::str::from_utf8(self.bytes()?).map_err(|_| Error::Protobuf("string is not UTF-8"))
    }

    fn string(&mut self) -> Result<String, Error> {
        self.str().map(String::from)
    }

    /// `int32`/`enum` (negative values are sign-extended to 64 bits on the wire).
    fn int32(&mut self) -> Result<i32, Error> {
        Ok(self.varint()? as i64 as i32)
    }

    fn int64(&mut self) -> Result<i64, Error> {
        Ok(self.varint()? as i64)
    }

    fn uint32(&mut self) -> Result<u32, Error> {
        Ok(self.varint()? as u32)
    }

    fn skip(&mut self, wire: u8) -> Result<(), Error> {
        match wire {
            VARINT => self.varint().map(drop),
            I64 => self.take(8).map(drop),
            LEN => self.bytes().map(drop),
            I32 => self.take(4).map(drop),
            _ => Err(Error::Protobuf("unsupported wire type")),
        }
    }
}

/// Decodes `wire` as the expected type or fails, so a field with the right
/// number but wrong type can't be misread.
fn expect(wire: u8, want: u8) -> Result<(), Error> {
    if wire == want {
        Ok(())
    } else {
        Err(Error::Protobuf("unexpected wire type"))
    }
}

fn decode_header(buf: &[u8]) -> Result<Option<i64>, Error> {
    let mut r = Pb::new(buf);
    let mut ts = None;
    while let Some((field, wire)) = r.key()? {
        match field {
            3 => {
                expect(wire, VARINT)?;
                ts = Some(r.int64()?);
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(ts)
}

/// The `trip.trip_id` of a TripUpdate or VehiclePosition (both keep the
/// TripDescriptor in field 1), without allocating.
fn peek_trip_id(buf: &[u8]) -> Result<Option<&str>, Error> {
    let mut r = Pb::new(buf);
    while let Some((field, wire)) = r.key()? {
        if (field, wire) == (1, LEN) {
            let mut t = Pb::new(r.bytes()?);
            while let Some((f, w)) = t.key()? {
                if (f, w) == (1, LEN) {
                    return t.str().map(Some);
                }
                t.skip(w)?;
            }
            return Ok(None);
        }
        r.skip(wire)?;
    }
    Ok(None)
}

#[derive(Default)]
struct TripDescriptor {
    trip_id: String,
    start_date: Option<NaiveDate>,
    relationship: TripRelationship,
}

fn decode_trip_descriptor(buf: &[u8]) -> Result<TripDescriptor, Error> {
    let mut r = Pb::new(buf);
    let mut t = TripDescriptor::default();
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, LEN)?;
                t.trip_id = r.string()?;
            }
            3 => {
                expect(wire, LEN)?;
                t.start_date = parse_gtfs_date(r.str()?);
            }
            4 => {
                expect(wire, VARINT)?;
                t.relationship = match r.int32()? {
                    0 => TripRelationship::Scheduled,
                    1 => TripRelationship::Added,
                    2 => TripRelationship::Unscheduled,
                    3 => TripRelationship::Canceled,
                    5 => TripRelationship::Replacement,
                    6 => TripRelationship::Duplicated,
                    7 => TripRelationship::Deleted,
                    8 => TripRelationship::New,
                    n => TripRelationship::Unknown(n),
                };
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(t)
}

fn decode_vehicle_id(buf: &[u8]) -> Result<Option<String>, Error> {
    let mut r = Pb::new(buf);
    let mut id = None;
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, LEN)?;
                id = Some(r.string()?);
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(id)
}

fn decode_event(buf: &[u8]) -> Result<StopTimeEvent, Error> {
    let mut r = Pb::new(buf);
    let mut e = StopTimeEvent::default();
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, VARINT)?;
                e.delay = Some(r.int32()?);
            }
            2 => {
                expect(wire, VARINT)?;
                e.time = Some(r.int64()?);
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(e)
}

fn decode_stop_time_update(buf: &[u8]) -> Result<StopTimeUpdate, Error> {
    let mut r = Pb::new(buf);
    let mut u = StopTimeUpdate::default();
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, VARINT)?;
                u.stop_sequence = Some(r.uint32()?);
            }
            2 => {
                expect(wire, LEN)?;
                u.arrival = Some(decode_event(r.bytes()?)?);
            }
            3 => {
                expect(wire, LEN)?;
                u.departure = Some(decode_event(r.bytes()?)?);
            }
            4 => {
                expect(wire, LEN)?;
                u.stop_id = Some(r.string()?);
            }
            5 => {
                expect(wire, VARINT)?;
                u.relationship = match r.int32()? {
                    0 => StopRelationship::Scheduled,
                    1 => StopRelationship::Skipped,
                    2 => StopRelationship::NoData,
                    3 => StopRelationship::Unscheduled,
                    n => StopRelationship::Unknown(n),
                };
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(u)
}

fn decode_trip_update(buf: &[u8]) -> Result<TripUpdate, Error> {
    let mut r = Pb::new(buf);
    let mut tu = TripUpdate::default();
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, LEN)?;
                let t = decode_trip_descriptor(r.bytes()?)?;
                tu.trip_id = t.trip_id;
                tu.start_date = t.start_date;
                tu.relationship = t.relationship;
            }
            2 => {
                expect(wire, LEN)?;
                tu.stop_time_updates
                    .push(decode_stop_time_update(r.bytes()?)?);
            }
            3 => {
                expect(wire, LEN)?;
                tu.vehicle_id = decode_vehicle_id(r.bytes()?)?;
            }
            4 => {
                expect(wire, VARINT)?;
                tu.timestamp = Some(r.int64()?);
            }
            5 => {
                expect(wire, VARINT)?;
                tu.delay = Some(r.int32()?);
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(tu)
}

fn decode_vehicle(buf: &[u8]) -> Result<VehiclePosition, Error> {
    let mut r = Pb::new(buf);
    let mut vp = VehiclePosition::default();
    while let Some((field, wire)) = r.key()? {
        match field {
            1 => {
                expect(wire, LEN)?;
                let t = decode_trip_descriptor(r.bytes()?)?;
                vp.trip_id = t.trip_id;
                vp.start_date = t.start_date;
            }
            3 => {
                expect(wire, VARINT)?;
                vp.current_stop_sequence = Some(r.uint32()?);
            }
            5 => {
                expect(wire, VARINT)?;
                vp.timestamp = Some(r.int64()?);
            }
            7 => {
                expect(wire, LEN)?;
                vp.stop_id = Some(r.string()?);
            }
            8 => {
                expect(wire, LEN)?;
                vp.vehicle_id = decode_vehicle_id(r.bytes()?)?;
            }
            _ => r.skip(wire)?,
        }
    }
    Ok(vp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::rt;
    use alloc::vec;

    fn date(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(y, m, d)
    }

    fn decode(buf: &[u8]) -> Realtime {
        let mut r = Realtime::default();
        r.decode_feed(buf, |t| t.starts_with('T')).unwrap();
        r
    }

    #[test]
    fn decodes_a_trip_update() {
        let buf = rt::encode(
            1_796_099_892,
            vec![rt::trip_update_entity(
                "e1",
                rt::TripUpdate {
                    trip: Some(rt::trip("T1", Some("20261130"))),
                    stop_time_update: vec![
                        rt::stu(16, "S3", Some(153), Some(1_796_099_861)),
                        rt::stu(17, "S1", Some(-140), None),
                    ],
                    vehicle: Some(rt::VehicleDescriptor {
                        id: Some("4326".into()),
                        label: None,
                    }),
                    timestamp: Some(1_796_099_860),
                    delay: Some(60),
                },
            )],
        );
        let r = decode(&buf);
        assert_eq!(
            r.trip_updates,
            vec![TripUpdate {
                trip_id: "T1".into(),
                start_date: date(2026, 11, 30),
                relationship: TripRelationship::Scheduled,
                vehicle_id: Some("4326".into()),
                timestamp: Some(1_796_099_860),
                delay: Some(60),
                stop_time_updates: vec![
                    StopTimeUpdate {
                        stop_sequence: Some(16),
                        stop_id: Some("S3".into()),
                        arrival: Some(StopTimeEvent {
                            delay: Some(153),
                            time: Some(1_796_099_861)
                        }),
                        departure: Some(StopTimeEvent {
                            delay: Some(153),
                            time: Some(1_796_099_861)
                        }),
                        relationship: StopRelationship::Scheduled,
                    },
                    StopTimeUpdate {
                        stop_sequence: Some(17),
                        stop_id: Some("S1".into()),
                        arrival: Some(StopTimeEvent {
                            delay: Some(-140),
                            time: None
                        }),
                        departure: Some(StopTimeEvent {
                            delay: Some(-140),
                            time: None
                        }),
                        relationship: StopRelationship::Scheduled,
                    },
                ],
            }]
        );
    }

    #[test]
    fn skips_unwanted_trips_and_other_entity_types() {
        let buf = rt::encode(
            100,
            vec![
                rt::trip_update_entity(
                    "a",
                    rt::TripUpdate {
                        trip: Some(rt::trip("X9", None)),
                        ..Default::default()
                    },
                ),
                rt::FeedEntity {
                    id: "alert".into(),
                    alert: Some(vec![1, 2, 3]),
                    ..Default::default()
                },
                rt::trip_update_entity(
                    "b",
                    rt::TripUpdate {
                        trip: Some(rt::trip("T2", None)),
                        ..Default::default()
                    },
                ),
            ],
        );
        let r = decode(&buf);
        assert_eq!(r.trip_updates.len(), 1);
        assert_eq!(r.trip_updates[0].trip_id, "T2");
    }

    #[test]
    fn falls_back_to_header_timestamp() {
        let buf = rt::encode(
            555,
            vec![rt::trip_update_entity(
                "a",
                rt::TripUpdate {
                    trip: Some(rt::trip("T1", None)),
                    ..Default::default()
                },
            )],
        );
        assert_eq!(decode(&buf).trip_updates[0].timestamp, Some(555));
    }

    #[test]
    fn decodes_relationships() {
        let mut canceled = rt::trip("T1", None);
        canceled.schedule_relationship = Some(3);
        let mut skipped = rt::stu(2, "S1", None, None);
        skipped.schedule_relationship = Some(1);
        let mut no_data = rt::stu(3, "S2", None, None);
        no_data.schedule_relationship = Some(2);
        let buf = rt::encode(
            1,
            vec![
                rt::trip_update_entity(
                    "a",
                    rt::TripUpdate {
                        trip: Some(canceled),
                        ..Default::default()
                    },
                ),
                rt::trip_update_entity(
                    "b",
                    rt::TripUpdate {
                        trip: Some(rt::trip("T2", None)),
                        stop_time_update: vec![skipped, no_data],
                        ..Default::default()
                    },
                ),
            ],
        );
        let r = decode(&buf);
        assert_eq!(r.trip_updates[0].relationship, TripRelationship::Canceled);
        let stus = &r.trip_updates[1].stop_time_updates;
        assert_eq!(stus[0].relationship, StopRelationship::Skipped);
        assert_eq!(stus[1].relationship, StopRelationship::NoData);
    }

    #[test]
    fn decodes_vehicle_positions_skipping_fixed_width_fields() {
        let buf = rt::encode(
            1_796_099_892,
            vec![rt::vehicle_entity(
                "v",
                rt::VehiclePosition {
                    trip: Some(rt::trip("T1", Some("20261130"))),
                    position: Some(rt::Position {
                        latitude: 47.6,
                        longitude: -122.3,
                        speed_like_double: Some(3.5),
                    }),
                    current_stop_sequence: Some(17),
                    current_status: Some(2),
                    timestamp: Some(1_796_099_860),
                    stop_id: Some("S1".into()),
                    vehicle: Some(rt::VehicleDescriptor {
                        id: Some("4326".into()),
                        label: Some("x".into()),
                    }),
                },
            )],
        );
        assert_eq!(
            decode(&buf).vehicles,
            vec![VehiclePosition {
                trip_id: "T1".into(),
                start_date: date(2026, 11, 30),
                vehicle_id: Some("4326".into()),
                current_stop_sequence: Some(17),
                stop_id: Some("S1".into()),
                timestamp: Some(1_796_099_860),
            }]
        );
    }

    #[test]
    fn merges_multiple_feeds() {
        let tu = rt::encode(
            1,
            vec![rt::trip_update_entity(
                "a",
                rt::TripUpdate {
                    trip: Some(rt::trip("T1", None)),
                    ..Default::default()
                },
            )],
        );
        let vp = rt::encode(
            1,
            vec![rt::vehicle_entity(
                "v",
                rt::VehiclePosition {
                    trip: Some(rt::trip("T1", None)),
                    ..Default::default()
                },
            )],
        );
        let mut r = Realtime::default();
        r.decode_feed(&tu, |_| true).unwrap();
        r.decode_feed(&vp, |_| true).unwrap();
        assert_eq!((r.trip_updates.len(), r.vehicles.len()), (1, 1));
    }

    #[test]
    fn empty_feed_is_fine() {
        assert_eq!(decode(&[]), Realtime::default());
    }

    #[test]
    fn truncated_input_is_an_error() {
        let buf = rt::encode(
            1,
            vec![rt::trip_update_entity(
                "a",
                rt::TripUpdate {
                    trip: Some(rt::trip("T1", None)),
                    ..Default::default()
                },
            )],
        );
        let mut r = Realtime::default();
        assert!(matches!(
            r.decode_feed(&buf[..buf.len() - 3], |_| true),
            Err(Error::Protobuf(_))
        ));
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let mut r = Realtime::default();
        for junk in [
            &[0xFFu8; 12][..],
            &[0x12, 0x7F, 0x00],
            &[0x0B, 0x01],
            b"<html>404</html>",
        ] {
            assert!(r.decode_feed(junk, |_| true).is_err(), "{junk:?}");
        }
    }
}
