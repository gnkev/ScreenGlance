//! The numbers the daily message templates draw on, worked out from the
//! last two weeks of saved sessions. Hidden apps are left out everywhere.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Days, NaiveDate, NaiveTime, Timelike, Weekday};
use rusqlite::Connection;

use crate::db::limits as limit_db;
use crate::db::queries::{self, AppInfo};
use crate::limits::{DONE, Scope};
use crate::timeline::Span;
use crate::tracker::day::{DayClock, LocalZone};
use crate::tracker::session::RecordKind;

/// Days of history looked at, today included.
const HISTORY_DAYS: u64 = 15;
/// Sessions can start before the window they're counted in (late nights).
const LOOKBACK_SEC: i64 = 6 * 3600;
/// Late night: 10 PM to 4 AM, local time.
const LATE_START_HOUR: u32 = 22;
const LATE_END_HOUR: u32 = 4;
/// Time with one app in a night for it to count towards a streak.
const LATE_MIN_SEC: i64 = 10 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppStat {
    pub name: String,
    pub category: String,
    pub sec: i64,
}

/// Yesterday was the biggest day in a week for its top category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The category's most used app yesterday.
    pub top_app: AppStat,
    pub category_sec: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stats {
    pub weekday: Weekday,
    /// Active seconds today.
    pub today_total: i64,
    pub today_top: Option<AppStat>,
    pub yesterday_top: Option<AppStat>,
    pub record: Option<Record>,
    /// The app and how many nights running it was the late-night top app.
    pub late_streak: Option<(AppStat, u32)>,
    /// Today so far as a % of the usual by this time of day.
    pub vs_average: Option<i64>,
    /// This week's finished days vs the same days last week, in % (+ is more).
    pub week_change: Option<i64>,
    /// `None`: no limits applied yesterday (or no data). `Some(None)`: all
    /// kept. `Some(Some(name))`: this one ran out.
    pub limits_yesterday: Option<Option<String>>,
    /// Days since the first saved session (0 on the first day).
    pub days_tracked: i64,
}

/// `Weekday` has no default, so this is written out by hand.
impl Default for Stats {
    fn default() -> Self {
        Self {
            weekday: Weekday::Mon,
            today_total: 0,
            today_top: None,
            yesterday_top: None,
            record: None,
            late_streak: None,
            vs_average: None,
            week_change: None,
            limits_yesterday: None,
            days_tracked: 0,
        }
    }
}

/// Active seconds per app on each day.
type DayTotals = HashMap<NaiveDate, HashMap<i64, i64>>;

pub fn build<Z: LocalZone>(
    conn: &Connection,
    clock: &DayClock<Z>,
    now: i64,
) -> rusqlite::Result<Stats> {
    let today = clock.day_of(now);
    let yesterday = today - Days::new(1);
    let first = today - Days::new(HISTORY_DAYS - 1);
    let (today_start, _) = clock.day_range(today);

    let apps = queries::app_infos_by_id(conn)?;
    let hidden = queries::hidden_app_ids(conn)?;
    let spans: Vec<Span> = queries::spans_in_range(
        conn,
        RecordKind::Active,
        clock.day_start(first) - LOOKBACK_SEC,
        now + 1,
    )?
    .into_iter()
    .filter(|s| !hidden.contains(&s.app_id))
    .collect();

    // Per day per app, counting each session on the day it started (as the
    // rest of the app does), plus the same "so far by this time of day".
    let elapsed = now - today_start;
    let mut days: DayTotals = HashMap::new();
    let mut so_far: HashMap<NaiveDate, i64> = HashMap::new();
    for span in &spans {
        let day = clock.day_of(span.start);
        if day < first {
            continue;
        }
        *days.entry(day).or_default().entry(span.app_id).or_default() += span.end - span.start;
        let cutoff = clock.day_start(day) + elapsed;
        if span.start < cutoff {
            *so_far.entry(day).or_default() += span.end.min(cutoff) - span.start;
        }
    }

    let stat = |app_id: i64, sec: i64| {
        let app = apps.get(&app_id);
        AppStat {
            name: app.map(|a| a.display_name.clone()).unwrap_or_default(),
            category: app
                .map(|a| a.category.clone())
                .unwrap_or_else(|| "Other".into()),
            sec,
        }
    };
    let top = |day: NaiveDate| {
        let apps = days.get(&day)?;
        top_entry(apps).map(|(id, sec)| stat(id, sec))
    };

    let first_session: Option<i64> =
        conn.query_row("SELECT MIN(start_ts) FROM sessions", [], |row| row.get(0))?;
    let days_tracked = first_session
        .map(|ts| (today - clock.day_of(ts)).num_days().max(0))
        .unwrap_or(0);

    Ok(Stats {
        weekday: today.weekday(),
        today_total: day_total(&days, today),
        today_top: top(today),
        yesterday_top: top(yesterday),
        record: record(&days, &apps, yesterday).map(|(app_id, app_sec, category_sec)| Record {
            top_app: stat(app_id, app_sec),
            category_sec,
        }),
        late_streak: late_streak(&spans, clock.zone(), now)
            .map(|(app_id, sec, nights)| (stat(app_id, sec), nights)),
        vs_average: vs_average(&days, &so_far, today),
        week_change: week_change(&days, today),
        limits_yesterday: limits_yesterday(conn, &days, &apps, yesterday)?,
        days_tracked,
    })
}

