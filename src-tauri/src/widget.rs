//! The desktop widget (SPEC §10): a small frameless, transparent window with
//! today's total, top apps and the daily message. It's either pinned to the
//! desktop (kept below other windows) or always on top, and it remembers
//! where it sits on each monitor.
//!
//! Like the dashboard, the window is destroyed when hidden, so a hidden
//! widget costs no memory. While it exists the tracker sends live ticks.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};

use crate::commands::Db;
use crate::db::queries;
use crate::lock;
use crate::platform::windows as win;
use crate::tracker::TrackerHandle;
use crate::tray;

pub const LABEL: &str = "widget";
const SETTINGS_KEY: &str = "widget";
/// Space from the work area's edge when there's no saved position.
const EDGE_GAP: f64 = 24.0;
/// The position is saved once the widget has stopped moving for this long.
const SAVE_AFTER: Duration = Duration::from_millis(600);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Kept below other windows, like part of the wallpaper.
    #[default]
    Desktop,
    /// Always on top of other windows.
    Top,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    /// The window's size in logical pixels, including a 12 px transparent
    /// margin around the card. The page sets the exact height to fit its
    /// content; this is the starting guess.
    fn logical(self) -> (f64, f64) {
        match self {
            Size::Small => (264.0, 156.0),
            Size::Medium => (344.0, 320.0),
            Size::Large => (344.0, 460.0),
        }
    }
}

/// Where the widget sits on one monitor: physical pixels from the
/// monitor's top-left corner, so rearranging monitors doesn't lose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    x: i32,
    y: i32,
    size: Size,
}

/// What the widget shows and how OLED care behaves. Only the page uses
/// these; Rust just stores them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub show_message: bool,
    /// Top apps listed on the medium and large sizes (1–5).
    pub top_apps: u8,
    /// OLED care on or off; the details below apply while it's on.
    pub oled: bool,
    /// Move a few pixels every 5 minutes.
    pub oled_shift: bool,
    /// Dim after this long without the mouse over it; 0 = never.
    pub oled_dim_after_sec: u32,
    /// Opacity when dimmed, in percent.
    pub oled_dim_percent: u8,
    /// Pure-black background in dark mode.
    pub oled_black: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            show_message: true,
            top_apps: 3,
            oled: false,
            oled_shift: true,
            oled_dim_after_sec: 120,
            oled_dim_percent: 40,
            oled_black: true,
        }
    }
}

/// Saved as JSON in the settings table. `default` fills in anything missing,
/// so older or hand-edited settings still load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    visible: bool,
    mode: Mode,
    /// `flatten` stores these fields at the top level of the JSON, next to
    /// the others (so the older `"oled": true` still reads correctly).
    #[serde(flatten)]
    look: Look,
    /// The size last chosen, for monitors it hasn't been placed on yet.
    size: Size,
    /// The monitor it was last on (Windows' name for it, e.g. `\\.\DISPLAY2`).
    monitor: Option<String>,
    places: HashMap<String, Place>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            // Shown on first run.
            visible: true,
            mode: Mode::default(),
            look: Look::default(),
            size: Size::default(),
            monitor: None,
            places: HashMap::new(),
        }
    }
}

impl Prefs {
    fn size(&self) -> Size {
        self.monitor
            .as_ref()
            .and_then(|name| self.places.get(name))
            .map_or(self.size, |place| place.size)
    }
}

/// Everything about the widget the UI shows and edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetConfig {
    pub visible: bool,
    pub size: Size,
    pub mode: Mode,
    #[serde(flatten)]
    pub look: Look,
}

/// A change from the widget's toolbar or settings; `None` leaves it alone.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetOptions {
    pub size: Option<Size>,
    pub mode: Option<Mode>,
    pub show_message: Option<bool>,
    pub top_apps: Option<u8>,
    pub oled: Option<bool>,
    pub oled_shift: Option<bool>,
    pub oled_dim_after_sec: Option<u32>,
    pub oled_dim_percent: Option<u8>,
    pub oled_black: Option<bool>,
}

