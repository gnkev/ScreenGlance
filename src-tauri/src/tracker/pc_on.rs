//! How long the PC was on: awake time, whatever is (or isn't) in front.
//! Idle and locked time count; sleep, shutdown and paused tracking don't.
//! It's a tally of its own and never changes the apps' screen time.
//!
//! Pure logic, like [`super::session`]: spans open and close on what the
//! tracker tells it, never cross a day boundary, and a time jump (sleep we
//! didn't hear about, clock change) closes the span at the last tick.

use super::day::DayBoundaries;

/// A stretch of time the PC was on. `id` is unique per tracker run, so the
/// writer can update the row it saved while the span was still open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnSpan {
    pub id: u64,
    pub start: i64,
    pub end: i64,
}

pub struct PcOnTracker<B> {
    days: B,
    max_gap: i64,
    next_id: u64,
    /// (id, start) of the open span.
    open: Option<(u64, i64)>,
    paused: bool,
    suspended: bool,
    last_seen: Option<i64>,
    next_boundary: Option<i64>,
    finished: Vec<OnSpan>,
}

impl<B: DayBoundaries> PcOnTracker<B> {
    pub fn new(days: B, max_gap: i64) -> Self {
        Self {
            days,
            max_gap,
            next_id: 1,
            open: None,
            paused: false,
            suspended: false,
            last_seen: None,
            next_boundary: None,
            finished: Vec::new(),
        }
    }

    /// The regular 1-second tick: opens a span if the PC counts as on.
    pub fn tick(&mut self, now: i64) {
        self.advance(now);
        self.open_if_counting(now);
    }

    pub fn set_paused(&mut self, now: i64, paused: bool) {
        self.advance(now);
        self.paused = paused;
        self.update(now);
    }

    pub fn set_suspended(&mut self, now: i64, suspended: bool) {
        self.advance(now);
        self.suspended = suspended;
        self.update(now);
    }

    /// Closes the open span, e.g. on shutdown or sign-out.
    pub fn end_all(&mut self, now: i64) {
        self.advance(now);
        self.close(now);
    }

    /// Spans closed since the last call (zero-length ones too: the writer
    /// may have saved them while open and needs to delete them).
    pub fn take_finished(&mut self) -> Vec<OnSpan> {
        std::mem::take(&mut self.finished)
    }

    /// The open span as if it ended at `now`.
    pub fn open_span(&self, now: i64) -> Option<OnSpan> {
        self.open.map(|(id, start)| OnSpan {
            id,
            start,
            end: now.max(start),
        })
    }

    fn counting(&self) -> bool {
        !self.paused && !self.suspended
    }

    fn update(&mut self, now: i64) {
        if self.counting() {
            self.open_if_counting(now);
        } else {
            self.close(now);
        }
    }

    fn open_if_counting(&mut self, now: i64) {
        if self.counting() && self.open.is_none() {
            let id = self.next_id;
            self.next_id += 1;
            self.open = Some((id, now));
        }
    }

    fn close(&mut self, at: i64) {
        if let Some((id, start)) = self.open.take() {
            self.finished.push(OnSpan {
                id,
                start,
                end: at.max(start),
            });
        }
    }

    /// The gap guard and day-boundary splitting, before every input.
    fn advance(&mut self, now: i64) {
        if let Some(last) = self.last_seen
            && (now < last || now - last > self.max_gap)
        {
            self.close(last);
            self.next_boundary = None;
        }
        loop {
            let boundary = *self
                .next_boundary
                .get_or_insert_with(|| self.days.next_boundary(now));
            if now < boundary {
                break;
            }
            if self.open.is_some_and(|(_, start)| start < boundary) {
                self.close(boundary);
                self.open_if_counting(boundary);
            }
            let next = self.days.next_boundary(boundary);
            self.next_boundary = Some(if next > boundary {
                next
            } else {
                boundary + 86_400
            });
        }
        self.last_seen = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::day::DayClock;
    use crate::tracker::day::tests::{UtcZone, utc};

    fn tracker() -> PcOnTracker<DayClock<UtcZone>> {
        PcOnTracker::new(DayClock::new(UtcZone, Default::default()), 30)
    }

    fn spans(t: &mut PcOnTracker<DayClock<UtcZone>>) -> Vec<(i64, i64)> {
        t.take_finished().iter().map(|s| (s.start, s.end)).collect()
    }

    #[test]
    fn counts_from_the_first_tick_until_sleep_and_again_after() {
        let mut t = tracker();
        let t0 = utc(2026, 3, 2, 9, 0);
        for s in 0..=10 {
            t.tick(t0 + s);
        }
        t.set_suspended(t0 + 10, true);
        t.tick(t0 + 20); // the tracker may tick once more before sleeping
        assert_eq!(spans(&mut t), vec![(t0, t0 + 10)]);
        assert_eq!(t.open_span(t0 + 20), None);

        t.set_suspended(t0 + 600, false);
        t.tick(t0 + 601);
        assert_eq!(t.open_span(t0 + 605).map(|s| s.start), Some(t0 + 600));
    }

    #[test]
    fn pausing_stops_the_count() {
        let mut t = tracker();
        let t0 = utc(2026, 3, 2, 9, 0);
        t.tick(t0);
        t.set_paused(t0 + 5, true);
        t.tick(t0 + 6);
        t.set_paused(t0 + 25, false);
        t.end_all(t0 + 28);
        assert_eq!(spans(&mut t), vec![(t0, t0 + 5), (t0 + 25, t0 + 28)]);
    }

    #[test]
    fn splits_at_midnight_and_closes_at_a_time_jump() {
        let mut t = tracker();
        let midnight = utc(2026, 3, 3, 0, 0);
        for s in (midnight - 4)..=(midnight + 3) {
            t.tick(s);
        }
        // An unannounced sleep: the next tick is an hour later.
        t.tick(midnight + 3600);
        assert_eq!(
            spans(&mut t),
            vec![(midnight - 4, midnight), (midnight, midnight + 3)]
        );
        assert_eq!(
            t.open_span(midnight + 3601).map(|s| s.start),
            Some(midnight + 3600)
        );
    }
}
