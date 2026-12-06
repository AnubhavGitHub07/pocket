//! What `main.rs` needs from a board's display. Each board module
//! (`board_*.rs`) implements this for its display and returns it from
//! `setup`; see `docs/adapting.md` for adding one.

use oba_pocket_core::{Arrival, Index};

pub trait Display {
    /// What [`prepare`](Self::prepare) hands to [`show`](Self::show): built
    /// while the poll's arrivals are alive, shown after they (and the
    /// poll's real-time data) are freed, so the two never take memory at
    /// once. A display that can't refresh yet returns nothing here (an
    /// `Option`), to build nothing.
    type Pending;

    /// Says what the board is doing before the first arrivals ("Joining
    /// Wi-Fi"). A display too slow to bother can ignore it.
    fn status(&mut self, text: &str);

    /// Says setup failed for good ("Clock failed"): the board shows no
    /// arrivals after this. By default, the same as a status.
    fn failed(&mut self, text: &str) {
        self.status(text);
    }

    /// Builds what to show from a poll's arrivals for `index`'s stops, as
    /// [`arrivals::for_stops`](oba_pocket_core::arrivals::for_stops) returns
    /// them at `now`.
    fn prepare(
        &mut self,
        index: &Index,
        per_stop: &[Vec<Arrival<'_>>],
        now: i64,
        minutes_after: u32,
    ) -> Self::Pending;

    /// Shows what `prepare` built. May block (an e-ink refresh takes ~15 s).
    fn show(&mut self, pending: Self::Pending, now: i64);
}