impl WidgetOptions {
    /// Applies the change, keeping numbers in their allowed ranges.
    fn apply(&self, look: &mut Look) {
        let set = |target: &mut bool, value: Option<bool>| {
            if let Some(value) = value {
                *target = value;
            }
        };
        set(&mut look.show_message, self.show_message);
        set(&mut look.oled, self.oled);
        set(&mut look.oled_shift, self.oled_shift);
        set(&mut look.oled_black, self.oled_black);
        if let Some(n) = self.top_apps {
            look.top_apps = n.clamp(1, 5);
        }
        if let Some(sec) = self.oled_dim_after_sec {
            look.oled_dim_after_sec = sec.min(3600);
        }
        if let Some(percent) = self.oled_dim_percent {
            look.oled_dim_percent = percent.clamp(10, 90);
        }
    }
}

/// Sent to every window whenever the widget's options change, so the
/// widget and the Settings screen stay in step.
const CONFIG_EVENT: &str = "widget:config";

/// Kept in Tauri's managed state.
pub struct Widget {
    prefs: Mutex<Prefs>,
    /// Held while the window is being created, so it's only created once.
    building: Mutex<()>,
    /// Counts moves, so the save waits until they stop.
    moves: AtomicU64,
    save_pending: AtomicBool,
}

impl Widget {
    pub fn load(conn: &Connection) -> Self {
        let prefs = match queries::get_setting(conn, SETTINGS_KEY) {
            Ok(Some(json)) => serde_json::from_str(&json).unwrap_or_else(|e| {
                log::warn!("ignoring invalid widget settings: {e}");
                Prefs::default()
            }),
            Ok(None) => Prefs::default(),
            Err(e) => {
                log::warn!("could not read widget settings: {e}");
                Prefs::default()
            }
        };
        Self {
            prefs: Mutex::new(prefs),
            building: Mutex::new(()),
            moves: AtomicU64::new(0),
            save_pending: AtomicBool::new(false),
        }
    }

    pub fn config(&self) -> WidgetConfig {
        let prefs = lock(&self.prefs);
        WidgetConfig {
            visible: prefs.visible,
            size: prefs.size(),
            mode: prefs.mode,
            look: prefs.look,
        }
    }

    pub fn visible(&self) -> bool {
        lock(&self.prefs).visible
    }
}

fn state(app: &AppHandle) -> Option<tauri::State<'_, Widget>> {
    app.try_state::<Widget>()
}

fn save(app: &AppHandle) {
    let (Some(widget), Some(db)) = (state(app), app.try_state::<Db>()) else {
        return;
    };
    let json = match serde_json::to_string(&*lock(&widget.prefs)) {
        Ok(json) => json,
        Err(e) => return log::error!("could not save widget settings: {e}"),
    };
    if let Err(e) = queries::set_setting(&lock(&db.0), SETTINGS_KEY, &json) {
        log::error!("could not save widget settings: {e}");
    }
}

/// Opens the widget at startup if it wasn't hidden last time.
pub fn startup(app: &AppHandle) {
    let visible = state(app).is_some_and(|w| w.visible());
    tray::show_widget_checked(app, visible);
    if visible {
        build_in_background(app);
    }
}

/// Shows the widget (creating it if needed) and remembers that it's shown.
pub fn open(app: &AppHandle) {
    set_visible(app, true);
    if let Some(window) = app.get_webview_window(LABEL) {
        if let Ok(hwnd) = window.hwnd() {
            win::show_without_focus(hwnd);
        }
        return;
    }
    build_in_background(app);
}

/// Closes the widget and remembers that it's hidden.
pub fn hide(app: &AppHandle) {
    set_visible(app, false);
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
}

fn set_visible(app: &AppHandle, visible: bool) {
    if let Some(widget) = state(app) {
        lock(&widget.prefs).visible = visible;
    }
    save(app);
    tray::show_widget_checked(app, visible);
    announce(app);
}

/// Tells every window the widget's options changed.
fn announce(app: &AppHandle) {
    if let Some(widget) = state(app) {
        let _ = app.emit(CONFIG_EVENT, widget.config());
    }
}

