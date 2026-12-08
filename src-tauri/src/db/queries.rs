//! SQL queries. Every function takes `&Connection`, which also accepts a
//! transaction (a `Transaction` derefs to a `Connection`).

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use crate::identity::names;
use crate::platform::exe_file_name;
use crate::timeline::Span;
use crate::tracker::session::RecordKind;

pub fn load_app_ids(conn: &Connection) -> rusqlite::Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare("SELECT exe_path, id FROM apps")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

/// Creates the app with a name from its file; the identity thread replaces
/// that with the real name shortly after.
pub fn get_or_create_app(conn: &Connection, exe_path: &str, now: i64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO apps (exe_path, display_name, created_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (exe_path) DO NOTHING",
        params![exe_path, names::from_exe(exe_path), now],
    )?;
    conn.query_row(
        "SELECT id FROM apps WHERE exe_path = ?1",
        [exe_path],
        |row| row.get(0),
    )
}

/// The name shown for an exe: the user's rename, else the resolved name.
pub fn app_name_for_exe(conn: &Connection, exe_path: &str) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached("SELECT COALESCE(custom_name, display_name) FROM apps WHERE exe_path = ?1")?
        .query_row([exe_path], |row| row.get(0))
        .optional()
}

/// How the UI shows an app wherever it appears: name, icon and category.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub app_id: i64,
    pub exe_path: String,
    /// Exe file name, e.g. `Code.exe`; picks the monogram colour.
    pub exe_name: String,
    /// What to show: `custom_name` if set, else `display_name`.
    pub name: String,
    pub display_name: String,
    pub custom_name: Option<String>,
    /// One of `identity::categories::ALL`; "Other" until known.
    pub category: String,
    /// Changes whenever the cached icon does; `None` = no icon, show a monogram.
    pub icon_version: Option<i64>,
    pub hidden: bool,
    /// The user picked this icon (see [`set_custom_icon`]).
    pub custom_icon: bool,
}

/// Columns read by [`app_info_row`], for a query over `apps a`.
const APP_INFO_COLUMNS: &str = "a.id, a.exe_path, COALESCE(a.custom_name, a.display_name),
     a.display_name, a.custom_name, COALESCE(a.category, 'Other'),
     COALESCE(a.custom_icon_at, CASE WHEN a.icon_path IS NOT NULL THEN COALESCE(a.identity_at, 0) END),
     a.hidden, a.custom_icon_at IS NOT NULL";

/// How many columns [`APP_INFO_COLUMNS`] has; a query's own columns follow.
const APP_INFO_COUNT: usize = 9;

fn app_info_row(row: &Row<'_>) -> rusqlite::Result<AppInfo> {
    let exe_path: String = row.get(1)?;
    Ok(AppInfo {
        app_id: row.get(0)?,
        exe_name: exe_file_name(&exe_path).to_owned(),
        exe_path,
        name: row.get(2)?,
        display_name: row.get(3)?,
        custom_name: row.get(4)?,
        category: row.get(5)?,
        icon_version: row.get(6)?,
        hidden: row.get(7)?,
        custom_icon: row.get(8)?,
    })
}

/// Every app ever seen, by name.
pub fn list_apps(conn: &Connection) -> rusqlite::Result<Vec<AppInfo>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {APP_INFO_COLUMNS} FROM apps a ORDER BY COALESCE(a.custom_name, a.display_name) COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], app_info_row)?;
    rows.collect()
}

pub fn app_info(conn: &Connection, app_id: i64) -> rusqlite::Result<Option<AppInfo>> {
    conn.query_row(
        &format!("SELECT {APP_INFO_COLUMNS} FROM apps a WHERE a.id = ?1"),
        [app_id],
        app_info_row,
    )
    .optional()
}

