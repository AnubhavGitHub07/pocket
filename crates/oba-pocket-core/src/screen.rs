//! The arrivals board on a 250×122 tricolor (black, red, white) e-ink panel:
//! Adafruit's 2.13" HD tricolor FeatherWing (product 4814, SSD1680).
//!
//! A tricolor panel takes about 15 seconds to refresh and shouldn't refresh
//! more often than every few minutes, so the board shows clock times, which
//! stay right between refreshes, rather than countdowns. [`Board`] is what's
//! on the screen apart from the "updated" stamp: redraw when it changes.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::convert::Infallible;

use chrono_tz::Tz;
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{OriginDimensions, Point, Size};
use embedded_graphics_core::pixelcolor::PixelColor;
use u8g2_fonts::types::{FontColor, HorizontalAlignment, VerticalPosition};
use u8g2_fonts::{FontRenderer, fonts};

use crate::arrivals::round_minutes;
use crate::{Arrival, ArrivalStatus, Index};

/// Panel size in pixels, landscape.
pub const WIDTH: u32 = 250;
pub const HEIGHT: u32 = 122;

/// Bytes per gate line in the controller's RAM: 122 source pixels, padded to
/// 128 bits.
const STRIDE: usize = HEIGHT.div_ceil(8) as usize;

/// Bytes in each of the two planes the controller takes.
pub const PLANE_LEN: usize = STRIDE * WIDTH as usize;

/// A buffered arrival this many minutes late or more is drawn in red.
pub const LATE_MINUTES: i64 = 2;

/// One pixel's ink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    White,
    Black,
    Red,
}

impl PixelColor for Ink {
    type Raw = ();
}

/// A full screen, held as the two planes the SSD1680 takes.
///
/// The layout matches Adafruit_EPD's for this panel at rotation 0: each
/// screen column is one 16-byte gate line, rightmost column first, with the
/// top pixel in the most significant bit. The black plane is inverted (a
/// clear bit is black); a set bit in the red plane is red.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    black: Vec<u8>,
    red: Vec<u8>,
    flipped: bool,
}

impl Frame {
    /// A white screen. `flipped` turns everything drawn upside down, for a
    /// panel mounted the other way up.
    pub fn new(flipped: bool) -> Frame {
        Frame {
            black: vec![0xFF; PLANE_LEN],
            red: vec![0x00; PLANE_LEN],
            flipped,
        }
    }

    /// The black/white plane, for the controller's RAM 0x24.
    pub fn black_plane(&self) -> &[u8] {
        &self.black
    }

    /// The red plane, for the controller's RAM 0x26.
    pub fn red_plane(&self) -> &[u8] {
        &self.red
    }

    fn locate(&self, x: i32, y: i32) -> Option<(usize, u8)> {
        if !(0..WIDTH as i32).contains(&x) || !(0..HEIGHT as i32).contains(&y) {
            return None;
        }
        let (x, y) = if self.flipped {
            (WIDTH as i32 - 1 - x, HEIGHT as i32 - 1 - y)
        } else {
            (x, y)
        };
        let addr = (WIDTH as usize - 1 - x as usize) * STRIDE + y as usize / 8;
        Some((addr, 0x80 >> (y % 8)))
    }

    pub fn set(&mut self, x: i32, y: i32, ink: Ink) {
        let Some((addr, bit)) = self.locate(x, y) else {
            return;
        };
        match ink {
            Ink::White => {
                self.black[addr] |= bit;
                self.red[addr] &= !bit;
            }
            Ink::Black => {
                self.black[addr] &= !bit;
                self.red[addr] &= !bit;
            }
            Ink::Red => {
                self.black[addr] |= bit;
                self.red[addr] |= bit;
            }
        }
    }

