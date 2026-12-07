//! Export (SPEC §8 `export_data`): everything ScreenGlance stores, as one
//! JSON file plus two CSV files for spreadsheets, written to a new folder.
//!
//! - `screenglance.json`: apps, active sessions, idle periods, launches,
//!   limits and settings. Times are Unix seconds (UTC).
//! - `sessions.csv`: one row per active session or idle period, in local time.
//! - `daily.csv`: active time, idle time and launches per app per day.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone};
use rusqlite::Connection;
use serde_json::json;

use crate::db::limits as limit_db;
use crate::db::queries::{self, AppInfo};
use crate::tracker::day::{DayClock, LocalZone};

pub const JSON_FILE: &str = "screenglance.json";

struct Row {
    app_id: i64,
    start: i64,
    end: i64,
}

fn rows(conn: &Connection, sql: &str) -> rusqlite::Result<Vec<Row>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok(Row {
            app_id: r.get(0)?,
            start: r.get(1)?,
            end: r.get(2)?,
        })
    })?;
    rows.collect()
}

/// Writes the export into a new folder inside `parent` and returns the
/// JSON file's path.
pub fn write<Z: LocalZone>(
    conn: &Connection,
    clock: &DayClock<Z>,
    parent: &Path,
    now: i64,
) -> Result<PathBuf, String> {
    let folder = parent.join(format!(
        "ScreenGlance export {}",
        local(now, "%Y-%m-%d %H%M")
    ));
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("could not create {}: {e}", folder.display()))?;

    let apps = queries::list_apps(conn).map_err(|e| e.to_string())?;
    let by_id: BTreeMap<i64, &AppInfo> = apps.iter().map(|a| (a.app_id, a)).collect();
    let sessions = rows(
        conn,
        "SELECT app_id, start_ts, end_ts FROM sessions ORDER BY start_ts",
    )
    .map_err(|e| e.to_string())?;
    let idle = rows(
        conn,
        "SELECT app_id, start_ts, end_ts FROM idle_periods ORDER BY start_ts",
    )
    .map_err(|e| e.to_string())?;
    let launches =
        rows(conn, "SELECT app_id, ts, ts FROM launches ORDER BY ts").map_err(|e| e.to_string())?;
    let limits = limit_db::list(conn).map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT key, value FROM settings ORDER BY key")
        .map_err(|e| e.to_string())?;
    let settings: BTreeMap<String, String> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .and_then(Iterator::collect)
        .map_err(|e| e.to_string())?;

    let span = |r: &Row| json!({ "appId": r.app_id, "start": r.start, "end": r.end });
    let document = json!({
        "format": "screenglance-export",
        "formatVersion": 1,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "exportedAt": now,
        "timesAre": "Unix seconds (UTC)",
        "apps": apps,
        "sessions": sessions.iter().map(span).collect::<Vec<_>>(),
        "idlePeriods": idle.iter().map(span).collect::<Vec<_>>(),
        "launches": launches.iter().map(|r| json!({ "appId": r.app_id, "ts": r.start })).collect::<Vec<_>>(),
        "limits": limits.iter().map(|l| json!({
            "id": l.id,
            "scope": l.scope.kind(),
            "target": l.scope.target(),
            "minutes": l.minutes,
            "daysMask": l.days_mask,
            "strict": l.strict,
            "enabled": l.enabled,
        })).collect::<Vec<_>>(),
        "settings": settings,
    });
    let json_path = folder.join(JSON_FILE);
    let text = serde_json::to_string_pretty(&document).map_err(|e| e.to_string())?;
    save(&json_path, &text)?;
    save(
        &folder.join("sessions.csv"),
        &sessions_csv(&sessions, &idle, &by_id),
    )?;
    save(
        &folder.join("daily.csv"),
        &daily_csv(clock, &sessions, &idle, &launches, &by_id),
    )?;
    Ok(json_path)
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
}

/// Unix seconds as local time.
fn local(ts: i64, format: &str) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|t| t.format(format).to_string())
        .unwrap_or_default()
}

/// Quotes a CSV field when it needs it (commas, quotes, line breaks).
fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn app_fields(app: Option<&&AppInfo>) -> [String; 3] {
    match app {
        Some(app) => [
            csv_field(&app.name),
            csv_field(&app.exe_name),
            csv_field(&app.category),
        ],
        None => [String::new(), String::new(), String::new()],
    }
}

