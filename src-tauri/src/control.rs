//! Commands behind the Settings screen, the widget's own settings panel and
//! first-run onboarding: settings, pausing, the widget, export and delete.

use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::commands::{Clock, Db, FLUSH_WAIT, db_error};
use crate::dashboard::{self, PendingSection};
use crate::platform::windows::shell;
use crate::settings::{IDLE_TIMEOUT_RANGE, Settings, Theme};
use crate::tracker::day::parse_reset;
use crate::tracker::ignore::IgnoreRules;
use crate::tracker::{PauseRequest, TrackerHandle};
use crate::widget::{self, Widget, WidgetConfig, WidgetOptions};
use crate::{export, lock, paths, unix_now};

/// The settings as saved, kept in Tauri's managed state.
pub struct CurrentSettings(pub Mutex<Settings>);

/// Sent to every window when a setting changes.
const SETTINGS_EVENT: &str = "settings:changed";
/// Most apps the "don't track" list may hold.
const MAX_IGNORED: usize = 200;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    idle_timeout_sec: i64,
    /// "HH:MM".
    day_reset: String,
    ignore_exes: Vec<String>,
    theme: Theme,
    start_with_windows: bool,
    disclaimer_accepted: bool,
    onboarded: bool,
    /// The day reset time was changed and applies after a restart.
    restart_needed: bool,
    version: &'static str,
    data_dir: String,
}

/// A change from the Settings screen or onboarding; `None` leaves it alone.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    idle_timeout_sec: Option<i64>,
    day_reset: Option<String>,
    ignore_exes: Option<Vec<String>>,
    theme: Option<Theme>,
    start_with_windows: Option<bool>,
    accept_disclaimer: Option<bool>,
    onboarded: Option<bool>,
}

/// Points an existing "Start with Windows" entry at this exe again. The
/// release is a portable exe, so after its folder is moved the Run entry
/// would start nothing.
pub fn refresh_autostart(app: &AppHandle) {
    let autostart = app.autolaunch();
    if autostart.is_enabled().unwrap_or(false)
        && let Err(e) = autostart.enable()
    {
        log::warn!("couldn't refresh the Start with Windows entry: {e}");
    }
}

fn view(app: &AppHandle, settings: &Settings) -> SettingsView {
    let running_reset = app.try_state::<Clock>().map(|c| c.0.reset());
    SettingsView {
        idle_timeout_sec: settings.idle_timeout_sec,
        day_reset: settings.day_reset.format("%H:%M").to_string(),
        ignore_exes: settings.ignore_exes.clone(),
        theme: settings.theme,
        start_with_windows: app.autolaunch().is_enabled().unwrap_or(false),
        disclaimer_accepted: settings.accepted_disclaimer.is_some(),
        onboarded: settings.onboarded,
        restart_needed: running_reset.is_some_and(|reset| reset != settings.day_reset),
        version: env!("CARGO_PKG_VERSION"),
        data_dir: paths::data_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_default(),
    }
}

/// "C:\Games\Game.exe" or " game.EXE " → "game.EXE"; `None` if it isn't an exe name.
fn clean_exe_name(value: &str) -> Option<String> {
    let name = value.trim().rsplit(['\\', '/']).next()?.trim();
    let is_exe = name.len() > 4 && name.to_ascii_lowercase().ends_with(".exe");
    is_exe.then(|| name.to_owned())
}

/// Checks a patch and applies it to a copy of `current`.
fn apply(current: &Settings, patch: &SettingsPatch) -> Result<Settings, String> {
    let mut next = current.clone();
    if let Some(secs) = patch.idle_timeout_sec {
        if !IDLE_TIMEOUT_RANGE.contains(&secs) {
            return Err("Idle timeout must be between 1 and 60 minutes.".into());
        }
        next.idle_timeout_sec = secs;
    }
    if let Some(value) = &patch.day_reset {
        next.day_reset = parse_reset(value).ok_or("Day reset must be a time like 04:00.")?;
    }
    if let Some(list) = &patch.ignore_exes {
        // Sorted, without duplicates (ignoring case).
        let mut seen = BTreeSet::new();
        let mut cleaned = Vec::new();
        for entry in list {
            let name = clean_exe_name(entry)
                .ok_or_else(|| format!("'{entry}' isn't a program name (like Game.exe)."))?;
            if seen.insert(name.to_lowercase()) {
                cleaned.push(name);
            }
        }
        if cleaned.len() > MAX_IGNORED {
            return Err(format!("At most {MAX_IGNORED} apps can be left untracked."));
        }
        cleaned.sort_by_key(|name| name.to_lowercase());
        next.ignore_exes = cleaned;
    }
    if let Some(theme) = patch.theme {
        next.theme = theme;
    }
    if patch.accept_disclaimer == Some(true) {
        next.accepted_disclaimer = Some(env!("CARGO_PKG_VERSION").to_owned());
    }
    if let Some(onboarded) = patch.onboarded {
        next.onboarded = onboarded;
    }
    Ok(next)
}