    /// The ink at a pixel; white off the screen.
    pub fn get(&self, x: i32, y: i32) -> Ink {
        match self.locate(x, y) {
            None => Ink::White,
            Some((addr, bit)) if self.red[addr] & bit != 0 => Ink::Red,
            Some((addr, bit)) if self.black[addr] & bit == 0 => Ink::Black,
            Some(_) => Ink::White,
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, ink: Ink) {
        for yy in y..y + h as i32 {
            for xx in x..x + w as i32 {
                self.set(xx, yy, ink);
            }
        }
    }
}

impl OriginDimensions for Frame {
    fn size(&self) -> Size {
        Size::new(WIDTH, HEIGHT)
    }
}

impl DrawTarget for Frame {
    type Color = Ink;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Infallible>
    where
        I: IntoIterator<Item = Pixel<Ink>>,
    {
        for Pixel(p, ink) in pixels {
            self.set(p.x, p.y, ink);
        }
        Ok(())
    }
}

/// What the screen shows, apart from the "updated" stamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub sections: Vec<Section>,
    /// The agency's timezone, for the clock times.
    pub tz: Tz,
}

/// One stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    /// Shown at the right of the title: stops on either side of a street
    /// often share a name.
    pub stop_id: String,
    pub rows: Vec<Row>,
    /// Shown instead of rows when there are none, if there's room for it.
    pub empty: Option<String>,
}

/// One arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub route: String,
    pub headsign: String,
    /// `2:07`, `~2:07` (headway estimate), `canceled` or `skipped`.
    pub time: String,
    /// Red for late, canceled and skipped.
    pub ink: Ink,
    /// From real-time data (drawn bold) rather than the schedule.
    pub live: bool,
}

/// Pixel layout. The rows fill what the stop titles and footer leave.
const MARGIN: i32 = 2;
const TITLE_H: u32 = 12;
/// Space between a title bar and its first row.
const TITLE_GAP: u32 = 2;
const ROW_H: u32 = 13;
const FOOTER_H: u32 = 10;
const GAP: i32 = 4;

const TITLE: FontRenderer =
    FontRenderer::new::<fonts::u8g2_font_helvB08_tf>().with_ignore_unknown_chars(true);
const BOLD: FontRenderer =
    FontRenderer::new::<fonts::u8g2_font_helvB10_tf>().with_ignore_unknown_chars(true);
const REGULAR: FontRenderer =
    FontRenderer::new::<fonts::u8g2_font_helvR10_tf>().with_ignore_unknown_chars(true);
const SMALL: FontRenderer =
    FontRenderer::new::<fonts::u8g2_font_helvR08_tf>().with_ignore_unknown_chars(true);

/// `2:07` in the agency timezone; the panel has no room for AM/PM, and the
/// window is under an hour.
fn short_clock(t: i64, tz: Tz) -> String {
    crate::render::format_time(t, tz, "%-I:%M")
}

fn row(a: &Arrival<'_>, tz: Tz) -> Row {
    let (time, ink) = match a.status {
        ArrivalStatus::Canceled => ("canceled".into(), Ink::Red),
        ArrivalStatus::Skipped => ("skipped".into(), Ink::Red),
        ArrivalStatus::Scheduled => {
            let clock = short_clock(a.effective_time(), tz);
            let late = a
                .deviation_secs()
                .is_some_and(|d| round_minutes(d) >= LATE_MINUTES);
            let time = if a.is_estimate() {
                alloc::format!("~{clock}")
            } else {
                clock
            };
            (time, if late { Ink::Red } else { Ink::Black })
        }
    };
    Row {
        route: a.route_name.into(),
        headsign: a.headsign.into(),
        time,
        ink,
        live: a.is_predicted(),
    }
}

/// Lines (arrivals or "no buses" notes) that fit under `stops` titles. None
/// when the titles alone fill the screen.
fn rows_that_fit(stops: usize) -> usize {
    let titles = (TITLE_H + TITLE_GAP).saturating_mul(u32::try_from(stops).unwrap_or(u32::MAX));
    let body = (HEIGHT - FOOTER_H).saturating_sub(titles);
    (body / ROW_H) as usize
}

