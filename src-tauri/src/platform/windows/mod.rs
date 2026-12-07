//! Win32 implementation of [`Platform`].
//!
//! `unsafe` blocks here wrap calls into the Windows API, which Rust can't
//! check. Each one passes valid, correctly sized buffers and closes any
//! handle it opens.
//!
//! Paths start with `::windows` (the crate) to tell it apart from this module,
//! which is also called `windows`.

pub mod events;
pub mod registry;
pub mod shell;
pub mod version_info;

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;

use ::windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use ::windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use ::windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use ::windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use ::windows::Win32::System::SystemInformation::GetTickCount;
use ::windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, SW_MINIMIZE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongW, SetWindowPos, ShowWindow,
    ShowWindowAsync, WS_CAPTION, WS_EX_TOOLWINDOW,
};
use ::windows::core::{BOOL, PWSTR};

use super::{ForegroundWindow, Platform, ProcInfo, exe_file_name};

/// Hosts the windows of Store (UWP) apps; the real app is a child window's process.
const FRAME_HOST: &str = "ApplicationFrameHost.exe";
const DESKTOP_CLASSES: &[&str] = &["Progman", "WorkerW"];

#[derive(Default)]
pub struct WinPlatform {
    /// pid → exe path, so each process is opened once rather than every poll.
    exe_cache: HashMap<u32, CachedExe>,
}

struct CachedExe {
    /// From the process snapshot; a change means the pid was reused.
    file_name: String,
    /// `None` for processes we may not open (system/elevated).
    path: Option<String>,
}

impl WinPlatform {
    pub fn new() -> Self {
        Self::default()
    }

    fn cached_exe(&self, pid: u32) -> Option<String> {
        match self.exe_cache.get(&pid) {
            Some(cached) => cached.path.clone(),
            None => exe_path_of(pid),
        }
    }
}

impl Platform for WinPlatform {
    fn foreground(&mut self) -> Option<ForegroundWindow> {
        let (hwnd, exe) = foreground_exe()?;
        Some(ForegroundWindow {
            exe,
            class: class_name(hwnd),
        })
    }

    fn last_input_ts(&self, now: i64) -> i64 {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a correctly sized out-parameter.
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return now; // Assume active rather than wrongly marking idle.
        }
        // Both are 32-bit millisecond counters that wrap every 49.7 days;
        // wrapping subtraction gives the right answer across a wrap.
        // SAFETY: no arguments.
        let idle_ms = unsafe { GetTickCount() }.wrapping_sub(info.dwTime);
        now - i64::from(idle_ms / 1000)
    }

    fn foreground_is_fullscreen(&self) -> bool {
        // SAFETY: plain queries on a window handle; all out-parameters are sized.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_invalid() || DESKTOP_CLASSES.contains(&class_name(hwnd).as_str()) {
                return false;
            }
            // Maximized windows keep their title bar; fullscreen ones don't.
            if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0 {
                return false;
            }
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return false;
            }
            let m = info.rcMonitor;
            rect.left <= m.left
                && rect.top <= m.top
                && rect.right >= m.right
                && rect.bottom >= m.bottom
        }
    }

    fn processes(&mut self) -> Vec<ProcInfo> {
        let snapshot_list = match snapshot_processes() {
            Ok(list) => list,
            Err(e) => {
                log::warn!("process snapshot failed: {e}");
                return Vec::new();
            }
        };

        let alive: HashSet<u32> = snapshot_list.iter().map(|(pid, _)| *pid).collect();
        self.exe_cache.retain(|pid, _| alive.contains(pid));

        let mut out = Vec::with_capacity(snapshot_list.len());
        for (pid, file_name) in snapshot_list {
            if pid == 0 || pid == 4 {
                continue; // System Idle Process and System
            }
            let stale = self
                .exe_cache
                .get(&pid)
                .is_none_or(|c| c.file_name != file_name);
            if stale {
                self.exe_cache.insert(
                    pid,
                    CachedExe {
                        file_name,
                        path: exe_path_of(pid),
                    },
                );
            }
            if let Some(path) = self.exe_cache.get(&pid).and_then(|c| c.path.clone()) {
                out.push(ProcInfo { pid, exe: path });
            }
        }
        out
    }

    fn windowed_exes(&mut self) -> HashSet<String> {
        let mut exes = HashSet::new();
        for hwnd in top_level_windows() {
            if !is_app_window(hwnd) {
                continue;
            }
            let mut pid = window_pid(hwnd);
            if self.cached_exe(pid).is_some_and(|exe| is_frame_host(&exe)) {
                match frame_child_pid(hwnd, pid) {
                    Some(child) => pid = child,
                    None => continue,
                }
            }
            if let Some(exe) = self.cached_exe(pid) {
                exes.insert(exe);
            }
        }
        exes
    }

    fn minimize_foreground(&mut self, exe: &str) -> bool {
        match foreground_exe() {
            Some((hwnd, front)) if front.eq_ignore_ascii_case(exe) => {
                // Async: a frozen app can't make us wait. For Store apps this
                // is the frame window, which is what minimizes the app.
                // SAFETY: a window handle from GetForegroundWindow.
                unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) }.as_bool()
            }
            _ => false,
        }
    }
}

