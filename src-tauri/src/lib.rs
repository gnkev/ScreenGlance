//! ScreenGlance core. The binary in `main.rs` only calls [`run`]; everything else
//! lives in this library crate so it can be unit-tested.

mod alerts;
mod commands;
mod control;
mod dashboard;
mod db;
mod export;
mod identity;
mod launches;
mod limits;
mod messages;
mod paths;
mod platform;
mod settings;
mod summary;
mod timeline;
mod tracker;
mod tray;
mod widget;

use std::error::Error;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

use identity::IdentityHandle;
use platform::SystemEvent;
use platform::windows::WinPlatform;
use platform::windows::events::{self, EventThread};
use tracker::day::{DayClock, SystemZone};
use tracker::{PauseRequest, TrackerConfig, TrackerHandle, TrackerMsg};

/// Current time as Unix seconds (UTC).
pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Locks a mutex. If another thread panicked while holding it, the mutex is
/// "poisoned"; we take the data anyway rather than crash, since none of our
/// shared state can be left half-updated in a dangerous way.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The Windows event listener, kept so it can be stopped on exit.
struct EventListener(Mutex<Option<EventThread>>);

/// Builds the app context from `tauri.conf.json` and the bundled front end.
///
/// `generate_context!` is a macro that runs at compile time: it reads the config
/// file and embeds the built front end (`../dist`) into the binary. That is why
/// `npm run build` must run before any cargo build, test or clippy.
fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    log_panics();
    let app = tauri::Builder::default()
        // Registered first: launching a second copy just opens the dashboard.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| dashboard::open(app)))
        .plugin(log_plugin())
        // "Start with Windows" adds a Run entry for this exe; `--autostart`
        // marks those launches in the log.
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--autostart"])
                .build(),
        )
        .setup(|app| setup(app.handle()))
        .register_uri_scheme_protocol(ICON_SCHEME, |_ctx, request| serve_icon(&request))
        .invoke_handler(tauri::generate_handler![
            commands::get_today_summary,
            commands::get_hourly_timeline,
            commands::get_range_summary,
            commands::get_app_detail,
            commands::get_timeline,
            commands::list_apps,
            commands::update_app,
            commands::set_app_icon,
            commands::reset_app_icon,
            commands::list_limits,
            commands::upsert_limit,
            commands::delete_limit,
            commands::snooze_limit,
            commands::current_alert,
            commands::get_daily_message,
            control::get_settings,
            control::update_settings,
            control::restart_app,
            control::quit_app,
            control::pause_tracking,
            control::get_widget_config,
            control::set_widget_options,
            control::show_widget,
            control::open_dashboard,
            control::take_dashboard_section,
            control::export_data,
            control::delete_all_data,
            control::open_folder,
        ])
        .build(context())
        .expect("error while building ScreenGlance");

    app.run(|app, event| match event {
        // Closing the last window must not quit: tracking lives on in the tray.
        // Quit from the tray menu passes an exit code, so it isn't caught here.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::Exit => shutdown(app),
        _ => {}
    });
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn Error>> {
    let db_path = paths::db_path()?;
    let at_login = std::env::args().any(|arg| arg == "--autostart");
    log::info!(
        "ScreenGlance {} starting{}; data in {}",
        env!("CARGO_PKG_VERSION"),
        if at_login { " with Windows" } else { "" },
        db_path.display()
    );

    let ui_db = db::open(&db_path)?;
    let tracker_db = db::open(&db_path)?;
    // Events go to every open window; with none open they cost nothing.
    let emitter = app.clone();
    let identity = identity::spawn(
        db::open(&db_path)?,
        paths::icons_dir()?,
        Box::new(move |info| {
            let _ = emitter.emit("app:new", info);
        }),
    )?;
    let settings = settings::Settings::load(&ui_db);
    let clock = DayClock::new(SystemZone, settings.day_reset);
    // Before any window exists, so every window starts in the right theme.
    app.set_theme(settings.theme.to_tauri());
    control::refresh_autostart(app);

    let config = TrackerConfig {
        idle_threshold_sec: settings.idle_timeout_sec,
        clock,
        ignore: control::ignore_rules(&settings.ignore_exes),
        on_new_apps: identity.notifier(),
        on_usage: Box::new({
            let emitter = app.clone();
            move |tick| {
                let _ = emitter.emit("usage:tick", tick);
            }
        }),
        on_limit: Box::new({
            let app = app.clone();
            move |alert| alerts::show(&app, alert)
        }),
    };
    let tray_app = app.clone();
    let tracker = tracker::spawn(
        WinPlatform::new(),
        tracker_db,
        config,
        Box::new(move |status| tray::show_status(&tray_app, status)),
    )?;

    let tx = tracker.sender();
    let listener = events::spawn(Box::new(move |event| {
        let _ = tx.send(TrackerMsg::System(event));
        if event == SystemEvent::EndingSession {
            // Windows may end the process right after this; wait for the save.
            tracker::flush_via(&tx, Duration::from_secs(3));
        }
    }))?;

    // Nothing is recorded until the disclaimer is accepted (onboarding).
    if settings.accepted_disclaimer.is_none() {
        tracker.pause(PauseRequest::UntilResumed);
    }
    app.manage(tracker);
    app.manage(identity);
    app.manage(EventListener(Mutex::new(Some(listener))));
    app.manage(widget::Widget::load(&ui_db));
    app.manage(commands::Db(Mutex::new(ui_db)));
    app.manage(commands::Clock(clock));
    app.manage(alerts::Alerts::default());
    app.manage(dashboard::PendingSection::default());
    let onboarded = settings.onboarded;
    app.manage(control::CurrentSettings(Mutex::new(settings)));
    tray::create(app)?;
    widget::startup(app);

    // First run: the dashboard opens on the welcome screen.
    if cfg!(debug_assertions) || !onboarded {
        dashboard::open(app);
    }
    Ok(())
}