/// Changes the widget's options (see [`WidgetOptions`]).
pub fn set_options(app: &AppHandle, options: WidgetOptions) -> Option<WidgetConfig> {
    let widget = state(app)?;
    {
        let mut prefs = lock(&widget.prefs);
        if let Some(size) = options.size {
            prefs.size = size;
            if let Some(name) = prefs.monitor.clone()
                && let Some(place) = prefs.places.get_mut(&name)
            {
                place.size = size;
            }
        }
        if let Some(mode) = options.mode {
            prefs.mode = mode;
        }
        options.apply(&mut prefs.look);
    }
    save(app);
    announce(app);
    let config = widget.config();
    let (size, mode) = (options.size, options.mode);
    if let Some(window) = app.get_webview_window(LABEL) {
        if size.is_some() {
            let (w, h) = config.size.logical();
            let _ = window.set_size(LogicalSize::new(w, h));
        }
        // Done with Win32 directly rather than `set_always_on_top`, which
        // re-applies every window style and would undo `hide_from_alt_tab`.
        // Unpinned it stays where it is for now (you just clicked it) and
        // drops behind your windows when you click one of them.
        if mode.is_some()
            && let Ok(hwnd) = window.hwnd()
        {
            win::keep_on_top(hwnd, config.mode == Mode::Top);
        }
    }
    Some(config)
}

/// Windows are created from another thread: creating one inside a tray or
/// menu handler can deadlock on Windows.
fn build_in_background(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(widget) = state(&app) else {
            return;
        };
        let _building = lock(&widget.building);
        if app.get_webview_window(LABEL).is_some() {
            return;
        }
        if let Err(e) = build(&app, &widget) {
            log::error!("could not show the widget: {e}");
        }
    });
}

fn build(app: &AppHandle, widget: &Widget) -> tauri::Result<()> {
    let config = widget.config();
    let (w, h) = config.size.logical();
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("ScreenGlance widget")
        .inner_size(w, h)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(config.mode == Mode::Top)
        .skip_taskbar(true)
        // Shown without taking focus, off-screen until it's placed. Shown by
        // Tauri rather than by hand, so Tauri knows it's visible: changing
        // any window flag later would otherwise hide it again.
        .focused(false)
        .visible(true)
        .position(-30000.0, -30000.0)
        .build()?;
    let hwnd = window.hwnd()?;
    win::hide_from_alt_tab(hwnd);
    place(app, &window, widget);
    if config.mode == Mode::Desktop {
        win::send_to_back(hwnd);
    }

    set_live(app, true);
    let app = app.clone();
    let handle = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) => schedule_save(&app, &handle),
        // Clicking the widget brings it forward; pinned to the desktop, it
        // goes back down as soon as you click elsewhere.
        WindowEvent::Focused(false) => {
            let pinned = state(&app).is_some_and(|w| w.config().mode == Mode::Desktop);
            if pinned && let Ok(hwnd) = handle.hwnd() {
                win::send_to_back(hwnd);
            }
        }
        WindowEvent::Destroyed => set_live(&app, false),
        _ => {}
    });
    Ok(())
}

fn set_live(app: &AppHandle, on: bool) {
    if let Some(tracker) = app.try_state::<TrackerHandle>() {
        tracker.set_live(LABEL, on);
    }
}

/// Puts the window where it was last on the same monitor. If that monitor
/// is gone, it goes on the main monitor (top right, the first time).
fn place(app: &AppHandle, window: &WebviewWindow, widget: &Widget) {
    let monitors = app.available_monitors().unwrap_or_default();
    let mut prefs = lock(&widget.prefs);
    let previous_size = prefs.size();
    let monitor = prefs
        .monitor
        .as_ref()
        .and_then(|name| monitors.iter().find(|m| m.name() == Some(name)).cloned())
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| monitors.first().cloned());
    let Some(monitor) = monitor else {
        return;
    };
    let name = monitor.name().cloned().unwrap_or_default();
    let origin = monitor.position();
    let scale = monitor.scale_factor();
    let place = prefs.places.get(&name).copied().unwrap_or_else(|| {
        let (w, _) = previous_size.logical();
        let area = monitor.work_area();
        let gap = (EDGE_GAP * scale) as i32;
        Place {
            x: area.position.x - origin.x + area.size.width as i32 - (w * scale) as i32 - gap,
            y: area.position.y - origin.y + gap,
            size: previous_size,
        }
    });
    let (w, h) = place.size.logical();
    let (x, y) = clamp(&monitor, origin.x + place.x, origin.y + place.y, w, h);
    prefs.monitor = Some(name.clone());
    prefs.places.insert(name, place);
    drop(prefs);
    let _ = window.set_position(PhysicalPosition::new(x, y));
    // Moving to a monitor with a different scale can change the size.
    let _ = window.set_size(LogicalSize::new(w, h));
}

