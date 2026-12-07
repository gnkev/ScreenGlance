//! The boundary between tracking logic and the operating system (SPEC §14).
//!
//! All Win32 calls live in [`windows`]. The tracker only sees the [`Platform`]
//! trait and the plain data types below, which keeps its logic testable.

use std::collections::HashSet;

pub mod windows;

/// The window in front, resolved to the exe that really owns it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForegroundWindow {
    pub exe: String,
    pub class: String,
}

/// One running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub exe: String,
}

/// Notifications pushed by Windows (as opposed to things we poll).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    ForegroundChanged,
    Locked,
    Unlocked,
    Suspending,
    Resumed,
    /// The user is logging off or shutting down; save everything now.
    EndingSession,
}

/// What the tracker needs to ask the OS.
pub trait Platform {
    fn foreground(&mut self) -> Option<ForegroundWindow>;
    /// Unix time of the last keyboard/mouse input.
    fn last_input_ts(&self, now: i64) -> i64;
    /// Whether the foreground window covers its whole monitor (games, videos).
    fn foreground_is_fullscreen(&self) -> bool;
    fn processes(&mut self) -> Vec<ProcInfo>;
    /// Exe paths that currently own a visible top-level app window.
    fn windowed_exes(&mut self) -> HashSet<String>;
    /// Minimizes the window in front if it still belongs to `exe` (strict
    /// limits). Returns whether it asked Windows to.
    fn minimize_foreground(&mut self, exe: &str) -> bool;
}

/// `C:\Program Files\App\App.exe` → `App.exe`.
pub fn exe_file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::exe_file_name;

    #[test]
    fn exe_file_name_takes_the_last_path_component() {
        assert_eq!(exe_file_name(r"C:\Program Files\App\App.exe"), "App.exe");
        assert_eq!(exe_file_name("App.exe"), "App.exe");
    }
}
