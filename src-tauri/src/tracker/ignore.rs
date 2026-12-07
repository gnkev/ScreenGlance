//! Which foreground windows don't count toward any app (SPEC §4.1).

use std::collections::HashSet;

use crate::platform::exe_file_name;

/// Shell surfaces that take focus but aren't apps. Always ignored; the
/// `ignore_exes` setting adds apps the user chose not to track.
pub const DEFAULT_IGNORED_EXES: &[&str] = &[
    "LockApp.exe",
    "LogonUI.exe",
    "StartMenuExperienceHost.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "ShellExperienceHost.exe",
    "ShellHost.exe",
];

/// explorer.exe window classes for the desktop, taskbar and Alt-Tab view.
/// File Explorer windows (`CabinetWClass`) are not here: they count.
const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "MultitaskingViewFrame",
    "XamlExplorerHostIslandWindow",
    "TaskListThumbnailWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "ForegroundStaging",
];

#[derive(Clone, Debug)]
pub struct IgnoreRules {
    exe_names: HashSet<String>,
    own_exe: Option<String>,
}

impl IgnoreRules {
    pub fn new<S: AsRef<str>>(exe_names: &[S], own_exe: Option<&str>) -> Self {
        Self {
            exe_names: exe_names
                .iter()
                .map(|s| s.as_ref().to_lowercase())
                .collect(),
            own_exe: own_exe.map(str::to_lowercase),
        }
    }

    /// The built-in shell surfaces plus the user's own list.
    pub fn with_defaults<S: AsRef<str>>(user_exes: &[S], own_exe: Option<&str>) -> Self {
        let names: Vec<&str> = DEFAULT_IGNORED_EXES
            .iter()
            .copied()
            .chain(user_exes.iter().map(AsRef::as_ref))
            .collect();
        Self::new(&names, own_exe)
    }

    pub fn ignores_exe(&self, exe_path: &str) -> bool {
        let path = exe_path.to_lowercase();
        self.own_exe.as_deref() == Some(path.as_str())
            || self.exe_names.contains(exe_file_name(&path))
    }

    pub fn ignores_window(&self, exe_path: &str, class: &str) -> bool {
        SHELL_CLASSES.contains(&class) || self.ignores_exe(exe_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> IgnoreRules {
        IgnoreRules::new(
            DEFAULT_IGNORED_EXES,
            Some(r"C:\Apps\ScreenGlance\screenglance.exe"),
        )
    }

    #[test]
    fn ignores_the_desktop_and_taskbar_but_not_file_explorer() {
        let explorer = r"C:\Windows\explorer.exe";
        assert!(rules().ignores_window(explorer, "Progman"));
        assert!(rules().ignores_window(explorer, "Shell_TrayWnd"));
        assert!(!rules().ignores_window(explorer, "CabinetWClass"));
    }

    #[test]
    fn ignores_shell_exes_case_insensitively() {
        let lock = r"C:\Windows\SystemApps\Microsoft.LockApp_cw5n1h2txyewy\lockapp.EXE";
        assert!(rules().ignores_exe(lock));
    }

    #[test]
    fn ignores_our_own_process() {
        assert!(rules().ignores_exe(r"c:\apps\screenglance\ScreenGlance.exe"));
        assert!(!rules().ignores_exe(r"C:\Program Files\Microsoft VS Code\Code.exe"));
    }
}
