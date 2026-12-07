//! Day boundaries (SPEC §4.4). A ScreenGlance "day" runs from the reset time
//! (default 00:00, user-configurable, e.g. 04:00) to the same time on the next
//! calendar day. Days can be 23 or 25 hours long around daylight-saving changes.

use chrono::{
    DateTime, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone,
};

/// Converts between Unix timestamps and local wall-clock time.
///
/// It's a trait (Rust's version of an interface) so tests can swap in a fake
/// time zone with daylight saving instead of depending on the machine's zone.
pub trait LocalZone {
    fn local_time(&self, ts: i64) -> NaiveDateTime;
    /// Wall-clock time → Unix timestamp. A time skipped by a spring-forward jump
    /// resolves to the first valid instant after it; a time that happens twice
    /// (fall-back) resolves to the earlier one.
    fn timestamp_of(&self, local: NaiveDateTime) -> i64;
}

/// The Windows time zone, via chrono's `Local`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemZone;

impl LocalZone for SystemZone {
    fn local_time(&self, ts: i64) -> NaiveDateTime {
        match Local.timestamp_opt(ts, 0) {
            LocalResult::Single(dt) | LocalResult::Ambiguous(dt, _) => dt.naive_local(),
            LocalResult::None => utc_naive(ts),
        }
    }

    fn timestamp_of(&self, local: NaiveDateTime) -> i64 {
        resolve_local(local, |candidate| {
            match Local.from_local_datetime(&candidate) {
                LocalResult::Single(dt) | LocalResult::Ambiguous(dt, _) => Some(dt.timestamp()),
                LocalResult::None => None,
            }
        })
    }
}

fn utc_naive(ts: i64) -> NaiveDateTime {
    DateTime::from_timestamp(ts, 0)
        .map(|dt| dt.naive_utc())
        .unwrap_or_default()
}

/// Shared handling for wall-clock times that don't exist (DST gaps): step
/// forward 15 minutes at a time, up to 3 hours, until one resolves.
fn resolve_local(local: NaiveDateTime, resolve: impl Fn(NaiveDateTime) -> Option<i64>) -> i64 {
    (0..=12)
        .find_map(|step| resolve(local + Duration::minutes(15 * step)))
        .unwrap_or_else(|| local.and_utc().timestamp())
}

/// Parses a reset time such as `"04:00"`.
pub fn parse_reset(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value.trim(), "%H:%M").ok()
}

/// Anything that can say when the current day ends. The session tracker only
/// needs this one question answered, which keeps its tests simple.
pub trait DayBoundaries {
    /// The first day boundary strictly after `ts`.
    fn next_boundary(&self, ts: i64) -> i64;
}

/// Day arithmetic for one time zone and reset time.
#[derive(Clone, Copy, Debug)]
pub struct DayClock<Z> {
    zone: Z,
    reset: NaiveTime,
}

impl<Z: LocalZone> DayClock<Z> {
    pub fn new(zone: Z, reset: NaiveTime) -> Self {
        Self { zone, reset }
    }

    /// The day `ts` belongs to. With a 04:00 reset, 03:59 on the 8th belongs to the 7th.
    pub fn day_of(&self, ts: i64) -> NaiveDate {
        let local = self.zone.local_time(ts);
        if local.time() < self.reset {
            local.date().pred_opt().unwrap_or(local.date())
        } else {
            local.date()
        }
    }

    /// When each day starts (e.g. 04:00).
    pub fn reset(&self) -> NaiveTime {
        self.reset
    }

    pub fn zone(&self) -> &Z {
        &self.zone
    }

    /// When `day` starts, as a Unix timestamp.
    pub fn day_start(&self, day: NaiveDate) -> i64 {
        self.zone.timestamp_of(day.and_time(self.reset))
    }

    /// `[start, end)` of `day` as Unix timestamps.
    pub fn day_range(&self, day: NaiveDate) -> (i64, i64) {
        let next = day.succ_opt().unwrap_or(day);
        (self.day_start(day), self.day_start(next))
    }
}