impl Board {
    /// The board for `index`'s stops, given their arrivals as
    /// [`arrivals::for_stops`](crate::arrivals::for_stops) returns them.
    pub fn for_index(
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Board {
        let stops: Vec<_> = index
            .stops
            .iter()
            .zip(per_stop)
            .map(|(s, list)| (s.name.as_str(), s.id.as_str(), list.as_slice()))
            .collect();
        Board::new(&stops, now, index.timezone, minutes_after)
    }

    /// The board for `stops` (name, ID and arrivals, as
    /// `arrivals::for_stops` returns them) at `now`. Buses that have already left are dropped:
    /// a clock time already past is no use on a screen that refreshes every
    /// few minutes. The rows are shared out among the stops in turn.
    pub fn new(
        stops: &[(&str, &str, &[Arrival<'_>])],
        now: i64,
        tz: Tz,
        minutes_after: u32,
    ) -> Board {
        let upcoming: Vec<Vec<&Arrival<'_>>> = stops
            .iter()
            .map(|(_, _, list)| list.iter().filter(|a| a.effective_time() >= now).collect())
            .collect();
        let mut take = vec![0usize; stops.len()];
        // A stop with nothing coming takes a line to say so, in its turn,
        // when there's room for it.
        let mut note = vec![false; stops.len()];
        let mut left = rows_that_fit(stops.len());
        let longest = upcoming.iter().map(Vec::len).max().unwrap_or(0).max(1);
        for round in 0..longest {
            for ((n, noted), list) in take.iter_mut().zip(&mut note).zip(&upcoming) {
                if left == 0 {
                    break;
                }
                if round < list.len() {
                    *n += 1;
                    left -= 1;
                } else if round == 0 {
                    *noted = true;
                    left -= 1;
                }
            }
        }
        let sections = stops
            .iter()
            .zip(&upcoming)
            .zip(take.iter().zip(&note))
            .map(|(((name, id, _), list), (&n, &noted))| Section {
                title: (*name).into(),
                stop_id: (*id).into(),
                rows: list.iter().take(n).map(|a| row(a, tz)).collect(),
                empty: noted.then(|| alloc::format!("No buses in the next {minutes_after} min")),
            })
            .collect();
        Board { sections, tz }
    }

    /// Draws the board, with "updated" and the time at the bottom.
    pub fn draw(&self, updated: i64, flipped: bool) -> Frame {
        let mut f = Frame::new(flipped);
        let right = WIDTH as i32 - MARGIN;
        let route_w = self
            .sections
            .iter()
            .flat_map(|s| &s.rows)
            .map(|r| width(&BOLD, &r.route))
            .max()
            .unwrap_or(0)
            .min(64);

        // Board::new only hands out the lines that fit, but titles alone can
        // overflow; keep them off the footer.
        let body_bottom = (HEIGHT - FOOTER_H) as i32;
        let mut y = 0i32;
        for section in &self.sections {
            if y + TITLE_H as i32 > body_bottom {
                break;
            }
            f.fill_rect(0, y, WIDTH, TITLE_H, Ink::Black);
            let title_y = y + TITLE_H as i32 - 3;
            text(
                &mut f,
                &SMALL,
                &section.stop_id,
                right,
                title_y,
                Ink::White,
                true,
            );
            let id_w = width(&SMALL, &section.stop_id);
            let name = fit(&TITLE, &section.title, right - id_w - GAP - MARGIN);
            text(&mut f, &TITLE, &name, MARGIN, title_y, Ink::White, false);
            y += (TITLE_H + TITLE_GAP) as i32;

            let baseline = |y: i32| y + ROW_H as i32 - 2;
            if let Some(note) = &section.empty {
                text(
                    &mut f,
                    &REGULAR,
                    note,
                    MARGIN,
                    baseline(y),
                    Ink::Black,
                    false,
                );
                y += ROW_H as i32;
            }
            for r in &section.rows {
                let time_font = if r.live { &BOLD } else { &REGULAR };
                let route = fit(&BOLD, &r.route, route_w);
                text(
                    &mut f,
                    &BOLD,
                    &route,
                    MARGIN,
                    baseline(y),
                    Ink::Black,
                    false,
                );
                let head_x = MARGIN + route_w + GAP;
                let head_w = right - width(time_font, &r.time) - GAP - head_x;
                let head = fit(&REGULAR, &r.headsign, head_w);
                text(
                    &mut f,
                    &REGULAR,
                    &head,
                    head_x,
                    baseline(y),
                    Ink::Black,
                    false,
                );
                text(&mut f, time_font, &r.time, right, baseline(y), r.ink, true);
                y += ROW_H as i32;
            }
        }

        let footer_y = HEIGHT as i32 - 2;
        text(
            &mut f,
            &SMALL,
            "OneBusAway Pocket",
            MARGIN,
            footer_y,
            Ink::Black,
            false,
        );
        let stamp = alloc::format!("updated {}", crate::render::clock(updated, self.tz));
        text(&mut f, &SMALL, &stamp, right, footer_y, Ink::Black, true);
        f
    }
}

/// Draws `s` on the baseline at `y`, starting at `x` or, if `right`, ending
/// there.
fn text(f: &mut Frame, font: &FontRenderer, s: &str, x: i32, y: i32, ink: Ink, right: bool) {
    let (at, color) = (Point::new(x, y), FontColor::Transparent(ink));
    let base = VerticalPosition::Baseline;
    // Drawing on a Frame can't fail, and an unknown glyph is skipped.
    if right {
        let _ = font.render_aligned(s, at, base, HorizontalAlignment::Right, color, f);
    } else {
        let _ = font.render(s, at, base, color, f);
    }
}

/// How far `s` advances the pen.
fn width(font: &FontRenderer, s: &str) -> i32 {
    font.get_rendered_dimensions(s, Point::zero(), VerticalPosition::Top)
        .map_or(0, |d| d.advance.x)
}

/// The longest prefix of `s` that fits in `max` pixels.
fn fit(font: &FontRenderer, s: &str, max: i32) -> String {
    let fits = |t: &str| width(font, t) <= max;
    if fits(s) {
        return s.into();
    }
    let mut end = s.len();
    while end > 0 {
        end = s[..end].char_indices().last().map_or(0, |(i, _)| i);
        let t = s[..end].trim_end();
        if fits(t) {
            return t.into();
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ArrivalFrequency, TimeKind};
    use chrono::NaiveDate;
    use chrono_tz::America::Los_Angeles;

    /// 2026-11-30 14:00 PST.
    const NOW: i64 = 1_796_076_000;

    fn arrival<'a>(route: &'a str, headsign: &'a str, min: i64, dev: Option<i64>) -> Arrival<'a> {
        let t = NOW + min * 60;
        Arrival {
            stop_id: "1000",
            trip_id: "t",
            route_id: "r",
            route_name: route,
            route_color: None,
            route_text_color: None,
            headsign,
            service_date: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
            stop_sequence: 1,
            scheduled_arrival: t,
            scheduled_departure: t,
            predicted_arrival: dev.map(|d| t + d),
            predicted_departure: dev.map(|d| t + d),
            vehicle_id: None,
            stops_away: None,
            status: ArrivalStatus::Scheduled,
            kind: TimeKind::Departure,
            frequency: None,
        }
    }

    /// The frame as text, one character per pixel: `.` white, `#` black,
    /// `r` red.
    fn ascii(f: &Frame) -> String {
        let mut out = String::new();
        for y in 0..HEIGHT as i32 {
            for x in 0..WIDTH as i32 {
                out.push(match f.get(x, y) {
                    Ink::White => '.',
                    Ink::Black => '#',
                    Ink::Red => 'r',
                });
            }
            out.push('\n');
        }
        out
    }

    /// Compares `f` with `tests/golden/<name>.txt`. `UPDATE_GOLDEN=1`
    /// rewrites the file; a mismatch writes `<name>.actual.txt` beside it.
    fn golden(name: &str, f: &Frame) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
        let path = dir.join(alloc::format!("{name}.txt"));
        let got = ascii(f);
        if std::env::var_os("UPDATE_GOLDEN").is_some() {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &got).unwrap();
            return;
        }
        let want = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}; run with UPDATE_GOLDEN=1", path.display()));
        if got != want {
            let actual = dir.join(alloc::format!("{name}.actual.txt"));
            std::fs::write(&actual, &got).unwrap();
            panic!(
                "{name} differs from {}; see {}",
                path.display(),
                actual.display()
            );
        }
    }

    /// Two stops with every kind of row, and one with nothing coming.
    fn mixed_stops<'a>(one: &'a mut Vec<Arrival<'a>>, two: &'a [Arrival<'a>]) -> Board {
        let mut c = arrival("40", "Northgate", 9, None);
        c.status = ArrivalStatus::Canceled;
        let mut h = arrival("C Line", "Westwood Village", 12, None);
        h.frequency = Some(ArrivalFrequency {
            headway_secs: 600,
            exact_times: false,
            start_secs: 0,
        });
        one.extend([
            arrival(
                "C Line",
                "Downtown Seattle via Alaska Junction",
                3,
                Some(30),
            ),
            arrival("C Line", "Downtown Seattle", 8, Some(240)),
            c,
            h,
        ]);
        let none: &[Arrival<'_>] = &[];
        Board::new(
            &[
                ("Alaska Junction & California Ave SW", "1000", one),
                ("SLU (NB)", "2", two),
                ("Empty", "3", none),
            ],
            NOW,
            Los_Angeles,
            35,
        )
    }

    #[test]
    fn matches_the_golden_boards() {
        let mut one = Vec::new();
        let two = [arrival("RapidRide H", "Burien Transit Center", 6, None)];
        let board = mixed_stops(&mut one, &two);
        golden("screen_mixed", &board.draw(NOW + 60, false));
        golden("screen_mixed_flipped", &board.draw(NOW + 60, true));

        // One stop, one route: every line goes to it.
        let many: Vec<_> = (0..9)
            .map(|i| arrival("7", "Rainier Beach", i * 4 + 1, Some(20)))
            .collect();
        let board = Board::new(&[("3rd Ave & Pike St", "431", &many)], NOW, Los_Angeles, 35);
        golden("screen_one_route", &board.draw(NOW, false));

        // More titles than fit.
        let a = [arrival("7", "x", 3, None)];
        let stops: Vec<(&str, &str, &[Arrival<'_>])> =
            (0..12).map(|_| ("Stop", "1", &a[..])).collect();
        golden(
            "screen_overflow",
            &Board::new(&stops, NOW, Los_Angeles, 35).draw(NOW, false),
        );
    }

    #[test]
    fn pixels_land_where_adafruit_puts_them() {
        let mut f = Frame::new(false);
        // Top-left pixel: the last gate line, first byte, top bit.
        f.set(0, 0, Ink::Black);
        assert_eq!(f.black_plane()[249 * STRIDE], 0x7F);
        // Bottom-right: the first gate line, byte 15, bit 1 (y = 121).
        f.set(249, 121, Ink::Red);
        assert_eq!(f.red_plane()[15], 0x40);
        assert_eq!(
            f.black_plane()[15],
            0xFF,
            "red leaves the black plane white"
        );
        assert_eq!(
            (f.get(0, 0), f.get(249, 121), f.get(5, 5)),
            (Ink::Black, Ink::Red, Ink::White)
        );
        f.set(0, 0, Ink::White);
        assert_eq!(f.black_plane()[249 * STRIDE], 0xFF);
    }

    #[test]
    fn flipping_turns_the_screen_upside_down() {
        let mut f = Frame::new(true);
        f.set(0, 0, Ink::Black);
        assert_eq!(f.black_plane()[15], 0xBF);
        assert_eq!(f.get(0, 0), Ink::Black);
    }

    #[test]
    fn rows_show_clock_times_and_mark_late_and_canceled_in_red() {
        let on_time = row(&arrival("7", "Rainier Beach", 5, Some(30)), Los_Angeles);
        assert_eq!(
            (on_time.time.as_str(), on_time.ink, on_time.live),
            ("2:05", Ink::Black, true)
        );
        let late = row(&arrival("7", "x", 5, Some(180)), Los_Angeles);
        assert_eq!((late.time.as_str(), late.ink), ("2:08", Ink::Red));
        let scheduled = row(&arrival("7", "x", 5, None), Los_Angeles);
        assert_eq!((scheduled.ink, scheduled.live), (Ink::Black, false));
        let mut c = arrival("7", "x", 5, None);
        c.status = ArrivalStatus::Canceled;
        assert_eq!(row(&c, Los_Angeles).time, "canceled");
        let mut h = arrival("7", "x", 5, None);
        h.frequency = Some(ArrivalFrequency {
            headway_secs: 600,
            exact_times: false,
            start_secs: 0,
        });
        assert_eq!(row(&h, Los_Angeles).time, "~2:05");
    }

    #[test]
    fn shares_rows_among_stops_and_drops_departed_buses() {
        let a: Vec<_> = (0..8).map(|i| arrival("A", "x", i * 4 - 2, None)).collect();
        let b = [arrival("B", "y", 3, None)];
        let board = Board::new(
            &[("One", "1", &a), ("Two", "2", &b), ("Three", "3", &[])],
            NOW,
            Los_Angeles,
            35,
        );
        // Three titles leave 5 lines; Three's note takes one, Two needs one.
        assert_eq!(rows_that_fit(3), 5);
        let counts: Vec<_> = board.sections.iter().map(|s| s.rows.len()).collect();
        assert_eq!(counts, [3, 1, 0]);
        // The bus that left two minutes ago is gone.
        assert_eq!(board.sections[0].rows[0].time, "2:02");
        assert!(board.sections[2].empty.is_some());
    }

    #[test]
    fn more_stops_than_fit_dont_overflow() {
        assert_eq!(rows_that_fit(8), 0);
        assert_eq!(rows_that_fit(20), 0);
        let stops: Vec<(&str, &str, &[Arrival<'_>])> = vec![("S", "1", &[]); 12];
        let board = Board::new(&stops, NOW, Los_Angeles, 35);
        assert!(board.sections.iter().all(|s| s.rows.is_empty()));
        board.draw(NOW, false);
    }

    #[test]
    fn notes_take_turns_with_rows_and_stay_off_the_footer() {
        let a = [arrival("A", "x", 3, None)];
        let none: &[Arrival<'_>] = &[];
        // Six titles leave two lines, for the first two stops.
        let stops = [
            ("S1", "1", none),
            ("S2", "2", &a[..]),
            ("S3", "3", none),
            ("S4", "4", &a[..]),
            ("S5", "5", none),
            ("S6", "6", &a[..]),
        ];
        let board = Board::new(&stops, NOW, Los_Angeles, 35);
        let lines: usize = board
            .sections
            .iter()
            .map(|s| s.rows.len() + usize::from(s.empty.is_some()))
            .sum();
        assert_eq!(lines, rows_that_fit(6));
        assert!(board.sections[0].empty.is_some() && board.sections[1].rows.len() == 1);
        // Nothing but the footer text below the body.
        let f = Board::new(&[("S", "1", none); 12], NOW, Los_Angeles, 35).draw(NOW, false);
        let body = (HEIGHT - FOOTER_H) as i32;
        assert!((body..HEIGHT as i32).all(|y| f.get(WIDTH as i32 / 2, y) == Ink::White));
    }

    #[test]
    fn fits_text_to_a_width() {
        let f = &REGULAR;
        let s = "Downtown Seattle via Rainier Ave S";
        let cut = fit(f, s, 80);
        assert!(s.starts_with(&cut) && cut.len() < s.len() && !cut.is_empty());
        assert_eq!(fit(f, "Short", 200), "Short");
    }

    #[test]
    fn draws_titles_and_late_times() {
        let a = [arrival("7", "Rainier Beach", 5, Some(240))];
        let board = Board::new(&[("Pine St & 4th Ave", "1000", &a)], NOW, Los_Angeles, 35);
        let f = board.draw(NOW, false);
        // The title bar is black, and the late time put red at the right.
        assert_eq!(f.get(WIDTH as i32 - 1, 1), Ink::Black);
        let red = (200..WIDTH as i32).any(|x| (12..25).any(|y| f.get(x, y) == Ink::Red));
        assert!(red);
    }
}