fn sessions_csv(sessions: &[Row], idle: &[Row], apps: &BTreeMap<i64, &AppInfo>) -> String {
    let mut all: Vec<(&Row, &str)> = sessions
        .iter()
        .map(|r| (r, "active"))
        .chain(idle.iter().map(|r| (r, "idle")))
        .collect();
    all.sort_by_key(|(r, _)| r.start);
    let mut out = String::from("app,exe,category,kind,start,end,seconds\r\n");
    for (row, kind) in all {
        let [name, exe, category] = app_fields(apps.get(&row.app_id));
        let _ = write!(
            out,
            "{name},{exe},{category},{kind},{},{},{}\r\n",
            local(row.start, "%Y-%m-%d %H:%M:%S"),
            local(row.end, "%Y-%m-%d %H:%M:%S"),
            row.end - row.start
        );
    }
    out
}

fn daily_csv<Z: LocalZone>(
    clock: &DayClock<Z>,
    sessions: &[Row],
    idle: &[Row],
    launches: &[Row],
    apps: &BTreeMap<i64, &AppInfo>,
) -> String {
    // (day, app id) → [active, idle, launches]. A BTreeMap keeps it sorted.
    let mut totals: BTreeMap<(chrono::NaiveDate, i64), [i64; 3]> = BTreeMap::new();
    for (rows, index) in [(sessions, 0), (idle, 1)] {
        for row in rows {
            totals
                .entry((clock.day_of(row.start), row.app_id))
                .or_default()[index] += row.end - row.start;
        }
    }
    for row in launches {
        totals
            .entry((clock.day_of(row.start), row.app_id))
            .or_default()[2] += 1;
    }
    let mut out = String::from("day,app,exe,category,active_seconds,idle_seconds,launches\r\n");
    for ((day, app_id), [active, idle, launched]) in totals {
        let [name, exe, category] = app_fields(apps.get(&app_id));
        let _ = write!(
            out,
            "{day},{name},{exe},{category},{active},{idle},{launched}\r\n"
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::tracker::day::tests::UtcZone;
    use chrono::NaiveTime;
    use rusqlite::params;

    #[test]
    fn csv_fields_are_quoted_only_when_needed() {
        assert_eq!(csv_field("Chrome"), "Chrome");
        assert_eq!(csv_field("Games, etc"), "\"Games, etc\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
    }

    #[test]
    fn writes_json_and_csv_files() {
        let conn = open_in_memory().unwrap();
        let app = queries::get_or_create_app(&conn, r"C:\Games\game.exe", 0).unwrap();
        for (start, end) in [(3600, 7200), (90_000, 90_600)] {
            conn.execute(
                "INSERT INTO sessions (app_id, start_ts, end_ts, active_sec) VALUES (?1, ?2, ?3, ?3 - ?2)",
                params![app, start, end],
            )
            .unwrap();
        }
        conn.execute("INSERT INTO launches (app_id, ts) VALUES (?1, 3600)", [app])
            .unwrap();
        let dir = std::env::temp_dir().join(format!("sg-export-test-{}", std::process::id()));
        let clock = DayClock::new(UtcZone, NaiveTime::MIN);

        let json_path = write(&conn, &clock, &dir, 100_000).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&json_path).unwrap()).unwrap();
        assert_eq!(json["sessions"].as_array().unwrap().len(), 2);
        assert_eq!(json["launches"][0]["ts"], 3600);

        let folder = json_path.parent().unwrap();
        let daily = std::fs::read_to_string(folder.join("daily.csv")).unwrap();
        let lines: Vec<&str> = daily.lines().collect();
        assert_eq!(lines.len(), 3, "{daily}");
        assert!(lines[1].starts_with("1970-01-01,"));
        assert!(lines[1].ends_with(",3600,0,1"), "{}", lines[1]);
        assert!(lines[2].ends_with(",600,0,0"), "{}", lines[2]);
        let sessions = std::fs::read_to_string(folder.join("sessions.csv")).unwrap();
        assert_eq!(sessions.lines().count(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
