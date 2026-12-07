//! The dashboard window. It's created on demand and destroyed when closed
//! (SPEC §3) so it costs no memory while you're not looking at it.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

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
            .inner_size(1100.0, 760.0)
            .min_inner_size(720.0, 520.0)
            .center()
            .build();
        if let Err(e) = result {
            log::error!("could not open the dashboard: {e}");
        }
    });
}