/// Records that the user picked an icon for the app. The version always
/// moves forward, so the UI never shows a cached older picture. `false` if
/// there's no such app.
pub fn set_custom_icon(conn: &Connection, app_id: i64, now: i64) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE apps SET custom_icon_at =
             MAX(?2, COALESCE(custom_icon_at, 0) + 1, COALESCE(identity_at, 0) + 1)
         WHERE id = ?1",
        params![app_id, now],
    )?;
    Ok(changed > 0)
}

/// Goes back to the app's own icon (or a monogram).
pub fn clear_custom_icon(conn: &Connection, app_id: i64) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE apps SET custom_icon_at = NULL WHERE id = ?1",
        [app_id],
    )?;
    Ok(changed > 0)
}

/// When the app was first seen (Unix seconds).
pub fn app_created_at(conn: &Connection, app_id: i64) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT created_at FROM apps WHERE id = ?1",
        [app_id],
        |row| row.get(0),
    )
    .optional()
}

pub fn hidden_app_ids(conn: &Connection) -> rusqlite::Result<HashSet<i64>> {
    let mut stmt = conn.prepare_cached("SELECT id FROM apps WHERE hidden = 1")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// App id → category (`Other` when none is set), for category limits.
pub fn app_categories(conn: &Connection) -> rusqlite::Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare_cached("SELECT id, COALESCE(category, 'Other') FROM apps")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub fn app_infos_by_id(conn: &Connection) -> rusqlite::Result<HashMap<i64, AppInfo>> {
    Ok(list_apps(conn)?
        .into_iter()
        .map(|app| (app.app_id, app))
        .collect())
}

/// A user edit. `None` leaves a field as it is; for the name and category,
/// `Some(None)` clears the user's choice.
#[derive(Debug, Default)]
pub struct AppEdit {
    pub custom_name: Option<Option<String>>,
    pub category: Option<Option<String>>,
    pub hidden: Option<bool>,
}

/// Applies an edit; returns `false` if there is no such app.
pub fn update_app(conn: &mut Connection, app_id: i64, edit: &AppEdit) -> rusqlite::Result<bool> {
    let tx = conn.transaction()?;
    let exists = tx
        .query_row("SELECT 1 FROM apps WHERE id = ?1", [app_id], |_| Ok(()))
        .optional()?
        .is_some();
    if !exists {
        return Ok(false);
    }
    if let Some(name) = &edit.custom_name {
        tx.execute(
            "UPDATE apps SET custom_name = ?2 WHERE id = ?1",
            params![app_id, name],
        )?;
    }
    if let Some(category) = &edit.category {
        tx.execute(
            "UPDATE apps SET category = ?2 WHERE id = ?1",
            params![app_id, category],
        )?;
    }
    if let Some(hidden) = edit.hidden {
        tx.execute(
            "UPDATE apps SET hidden = ?2 WHERE id = ?1",
            params![app_id, hidden],
        )?;
    }
    tx.commit()?;
    Ok(true)
}

/// What the identity thread knows about an app before resolving it.
#[derive(Debug)]
pub struct AppIdentity {
    pub id: i64,
    pub exe_path: String,
    pub icon_path: Option<String>,
    pub category: Option<String>,
    /// Whether it has been resolved at least once.
    pub resolved: bool,
}

/// One app (`Some(id)`) or all of them (`None`).
pub fn app_identities(conn: &Connection, id: Option<i64>) -> rusqlite::Result<Vec<AppIdentity>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, exe_path, icon_path, category, identity_at IS NOT NULL
         FROM apps WHERE ?1 IS NULL OR id = ?1",
    )?;
    let rows = stmt.query_map([id], |row| {
        Ok(AppIdentity {
            id: row.get(0)?,
            exe_path: row.get(1)?,
            icon_path: row.get(2)?,
            category: row.get(3)?,
            resolved: row.get(4)?,
        })
    })?;
    rows.collect()
}

