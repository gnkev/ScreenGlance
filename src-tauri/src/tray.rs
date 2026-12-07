//! Tray icon and menu (SPEC §12): open the dashboard or its settings, show
//! or hide the widget, pause, resume, quit.

use chrono::{Local, TimeZone};
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::tracker::{PauseRequest, TrackerHandle, TrackerStatus, UNTIL_RESUMED};
use crate::{dashboard, widget};

const TRAY_ID: &str = "main";

/// Menu entries whose state changes with the tracker status.
struct TrayMenu {
    widget: CheckMenuItem<Wry>,
    pause: Submenu<Wry>,
    resume: MenuItem<Wry>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open dashboard", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let show_widget =
        CheckMenuItem::with_id(app, "widget", "Show widget", true, false, None::<&str>)?;
    let pause_15m = MenuItem::with_id(app, "pause_15m", "For 15 minutes", true, None::<&str>)?;
    let pause_1h = MenuItem::with_id(app, "pause_1h", "For 1 hour", true, None::<&str>)?;
    let pause_tomorrow =
        MenuItem::with_id(app, "pause_tomorrow", "Until tomorrow", true, None::<&str>)?;
    let pause = Submenu::with_items(
        app,
        "Pause tracking",
        true,
        &[&pause_15m, &pause_1h, &pause_tomorrow],
    )?;
    let resume = MenuItem::with_id(app, "resume", "Resume tracking", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit ScreenGlance", true, None::<&str>)?;
    let separator_1 = PredefinedMenuItem::separator(app)?;
    let separator_2 = PredefinedMenuItem::separator(app)?;

    // `&dyn IsMenuItem` lets one list hold different kinds of menu entries.
    let items: [&dyn IsMenuItem<Wry>; 8] = [
        &open,
        &settings,
        &show_widget,
        &separator_1,
        &pause,
        &resume,
        &separator_2,
        &quit,
    ];
    let menu = Menu::with_items(app, &items)?;

    // `include_image!` decodes the PNG at compile time and embeds the pixels.
    // The tray uses just the cat's head, which reads better at 16 px than the
    // full app icon.
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(tauri::include_image!("icons/tray.png"))
        .tooltip("ScreenGlance")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                dashboard::open(tray.app_handle());
            }
        })
        .build(app)?;
    app.manage(TrayMenu {
        widget: show_widget,
        pause,
        resume,
    });
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let pause = |request| {
        if let Some(tracker) = app.try_state::<TrackerHandle>() {
            tracker.pause(request);
        }
    };
    match id {
        "open" => dashboard::open(app),
        "settings" => dashboard::open_at(app, Some("settings")),
        // The menu ticks or unticks the item itself before telling us.
        "widget" => {
            let checked = app
                .try_state::<TrayMenu>()
                .and_then(|menu| menu.widget.is_checked().ok())
                .unwrap_or(false);
            if checked {
                widget::open(app);
            } else {
                widget::hide(app);
            }
        }
        "pause_15m" => pause(PauseRequest::ForSeconds(15 * 60)),
        "pause_1h" => pause(PauseRequest::ForSeconds(60 * 60)),
        "pause_tomorrow" => pause(PauseRequest::UntilTomorrow),
        "resume" => pause(PauseRequest::Resume),
        "quit" => app.exit(0),
        _ => {}
    }
}

/// Keeps the "Show widget" tick in step with the widget.
pub fn show_widget_checked(app: &AppHandle, shown: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(menu) = handle.try_state::<TrayMenu>() {
            let _ = menu.widget.set_checked(shown);
        }
    });
}

/// Called from the tracker thread whenever its status changes. The update is
/// queued onto the UI thread without waiting, so the tracker never blocks on it.
pub fn show_status(app: &AppHandle, status: &TrackerStatus) {
    let handle = app.clone();
    let status = status.clone();
    let _ = app.run_on_main_thread(move || apply_status(&handle, &status));
}

fn apply_status(app: &AppHandle, status: &TrackerStatus) {
    let paused = status.paused_until.is_some();
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.pause.set_enabled(!paused);
        let _ = menu.resume.set_enabled(paused);
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip(status)));
    }
}

fn tooltip(status: &TrackerStatus) -> String {
    if status.paused_until == Some(UNTIL_RESUMED) {
        "ScreenGlance: paused".into()
    } else if let Some(until) = status.paused_until {
        let time = Local
            .timestamp_opt(until, 0)
            .single()
            .map(|t| t.format("%H:%M").to_string())
            .unwrap_or_default();
        format!("ScreenGlance: paused until {time}")
    } else if status.locked {
        "ScreenGlance: locked".into()
    } else if status.idle {
        "ScreenGlance: idle".into()
    } else if let Some(app) = &status.foreground {
        format!("ScreenGlance: tracking {app}")
    } else {
        "ScreenGlance".into()
    }
}
