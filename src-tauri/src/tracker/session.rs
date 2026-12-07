//! The session state machine (SPEC §4.1, §4.2). It turns observations
//! (foreground app, last input time, lock, sleep, pause) into time records:
//! *active* sessions and *idle* periods.
//!
//! Pure logic: no Windows calls and no I/O, so every rule here is unit-tested.
//!
//! Rules:
//! - One open record at a time: either an active session or an idle period.
//! - After `idle_threshold` seconds without input, the active session is cut
//!   back to the moment of the last input and an idle period starts there.
//!   Fullscreen windows (games, videos) never go idle.
//! - Lock, sleep and pause close everything; nothing is recorded meanwhile.
//! - A jump of more than `max_gap` seconds between observations (sleep we
//!   didn't hear about, clock changes) closes records at the last observation.
//! - Records never cross a day boundary: they are split there.

use super::day::DayBoundaries;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    Active,
    Idle,
}

/// A stretch of time attributed to one app. `id` is unique per tracker run and
/// lets the writer update a row it already saved while the record was open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: u64,
    pub kind: RecordKind,
    pub app: String,
    pub start: i64,
    pub end: i64,
}

/// What stops tracking. Several can be true at once (paused *and* locked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Paused,
    Locked,
    Suspended,
}

/// One tick's worth of observations.
#[derive(Clone, Copy, Debug)]
pub struct Observation<'a> {
    /// Exe path of the foreground app, or `None` for desktop/taskbar/ignored.
    pub app: Option<&'a str>,
    /// Unix time of the last keyboard or mouse input.
    pub last_input: i64,
    pub fullscreen: bool,
}

#[derive(Debug)]
struct Open {
    id: u64,
    app: String,
    start: i64,
}

pub struct SessionTracker<B> {
    days: B,
    idle_threshold: i64,
    max_gap: i64,
    next_id: u64,
    foreground: Option<String>,
    active: Option<Open>,
    idle: Option<Open>,
    paused: bool,
    locked: bool,
    suspended: bool,
    last_seen: Option<i64>,
    next_boundary: Option<i64>,
    last_fullscreen: Option<i64>,
    finished: Vec<Record>,
}

impl<B: DayBoundaries> SessionTracker<B> {
    pub fn new(days: B, idle_threshold: i64, max_gap: i64) -> Self {
        Self {
            days,
            idle_threshold,
            max_gap,
            next_id: 1,
            foreground: None,
            active: None,
            idle: None,
            paused: false,
            locked: false,
            suspended: false,
            last_seen: None,
            next_boundary: None,
            last_fullscreen: None,
            finished: Vec::new(),
        }
    }

    /// Changes the idle timeout from the next observation on.
    pub fn set_idle_threshold(&mut self, seconds: i64) {
        self.idle_threshold = seconds;
    }

    /// The regular 1-second observation.
    pub fn tick(&mut self, now: i64, obs: Observation<'_>) {
        self.advance(now);
        self.set_foreground(now, obs.app);
        if obs.fullscreen {
            self.last_fullscreen = Some(now);
        }
        if self.is_blocked() {
            return;
        }

        let input_age = now - obs.last_input;
        let idle_now = !obs.fullscreen && input_age >= self.idle_threshold;

        if idle_now {
            if self.idle.is_some() {
                return;
            }
            if let Some(active) = self.active.take() {
                // Trim back to the last input, but never before the session
                // started or before a moment we saw a fullscreen window.
                let floor = active.start.max(self.last_fullscreen.unwrap_or(i64::MIN));
                let at = obs.last_input.max(floor).min(now);
                let app = active.app.clone();
                self.finish(active, RecordKind::Active, at);
                self.idle = Some(Open {
                    id: self.alloc_id(),
                    app,
                    start: at,
                });
            } else if let Some(app) = self.foreground.clone() {
                self.idle = Some(Open {
                    id: self.alloc_id(),
                    app,
                    start: now,
                });
            }
        } else if let Some(idle) = self.idle.take() {
            // Input came back (or a fullscreen window appeared).
            let resumed = if input_age < self.idle_threshold {
                obs.last_input
            } else {
                now
            };
            let at = resumed.max(idle.start).min(now);
            self.finish(idle, RecordKind::Idle, at);
            self.start_active(at);
        } else if self.active.is_none() {
            self.start_active(now);
        }
    }

    /// A foreground change reported by the Windows hook, between ticks.
    pub fn foreground_changed(&mut self, now: i64, app: Option<&str>) {
        self.advance(now);
        self.set_foreground(now, app);
    }

