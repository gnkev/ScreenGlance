//! SQLite storage (SPEC §6), in `%APPDATA%\ScreenGlance\data.db`.

pub mod limits;
pub mod migrations;
pub mod queries;

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

/// Opens (or creates) the database and brings its schema up to date.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    init(Connection::open(path)?)
}

#[cfg(test)]
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    init(Connection::open_in_memory()?)
}

fn init(mut conn: Connection) -> rusqlite::Result<Connection> {
    conn.busy_timeout(Duration::from_secs(5))?;
    // WAL lets the dashboard read while the tracker writes.
    let _mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    migrations::run(&mut conn)?;
    Ok(conn)
}

/// Deletes all tracked data: usage, apps, limits and message history, and
/// with `settings` also every setting. Then compacts the file, so the
/// deleted data doesn't linger in free pages.
pub fn wipe(conn: &mut Connection, settings: bool) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    // Children before parents, for the foreign keys.
    for table in [
        "limit_events",
        "limit_extensions",
        "limits",
        "message_history",
        "launches",
        "idle_periods",
        "sessions",
        "pc_on",
        "apps",
    ] {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
    }
    if settings {
        tx.execute("DELETE FROM settings", [])?;
    }
    tx.commit()?;
    conn.execute_batch("VACUUM")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn wipe_deletes_everything_but_settings_unless_asked() {
        let mut conn = open_in_memory().unwrap();
        let app = queries::get_or_create_app(&conn, r"C:\a.exe", 0).unwrap();
        conn.execute(
            "INSERT INTO sessions (app_id, start_ts, end_ts, active_sec) VALUES (?1, 0, 60, 60)",
            [app],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO limits (scope, target, minutes, days_mask, mode, enabled)
             VALUES ('total', NULL, 60, 127, 'gentle', 1)",
            [],
        )
        .unwrap();
        queries::set_setting(&conn, "theme", "dark").unwrap();
        queries::insert_pc_on(&conn, 0, 60).unwrap();

        wipe(&mut conn, false).unwrap();
        for table in ["sessions", "apps", "limits", "pc_on"] {
            assert_eq!(count(&conn, table), 0, "{table}");
        }
        assert_eq!(count(&conn, "settings"), 1);

        wipe(&mut conn, true).unwrap();
        assert_eq!(count(&conn, "settings"), 0);
    }
}