/// The tracker's ignore rules for a "don't track" list.
pub fn ignore_rules(user_exes: &[String]) -> IgnoreRules {
    let own_exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    IgnoreRules::with_defaults(user_exes, own_exe.as_deref())
}

#[tauri::command]
pub fn get_settings(app: AppHandle, settings: State<'_, CurrentSettings>) -> SettingsView {
    view(&app, &lock(&settings.0))
}

#[tauri::command(async)]
pub fn update_settings(
    app: AppHandle,
    patch: SettingsPatch,
    settings: State<'_, CurrentSettings>,
    db: State<'_, Db>,
    tracker: State<'_, TrackerHandle>,
) -> Result<SettingsView, String> {
    let (previous, next) = {
        let current = lock(&settings.0);
        (current.clone(), apply(&current, &patch)?)
    };
    if let Some(on) = patch.start_with_windows {
        let autostart = app.autolaunch();
        let result = if on {
            autostart.enable()
        } else {
            autostart.disable()
        };
        result.map_err(|e| {
            log::error!("could not change start with Windows: {e}");
            format!("Couldn't change \"Start with Windows\": {e}")
        })?;
    }
    next.save(&lock(&db.0)).map_err(db_error)?;
    if next.idle_timeout_sec != previous.idle_timeout_sec
        || next.ignore_exes != previous.ignore_exes
    {
        tracker.configure(next.idle_timeout_sec, ignore_rules(&next.ignore_exes));
    }
    if next.theme != previous.theme {
        app.set_theme(next.theme.to_tauri());
    }
    // Tracking waits for the disclaimer (see `setup`).
    if previous.accepted_disclaimer.is_none() && next.accepted_disclaimer.is_some() {
        log::info!("disclaimer accepted; tracking starts");
        tracker.pause(PauseRequest::Resume);
    }
    *lock(&settings.0) = next.clone();
    if next.theme != previous.theme {
        dashboard::update_icon(&app);
    }
    let view = view(&app, &next);
    let _ = app.emit(SETTINGS_EVENT, &view);
    Ok(view)
}

/// Restarts ScreenGlance (after changing the day reset time). Runs off the
/// UI thread, which Tauri needs to exit cleanly first.
#[tauri::command(async)]
pub fn restart_app(app: AppHandle) {
    log::info!("restarting");
    app.restart();
}

/// Quits ScreenGlance, as "Quit" in the tray menu (used when the
/// disclaimer isn't accepted).
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// "15m", "1h", "tomorrow" or "resume", as in the tray menu.
#[tauri::command]
pub fn pause_tracking(pause: String, tracker: State<'_, TrackerHandle>) -> Result<(), String> {
    let request = match pause.as_str() {
        "15m" => PauseRequest::ForSeconds(15 * 60),
        "1h" => PauseRequest::ForSeconds(60 * 60),
        "tomorrow" => PauseRequest::UntilTomorrow,
        "resume" => PauseRequest::Resume,
        _ => return Err(format!("unknown pause '{pause}'")),
    };
    tracker.pause(request);
    Ok(())
}

#[tauri::command]
pub fn get_widget_config(widget: State<'_, Widget>) -> WidgetConfig {
    widget.config()
}

/// Changes the widget's options; leave out what stays the same.
#[tauri::command(async)]
pub fn set_widget_options(app: AppHandle, options: WidgetOptions) -> Result<WidgetConfig, String> {
    widget::set_options(&app, options).ok_or_else(|| "widget not ready".into())
}

