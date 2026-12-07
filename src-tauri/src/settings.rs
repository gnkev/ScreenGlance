//! App settings stored in the `settings` table (key → text value), edited
//! on the Settings screen. Missing or invalid values fall back to defaults.
//! The widget keeps its own options under the `widget` key (see widget.rs).

use chrono::NaiveTime;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::db::queries;
use crate::tracker::day::parse_reset;

pub const IDLE_TIMEOUT_SEC: &str = "idle_timeout_sec";
pub const DAY_RESET: &str = "day_reset";
pub const IGNORE_EXES: &str = "ignore_exes";
pub const THEME: &str = "theme";
/// The version whose disclaimer was accepted (first-run onboarding).
pub const ACCEPTED_DISCLAIMER: &str = "accepted_disclaimer";
pub const ONBOARDED: &str = "onboarded";

/// Idle timeout range, in seconds (1 minute to 1 hour).
pub const IDLE_TIMEOUT_RANGE: std::ops::RangeInclusive<i64> = 60..=3600;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follow the Windows app theme.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn key(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Theme::System),
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }

    /// For Tauri: `None` follows Windows.
    pub fn to_tauri(self) -> Option<tauri::Theme> {
        match self {
            Theme::System => None,
            Theme::Light => Some(tauri::Theme::Light),
            Theme::Dark => Some(tauri::Theme::Dark),
        }
    }

    /// Light or dark as shown: `System` asks Windows' app mode.
    pub fn resolve(self) -> tauri::Theme {
        self.to_tauri().unwrap_or_else(|| {
            let light = crate::platform::windows::registry::read_dword(
                crate::platform::windows::registry::Root::CurrentUser,
                r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "AppsUseLightTheme",
            );
            // Missing (older Windows) means light, as Windows itself assumes.
            if light == Some(0) {
                tauri::Theme::Dark
            } else {
                tauri::Theme::Light
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub idle_timeout_sec: i64,
    pub day_reset: NaiveTime,
    /// Apps you chose not to track (exe file names). The built-in list of
    /// Windows shell surfaces (`DEFAULT_IGNORED_EXES`) always applies too.
    pub ignore_exes: Vec<String>,
    pub theme: Theme,
    pub accepted_disclaimer: Option<String>,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            idle_timeout_sec: 5 * 60,
            day_reset: NaiveTime::MIN,
            ignore_exes: Vec::new(),
            theme: Theme::System,
            accepted_disclaimer: None,
            onboarded: false,
        }
    }
}

impl Settings {
    /// Missing or invalid values fall back to the defaults (with a warning).
    pub fn load(conn: &Connection) -> Self {
        let mut settings = Self::default();
        if let Some(value) = read(conn, IDLE_TIMEOUT_SEC) {
            match value.trim().parse::<i64>() {
                Ok(secs) if IDLE_TIMEOUT_RANGE.contains(&secs) => settings.idle_timeout_sec = secs,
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
        if let Some(value) = read(conn, THEME) {
            match Theme::parse(&value) {
                Some(theme) => settings.theme = theme,
                None => log::warn!("ignoring invalid {THEME} '{value}'"),
            }
        }
        settings.accepted_disclaimer = read(conn, ACCEPTED_DISCLAIMER);
        settings.onboarded = read(conn, ONBOARDED).is_some_and(|v| v == "1");
        settings
    }

    /// Writes every setting (they're few, and this keeps saving in one place).
    pub fn save(&self, conn: &Connection) -> rusqlite::Result<()> {
        queries::set_setting(conn, IDLE_TIMEOUT_SEC, &self.idle_timeout_sec.to_string())?;
        queries::set_setting(conn, DAY_RESET, &self.day_reset.format("%H:%M").to_string())?;
        let ignore = serde_json::to_string(&self.ignore_exes).unwrap_or_else(|_| "[]".into());
        queries::set_setting(conn, IGNORE_EXES, &ignore)?;
        queries::set_setting(conn, THEME, self.theme.key())?;
        if let Some(version) = &self.accepted_disclaimer {
            queries::set_setting(conn, ACCEPTED_DISCLAIMER, version)?;
        }
        queries::set_setting(conn, ONBOARDED, if self.onboarded { "1" } else { "0" })?;
        Ok(())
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
        set(&conn, THEME, "dark");
        set(&conn, ONBOARDED, "1");
        let s = Settings::load(&conn);
        assert_eq!(s.idle_timeout_sec, 600);
        assert_eq!(s.day_reset, NaiveTime::from_hms_opt(4, 0, 0).unwrap());
        assert_eq!(s.ignore_exes, vec!["Foo.exe".to_owned()]);
        assert_eq!(s.theme, Theme::Dark);
        assert!(s.onboarded);
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let conn = open_in_memory().unwrap();
        set(&conn, IDLE_TIMEOUT_SEC, "5");
        set(&conn, DAY_RESET, "late");
        set(&conn, IGNORE_EXES, "not json");
        set(&conn, THEME, "purple");
        assert_eq!(Settings::load(&conn), Settings::default());
    }

    #[test]
    fn saves_and_loads_back() {
        let conn = open_in_memory().unwrap();
        let settings = Settings {
            idle_timeout_sec: 900,
            day_reset: NaiveTime::from_hms_opt(4, 30, 0).unwrap(),
            ignore_exes: vec!["Game.exe".into()],
            theme: Theme::Light,
            accepted_disclaimer: Some("0.8.0-beta".into()),
            onboarded: true,
        };
        settings.save(&conn).unwrap();
        assert_eq!(Settings::load(&conn), settings);
    }
}
