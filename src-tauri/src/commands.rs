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
use rusqlite::{Connection, ErrorCode};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, WebviewWindow};

use crate::alerts::Alerts;
use crate::db::limits as limit_db;
use crate::db::queries::{self, AppEdit, AppInfo, AppTotal};
use crate::identity::{self, categories};
use crate::limits::{EVERY_DAY, Limit, LimitAlert, Scope};
use crate::messages::{self, DailyMessage, Slot};
use crate::platform::windows::shell::ComApartment;
use crate::summary::{self, CategorySec, DaySummary, HourBucket};
use crate::timeline::{self, DayWindow, Span, TimelineDay};
use crate::tracker::day::{DayClock, SystemZone};
use crate::tracker::session::RecordKind;
use crate::tracker::{TrackerHandle, TrackerStatus};
use crate::{lock, paths, unix_now};

/// The UI's own database connection (the tracker has a separate one).
pub struct Db(pub Mutex<Connection>);
pub struct Clock(pub DayClock<SystemZone>);

pub(crate) const FLUSH_WAIT: Duration = Duration::from_secs(2);
const MAX_RANGE_DAYS: i64 = 400;
const DAY_FORMAT: &str = "%Y-%m-%d";
const MAX_NAME_CHARS: usize = 80;
/// Longest limit: a whole day.
const MAX_LIMIT_MINUTES: i64 = 24 * 60;
/// Most time "Add time" can add at once.
const MAX_EXTRA_MINUTES: i64 = 4 * 60;
/// Most bytes accepted for a picture picked as an app icon.
const MAX_ICON_BYTES: usize = 20 * 1024 * 1024;
/// Tells every window about a new or changed app (name, icon).
const APP_EVENT: &str = "app:new";
/// Tells every window that limits or their added time changed.
const LIMITS_CHANGED: &str = "limits:changed";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TodaySummary {
    day: String,
    start_ts: i64,
    end_ts: i64,
    total_active_sec: i64,
    total_idle_sec: i64,
    total_launches: i64,
    /// How long the PC has been on today: awake, idle and locked time
    /// included, whatever was in front. Separate from the apps' totals.
    pc_on_sec: i64,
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
    let conn = lock(&db.0);
    let apps = queries::app_totals(&conn, start, end).map_err(db_error)?;
    let pc_on_sec = queries::pc_on_sec(&conn, start, end).map_err(db_error)?;
    drop(conn);
    Ok(TodaySummary {
        day: today.format(DAY_FORMAT).to_string(),
        start_ts: start,
        end_ts: end,
        total_active_sec: apps.iter().map(|a| a.active_sec).sum(),
        total_idle_sec: apps.iter().map(|a| a.idle_sec).sum(),
        total_launches: apps.iter().map(|a| a.launches).sum(),
        pc_on_sec,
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
    /// How long the PC was on over the range (see [`TodaySummary`]).
    total_pc_on_sec: i64,
    /// The same per day, in the order of `days`; `None` for days before
    /// ScreenGlance started recording it.
    pc_on: Vec<Option<i64>>,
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
    let pc_on = pc_on_by_day(&conn, &windows)?;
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
        total_pc_on_sec: pc_on.iter().flatten().sum(),
        pc_on,
        categories: summary::category_totals(&days),
        days,
        apps,
    })
}

/// "PC on" seconds for each day; `None` for days that ended before the
/// first recorded span (the feature didn't exist yet, so 0 would mislead).
fn pc_on_by_day(conn: &Connection, windows: &[DayWindow]) -> Result<Vec<Option<i64>>, String> {
    let since = queries::pc_on_since(conn).map_err(db_error)?;
    windows
        .iter()
        .map(|w| match since {
            Some(since) if w.end > since => queries::pc_on_sec(conn, w.start, w.end)
                .map(Some)
                .map_err(db_error),
            _ => Ok(None),
        })
        .collect()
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
    tracker: State<'_, TrackerHandle>,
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
        Ok(true) => {
            // Category and hidden feed into limits.
            tracker.limits_changed();
            Ok(())
        }
        Ok(false) => Err(format!("no app with id {app_id}")),
        Err(e) => Err(db_error(e)),
    }
}

