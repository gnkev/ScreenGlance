//! The dashboard window. It's created on demand and destroyed when closed
//! (SPEC §3) so it costs no memory while you're not looking at it. While it
//! exists, the tracker sends live `usage:tick` events.

use std::sync::Mutex;

use tauri::image::Image;
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::control::CurrentSettings;
use crate::lock;
use crate::tracker::TrackerHandle;

pub const LABEL: &str = "main";
/// Tells an open dashboard to show a section (e.g. "settings").
const NAVIGATE_EVENT: &str = "dashboard:navigate";

/// A section to show once a dashboard that's being created has loaded.
#[derive(Default)]
pub struct PendingSection(Mutex<Option<String>>);

impl PendingSection {
    /// The section asked for before the page loaded, if any (once).
    pub fn take(&self) -> Option<String> {
        lock(&self.0).take()
    }
}

/// Shows the dashboard, creating it if needed.
pub fn open(app: &AppHandle) {
    open_at(app, None);
}

/// Shows the dashboard at `section` ("today", "settings", ...), or wherever
/// it was if `None`.
pub fn open_at(app: &AppHandle, section: Option<&str>) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(section) = section {
            let _ = app.emit_to(LABEL, NAVIGATE_EVENT, section);
        }
        return;
    }
    if let (Some(section), Some(pending)) = (section, app.try_state::<PendingSection>()) {
        *lock(&pending.0) = Some(section.to_owned());
    }
    // Build from a separate thread: creating a window inside a tray or menu
    // handler can deadlock on Windows.
    let app = app.clone();
    std::thread::spawn(move || {
        let result = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::default())
            .title("ScreenGlance")
            .inner_size(1180.0, 800.0)
            .min_inner_size(860.0, 560.0)
            .center()
            // Tauri's file-drop handling would swallow the page's own drag
            // and drop (rearranging Settings cards); no files are dropped here.
            .disable_drag_drop_handler()
            .build();
        match result {
            Ok(window) => {
                set_live(&app, true);
                update_icon(&app);
                let app = app.clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::Destroyed => set_live(&app, false),
                    // Windows switched between light and dark ("Match Windows").
                    WindowEvent::ThemeChanged(_) => update_icon(&app),
                    _ => {}
                });
            }
            Err(e) => log::error!("could not open the dashboard: {e}"),
        }
    });
}

/// Gives the dashboard's title bar and taskbar button the logo that suits
/// the theme: the dark tile in dark mode, a light one in light mode.
pub fn update_icon(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let theme = app
        .try_state::<CurrentSettings>()
        .map(|s| lock(&s.0).theme)
        .unwrap_or_default()
        .resolve();
    let icon = match theme {
        Theme::Light => tauri::include_image!("icons/icon-light.png"),
        _ => tauri::include_image!("icons/128x128.png"),
    };
    if let Err(e) = window.set_icon(Image::clone(&icon)) {
        log::warn!("couldn't set the dashboard icon: {e}");
    }
}

fn set_live(app: &AppHandle, on: bool) {
    if let Some(tracker) = app.try_state::<TrackerHandle>() {
        tracker.set_live("dashboard", on);
    }
}