    pub fn set_blocked(&mut self, now: i64, block: Block, on: bool) {
        self.advance(now);
        let was_blocked = self.is_blocked();
        match block {
            Block::Paused => self.paused = on,
            Block::Locked => self.locked = on,
            Block::Suspended => self.suspended = on,
        }
        match (was_blocked, self.is_blocked()) {
            (false, true) => self.close_all(now),
            (true, false) => self.start_active(now),
            _ => {}
        }
    }

    /// Closes everything at `now`, e.g. on shutdown or logoff.
    pub fn end_all(&mut self, now: i64) {
        self.advance(now);
        self.close_all(now);
    }

    /// Records closed since the last call. Zero-length records are included on
    /// purpose: an earlier flush may have saved them while open, and the writer
    /// needs to know to delete them.
    pub fn take_finished(&mut self) -> Vec<Record> {
        std::mem::take(&mut self.finished)
    }

    /// Snapshots of the still-open records, as if they ended at `now`.
    pub fn open_records(&self, now: i64) -> Vec<Record> {
        let snapshot = |open: &Open, kind| Record {
            id: open.id,
            kind,
            app: open.app.clone(),
            start: open.start,
            end: now.max(open.start),
        };
        self.active
            .iter()
            .map(|o| snapshot(o, RecordKind::Active))
            .chain(self.idle.iter().map(|o| snapshot(o, RecordKind::Idle)))
            .collect()
    }

    pub fn foreground(&self) -> Option<&str> {
        self.foreground.as_deref()
    }

    pub fn is_idle(&self) -> bool {
        self.idle.is_some()
    }

    fn is_blocked(&self) -> bool {
        self.paused || self.locked || self.suspended
    }

    /// Runs before every input: the gap guard and day-boundary splitting.
    fn advance(&mut self, now: i64) {
        if let Some(last) = self.last_seen
            && (now < last || now - last > self.max_gap)
        {
            log::debug!(
                "time jumped by {}s; closing records at the last tick",
                now - last
            );
            self.close_all(last);
            self.last_fullscreen = None;
            self.next_boundary = None;
        }
        loop {
            let boundary = *self
                .next_boundary
                .get_or_insert_with(|| self.days.next_boundary(now));
            if now < boundary {
                break;
            }
            self.cut(boundary);
            let next = self.days.next_boundary(boundary);
            self.next_boundary = Some(if next > boundary {
                next
            } else {
                boundary + 86_400
            });
        }
        self.last_seen = Some(now);
    }

    fn set_foreground(&mut self, now: i64, app: Option<&str>) {
        if self.foreground.as_deref() == app {
            return;
        }
        self.foreground = app.map(str::to_owned);
        // While idle, the idle period keeps going until input returns; it stays
        // attributed to the app that was in front when it started.
        if self.idle.is_some() || self.is_blocked() {
            return;
        }
        if let Some(active) = self.active.take() {
            self.finish(active, RecordKind::Active, now);
        }
        self.start_active(now);
    }

    fn start_active(&mut self, at: i64) {
        if self.is_blocked() || self.idle.is_some() || self.active.is_some() {
            return;
        }
        if let Some(app) = self.foreground.clone() {
            self.active = Some(Open {
                id: self.alloc_id(),
                app,
                start: at,
            });
        }
    }

    /// Splits open records at a day boundary: close at `at`, reopen from `at`.
    fn cut(&mut self, at: i64) {
        if let Some(active) = self.active.take_if(|a| a.start < at) {
            let app = active.app.clone();
            self.finish(active, RecordKind::Active, at);
            self.active = Some(Open {
                id: self.alloc_id(),
                app,
                start: at,
            });
        }
        if let Some(idle) = self.idle.take_if(|i| i.start < at) {
            let app = idle.app.clone();
            self.finish(idle, RecordKind::Idle, at);
            self.idle = Some(Open {
                id: self.alloc_id(),
                app,
                start: at,
            });
        }
    }

    fn close_all(&mut self, at: i64) {
        if let Some(active) = self.active.take() {
            self.finish(active, RecordKind::Active, at);
        }
        if let Some(idle) = self.idle.take() {
            self.finish(idle, RecordKind::Idle, at);
        }
    }