/// Keeps the window inside the monitor's work area (resolution changes).
fn clamp(monitor: &Monitor, x: i32, y: i32, w: f64, h: f64) -> (i32, i32) {
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let (w, h) = ((w * scale) as i32, (h * scale) as i32);
    let (left, top) = (area.position.x, area.position.y);
    let right = (left + area.size.width as i32 - w).max(left);
    let bottom = (top + area.size.height as i32 - h).max(top);
    (x.clamp(left, right), y.clamp(top, bottom))
}

/// Saves the position once moving has stopped: a drag sends many moves.
fn schedule_save(app: &AppHandle, window: &WebviewWindow) {
    let Some(widget) = state(app) else {
        return;
    };
    widget.moves.fetch_add(1, Ordering::Relaxed);
    if widget.save_pending.swap(true, Ordering::AcqRel) {
        return; // a saver thread is already waiting
    }
    let (app, window) = (app.clone(), window.clone());
    std::thread::spawn(move || {
        let Some(widget) = state(&app) else {
            return;
        };
        loop {
            let seen = widget.moves.load(Ordering::Relaxed);
            std::thread::sleep(SAVE_AFTER);
            if widget.moves.load(Ordering::Relaxed) == seen {
                break;
            }
        }
        widget.save_pending.store(false, Ordering::Release);
        remember_position(&app, &window, &widget);
        save(&app);
    });
}

fn remember_position(app: &AppHandle, window: &WebviewWindow, widget: &Widget) {
    let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    let (cx, cy) = (
        pos.x + size.width as i32 / 2,
        pos.y + size.height as i32 / 2,
    );
    let monitor = app
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .find(|m| contains(m, cx, cy))
        .or_else(|| window.current_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return;
    };
    let name = monitor.name().cloned().unwrap_or_default();
    let origin = monitor.position();
    let mut prefs = lock(&widget.prefs);
    // A widget dragged to another monitor keeps the size it has.
    let size = prefs.size();
    prefs.places.insert(
        name.clone(),
        Place {
            x: pos.x - origin.x,
            y: pos.y - origin.y,
            size,
        },
    );
    prefs.monitor = Some(name);
}

fn contains(monitor: &Monitor, x: i32, y: i32) -> bool {
    let (pos, size) = (monitor.position(), monitor.size());
    (pos.x..pos.x + size.width as i32).contains(&x)
        && (pos.y..pos.y + size.height as i32).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_fill_in_missing_fields_and_round_trip() {
        let prefs: Prefs = serde_json::from_str(r#"{"mode":"top"}"#).unwrap();
        assert!(prefs.visible);
        assert_eq!(prefs.mode, Mode::Top);
        assert_eq!(prefs.size(), Size::Medium);

        let mut prefs = Prefs {
            monitor: Some(r"\\.\DISPLAY2".into()),
            ..Prefs::default()
        };
        prefs.places.insert(
            r"\\.\DISPLAY2".into(),
            Place {
                x: -40,
                y: 12,
                size: Size::Large,
            },
        );
        let json = serde_json::to_string(&prefs).unwrap();
        let back: Prefs = serde_json::from_str(&json).unwrap();
        assert_eq!(back, prefs);
        assert_eq!(back.size(), Size::Large);
    }

    #[test]
    fn older_settings_keep_their_oled_choice() {
        let prefs: Prefs = serde_json::from_str(r#"{"visible":false,"oled":true}"#).unwrap();
        assert!(!prefs.visible);
        assert!(prefs.look.oled);
        assert_eq!(prefs.look.top_apps, 3);
        assert_eq!(prefs.look.oled_dim_percent, 40);
    }

    #[test]
    fn options_stay_in_range() {
        let mut look = Look::default();
        WidgetOptions {
            top_apps: Some(9),
            oled_dim_percent: Some(0),
            oled_dim_after_sec: Some(99_999),
            show_message: Some(false),
            ..WidgetOptions::default()
        }
        .apply(&mut look);
        assert_eq!(look.top_apps, 5);
        assert_eq!(look.oled_dim_percent, 10);
        assert_eq!(look.oled_dim_after_sec, 3600);
        assert!(!look.show_message);
        assert!(look.oled_shift, "untouched options stay as they were");
    }
}
