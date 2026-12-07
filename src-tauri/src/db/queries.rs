//! SQL queries. Every function takes `&Connection`, which also accepts a
//! transaction (a `Transaction` derefs to a `Connection`).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::platform::exe_file_name;
use crate::timeline::Span;
use crate::tracker::session::RecordKind;

/// Name shown until Phase 2 reads the real one from the exe:
/// `C:\...\Code.exe` → `Code`, `msedge.exe` → `Msedge`.
pub fn fallback_display_name(exe_path: &str) -> String {
    let file = exe_file_name(exe_path);
    let stem = file
        .len()
        .checked_sub(4)
        .and_then(|i| Some((file.get(..i)?, file.get(i..)?)))
        .filter(|(stem, ext)| ext.eq_ignore_ascii_case(".exe") && !stem.is_empty())
        .map_or(file, |(stem, _)| stem);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => exe_path.to_owned(),
    }
}

pub fn load_app_ids(conn: &Connection) -> rusqlite::Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare("SELECT exe_path, id FROM apps")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub fn get_or_create_app(conn: &Connection, exe_path: &str, now: i64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO apps (exe_path, display_name, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (exe_path) DO NOTHING",
        params![exe_path, fallback_display_name(exe_path), now],
    )?;
    conn.query_row(
        "SELECT id FROM apps WHERE exe_path = ?1",
        [exe_path],
        |row| row.get(0),
    )
}

pub fn app_names(conn: &Connection) -> rusqlite::Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare("SELECT id, COALESCE(custom_name, display_name) FROM apps")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub fn insert_record(
    conn: &Connection,
    kind: RecordKind,
    app_id: i64,
    start: i64,
    end: i64,
) -> rusqlite::Result<i64> {
    let sql = match kind {
        RecordKind::Active => {
            "INSERT INTO sessions (app_id, start_ts, end_ts, active_sec) VALUES (?1, ?2, ?3, ?3 - ?2)"
        }
        RecordKind::Idle => {
            "INSERT INTO idle_periods (app_id, start_ts, end_ts) VALUES (?1, ?2, ?3)"
        }
    };
    conn.execute(sql, params![app_id, start, end])?;
    Ok(conn.last_insert_rowid())
}

pub fn update_record_end(
    conn: &Connection,
    kind: RecordKind,
    row: i64,
    end: i64,
) -> rusqlite::Result<()> {
    let sql = match kind {
        RecordKind::Active => {
            "UPDATE sessions SET end_ts = ?2, active_sec = ?2 - start_ts WHERE id = ?1"
        }
        RecordKind::Idle => "UPDATE idle_periods SET end_ts = ?2 WHERE id = ?1",
    };
    conn.execute(sql, params![row, end])?;
    Ok(())
}

pub fn delete_record(conn: &Connection, kind: RecordKind, row: i64) -> rusqlite::Result<()> {
    let sql = match kind {
        RecordKind::Active => "DELETE FROM sessions WHERE id = ?1",
        RecordKind::Idle => "DELETE FROM idle_periods WHERE id = ?1",
    };
    conn.execute(sql, [row])?;
    Ok(())
}

pub fn insert_launch(conn: &Connection, app_id: i64, ts: i64) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO launches (app_id, ts) VALUES (?1, ?2)",
        params![app_id, ts],
    )?;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
        row.get(0)
    })
    .optional()
}

