//! The dashboard window. It's created on demand and destroyed when closed
//! (SPEC §3) so it costs no memory while you're not looking at it. While it
//! exists, the tracker sends live `usage:tick` events.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::tracker::TrackerHandle;

pub const LABEL: &str = "main";

/// Shows the dashboard, creating it if needed.
pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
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
            .build();
        match result {
            Ok(window) => {
                set_live(&app, true);
                let app = app.clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Destroyed = event {
                        set_live(&app, false);
                    }
                });
            }
            Err(e) => log::error!("could not open the dashboard: {e}"),
        }
    });
}

fn set_live(app: &AppHandle, on: bool) {
    if let Some(tracker) = app.try_state::<TrackerHandle>() {
        tracker.set_live("dashboard", on);
    }
}