    fn finish(&mut self, open: Open, kind: RecordKind, at: i64) {
        self.finished.push(Record {
            id: open.id,
            kind,
            start: open.start,
            end: at.max(open.start),
            app: open.app,
        });
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::day::DayClock;
    use crate::tracker::day::tests::{UtcZone, utc};
    use RecordKind::{Active, Idle};
    use chrono::NaiveTime;

    const IDLE: i64 = 300;

    struct NoBoundaries;
    impl DayBoundaries for NoBoundaries {
        fn next_boundary(&self, _ts: i64) -> i64 {
            i64::MAX
        }
    }

    fn tracker() -> SessionTracker<NoBoundaries> {
        SessionTracker::new(NoBoundaries, IDLE, 60)
    }

    /// Ticks once per second over `from..=to`. `input(t)` gives the last input time at `t`.
    fn ticks<B: DayBoundaries>(
        t: &mut SessionTracker<B>,
        from: i64,
        to: i64,
        app: Option<&str>,
        input: impl Fn(i64) -> i64,
    ) {
        for now in from..=to {
            t.tick(
                now,
                Observation {
                    app,
                    last_input: input(now),
                    fullscreen: false,
                },
            );
        }
    }

    /// (kind, app, start, end) of every finished record with a duration.
    fn finished<B: DayBoundaries>(
        t: &mut SessionTracker<B>,
    ) -> Vec<(RecordKind, String, i64, i64)> {
        t.take_finished()
            .into_iter()
            .filter(|r| r.end > r.start)
            .map(|r| (r.kind, r.app, r.start, r.end))
            .collect()
    }

    fn open<B: DayBoundaries>(t: &SessionTracker<B>, now: i64) -> Vec<(RecordKind, String, i64)> {
        t.open_records(now)
            .into_iter()
            .map(|r| (r.kind, r.app, r.start))
            .collect()
    }

    fn rec(kind: RecordKind, app: &str, start: i64, end: i64) -> (RecordKind, String, i64, i64) {
        (kind, app.to_owned(), start, end)
    }

    #[test]
    fn switching_apps_closes_the_previous_session() {
        let mut t = tracker();
        ticks(&mut t, 0, 100, Some("a.exe"), |now| now);
        t.foreground_changed(100, Some("b.exe"));
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 100)]);
        assert_eq!(open(&t, 150), vec![(Active, "b.exe".to_owned(), 100)]);
    }

    #[test]
    fn idle_time_is_trimmed_back_to_the_last_input() {
        let mut t = tracker();
        ticks(&mut t, 0, 10, Some("a.exe"), |now| now);
        // No input after t=10; idle is detected at t=310.
        ticks(&mut t, 11, 310, Some("a.exe"), |_| 10);
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 10)]);
        assert_eq!(open(&t, 310), vec![(Idle, "a.exe".to_owned(), 10)]);

        // Input returns at t=395.
        ticks(&mut t, 311, 400, Some("a.exe"), |now| {
            if now >= 395 { 395 } else { 10 }
        });
        assert_eq!(finished(&mut t), vec![rec(Idle, "a.exe", 10, 395)]);
        assert_eq!(open(&t, 400), vec![(Active, "a.exe".to_owned(), 395)]);
    }

    #[test]
    fn short_pauses_without_input_still_count_as_active() {
        let mut t = tracker();
        ticks(&mut t, 0, 299, Some("a.exe"), |_| 0);
        assert!(finished(&mut t).is_empty());
        assert_eq!(open(&t, 299), vec![(Active, "a.exe".to_owned(), 0)]);
    }

    #[test]
    fn fullscreen_never_goes_idle_and_its_time_is_kept() {
        let mut t = tracker();
        for now in 0..=1000 {
            t.tick(
                now,
                Observation {
                    app: Some("game.exe"),
                    last_input: 0,
                    fullscreen: true,
                },
            );
        }
        assert!(!t.is_idle());
        // Leaving fullscreen without touching anything: idle starts from the
        // last fullscreen moment, not from the last input 1000 s ago.
        t.tick(
            1001,
            Observation {
                app: Some("game.exe"),
                last_input: 0,
                fullscreen: false,
            },
        );
        assert_eq!(finished(&mut t), vec![rec(Active, "game.exe", 0, 1000)]);
        assert_eq!(open(&t, 1001), vec![(Idle, "game.exe".to_owned(), 1000)]);
    }

    #[test]
    fn switching_apps_while_idle_keeps_the_idle_period_until_input() {
        let mut t = tracker();
        ticks(&mut t, 0, 400, Some("a.exe"), |_| 0);
        t.foreground_changed(401, Some("b.exe"));
        assert!(t.is_idle());
        ticks(&mut t, 402, 410, Some("b.exe"), |now| now);
        assert_eq!(finished(&mut t), vec![rec(Idle, "a.exe", 0, 402)]);
        assert_eq!(open(&t, 410), vec![(Active, "b.exe".to_owned(), 402)]);
    }

    #[test]
    fn gap_longer_than_a_minute_closes_at_the_last_tick() {
        let mut t = tracker();
        ticks(&mut t, 0, 100, Some("a.exe"), |now| now);
        // Slept from 100 to 1000 without a suspend event.
        ticks(&mut t, 1000, 1010, Some("a.exe"), |now| now);
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 100)]);
        assert_eq!(open(&t, 1010), vec![(Active, "a.exe".to_owned(), 1000)]);
    }

    #[test]
    fn clock_going_backwards_closes_at_the_last_tick() {
        let mut t = tracker();
        ticks(&mut t, 0, 100, Some("a.exe"), |now| now);
        t.tick(
            50,
            Observation {
                app: Some("a.exe"),
                last_input: 50,
                fullscreen: false,
            },
        );
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 100)]);
        assert_eq!(open(&t, 50), vec![(Active, "a.exe".to_owned(), 50)]);
    }

    #[test]
    fn lock_stops_tracking_and_unlock_resumes() {
        let mut t = tracker();
        ticks(&mut t, 0, 100, Some("a.exe"), |now| now);
        t.set_blocked(100, Block::Locked, true);
        ticks(&mut t, 101, 200, None, |now| now);
        t.set_blocked(200, Block::Locked, false);
        t.foreground_changed(200, Some("a.exe"));
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 100)]);
        assert_eq!(open(&t, 210), vec![(Active, "a.exe".to_owned(), 200)]);
    }

    #[test]
    fn pause_stops_tracking_until_resumed() {
        let mut t = tracker();
        ticks(&mut t, 0, 50, Some("a.exe"), |now| now);
        t.set_blocked(50, Block::Paused, true);
        ticks(&mut t, 51, 80, Some("a.exe"), |now| now);
        assert!(open(&t, 80).is_empty());
        t.set_blocked(80, Block::Paused, false);
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 50)]);
        assert_eq!(open(&t, 90), vec![(Active, "a.exe".to_owned(), 80)]);
    }

    #[test]
    fn overlapping_blocks_resume_only_when_all_are_cleared() {
        let mut t = tracker();
        ticks(&mut t, 0, 10, Some("a.exe"), |now| now);
        t.set_blocked(10, Block::Paused, true);
        t.set_blocked(20, Block::Locked, true);
        t.set_blocked(30, Block::Paused, false);
        assert!(open(&t, 30).is_empty());
        t.set_blocked(40, Block::Locked, false);
        assert_eq!(open(&t, 40), vec![(Active, "a.exe".to_owned(), 40)]);
    }

    #[test]
    fn ignored_foreground_closes_the_session() {
        let mut t = tracker();
        ticks(&mut t, 0, 50, Some("a.exe"), |now| now);
        t.foreground_changed(50, None);
        assert_eq!(finished(&mut t), vec![rec(Active, "a.exe", 0, 50)]);
        assert!(open(&t, 60).is_empty());
    }

    #[test]
    fn sessions_are_split_at_the_day_boundary() {
        let reset = NaiveTime::from_hms_opt(4, 0, 0).unwrap();
        let mut t = SessionTracker::new(DayClock::new(UtcZone, reset), IDLE, 60);
        let before = utc(2026, 12, 8, 3, 59);
        let boundary = utc(2026, 12, 8, 4, 0);
        ticks(&mut t, before, boundary + 60, Some("a.exe"), |now| now);
        assert_eq!(
            finished(&mut t),
            vec![rec(Active, "a.exe", before, boundary)]
        );
        assert_eq!(
            open(&t, boundary + 60),
            vec![(Active, "a.exe".to_owned(), boundary)]
        );
    }

    #[test]
    fn idle_periods_are_split_at_the_day_boundary_too() {
        let reset = NaiveTime::from_hms_opt(0, 0, 0).unwrap();
        let mut t = SessionTracker::new(DayClock::new(UtcZone, reset), IDLE, 60);
        let start = utc(2026, 12, 7, 23, 50);
        let midnight = utc(2026, 12, 8, 0, 0);
        ticks(&mut t, start, midnight + 30, Some("a.exe"), |_| start);
        assert_eq!(finished(&mut t), vec![rec(Idle, "a.exe", start, midnight)]);
        assert_eq!(
            open(&t, midnight + 30),
            vec![(Idle, "a.exe".to_owned(), midnight)]
        );
    }

    #[test]
    fn zero_length_records_are_still_reported_for_cleanup() {
        let mut t = tracker();
        t.tick(
            0,
            Observation {
                app: Some("a.exe"),
                last_input: 0,
                fullscreen: false,
            },
        );
        t.foreground_changed(0, Some("b.exe"));
        let all = t.take_finished();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].start, all[0].end);
    }
}