/// Shows or hides the widget. Runs off the UI thread: hiding destroys the
/// widget, which may be the window waiting for the answer.
#[tauri::command(async)]
pub fn show_widget(app: AppHandle, visible: bool) {
    if visible {
        widget::open(&app);
    } else {
        widget::hide(&app);
    }
}

/// Opens the dashboard, at `section` if given ("settings", ...).
#[tauri::command]
pub fn open_dashboard(app: AppHandle, section: Option<String>) {
    dashboard::open_at(&app, section.as_deref());
}

/// The section the dashboard was opened for, asked once it has loaded.
#[tauri::command]
pub fn take_dashboard_section(pending: State<'_, PendingSection>) -> Option<String> {
    pending.take()
}

/// Exports everything to a new folder in Downloads and shows it in
/// Explorer. Returns the folder.
#[tauri::command(async)]
pub fn export_data(
    tracker: State<'_, TrackerHandle>,
    db: State<'_, Db>,
    clock: State<'_, Clock>,
) -> Result<String, String> {
    tracker.flush(FLUSH_WAIT);
    let parent = shell::downloads_dir()
        .or_else(|| paths::data_dir().ok())
        .ok_or("Couldn't find the Downloads folder.")?;
    let json = export::write(&lock(&db.0), &clock.0, &parent, unix_now())?;
    shell::show_in_explorer(&json);
    let folder = json.parent().unwrap_or(&parent);
    log::info!("exported data to {}", folder.display());
    Ok(folder.display().to_string())
}

/// Deletes all tracked data (and with `reset_settings`, every setting), then
/// restarts. Tracking stops first so nothing is written in between.
#[tauri::command(async)]
pub fn delete_all_data(app: AppHandle, reset_settings: bool) -> Result<(), String> {
    log::warn!("deleting all data (settings too: {reset_settings})");
    crate::shutdown(&app);
    if let Some(db) = app.try_state::<Db>() {
        crate::db::wipe(&mut lock(&db.0), reset_settings).map_err(db_error)?;
    }
    if let Ok(icons) = paths::icons_dir() {
        let _ = std::fs::remove_dir_all(&icons);
    }
    if reset_settings {
        let _ = app.autolaunch().disable();
    }
    app.restart();
}

/// Opens the data folder ("data") or the log folder ("logs") in Explorer.
#[tauri::command]
pub fn open_folder(which: String) -> Result<(), String> {
    let dir = match which.as_str() {
        "data" => paths::data_dir(),
        "logs" => paths::logs_dir(),
        _ => return Err(format!("unknown folder '{which}'")),
    }
    .map_err(|e| e.to_string())?;
    shell::show_in_explorer(&dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    #[test]
    fn exe_names_are_cleaned_up() {
        assert_eq!(
            clean_exe_name(r" C:\Games\Game.exe "),
            Some("Game.exe".into())
        );
        assert_eq!(clean_exe_name("steam.EXE"), Some("steam.EXE".into()));
        assert_eq!(clean_exe_name("notes.txt"), None);
        assert_eq!(clean_exe_name(".exe"), None);
    }

    #[test]
    fn patches_are_checked_before_anything_changes() {
        let current = Settings::default();
        let bad_idle = SettingsPatch {
            idle_timeout_sec: Some(10),
            ..SettingsPatch::default()
        };
        assert!(apply(&current, &bad_idle).is_err());

        let patch = SettingsPatch {
            day_reset: Some("04:30".into()),
            ignore_exes: Some(vec!["b.exe".into(), r"C:\x\A.exe".into(), "B.EXE".into()]),
            theme: Some(Theme::Dark),
            accept_disclaimer: Some(true),
            ..SettingsPatch::default()
        };
        let next = apply(&current, &patch).unwrap();
        assert_eq!(next.day_reset, NaiveTime::from_hms_opt(4, 30, 0).unwrap());
        assert_eq!(
            next.ignore_exes,
            vec!["A.exe".to_owned(), "b.exe".to_owned()]
        );
        assert_eq!(next.theme, Theme::Dark);
        assert_eq!(
            next.accepted_disclaimer.as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(next.idle_timeout_sec, current.idle_timeout_sec);
    }
}