/// Stops tracking and saves everything. Safe to call more than once.
pub(crate) fn shutdown(app: &AppHandle) {
    // Take the thread out first so the lock is released before waiting on it.
    let listener = app
        .try_state::<EventListener>()
        .and_then(|l| lock(&l.0).take());
    if let Some(thread) = listener {
        thread.stop();
    }
    if let Some(tracker) = app.try_state::<TrackerHandle>() {
        tracker.shutdown();
    }
    if let Some(identity) = app.try_state::<IdentityHandle>() {
        identity.shutdown();
    }
    log::info!("ScreenGlance stopped");
}

/// The dashboard loads app icons from `appicon://localhost/<app id>`
/// (`http://appicon.localhost/<app id>` on Windows), served from the icon
/// cache. Only numeric ids are accepted, so nothing else on disk is reachable.
const ICON_SCHEME: &str = "appicon";

fn serve_icon(request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let icon = request
        .uri()
        .path()
        .trim_start_matches('/')
        .parse::<u64>()
        .ok()
        .and_then(|id| {
            // The user's own pick wins over the app's icon.
            let file = format!("{id}.png");
            let custom = paths::custom_icons_dir().ok()?.join(&file);
            std::fs::read(custom)
                .ok()
                .or_else(|| std::fs::read(paths::icons_dir().ok()?.join(&file)).ok())
        });
    let response = match icon {
        // The UI adds `?v=<icon version>` to the URL, so a cached copy is
        // never stale and can be kept for good.
        Some(png) => Response::builder()
            .header(header::CONTENT_TYPE, "image/png")
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
            .body(png),
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new()),
    };
    response.unwrap_or_else(|e| {
        log::error!("icon response: {e}");
        Response::new(Vec::new())
    })
}

fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let own_level = if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };
    let mut builder = tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(Target::new(TargetKind::Stdout))
        .level(log::LevelFilter::Info)
        .level_for("screenglance_lib", own_level)
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .max_file_size(2_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(5));
    match paths::logs_dir() {
        Ok(dir) => {
            builder = builder.target(Target::new(TargetKind::Folder {
                path: dir,
                file_name: Some("screenglance".into()),
            }));
        }
        Err(e) => eprintln!("log folder unavailable, logging to console only: {e}"),
    }
    builder.build()
}

/// Sends panic messages to the log file as well as the console.
fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

// `#[cfg(test)]` means this module is compiled only for `cargo test`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_embedded() {
        let ctx = context();
        let config = ctx.config();
        assert_eq!(config.identifier, "com.screenglance.desktop");
        assert_eq!(config.product_name.as_deref(), Some("ScreenGlance"));
        // The dashboard is created on demand, not at startup.
        assert!(config.app.windows.is_empty());
    }
}