/// Rows of one kind starting in `[start, end)`, ordered by start.
pub fn spans_in_range(
    conn: &Connection,
    kind: RecordKind,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<Span>> {
    let sql = match kind {
        RecordKind::Active => {
            "SELECT app_id, start_ts, end_ts FROM sessions
             WHERE start_ts >= ?1 AND start_ts < ?2 ORDER BY start_ts"
        }
        RecordKind::Idle => {
            "SELECT app_id, start_ts, end_ts FROM idle_periods
             WHERE start_ts >= ?1 AND start_ts < ?2 ORDER BY start_ts"
        }
    };
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(params![start, end], |row| {
        Ok(Span {
            app_id: row.get(0)?,
            start: row.get(1)?,
            end: row.get(2)?,
        })
    })?;
    rows.collect()
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTotal {
    pub app_id: i64,
    pub exe_path: String,
    pub name: String,
    pub active_sec: i64,
    pub idle_sec: i64,
    pub launches: i64,
}

/// Per-app active time, idle time and launches in `[start, end)`.
pub fn app_totals(conn: &Connection, start: i64, end: i64) -> rusqlite::Result<Vec<AppTotal>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, exe_path, name, active_sec, idle_sec, launches FROM (
             SELECT a.id, a.exe_path, COALESCE(a.custom_name, a.display_name) AS name,
                 COALESCE((SELECT SUM(s.end_ts - s.start_ts) FROM sessions s
                           WHERE s.app_id = a.id AND s.start_ts >= ?1 AND s.start_ts < ?2), 0) AS active_sec,
                 COALESCE((SELECT SUM(i.end_ts - i.start_ts) FROM idle_periods i
                           WHERE i.app_id = a.id AND i.start_ts >= ?1 AND i.start_ts < ?2), 0) AS idle_sec,
                 (SELECT COUNT(*) FROM launches l
                  WHERE l.app_id = a.id AND l.ts >= ?1 AND l.ts < ?2) AS launches
             FROM apps a WHERE a.hidden = 0
         )
         WHERE active_sec > 0 OR idle_sec > 0 OR launches > 0
         ORDER BY active_sec DESC, launches DESC, name",
    )?;
    let rows = stmt.query_map(params![start, end], |row| {
        Ok(AppTotal {
            app_id: row.get(0)?,
            exe_path: row.get(1)?,
            name: row.get(2)?,
            active_sec: row.get(3)?,
            idle_sec: row.get(4)?,
            launches: row.get(5)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    #[test]
    fn fallback_names_come_from_the_exe_file() {
        assert_eq!(
            fallback_display_name(r"C:\Program Files\Microsoft VS Code\Code.exe"),
            "Code"
        );
        assert_eq!(
            fallback_display_name(r"C:\Program Files\Edge\msedge.EXE"),
            "Msedge"
        );
        assert_eq!(fallback_display_name(r"C:\tools\weird"), "Weird");
    }

    #[test]
    fn creating_an_app_twice_returns_the_same_id() {
        let conn = open_in_memory().unwrap();
        let a = get_or_create_app(&conn, r"C:\a\Code.exe", 1).unwrap();
        let b = get_or_create_app(&conn, r"C:\a\Code.exe", 2).unwrap();
        assert_eq!(a, b);
        assert_eq!(app_names(&conn).unwrap()[&a], "Code");
    }

    #[test]
    fn app_totals_sum_sessions_idle_and_launches_within_the_range() {
        let conn = open_in_memory().unwrap();
        let code = get_or_create_app(&conn, r"C:\a\Code.exe", 0).unwrap();
        let game = get_or_create_app(&conn, r"C:\b\Game.exe", 0).unwrap();
        insert_record(&conn, RecordKind::Active, code, 100, 400).unwrap();
        insert_record(&conn, RecordKind::Active, code, 500, 600).unwrap();
        insert_record(&conn, RecordKind::Idle, code, 400, 500).unwrap();
        insert_record(&conn, RecordKind::Active, game, 2000, 2500).unwrap(); // outside range
        insert_launch(&conn, code, 90).unwrap();
        insert_launch(&conn, game, 150).unwrap();

        let totals = app_totals(&conn, 0, 1000).unwrap();
        assert_eq!(totals.len(), 2);
        assert_eq!(
            (
                totals[0].name.as_str(),
                totals[0].active_sec,
                totals[0].idle_sec,
                totals[0].launches
            ),
            ("Code", 400, 100, 1)
        );
        assert_eq!(
            (
                totals[1].name.as_str(),
                totals[1].active_sec,
                totals[1].launches
            ),
            ("Game", 0, 1)
        );
    }
}
