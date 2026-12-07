//! `#[tauri::command]` functions the UI calls with `invoke` (SPEC §8).
//!
//! `#[tauri::command(async)]` runs a command on a background thread instead of
//! the UI thread, so database work never freezes a window. Errors are
//! returned as strings, which the UI receives as a rejected promise.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::db::queries::{self, AppTotal};
use crate::timeline::{self, DayWindow, TimelineDay};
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugTodayTotals {
    day: String,
    total_active_sec: i64,
    total_idle_sec: i64,
    apps: Vec<AppTotal>,
    status: TrackerStatus,
}

/// Phase 1 debug view: today's per-app totals. Saves pending data first so
/// the numbers are current to the second.
#[tauri::command(async)]
pub fn debug_today_totals(
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<DebugTodayTotals, String> {
    tracker.flush(FLUSH_WAIT);
    let today = clock.0.day_of(unix_now());
    let (start, end) = clock.0.day_range(today);
    let apps = queries::app_totals(&lock(&db.0), start, end).map_err(db_error)?;
    Ok(DebugTodayTotals {
        day: today.format(DAY_FORMAT).to_string(),
        total_active_sec: apps.iter().map(|a| a.active_sec).sum(),
        total_idle_sec: apps.iter().map(|a| a.idle_sec).sum(),
        apps,
        status: tracker.status(),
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
    let (from, to) = (parse_day(&from)?, parse_day(&to)?);
    let last_index = (to - from).num_days();
    if !(0..MAX_RANGE_DAYS).contains(&last_index) {
        return Err(format!("invalid range {from} to {to}"));
    }
    let days: Vec<DayWindow> = from
        .iter_days()
        .take(last_index as usize + 1)
        .map(|day| {
            let (start, end) = clock.0.day_range(day);
            DayWindow { day, start, end }
        })
        .collect();
    let (Some(first), Some(last)) = (days.first(), days.last()) else {
        return Ok(Vec::new());
    };
    let (query_start, query_end) = (first.start - timeline::LOOKBACK_SEC, last.end);

    tracker.flush(FLUSH_WAIT);
    let conn = lock(&db.0);
    let active = queries::spans_in_range(&conn, RecordKind::Active, query_start, query_end)
        .map_err(db_error)?;
    let idle = queries::spans_in_range(&conn, RecordKind::Idle, query_start, query_end)
        .map_err(db_error)?;
    let names = if with_blocks {
        queries::app_names(&conn).map_err(db_error)?
    } else {
        HashMap::new()
    };
    drop(conn);

    Ok(timeline::build_days(
        &days,
        &active,
        &idle,
        &names,
        with_blocks,
    ))
}

fn parse_day(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, DAY_FORMAT).map_err(|e| format!("bad date '{value}': {e}"))
}

fn db_error(e: rusqlite::Error) -> String {
    log::error!("database error: {e}");
    e.to_string()
}