impl<Z: LocalZone> DayBoundaries for DayClock<Z> {
    fn next_boundary(&self, ts: i64) -> i64 {
        let (_, end) = self.day_range(self.day_of(ts));
        // Guard against a zone that misbehaves: always move forward.
        if end > ts { end } else { ts + 86_400 }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// UTC, for tests that don't care about time zones.
    #[derive(Clone, Copy)]
    pub(crate) struct UtcZone;

    impl LocalZone for UtcZone {
        fn local_time(&self, ts: i64) -> NaiveDateTime {
            utc_naive(ts)
        }
        fn timestamp_of(&self, local: NaiveDateTime) -> i64 {
            local.and_utc().timestamp()
        }
    }

    /// Central European Time with the 2026 EU daylight-saving dates:
    /// UTC+1, or UTC+2 from 29 March 01:00 UTC to 25 October 01:00 UTC.
    struct FakeCet;

    fn dst_start() -> i64 {
        utc(2026, 3, 29, 1, 0)
    }
    fn dst_end() -> i64 {
        utc(2026, 10, 25, 1, 0)
    }
    fn offset(ts: i64) -> i64 {
        if (dst_start()..dst_end()).contains(&ts) {
            7200
        } else {
            3600
        }
    }

    impl LocalZone for FakeCet {
        fn local_time(&self, ts: i64) -> NaiveDateTime {
            utc_naive(ts + offset(ts))
        }
        fn timestamp_of(&self, local: NaiveDateTime) -> i64 {
            resolve_local(local, |candidate| {
                let wall = candidate.and_utc().timestamp();
                [wall - 7200, wall - 3600]
                    .into_iter()
                    .find(|&ts| ts + offset(ts) == wall)
            })
        }
    }

    pub(crate) fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        date(y, m, d)
            .and_hms_opt(h, min, 0)
            .unwrap()
            .and_utc()
            .timestamp()
    }
    pub(crate) fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }
    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn midnight_reset_assigns_calendar_days() {
        let clock = DayClock::new(UtcZone, at(0, 0));
        assert_eq!(clock.day_of(utc(2026, 12, 7, 23, 59)), date(2026, 12, 7));
        assert_eq!(clock.day_of(utc(2026, 12, 8, 0, 0)), date(2026, 12, 8));
    }

    #[test]
    fn early_morning_belongs_to_previous_day_with_4am_reset() {
        let clock = DayClock::new(UtcZone, at(4, 0));
        assert_eq!(clock.day_of(utc(2026, 12, 8, 3, 59)), date(2026, 12, 7));
        assert_eq!(clock.day_of(utc(2026, 12, 8, 4, 0)), date(2026, 12, 8));
        assert_eq!(
            clock.day_range(date(2026, 12, 7)),
            (utc(2026, 12, 7, 4, 0), utc(2026, 12, 8, 4, 0))
        );
    }

    #[test]
    fn next_boundary_is_the_end_of_the_current_day() {
        let clock = DayClock::new(UtcZone, at(4, 0));
        assert_eq!(
            clock.next_boundary(utc(2026, 12, 8, 3, 0)),
            utc(2026, 12, 8, 4, 0)
        );
        assert_eq!(
            clock.next_boundary(utc(2026, 12, 8, 4, 0)),
            utc(2026, 12, 9, 4, 0)
        );
    }

    #[test]
    fn spring_forward_day_is_23_hours() {
        let clock = DayClock::new(FakeCet, at(0, 0));
        let (start, end) = clock.day_range(date(2026, 3, 29));
        assert_eq!(end - start, 23 * 3600);
    }

    #[test]
    fn fall_back_day_is_25_hours() {
        let clock = DayClock::new(FakeCet, at(0, 0));
        let (start, end) = clock.day_range(date(2026, 10, 25));
        assert_eq!(end - start, 25 * 3600);
    }

    #[test]
    fn reset_time_inside_dst_gap_moves_to_end_of_gap() {
        // 02:30 doesn't exist on 29 March (clocks jump 02:00 → 03:00), so the day
        // starts at 03:00 local, which is the moment of the jump.
        let clock = DayClock::new(FakeCet, at(2, 30));
        assert_eq!(clock.day_start(date(2026, 3, 29)), dst_start());
    }

    #[test]
    fn parses_reset_times() {
        assert_eq!(parse_reset("04:00"), Some(at(4, 0)));
        assert_eq!(parse_reset(" 23:30 "), Some(at(23, 30)));
        assert_eq!(parse_reset("4am"), None);
    }
}