/// Sets an app's icon to a picture the user picked. The request body is the
/// picture file itself (sent as raw bytes, not JSON, so big pictures stay
/// quick); the `app-id` header says which app.
#[tauri::command(async)]
pub fn set_app_icon(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
    db: State<'_, Db>,
) -> Result<AppInfo, String> {
    let app_id: i64 = request
        .headers()
        .get("app-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .ok_or("missing app id")?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected the picture's bytes".into());
    };
    if bytes.len() > MAX_ICON_BYTES {
        return Err("That picture is too big (over 20 MB).".into());
    }
    if queries::app_info(&lock(&db.0), app_id)
        .map_err(db_error)?
        .is_none()
    {
        return Err(format!("no app with id {app_id}"));
    }
    // Decoding and saving use Windows' image codecs (COM). If this thread
    // already has COM in another mode, that works too.
    let _com = ComApartment::init().ok();
    let file = paths::custom_icons_dir()
        .map_err(|e| e.to_string())?
        .join(format!("{app_id}.png"));
    identity::save_custom_icon(bytes, &file)?;
    log::info!("custom icon set for app {app_id}");
    changed_app(&app, &db, app_id, |conn| {
        queries::set_custom_icon(conn, app_id, unix_now())
    })
}

/// Goes back to the app's own icon, or its monogram if it has none.
#[tauri::command(async)]
pub fn reset_app_icon(app: AppHandle, app_id: i64, db: State<'_, Db>) -> Result<AppInfo, String> {
    if let Ok(dir) = paths::custom_icons_dir() {
        let _ = std::fs::remove_file(dir.join(format!("{app_id}.png")));
    }
    log::info!("custom icon removed for app {app_id}");
    changed_app(&app, &db, app_id, |conn| {
        queries::clear_custom_icon(conn, app_id)
    })
}

/// Applies `change` to an app, then sends every window its new info.
fn changed_app(
    app: &AppHandle,
    db: &Db,
    app_id: i64,
    change: impl FnOnce(&Connection) -> rusqlite::Result<bool>,
) -> Result<AppInfo, String> {
    let info = {
        let conn = lock(&db.0);
        if !change(&conn).map_err(db_error)? {
            return Err(format!("no app with id {app_id}"));
        }
        queries::app_info(&conn, app_id).map_err(db_error)?
    }
    .ok_or_else(|| format!("no app with id {app_id}"))?;
    let _ = app.emit(APP_EVENT, &info);
    Ok(info)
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitInfo {
    id: i64,
    scope: &'static str,
    /// App id (as text), category name, or `None` for the whole PC.
    target: Option<String>,
    /// For app limits: the app's name, icon and category.
    app: Option<AppInfo>,
    minutes: i64,
    /// Minutes added today with "5 more minutes" or "Add 30 min".
    extra_minutes: i64,
    /// Monday is bit 0, Sunday bit 6.
    days_mask: i64,
    mode: &'static str,
    enabled: bool,
}

/// A limit as the UI sends it; `id` is `None` for a new one.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitInput {
    id: Option<i64>,
    scope: String,
    target: Option<String>,
    minutes: i64,
    days_mask: i64,
    mode: String,
    enabled: bool,
}

/// Every limit, with time added today. The UI fills the bars from live usage.
#[tauri::command(async)]
pub fn list_limits(db: State<'_, Db>, clock: State<'_, Clock>) -> Result<Vec<LimitInfo>, String> {
    let conn = lock(&db.0);
    let extra = limit_db::extra_minutes(&conn, &today_key(&clock)).map_err(db_error)?;
    let mut apps = queries::app_infos_by_id(&conn).map_err(db_error)?;
    let limits = limit_db::list(&conn).map_err(db_error)?;
    Ok(limits
        .into_iter()
        .map(|limit| LimitInfo {
            id: limit.id,
            scope: limit.scope.kind(),
            target: limit.scope.target(),
            app: match limit.scope {
                Scope::App(id) => apps.remove(&id),
                _ => None,
            },
            minutes: limit.minutes,
            extra_minutes: extra.get(&limit.id).copied().unwrap_or(0),
            days_mask: limit.days_mask,
            mode: if limit.strict { "strict" } else { "gentle" },
            enabled: limit.enabled,
        })
        .collect())
}