pub struct IdentityUpdate<'a> {
    pub display_name: &'a str,
    pub name_source: &'a str,
    pub icon_path: Option<&'a str>,
    /// Whether the icon file was (re)written or removed; bumps the version
    /// the UI uses to refetch it.
    pub icon_changed: bool,
    /// Only used if the app has no category yet (never overrides the user's).
    pub category: Option<&'a str>,
}

pub fn save_identity(
    conn: &Connection,
    app_id: i64,
    update: &IdentityUpdate<'_>,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE apps SET display_name = ?2, name_source = ?3, icon_path = ?4,
             category = COALESCE(category, ?5),
             identity_at = CASE WHEN ?6 OR identity_at IS NULL THEN ?7 ELSE identity_at END
         WHERE id = ?1",
        params![
            app_id,
            update.display_name,
            update.name_source,
            update.icon_path,
            update.category,
            update.icon_changed,
            now
        ],
    )?;
    Ok(())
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

pub fn insert_pc_on(conn: &Connection, start: i64, end: i64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO pc_on (start_ts, end_ts) VALUES (?1, ?2)",
        params![start, end],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn update_pc_on_end(conn: &Connection, row: i64, end: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE pc_on SET end_ts = ?2 WHERE id = ?1",
        params![row, end],
    )?;
    Ok(())
}

pub fn delete_pc_on(conn: &Connection, row: i64) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM pc_on WHERE id = ?1", [row])?;
    Ok(())
}

/// Seconds the PC was on in `[start, end)`. Rows never cross a day
/// boundary, so for a day range the start decides which day a row is in.
pub fn pc_on_sec(conn: &Connection, start: i64, end: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COALESCE(SUM(end_ts - start_ts), 0) FROM pc_on
         WHERE start_ts >= ?1 AND start_ts < ?2",
        params![start, end],
        |row| row.get(0),
    )
}

/// When "PC on" was first recorded; `None` before the first span.
pub fn pc_on_since(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT MIN(start_ts) FROM pc_on", [], |row| row.get(0))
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

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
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
    query_spans(conn, sql, params![start, end])
}

/// Like [`spans_in_range`], for one app.
pub fn app_spans_in_range(
    conn: &Connection,
    kind: RecordKind,
    app_id: i64,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<Span>> {
    let sql = match kind {
        RecordKind::Active => {
            "SELECT app_id, start_ts, end_ts FROM sessions
             WHERE app_id = ?1 AND start_ts >= ?2 AND start_ts < ?3 ORDER BY start_ts"
        }
        RecordKind::Idle => {
            "SELECT app_id, start_ts, end_ts FROM idle_periods
             WHERE app_id = ?1 AND start_ts >= ?2 AND start_ts < ?3 ORDER BY start_ts"
        }
    };
    query_spans(conn, sql, params![app_id, start, end])
}

fn query_spans(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> rusqlite::Result<Vec<Span>> {
    let mut stmt = conn.prepare_cached(sql)?;
    let rows = stmt.query_map(params, |row| {
        Ok(Span {
            app_id: row.get(0)?,
            start: row.get(1)?,
            end: row.get(2)?,
        })
    })?;
    rows.collect()
}

/// Launch times in `[start, end)`, sorted, for one app or (`None`) all apps.
pub fn launch_times(
    conn: &Connection,
    app_id: Option<i64>,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT ts FROM launches
         WHERE ts >= ?1 AND ts < ?2 AND (?3 IS NULL OR app_id = ?3) ORDER BY ts",
    )?;
    let rows = stmt.query_map(params![start, end, app_id], |row| row.get(0))?;
    rows.collect()
}

/// One app's time and launches over some period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub active_sec: i64,
    pub idle_sec: i64,
    pub launches: i64,
}

