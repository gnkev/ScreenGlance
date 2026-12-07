//! `#[tauri::command]` functions the UI calls with `invoke` (SPEC §8).
//!
//! `#[tauri::command(async)]` runs a command on a background thread instead of
//! the UI thread, so database work never freezes a window. Errors are
//! returned as strings, which the UI receives as a rejected promise.
//!
//! Commands that read usage first ask the tracker to save, so the numbers
//! are current to the second; after that, `usage:tick` events keep them live.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::db::queries::{self, AppEdit, AppInfo, AppTotal};
use crate::identity::categories;
use crate::summary::{self, CategorySec, DaySummary, HourBucket};
use crate::timeline::{self, DayWindow, Span, TimelineDay};
use crate::tracker::day::{DayClock, SystemZone};
use crate::tracker::session::RecordKind;
use crate::tracker::{TrackerHandle, TrackerStatus};
use crate::{lock, unix_now};

/// The UI's own database connection (the tracker has a separate one).
pub struct Db(pub Mutex<Connection>);
pub struct Clock(pub DayClock<SystemZone>);

const FLUSH_WAIT: Duration = Duration::from_secs(2);
const MAX_RANGE_DAYS: i64 = 400;
const DAY_FORMAT: &str = "%Y-%m-%d";
const MAX_NAME_CHARS: usize = 80;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodaySummary {
    day: String,
    start_ts: i64,
    end_ts: i64,
    total_active_sec: i64,
    total_idle_sec: i64,
    total_launches: i64,
    /// Apps used today, most used first. Hidden apps are left out.
    apps: Vec<AppTotal>,
    status: TrackerStatus,
}