fn day_total(days: &DayTotals, day: NaiveDate) -> i64 {
    days.get(&day).map(|apps| apps.values().sum()).unwrap_or(0)
}

/// The biggest entry; ties go to the lower id so the answer is stable.
fn top_entry<K: Copy + Ord>(totals: &HashMap<K, i64>) -> Option<(K, i64)> {
    totals
        .iter()
        .map(|(k, v)| (*k, *v))
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
}

fn category_totals<'a>(
    apps_on_day: &HashMap<i64, i64>,
    apps: &'a HashMap<i64, AppInfo>,
) -> HashMap<&'a str, i64> {
    let mut out = HashMap::new();
    for (id, sec) in apps_on_day {
        let category = apps.get(id).map(|a| a.category.as_str()).unwrap_or("Other");
        *out.entry(category).or_default() += sec;
    }
    out
}

/// Yesterday's top category (30 min or more), if it beat every one of the
/// 6 days before it, with at least 3 of those days tracked.
/// Returns (top app in it, that app's time, the category's time).
fn record(
    days: &DayTotals,
    apps: &HashMap<i64, AppInfo>,
    yesterday: NaiveDate,
) -> Option<(i64, i64, i64)> {
    let on_day = days.get(&yesterday)?;
    let (category, sec) = top_entry(&category_totals(on_day, apps))?;
    if sec < 30 * 60 {
        return None;
    }
    let before: Vec<i64> = (1..=6)
        .filter_map(|back| days.get(&(yesterday - Days::new(back))))
        .map(|day| {
            category_totals(day, apps)
                .get(category)
                .copied()
                .unwrap_or(0)
        })
        .collect();
    if before.len() < 3 || before.iter().any(|b| *b >= sec) {
        return None;
    }
    let in_category: HashMap<i64, i64> = on_day
        .iter()
        .filter(|(id, _)| apps.get(id).map(|a| a.category.as_str()).unwrap_or("Other") == category)
        .map(|(id, sec)| (*id, *sec))
        .collect();
    let (app_id, app_sec) = top_entry(&in_category)?;
    Some((app_id, app_sec, sec))
}

/// The same app topping 10 PM–4 AM (10 min or more) on consecutive nights.
/// At night the night under way must count; by day, the streak ends with
/// last night. Returns (app, its time on the latest night, nights).
fn late_streak<Z: LocalZone>(spans: &[Span], zone: &Z, now: i64) -> Option<(i64, i64, u32)> {
    let local = zone.local_time(now);
    // Nights are named by the date their evening falls on.
    let latest = if local.hour() >= LATE_START_HOUR {
        local.date()
    } else {
        local.date().pred_opt()?
    };
    let night_top = |evening: NaiveDate| {
        let start =
            zone.timestamp_of(evening.and_time(NaiveTime::from_hms_opt(LATE_START_HOUR, 0, 0)?));
        let morning = evening.succ_opt()?;
        let end =
            zone.timestamp_of(morning.and_time(NaiveTime::from_hms_opt(LATE_END_HOUR, 0, 0)?));
        let mut totals: HashMap<i64, i64> = HashMap::new();
        for span in spans {
            let sec = span.end.min(end) - span.start.max(start);
            if sec > 0 {
                *totals.entry(span.app_id).or_default() += sec;
            }
        }
        top_entry(&totals).filter(|(_, sec)| *sec >= LATE_MIN_SEC)
    };
    let (app_id, sec) = night_top(latest)?;
    let mut nights = 1;
    let mut evening = latest;
    while nights < 14 {
        evening = evening.pred_opt()?;
        match night_top(evening) {
            Some((id, _)) if id == app_id => nights += 1,
            _ => break,
        }
    }
    (nights >= 2).then_some((app_id, sec, nights))
}