/// Saved usage per app in `[start, end)`, hidden apps included.
pub fn usage_by_app(
    conn: &Connection,
    start: i64,
    end: i64,
) -> rusqlite::Result<HashMap<i64, Usage>> {
    let mut out: HashMap<i64, Usage> = HashMap::new();
    let mut stmt = conn.prepare_cached(
        "SELECT app_id, SUM(end_ts - start_ts) FROM sessions
         WHERE start_ts >= ?1 AND start_ts < ?2 GROUP BY app_id",
    )?;
    for row in stmt.query_map(params![start, end], |r| {
        Ok((r.get::<_, i64>(0)?, r.get(1)?))
    })? {
        let (id, sec) = row?;
        out.entry(id).or_default().active_sec = sec;
    }
    let mut stmt = conn.prepare_cached(
        "SELECT app_id, SUM(end_ts - start_ts) FROM idle_periods
         WHERE start_ts >= ?1 AND start_ts < ?2 GROUP BY app_id",
    )?;
    for row in stmt.query_map(params![start, end], |r| {
        Ok((r.get::<_, i64>(0)?, r.get(1)?))
    })? {
        let (id, sec) = row?;
        out.entry(id).or_default().idle_sec = sec;
    }
    let mut stmt = conn.prepare_cached(
        "SELECT app_id, COUNT(*) FROM launches WHERE ts >= ?1 AND ts < ?2 GROUP BY app_id",
    )?;
    for row in stmt.query_map(params![start, end], |r| {
        Ok((r.get::<_, i64>(0)?, r.get(1)?))
    })? {
        let (id, count) = row?;
        out.entry(id).or_default().launches = count;
    }
    Ok(out)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTotal {
    /// `flatten` merges the app's fields into this object in the JSON.
    #[serde(flatten)]
    pub app: AppInfo,
    pub active_sec: i64,
    pub idle_sec: i64,
    pub launches: i64,
}

/// Per-app active time, idle time and launches in `[start, end)`.
pub fn app_totals(conn: &Connection, start: i64, end: i64) -> rusqlite::Result<Vec<AppTotal>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT * FROM (
             SELECT {APP_INFO_COLUMNS},
                 COALESCE((SELECT SUM(s.end_ts - s.start_ts) FROM sessions s
                           WHERE s.app_id = a.id AND s.start_ts >= ?1 AND s.start_ts < ?2), 0) AS active_sec,
                 COALESCE((SELECT SUM(i.end_ts - i.start_ts) FROM idle_periods i
                           WHERE i.app_id = a.id AND i.start_ts >= ?1 AND i.start_ts < ?2), 0) AS idle_sec,
                 (SELECT COUNT(*) FROM launches l
                  WHERE l.app_id = a.id AND l.ts >= ?1 AND l.ts < ?2) AS launches,
                 COALESCE(a.custom_name, a.display_name) AS sort_name
             FROM apps a WHERE a.hidden = 0
         )
         WHERE active_sec > 0 OR idle_sec > 0 OR launches > 0
         ORDER BY active_sec DESC, launches DESC, sort_name"
    ))?;
    let rows = stmt.query_map(params![start, end], |row| {
        Ok(AppTotal {
            app: app_info_row(row)?,
            active_sec: row.get(APP_INFO_COUNT)?,
            idle_sec: row.get(APP_INFO_COUNT + 1)?,
            launches: row.get(APP_INFO_COUNT + 2)?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    #[test]
    fn creating_an_app_twice_returns_the_same_id() {
        let conn = open_in_memory().unwrap();
        let a = get_or_create_app(&conn, r"C:\a\Code.exe", 1).unwrap();
        let b = get_or_create_app(&conn, r"C:\a\Code.exe", 2).unwrap();
        assert_eq!(a, b);
        assert_eq!(app_infos_by_id(&conn).unwrap()[&a].name, "Code");
    }

    #[test]
    fn a_custom_icon_wins_until_cleared() {
        let conn = open_in_memory().unwrap();
        let id = get_or_create_app(&conn, r"C:\a\Tool.exe", 0).unwrap();
        // No icon of its own: a monogram.
        assert_eq!(app_info(&conn, id).unwrap().unwrap().icon_version, None);

        assert!(set_custom_icon(&conn, id, 100).unwrap());
        let info = app_info(&conn, id).unwrap().unwrap();
        assert_eq!((info.icon_version, info.custom_icon), (Some(100), true));
        // Picked again within the same second: still a new version.
        set_custom_icon(&conn, id, 100).unwrap();
        assert_eq!(
            app_info(&conn, id).unwrap().unwrap().icon_version,
            Some(101)
        );

        assert!(clear_custom_icon(&conn, id).unwrap());
        let info = app_info(&conn, id).unwrap().unwrap();
        assert_eq!((info.icon_version, info.custom_icon), (None, false));
        assert!(!set_custom_icon(&conn, id + 1, 100).unwrap());
    }

    #[test]
    fn identity_fills_in_names_but_never_overrides_the_user() {
        let mut conn = open_in_memory().unwrap();
        let id = get_or_create_app(&conn, r"C:\a\Code.exe", 0).unwrap();
        let fresh = &app_identities(&conn, Some(id)).unwrap()[0];
        assert!(!fresh.resolved);
        let info = &list_apps(&conn).unwrap()[0];
        assert_eq!((info.category.as_str(), info.icon_version), ("Other", None));

        let edit = AppEdit {
            category: Some(Some("Productivity".into())),
            ..AppEdit::default()
        };
        assert!(update_app(&mut conn, id, &edit).unwrap());
        let update = IdentityUpdate {
            display_name: "Visual Studio Code",
            name_source: "version",
            icon_path: Some(r"C:\icons\1.png"),
            icon_changed: true,
            category: Some("Coding"),
        };
        save_identity(&conn, id, &update, 50).unwrap();
        let info = &list_apps(&conn).unwrap()[0];
        assert_eq!(info.name, "Visual Studio Code");
        assert_eq!(info.category, "Productivity"); // the user's pick stays
        assert_eq!(info.icon_version, Some(50));
        assert_eq!(info.exe_name, "Code.exe");

        let rename = AppEdit {
            custom_name: Some(Some("VS Code".into())),
            ..AppEdit::default()
        };
        update_app(&mut conn, id, &rename).unwrap();
        let same_icon = IdentityUpdate {
            icon_changed: false,
            ..update
        };
        save_identity(&conn, id, &same_icon, 60).unwrap();
        assert_eq!(list_apps(&conn).unwrap()[0].icon_version, Some(50));
        assert_eq!(
            app_name_for_exe(&conn, r"C:\a\Code.exe")
                .unwrap()
                .as_deref(),
            Some("VS Code")
        );
        let info = &list_apps(&conn).unwrap()[0];
        assert_eq!(
            (info.name.as_str(), info.display_name.as_str()),
            ("VS Code", "Visual Studio Code")
        );

        let reset = AppEdit {
            custom_name: Some(None),
            ..AppEdit::default()
        };
        update_app(&mut conn, id, &reset).unwrap();
        assert_eq!(list_apps(&conn).unwrap()[0].name, "Visual Studio Code");
        assert!(!update_app(&mut conn, 999, &reset).unwrap());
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
                totals[0].app.name.as_str(),
                totals[0].active_sec,
                totals[0].idle_sec,
                totals[0].launches
            ),
            ("Code", 400, 100, 1)
        );
        let usage = usage_by_app(&conn, 0, 1000).unwrap();
        assert_eq!(
            usage[&code],
            Usage {
                active_sec: 400,
                idle_sec: 100,
                launches: 1
            }
        );
        assert_eq!(launch_times(&conn, None, 0, 1000).unwrap(), vec![90, 150]);
        assert_eq!(launch_times(&conn, Some(game), 0, 1000).unwrap(), vec![150]);
        assert_eq!(
            app_spans_in_range(&conn, RecordKind::Active, code, 0, 1000)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            (
                totals[1].app.name.as_str(),
                totals[1].active_sec,
                totals[1].launches
            ),
            ("Game", 0, 1)
        );
    }
}