/// Everything the Today screen needs at once.
#[tauri::command(async)]
pub fn get_today_summary(
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<TodaySummary, String> {
    tracker.flush(FLUSH_WAIT);
    let today = clock.0.day_of(unix_now());
    let (start, end) = clock.0.day_range(today);
    let apps = queries::app_totals(&lock(&db.0), start, end).map_err(db_error)?;
    Ok(TodaySummary {
        day: today.format(DAY_FORMAT).to_string(),
        start_ts: start,
        end_ts: end,
        total_active_sec: apps.iter().map(|a| a.active_sec).sum(),
        total_idle_sec: apps.iter().map(|a| a.idle_sec).sum(),
        total_launches: apps.iter().map(|a| a.launches).sum(),
        apps,
        status: tracker.status(),
    })
}

/// A day split into hours, with active time by category (Today screen).
#[tauri::command(async)]
pub fn get_hourly_timeline(
    day: String,
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<Vec<HourBucket>, String> {
    let day = parse_day(&day)?;
    let (start, end) = clock.0.day_range(day);
    let window = DayWindow { day, start, end };
    tracker.flush(FLUSH_WAIT);
    let conn = lock(&db.0);
    let spans = VisibleSpans::load(&conn, start - timeline::LOOKBACK_SEC, end)?;
    drop(conn);
    Ok(summary::hourly(
        &window,
        &spans.active,
        &spans.idle,
        &spans.categories,
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeSummary {
    total_active_sec: i64,
    total_idle_sec: i64,
    total_launches: i64,
    days: Vec<DaySummary>,
    /// Active time per category over the whole range.
    categories: Vec<CategorySec>,
    /// Apps used in the range, most used first.
    apps: Vec<AppTotal>,
}

/// Per-day totals by category for `from..=to`, plus the range's top apps
/// (Week screen).
#[tauri::command(async)]
pub fn get_range_summary(
    from: String,
    to: String,
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<RangeSummary, String> {
    let windows = day_windows(&clock.0, &from, &to)?;
    let (Some(first), Some(last)) = (windows.first(), windows.last()) else {
        return Err("empty range".into());
    };
    let (start, end) = (first.start, last.end);
    tracker.flush(FLUSH_WAIT);
    let conn = lock(&db.0);
    let spans = VisibleSpans::load(&conn, start - timeline::LOOKBACK_SEC, end)?;
    let launches = spans.visible_launches(&conn, start, end)?;
    let apps = queries::app_totals(&conn, start, end).map_err(db_error)?;
    drop(conn);

    let days = summary::daily(
        &windows,
        &spans.active,
        &spans.idle,
        &launches,
        &spans.categories,
    );
    Ok(RangeSummary {
        total_active_sec: days.iter().map(|d| d.active_sec).sum(),
        total_idle_sec: days.iter().map(|d| d.idle_sec).sum(),
        total_launches: days.iter().map(|d| d.launches).sum(),
        categories: summary::category_totals(&days),
        days,
        apps,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppDetail {
    app: AppInfo,
    /// When ScreenGlance first saw the app (Unix seconds).
    first_seen_ts: i64,
    total_active_sec: i64,
    total_idle_sec: i64,
    total_launches: i64,
    days: Vec<DaySummary>,
}

/// One app's usage and launches per day over `from..=to` (App detail screen).
#[tauri::command(async)]
pub fn get_app_detail(
    app_id: i64,
    from: String,
    to: String,
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<AppDetail, String> {
    let windows = day_windows(&clock.0, &from, &to)?;
    let (Some(first), Some(last)) = (windows.first(), windows.last()) else {
        return Err("empty range".into());
    };
    let (start, end) = (first.start - timeline::LOOKBACK_SEC, last.end);
    tracker.flush(FLUSH_WAIT);
    let conn = lock(&db.0);
    let app = queries::app_info(&conn, app_id)
        .map_err(db_error)?
        .ok_or_else(|| format!("no app with id {app_id}"))?;
    let first_seen_ts = queries::app_created_at(&conn, app_id)
        .map_err(db_error)?
        .unwrap_or_default();
    let active = queries::app_spans_in_range(&conn, RecordKind::Active, app_id, start, end)
        .map_err(db_error)?;
    let idle = queries::app_spans_in_range(&conn, RecordKind::Idle, app_id, start, end)
        .map_err(db_error)?;
    let launches =
        queries::launch_times(&conn, Some(app_id), first.start, end).map_err(db_error)?;
    drop(conn);

    let categories = HashMap::from([(app_id, app.category.clone())]);
    let days = summary::daily(&windows, &active, &idle, &launches, &categories);
    Ok(AppDetail {
        total_active_sec: days.iter().map(|d| d.active_sec).sum(),
        total_idle_sec: days.iter().map(|d| d.idle_sec).sum(),
        total_launches: days.iter().map(|d| d.launches).sum(),
        app,
        first_seen_ts,
        days,
    })
}

/// Per-day totals for `from..=to` (`YYYY-MM-DD`), with active/idle blocks
/// when `with_blocks` is true. Year views skip the blocks to stay fast.
#[tauri::command(async)]
pub fn get_timeline(
    from: String,
    to: String,
    with_blocks: bool,
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<Vec<TimelineDay>, String> {
    let days = day_windows(&clock.0, &from, &to)?;
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok(Vec::new());
    };
    let (query_start, query_end) = (first.start - timeline::LOOKBACK_SEC, last.end);

    tracker.flush(FLUSH_WAIT);
    let conn = lock(&db.0);
    let spans = VisibleSpans::load(&conn, query_start, query_end)?;
    let apps = if with_blocks {
        queries::app_infos_by_id(&conn).map_err(db_error)?
    } else {
        HashMap::new()
    };
    drop(conn);

    Ok(timeline::build_days(
        &days,
        &spans.active,
        &spans.idle,
        &apps,
        with_blocks,
    ))
}

/// Every app ever seen, with its name, category and icon.
#[tauri::command(async)]
pub fn list_apps(db: State<'_, Db>) -> Result<Vec<AppInfo>, String> {
    queries::list_apps(&lock(&db.0)).map_err(db_error)
}

/// Renames, recategorizes or hides an app. Omitted fields stay as they are;
/// an empty `custom_name` or `category` goes back to the automatic one.
#[tauri::command(async)]
pub fn update_app(
    app_id: i64,
    custom_name: Option<String>,
    category: Option<String>,
    hidden: Option<bool>,
    db: State<'_, Db>,
) -> Result<(), String> {
    let custom_name = custom_name.map(|name| {
        let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
        (!name.is_empty()).then_some(name)
    });
    let category = category.map(|c| (!c.is_empty()).then_some(c));
    if let Some(Some(c)) = &category
        && !categories::is_valid(c)
    {
        return Err(format!("unknown category '{c}'"));
    }
    let edit = AppEdit {
        custom_name,
        category,
        hidden,
    };
    match queries::update_app(&mut lock(&db.0), app_id, &edit) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("no app with id {app_id}")),
        Err(e) => Err(db_error(e)),
    }
}

/// Active and idle spans of apps that aren't hidden, with app categories.
struct VisibleSpans {
    active: Vec<Span>,
    idle: Vec<Span>,
    categories: summary::Categories,
    hidden: HashSet<i64>,
}

impl VisibleSpans {
    fn load(conn: &Connection, start: i64, end: i64) -> Result<Self, String> {
        let infos = queries::app_infos_by_id(conn).map_err(db_error)?;
        let hidden: HashSet<i64> = infos
            .values()
            .filter(|a| a.hidden)
            .map(|a| a.app_id)
            .collect();
        let visible = |spans: Vec<Span>| -> Vec<Span> {
            spans
                .into_iter()
                .filter(|s| !hidden.contains(&s.app_id))
                .collect()
        };
        let active = visible(
            queries::spans_in_range(conn, RecordKind::Active, start, end).map_err(db_error)?,
        );
        let idle =
            visible(queries::spans_in_range(conn, RecordKind::Idle, start, end).map_err(db_error)?);
        let categories = infos
            .into_values()
            .map(|a| (a.app_id, a.category))
            .collect();
        Ok(Self {
            active,
            idle,
            categories,
            hidden,
        })
    }

    /// Launch times in `[start, end)` of apps that aren't hidden.
    fn visible_launches(
        &self,
        conn: &Connection,
        start: i64,
        end: i64,
    ) -> Result<Vec<i64>, String> {
        let mut stmt = conn
            .prepare_cached(
                "SELECT app_id, ts FROM launches WHERE ts >= ?1 AND ts < ?2 ORDER BY ts",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map([start, end], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?;
        let mut times = Vec::new();
        for row in rows {
            let (app_id, ts) = row.map_err(db_error)?;
            if !self.hidden.contains(&app_id) {
                times.push(ts);
            }
        }
        Ok(times)
    }
}

/// The days `from..=to` with their start and end times.
fn day_windows(
    clock: &DayClock<SystemZone>,
    from: &str,
    to: &str,
) -> Result<Vec<DayWindow>, String> {
    let (from, to) = (parse_day(from)?, parse_day(to)?);
    let last_index = (to - from).num_days();
    if !(0..MAX_RANGE_DAYS).contains(&last_index) {
        return Err(format!("invalid range {from} to {to}"));
    }
    Ok(from
        .iter_days()
        .take(last_index as usize + 1)
        .map(|day| {
            let (start, end) = clock.day_range(day);
            DayWindow { day, start, end }
        })
        .collect())
}

fn parse_day(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, DAY_FORMAT).map_err(|e| format!("bad date '{value}': {e}"))
}

fn db_error(e: rusqlite::Error) -> String {
    log::error!("database error: {e}");
    e.to_string()
}
