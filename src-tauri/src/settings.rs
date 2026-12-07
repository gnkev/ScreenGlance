//! Tracker settings stored in the `settings` table. Read once at startup;
//! there's no screen to edit them until Phase 6, and changes need a restart.

use chrono::NaiveTime;
use rusqlite::Connection;

use crate::db::queries;
use crate::tracker::day::parse_reset;
use crate::tracker::ignore::DEFAULT_IGNORED_EXES;

pub const IDLE_TIMEOUT_SEC: &str = "idle_timeout_sec";
pub const DAY_RESET: &str = "day_reset";
pub const IGNORE_EXES: &str = "ignore_exes";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub idle_timeout_sec: i64,
    pub day_reset: NaiveTime,
    pub ignore_exes: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            idle_timeout_sec: 5 * 60,
            day_reset: NaiveTime::MIN,
            ignore_exes: DEFAULT_IGNORED_EXES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        }
    }
}

impl Settings {
    /// Missing or invalid values fall back to the defaults (with a warning).
    pub fn load(conn: &Connection) -> Self {
        let mut settings = Self::default();
        if let Some(value) = read(conn, IDLE_TIMEOUT_SEC) {
            match value.trim().parse::<i64>() {
                Ok(secs) if (60..=3600).contains(&secs) => settings.idle_timeout_sec = secs,
                _ => log::warn!("ignoring invalid {IDLE_TIMEOUT_SEC} '{value}'"),
            }
        }
        if let Some(value) = read(conn, DAY_RESET) {
            match parse_reset(&value) {
                Some(time) => settings.day_reset = time,
                None => log::warn!("ignoring invalid {DAY_RESET} '{value}'"),
            }
        }
        if let Some(value) = read(conn, IGNORE_EXES) {
            match serde_json::from_str::<Vec<String>>(&value) {
                Ok(list) => settings.ignore_exes = list,
                Err(e) => log::warn!("ignoring invalid {IGNORE_EXES}: {e}"),
            }
        }
        settings
    }
}

fn read(conn: &Connection, key: &str) -> Option<String> {
    queries::get_setting(conn, key).unwrap_or_else(|e| {
        log::warn!("could not read setting {key}: {e}");
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    fn set(conn: &Connection, key: &str, value: &str) {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)",
            [key, value],
        )
        .unwrap();
    }

    #[test]
    fn defaults_when_nothing_is_stored() {
        let conn = open_in_memory().unwrap();
        assert_eq!(Settings::load(&conn), Settings::default());
    }

    #[test]
    fn stored_values_override_defaults() {
        let conn = open_in_memory().unwrap();
        set(&conn, IDLE_TIMEOUT_SEC, "600");
        set(&conn, DAY_RESET, "04:00");
        set(&conn, IGNORE_EXES, r#"["Foo.exe"]"#);
        let s = Settings::load(&conn);
        assert_eq!(s.idle_timeout_sec, 600);
        assert_eq!(s.day_reset, NaiveTime::from_hms_opt(4, 0, 0).unwrap());
        assert_eq!(s.ignore_exes, vec!["Foo.exe".to_owned()]);
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let conn = open_in_memory().unwrap();
        set(&conn, IDLE_TIMEOUT_SEC, "5");
        set(&conn, DAY_RESET, "late");
        set(&conn, IGNORE_EXES, "not json");
        assert_eq!(Settings::load(&conn), Settings::default());
    }
}