/// Today so far vs the average of earlier days by the same time of day,
/// once there are 3 earlier days and the usual is 20 minutes or more.
fn vs_average(days: &DayTotals, so_far: &HashMap<NaiveDate, i64>, today: NaiveDate) -> Option<i64> {
    let earlier: Vec<i64> = days
        .keys()
        .filter(|day| **day < today)
        .map(|day| so_far.get(day).copied().unwrap_or(0))
        .collect();
    if earlier.len() < 3 {
        return None;
    }
    let usual = earlier.iter().sum::<i64>() / earlier.len() as i64;
    if usual < 20 * 60 {
        return None;
    }
    Some(so_far.get(&today).copied().unwrap_or(0) * 100 / usual)
}

/// Monday to yesterday vs the same days last week, from Wednesday on and
/// when last week had an hour or more.
fn week_change(days: &DayTotals, today: NaiveDate) -> Option<i64> {
    let done = u64::from(today.weekday().num_days_from_monday());
    if done < 2 {
        return None;
    }
    let total = |offset: u64| -> i64 {
        (1..=done)
            .map(|back| day_total(days, today - Days::new(back + offset)))
            .sum()
    };
    let (this, last) = (total(0), total(7));
    (last >= 3600).then(|| (this - last) * 100 / last)
}