/// Creates or edits a limit and returns its id.
#[tauri::command(async)]
pub fn upsert_limit(
    limit: LimitInput,
    app: AppHandle,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
    tracker: State<'_, TrackerHandle>,
) -> Result<i64, String> {
    let scope = Scope::from_parts(&limit.scope, limit.target.as_deref())
        .ok_or_else(|| format!("invalid limit on {} {:?}", limit.scope, limit.target))?;
    if !(1..=MAX_LIMIT_MINUTES).contains(&limit.minutes) {
        return Err("A limit must be between 1 minute and 24 hours.".into());
    }
    if !(1..=EVERY_DAY).contains(&limit.days_mask) {
        return Err("Pick at least one day.".into());
    }
    let strict = match limit.mode.as_str() {
        "gentle" => false,
        "strict" => true,
        other => return Err(format!("unknown mode '{other}'")),
    };
    if strict && scope == Scope::Total {
        return Err("Strict mode is for app and category limits only.".into());
    }
    let mut conn = lock(&db.0);
    match &scope {
        Scope::App(id) => {
            if queries::app_info(&conn, *id).map_err(db_error)?.is_none() {
                return Err(format!("no app with id {id}"));
            }
        }
        Scope::Category(category) if !categories::is_valid(category) => {
            return Err(format!("unknown category '{category}'"));
        }
        _ => {}
    }
    let limit = Limit {
        id: limit.id.unwrap_or(0),
        scope,
        minutes: limit.minutes,
        days_mask: limit.days_mask,
        strict,
        enabled: limit.enabled,
    };
    let id = limit_db::save(&mut conn, &limit, &today_key(&clock)).map_err(|e| match &e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::ConstraintViolation => {
            match limit.scope {
                Scope::Total => "There's already a limit for the whole PC.".to_owned(),
                _ => "That already has a limit; edit it instead.".to_owned(),
            }
        }
        rusqlite::Error::QueryReturnedNoRows => format!("no limit with id {}", limit.id),
        _ => db_error(e),
    })?;
    drop(conn);
    limits_changed(&app, &tracker);
    Ok(id)
}

#[tauri::command(async)]
pub fn delete_limit(
    limit_id: i64,
    app: AppHandle,
    db: State<'_, Db>,
    tracker: State<'_, TrackerHandle>,
) -> Result<(), String> {
    let deleted = limit_db::delete(&lock(&db.0), limit_id).map_err(db_error)?;
    if !deleted {
        return Err(format!("no limit with id {limit_id}"));
    }
    limits_changed(&app, &tracker);
    Ok(())
}

/// Adds time to a limit for today ("5 more minutes", "Add 30 min").
#[tauri::command(async)]
pub fn snooze_limit(
    limit_id: i64,
    minutes: i64,
    app: AppHandle,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
    tracker: State<'_, TrackerHandle>,
) -> Result<(), String> {
    if !(1..=MAX_EXTRA_MINUTES).contains(&minutes) {
        return Err(format!("can't add {minutes} minutes"));
    }
    let added = limit_db::add_time(&mut lock(&db.0), limit_id, &today_key(&clock), minutes)
        .map_err(db_error)?;
    if !added {
        return Err(format!("no limit with id {limit_id}"));
    }
    log::info!("limit {limit_id}: {minutes} min added for today");
    limits_changed(&app, &tracker);
    Ok(())
}

/// The alert the calling toast or popup window should show.
#[tauri::command]
pub fn current_alert(window: WebviewWindow, alerts: State<'_, Alerts>) -> Option<LimitAlert> {
    alerts.current(window.label())
}

fn limits_changed(app: &AppHandle, tracker: &TrackerHandle) {
    tracker.limits_changed();
    let _ = app.emit(LIMITS_CHANGED, ());
}

/// Today as stored with limits ("YYYY-MM-DD", respecting the day reset time).
fn today_key(clock: &Clock) -> String {
    clock.0.day_of(unix_now()).format(DAY_FORMAT).to_string()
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

/// The greeting and message for this part of the day (picked once, then
/// kept until the part of the day changes, with its numbers kept current).
#[tauri::command(async)]
pub fn get_daily_message(
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<DailyMessage, String> {
    tracker.flush(FLUSH_WAIT);
    let now = unix_now();
    let conn = lock(&db.0);
    messages::daily(
        &conn,
        clock.0.day_of(now),
        Slot::now(),
        || messages::build_stats(&conn, &clock.0, now),
        now,
    )
    .map_err(db_error)
}

pub(crate) fn db_error(e: rusqlite::Error) -> String {
    log::error!("database error: {e}");
    e.to_string()
}
