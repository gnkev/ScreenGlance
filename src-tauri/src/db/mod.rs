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