/// How yesterday went for the limits that applied to it. A limit counts as
/// run out only if its 100% alert fired, so limits made today don't count
/// against yesterday.
fn limits_yesterday(
    conn: &Connection,
    days: &DayTotals,
    apps: &HashMap<i64, AppInfo>,
    yesterday: NaiveDate,
) -> rusqlite::Result<Option<Option<String>>> {
    if day_total(days, yesterday) < 30 * 60 {
        return Ok(None);
    }
    let limits: Vec<_> = limit_db::list(conn)?
        .into_iter()
        .filter(|l| l.applies_on(yesterday))
        .collect();
    if limits.is_empty() {
        return Ok(None);
    }
    let key = yesterday.format("%Y-%m-%d").to_string();
    let log = limit_db::day_log(conn, &key)?;
    let ran_out: HashSet<i64> = log
        .fired
        .iter()
        .filter(|(_, threshold)| *threshold == DONE)
        .map(|(id, _)| *id)
        .collect();
    if let Some(limit) = limits.iter().find(|l| ran_out.contains(&l.id)) {
        let name = match &limit.scope {
            Scope::App(id) => apps
                .get(id)
                .map(|a| a.display_name.clone())
                .unwrap_or_else(|| "app".into()),
            Scope::Category(category) => category.clone(),
            Scope::Total => "daily".into(),
        };
        return Ok(Some(Some(name)));
    }
    let categories: HashMap<i64, String> = apps
        .iter()
        .map(|(id, a)| (*id, a.category.clone()))
        .collect();
    let usage = days
        .get(&yesterday)
        .map(|day| {
            day.iter()
                .map(|(id, sec)| {
                    (
                        *id,
                        queries::Usage {
                            active_sec: *sec,
                            ..Default::default()
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let all_kept = limits
        .iter()
        .all(|l| l.used_sec(&usage, &categories) < log.limit_sec(l));
    Ok(all_kept.then_some(None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::limits::{EVERY_DAY, Limit};
    use crate::tracker::day::tests::UtcZone;
    use rusqlite::params;

    const H: i64 = 3600;

    fn clock() -> DayClock<UtcZone> {
        DayClock::new(UtcZone, NaiveTime::MIN)
    }

    fn date(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    /// Timestamp of December `d` at `hour` UTC.
    fn at(d: u32, hour: i64) -> i64 {
        clock().day_start(date(d)) + hour * H
    }

    fn app(conn: &Connection, exe: &str, name: &str, category: &str) -> i64 {
        let id = queries::get_or_create_app(conn, exe, 0).unwrap();
        conn.execute(
            "UPDATE apps SET display_name = ?1, category = ?2 WHERE id = ?3",
            params![name, category, id],
        )
        .unwrap();
        id
    }

    fn session(conn: &Connection, app_id: i64, start: i64, sec: i64) {
        conn.execute(
            "INSERT INTO sessions (app_id, start_ts, end_ts, active_sec) VALUES (?1, ?2, ?3, ?3 - ?2)",
            params![app_id, start, start + sec],
        )
        .unwrap();
    }

    #[test]
    fn empty_database_gives_quiet_stats() {
        let conn = open_in_memory().unwrap();
        let stats = build(&conn, &clock(), at(9, 10)).unwrap();
        assert_eq!(stats.weekday, Weekday::Wed);
        assert_eq!(stats.today_total, 0);
        assert_eq!(stats.today_top, None);
        assert_eq!(stats.vs_average, None);
        assert_eq!(stats.days_tracked, 0);
    }

    #[test]
    fn tops_records_and_hidden_apps() {
        let conn = open_in_memory().unwrap();
        let code = app(&conn, r"C:\code.exe", "VS Code", "Coding");
        let game = app(&conn, r"C:\game.exe", "Elden Ring", "Games");
        let secret = app(&conn, r"C:\secret.exe", "Secret", "Coding");
        conn.execute("UPDATE apps SET hidden = 1 WHERE id = ?1", [secret])
            .unwrap();
        // Dec 1–5: an hour of coding a day; Dec 6 (yesterday): 3h12m.
        for d in 1..=5 {
            session(&conn, code, at(d, 10), H);
        }
        session(&conn, code, at(6, 10), 3 * H + 720);
        session(&conn, secret, at(6, 14), 9 * H);
        session(&conn, game, at(7, 8), 30 * 60);

        let stats = build(&conn, &clock(), at(7, 9)).unwrap();
        assert_eq!(stats.today_total, 30 * 60);
        assert_eq!(stats.today_top.unwrap().name, "Elden Ring");
        let record = stats.record.unwrap();
        assert_eq!(record.top_app.name, "VS Code");
        assert_eq!(record.category_sec, 3 * H + 720);
        assert_eq!(stats.yesterday_top.unwrap().sec, 3 * H + 720);
        assert_eq!(stats.days_tracked, 6);
    }

    #[test]
    fn late_night_streak_counts_consecutive_nights() {
        let conn = open_in_memory().unwrap();
        let game = app(&conn, r"C:\game.exe", "Elden Ring", "Games");
        // Nights of Dec 4, 5 and 6 (one session crossing midnight).
        session(&conn, game, at(4, 23), 30 * 60);
        session(&conn, game, at(5, 23), 2 * H);
        session(&conn, game, at(6, 22), 20 * 60);
        // At 23:00 on the 6th the night under way counts: 3 nights.
        let stats = build(&conn, &clock(), at(6, 23)).unwrap();
        let (app, nights) = stats.late_streak.unwrap();
        assert_eq!((app.name.as_str(), nights), ("Elden Ring", 3));
        // The next afternoon the streak ends with last night: still 3.
        assert_eq!(
            build(&conn, &clock(), at(7, 15))
                .unwrap()
                .late_streak
                .unwrap()
                .1,
            3
        );
        // The afternoon after, last night had none: no streak.
        assert_eq!(build(&conn, &clock(), at(8, 15)).unwrap().late_streak, None);
    }

    #[test]
    fn compares_with_the_usual_and_last_week() {
        let conn = open_in_memory().unwrap();
        let code = app(&conn, r"C:\code.exe", "VS Code", "Coding");
        // Last week Mon 30 Nov – Tue 1 Dec: 2h a day. This week Mon 7, Tue 8: 1h.
        session(
            &conn,
            code,
            NaiveDate::from_ymd_opt(2026, 11, 30)
                .map(|d| clock().day_start(d))
                .unwrap()
                + 9 * H,
            2 * H,
        );
        session(&conn, code, at(1, 9), 2 * H);
        for d in 2..=6 {
            session(&conn, code, at(d, 9), 2 * H);
        }
        session(&conn, code, at(7, 9), H);
        session(&conn, code, at(8, 9), H);
        // Wed 9th at noon, 10 minutes so far, vs a usual 2h by noon.
        session(&conn, code, at(9, 9), 10 * 60);
        let stats = build(&conn, &clock(), at(9, 12)).unwrap();
        assert_eq!(stats.week_change, Some(-50));
        // Earlier days: 7 × 2h and 2 × 1h by noon → usual ≈ 1h46m; 10 min is 9%.
        assert_eq!(stats.vs_average, Some(9));
    }

    #[test]
    fn limits_yesterday_kept_or_missed() {
        let mut conn = open_in_memory().unwrap();
        let game = app(&conn, r"C:\game.exe", "Elden Ring", "Games");
        session(&conn, game, at(6, 10), H);
        let limit = Limit {
            id: 0,
            scope: Scope::Category("Games".into()),
            minutes: 120,
            days_mask: EVERY_DAY,
            strict: false,
            enabled: true,
        };
        let id = limit_db::save(&mut conn, &limit, "2026-12-07").unwrap();
        let now = at(7, 9);
        assert_eq!(
            build(&conn, &clock(), now).unwrap().limits_yesterday,
            Some(None)
        );

        limit_db::record_alerts(&conn, id, "2026-12-06", &[DONE], 0).unwrap();
        assert_eq!(
            build(&conn, &clock(), now).unwrap().limits_yesterday,
            Some(Some("Games".into()))
        );
    }
}
