//! The limit alert windows: a toast in the corner at 90% and a popup in the
//! middle of the screen at 100%. Both are small, frameless and always on
//! top, created only when needed and destroyed when closed. They're shown
//! without taking focus, so whatever you're typing in keeps the keyboard.
//!
//! The windows load the same page as the dashboard, which picks what to
//! show from the window's label, then asks for its alert with the
//! `current_alert` command.

use std::sync::Mutex;

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::limits::{DONE, LimitAlert};
use crate::lock;
use crate::platform::windows as win;

pub const TOAST: &str = "toast";
pub const POPUP: &str = "limit-popup";
/// Tells an alert window that's already open to show a newer alert.
const UPDATE_EVENT: &str = "alert:update";

struct Kind {
    label: &'static str,
    width: f64,
    height: f64,
    centered: bool,
}

const TOAST_KIND: Kind = Kind {
    label: TOAST,
    width: 400.0,
    height: 120.0,
    centered: false,
};
const POPUP_KIND: Kind = Kind {
    label: POPUP,
    width: 440.0,
    height: 430.0,
    centered: true,
};

/// The latest alert of each kind, kept in Tauri's managed state.
#[derive(Default)]
pub struct Alerts {
    toast: Mutex<Option<LimitAlert>>,
    popup: Mutex<Option<LimitAlert>>,
    /// Held while a window is being created, so two alerts arriving
    /// together can't both try to create the same window.
    building: Mutex<()>,
}

impl Alerts {
    fn slot(&self, label: &str) -> Option<&Mutex<Option<LimitAlert>>> {
        match label {
            TOAST => Some(&self.toast),
            POPUP => Some(&self.popup),
            _ => None,
        }
    }

    /// The alert for the window with this label.
    pub fn current(&self, label: &str) -> Option<LimitAlert> {
        self.slot(label).and_then(|slot| lock(slot).clone())
    }
}

/// Emits `limit:threshold` and shows the toast or popup.
pub fn show(app: &AppHandle, alert: LimitAlert) {
    let _ = app.emit("limit:threshold", &alert);
    let kind = if alert.threshold >= DONE {
        &POPUP_KIND
    } else {
        &TOAST_KIND
    };
    if let Some(alerts) = app.try_state::<Alerts>()
        && let Some(slot) = alerts.slot(kind.label)
    {
        *lock(slot) = Some(alert.clone());
    }
    // Windows are created from another thread: the caller is the tracker,
    // which shouldn't wait, and creating a window can block until the UI
    // thread gets to it.
    let app = app.clone();
    std::thread::spawn(move || open(&app, kind, &alert));
}

fn open(app: &AppHandle, kind: &Kind, alert: &LimitAlert) {
    let Some(alerts) = app.try_state::<Alerts>() else {
        return;
    };
    let _building = lock(&alerts.building);
    if app.get_webview_window(kind.label).is_some() {
        let _ = app.emit_to(kind.label, UPDATE_EVENT, alert);
        return;
    }
    if let Err(e) = build(app, kind) {
        log::error!("could not show the {} window: {e}", kind.label);
    }
}

fn build(app: &AppHandle, kind: &Kind) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, kind.label, WebviewUrl::default())
        .title("ScreenGlance")
        .inner_size(kind.width, kind.height)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()?;
    place(app, &window, kind);
    win::show_without_focus(window.hwnd()?);
    Ok(())
}

/// Puts the window on the monitor you're using: bottom right for the
/// toast, centred for the popup, inside the work area (clear of the taskbar).
fn place(app: &AppHandle, window: &WebviewWindow, kind: &Kind) {
    let monitors = app.available_monitors().unwrap_or_default();
    let monitor = win::foreground_center()
        .and_then(|(x, y)| monitors.into_iter().find(|m| contains(m, x, y)))
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let px = |logical: f64| (logical * scale).round() as i32;
    let (w, h, margin) = (px(kind.width), px(kind.height), px(16.0));
    let area = monitor.work_area();
    let (left, top) = (area.position.x, area.position.y);
    let (width, height) = (area.size.width as i32, area.size.height as i32);
    let (x, y) = if kind.centered {
        (left + (width - w) / 2, top + (height - h) / 2)
    } else {
        (left + width - w - margin, top + height - h - margin)
    };
    let _ = window.set_position(PhysicalPosition::new(x, y));
    // Moving to a monitor with a different scale can change the size.
    let _ = window.set_size(LogicalSize::new(kind.width, kind.height));
}

fn contains(monitor: &Monitor, x: i32, y: i32) -> bool {
    let (pos, size) = (monitor.position(), monitor.size());
    (pos.x..pos.x + size.width as i32).contains(&x)
        && (pos.y..pos.y + size.height as i32).contains(&y)
}