/// The window in front and the exe that really owns it (for Store apps, the
/// app inside the ApplicationFrameHost frame).
fn foreground_exe() -> Option<(HWND, String)> {
    // SAFETY: no arguments; returns a possibly-null window handle.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let pid = window_pid(hwnd);
    let mut exe = exe_path_of(pid)?;
    if is_frame_host(&exe) {
        exe = exe_path_of(frame_child_pid(hwnd, pid)?)?;
    }
    Some((hwnd, exe))
}

/// Centre of the window in front, in physical pixels: alerts appear on the
/// monitor you're looking at.
pub fn foreground_center() -> Option<(i32, i32)> {
    // SAFETY: plain queries; `rect` is a correctly sized out-parameter.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        Some(((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2))
    }
}

/// Shows a window without activating it, so it doesn't take the keyboard
/// from whatever you're typing in.
pub fn show_without_focus(hwnd: HWND) {
    // SAFETY: a window handle owned by this process.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
}

/// Puts a window below every other window (just above the desktop),
/// without activating it.
pub fn send_to_back(hwnd: HWND) {
    set_z_order(hwnd, HWND_BOTTOM);
}

/// Makes a window "topmost" (above all normal windows, brought up right
/// away) or a normal window again, without activating it.
pub fn keep_on_top(hwnd: HWND, on: bool) {
    set_z_order(hwnd, if on { HWND_TOPMOST } else { HWND_NOTOPMOST });
}

fn set_z_order(hwnd: HWND, after: HWND) {
    // SAFETY: a window handle owned by this process.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

/// Makes a window a "tool window", which keeps it out of Alt+Tab.
pub fn hide_from_alt_tab(hwnd: HWND) {
    // SAFETY: a window handle owned by this process; only adds one style bit.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(hwnd, GWL_EXSTYLE, style | WS_EX_TOOLWINDOW.0 as i32);
    }
}

fn is_frame_host(exe: &str) -> bool {
    exe_file_name(exe).eq_ignore_ascii_case(FRAME_HOST)
}

fn exe_path_of(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: the handle is closed before returning; the buffer length is passed in.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        Some(String::from_utf16_lossy(buf.get(..len as usize)?))
    }
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: `pid` is a valid out-parameter.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the slice length tells Windows how much it may write.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    buf.get(..len.max(0) as usize)
        .map(String::from_utf16_lossy)
        .unwrap_or_default()
}

/// For a Store-app frame, the pid of the child window that belongs to the real app.
fn frame_child_pid(frame: HWND, frame_pid: u32) -> Option<u32> {
    struct Search {
        frame_pid: u32,
        found: Option<u32>,
    }

    unsafe extern "system" fn visit(child: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the `Search` below, alive for the whole enumeration.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let pid = window_pid(child);
        if pid != 0 && pid != search.frame_pid {
            search.found = Some(pid);
            return BOOL(0); // stop
        }
        BOOL(1) // continue
    }

    let mut search = Search {
        frame_pid,
        found: None,
    };
    // SAFETY: `search` outlives the call; `visit` matches the expected signature.
    unsafe {
        let _ = EnumChildWindows(Some(frame), Some(visit), LPARAM(&raw mut search as isize));
    }
    search.found
}

fn top_level_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the Vec below, alive for the whole enumeration.
        let list = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        list.push(hwnd);
        BOOL(1)
    }

    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: `list` outlives the call.
    if let Err(e) = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut list as isize)) } {
        log::debug!("EnumWindows stopped early: {e}");
    }
    list
}

/// A window the user would see as an app: visible, not hidden by the shell
/// ("cloaked", e.g. on another virtual desktop), not owned by another window,
/// and not a tool window.
fn is_app_window(hwnd: HWND) -> bool {
    // SAFETY: plain queries on a window handle; `cloaked` is a sized out-parameter.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid()) {
            return false;
        }
        if GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let ok = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
        .is_ok();
        !(ok && cloaked != 0)
    }
}

/// (pid, exe file name) for every process.
fn snapshot_processes() -> ::windows::core::Result<Vec<(u32, String)>> {
    // SAFETY: the snapshot handle is closed before returning; `entry.dwSize`
    // is set as the API requires.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut list = Vec::with_capacity(512);
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            let name_len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = entry
                .szExeFile
                .get(..name_len)
                .map(String::from_utf16_lossy)
                .unwrap_or_default();
            list.push((entry.th32ProcessID, name));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
        Ok(list)
    }
}
