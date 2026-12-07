//! Turning raw names (version info, launcher libraries, file names) into
//! something worth showing.

use crate::platform::exe_file_name;

/// Build-flavour suffixes games leave on their exe and description, e.g.
/// Unreal Engine's `Game-Win64-Shipping.exe`. Checked case-insensitively.
const BUILD_SUFFIXES: &[&str] = &[
    "-win64-shipping",
    "-wingdk-shipping",
    "-win64-test",
    "-win64",
    "_x64",
    "-x64",
    " (x64)",
    " x64",
];

/// Names that say nothing about the app; treated as missing.
const GENERIC_NAMES: &[&str] = &[
    "app",
    "application",
    "bootstrappackagedgame",
    "client",
    "game",
    "launcher",
    "microsoft windows operating system",
    "windows operating system",
];

/// Apps whose own name is misleading: Steam's window belongs to its web
/// helper, and Explorer still calls itself "Windows Explorer".
const BUILT_IN_NAMES: &[(&str, &str)] = &[
    ("steamwebhelper.exe", "Steam"),
    ("explorer.exe", "File Explorer"),
];

/// A fixed name for a few well-known exes, by file name.
pub fn built_in(exe_file_name: &str) -> Option<&'static str> {
    BUILT_IN_NAMES
        .iter()
        .find(|(exe, _)| exe.eq_ignore_ascii_case(exe_file_name))
        .map(|(_, name)| *name)
}

/// Cleans a name from version info or a library. `None` if nothing useful is left.
pub fn clean(raw: &str) -> Option<String> {
    let without_marks: String = raw
        .chars()
        .filter(|c| !matches!(c, '®' | '™' | '©'))
        .collect();
    let mut name = without_marks
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    strip_suffix_ignore_case(&mut name, ".exe");
    strip_build_suffixes(&mut name);
    let name = name.trim();
    if name.is_empty() || GENERIC_NAMES.iter().any(|g| name.eq_ignore_ascii_case(g)) {
        return None;
    }
    Some(name.to_owned())
}

/// Last-resort name from the file: `C:\...\Code.exe` → `Code`,
/// `sublime_text.exe` → `Sublime text`, `Game-Win64-Shipping.exe` → `Game`.
pub fn from_exe(exe_path: &str) -> String {
    let mut stem = exe_file_name(exe_path).to_owned();
    strip_suffix_ignore_case(&mut stem, ".exe");
    strip_build_suffixes(&mut stem);
    let stem = stem.replace('_', " ");
    let stem = stem.trim();
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => exe_path.to_owned(),
    }
}

fn strip_build_suffixes(name: &mut String) {
    while BUILD_SUFFIXES
        .iter()
        .any(|suffix| strip_suffix_ignore_case(name, suffix))
    {}
}

/// Removes `suffix` if present (ignoring ASCII case); returns whether it did.
/// Keeps at least one character so a name never strips down to nothing.
fn strip_suffix_ignore_case(name: &mut String, suffix: &str) -> bool {
    let Some(cut) = name.len().checked_sub(suffix.len()) else {
        return false;
    };
    let matches = cut > 0
        && name
            .get(cut..)
            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix));
    if matches {
        name.truncate(cut);
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_lose_extension_and_build_suffixes() {
        assert_eq!(
            from_exe(r"C:\Program Files\Microsoft VS Code\Code.exe"),
            "Code"
        );
        assert_eq!(from_exe(r"C:\Edge\msedge.EXE"), "Msedge");
        assert_eq!(from_exe(r"C:\g\Palworld-Win64-Shipping.exe"), "Palworld");
        assert_eq!(from_exe(r"C:\g\sublime_text.exe"), "Sublime text");
        assert_eq!(from_exe(r"C:\tools\weird"), "Weird");
    }

    #[test]
    fn cleaning_drops_trademarks_junk_and_generic_names() {
        assert_eq!(clean("Microsoft® Edge™").as_deref(), Some("Microsoft Edge"));
        assert_eq!(clean("  Notepad.exe ").as_deref(), Some("Notepad"));
        assert_eq!(clean("Stray-Win64-Shipping").as_deref(), Some("Stray"));
        assert_eq!(clean("Microsoft® Windows® Operating System"), None);
        assert_eq!(clean("BootstrapPackagedGame"), None);
        assert_eq!(clean("   "), None);
    }

    #[test]
    fn built_in_names_override_misleading_ones() {
        assert_eq!(built_in("SteamWebHelper.exe"), Some("Steam"));
        assert_eq!(built_in("code.exe"), None);
    }

    #[test]
    fn a_suffix_alone_is_not_stripped_to_nothing() {
        assert_eq!(clean("x64").as_deref(), Some("x64"));
        assert_eq!(from_exe(r"C:\a\.exe"), ".exe");
    }
}
