//! Real names for games (and other installed programs), read from the files
//! and registry entries the launchers keep locally. Nothing goes online.
//!
//! - Steam: `steamapps\appmanifest_*.acf` in every library folder
//! - Epic: `%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests\*.item`
//! - GOG: `HKLM\SOFTWARE\WOW6432Node\GOG.com\Games\*`
//! - Xbox app: the `XboxGames\<Game name>\` folder the game sits in
//! - Anything else: the "Apps & features" uninstall list
//!
//! An exe belongs to an entry when it sits inside the entry's install folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::platform::windows::registry::{self, Root};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Library {
    Steam,
    Epic,
    Gog,
    Xbox,
    /// The general uninstall list; not necessarily a game.
    Installed,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    /// Install folder, normalized by [`normalize_dir`].
    dir: String,
    pub name: String,
    pub library: Library,
}

#[derive(Debug, Default)]
pub struct LibraryIndex {
    entries: Vec<Entry>,
}

impl LibraryIndex {
    fn add(&mut self, dir: &str, name: &str, library: Library) {
        let dir = normalize_dir(dir);
        let name = name.trim();
        if !name.is_empty() && is_specific_dir(&dir) {
            self.entries.push(Entry {
                dir,
                name: name.to_owned(),
                library,
            });
        }
    }

    /// The game (Steam, Epic, GOG or Xbox) this exe belongs to.
    pub fn game(&self, exe_path: &str) -> Option<(String, Library)> {
        self.best_match(exe_path, |lib| lib != Library::Installed)
            .map(|e| (e.name.clone(), e.library))
            .or_else(|| xbox_game_name(exe_path).map(|name| (name, Library::Xbox)))
    }

    /// The installed program this exe belongs to, from the uninstall list.
    pub fn installed(&self, exe_path: &str) -> Option<String> {
        self.best_match(exe_path, |lib| lib == Library::Installed)
            .map(|e| e.name.clone())
    }

    /// The entry with the deepest install folder containing the exe.
    fn best_match(&self, exe_path: &str, wanted: impl Fn(Library) -> bool) -> Option<&Entry> {
        let exe = normalize_dir(exe_path);
        self.entries
            .iter()
            .filter(|e| wanted(e.library))
            .filter(|e| {
                exe.strip_prefix(e.dir.as_str())
                    .is_some_and(|rest| rest.starts_with('\\'))
            })
            .max_by_key(|e| e.dir.len())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

/// Reads every library on this PC. Missing launchers are simply skipped.
pub fn load() -> LibraryIndex {
    let mut index = LibraryIndex::default();
    load_steam(&mut index);
    load_epic(&mut index);
    load_gog(&mut index);
    load_installed(&mut index);
    index
}

/// Lowercase, backslashes, no trailing backslash: `D:/Games/X/` → `d:\games\x`.
pub fn normalize_dir(path: &str) -> String {
    path.trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Rejects install folders so broad they would claim unrelated apps, such as
/// a drive root or `C:\Program Files`.
fn is_specific_dir(dir: &str) -> bool {
    const BROAD_ENDINGS: &[&str] = &[
        "\\program files",
        "\\program files (x86)",
        "\\programdata",
        "\\appdata\\local",
        "\\appdata\\roaming",
        "\\appdata\\local\\programs",
        "\\steamapps\\common",
    ];
    let depth = dir.split('\\').filter(|part| !part.is_empty()).count();
    depth >= 2
        && !dir.starts_with("c:\\windows")
        && !BROAD_ENDINGS.iter().any(|ending| dir.ends_with(ending))
}

/// `C:\XboxGames\Forza Horizon 5\Content\game.exe` → `Forza Horizon 5`.
fn xbox_game_name(exe_path: &str) -> Option<String> {
    let parts: Vec<&str> = exe_path.split(['\\', '/']).collect();
    let at = parts
        .iter()
        .position(|part| part.eq_ignore_ascii_case("XboxGames"))?;
    // The game folder must be followed by more path, i.e. the exe is inside it.
    let name = parts.get(at + 1).filter(|_| parts.len() > at + 2)?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

// ---- Steam -----------------------------------------------------------------

fn load_steam(index: &mut LibraryIndex) {
    let Some(steam) =
        registry::read_string(Root::CurrentUser, r"Software\Valve\Steam", "SteamPath").or_else(
            || {
                registry::read_string(
                    Root::LocalMachine,
                    r"SOFTWARE\WOW6432Node\Valve\Steam",
                    "InstallPath",
                )
            },
        )
    else {
        return;
    };
    let steam = PathBuf::from(steam.replace('/', "\\"));
    let mut libraries = vec![steam.clone()];
    if let Ok(text) = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")) {
        libraries.extend(steam_library_paths(&text).into_iter().map(PathBuf::from));
    }
    // The Steam folder is usually listed in the file too, spelled differently.
    let mut seen = HashSet::new();
    libraries.retain(|path| seen.insert(normalize_dir(&path.to_string_lossy())));

    for library in libraries {
        let steamapps = library.join("steamapps");
        for manifest in files_with_extension(&steamapps, "acf") {
            let Ok(text) = std::fs::read_to_string(&manifest) else {
                continue;
            };
            if let Some((name, install_dir)) = steam_app(&text) {
                let dir = steamapps.join("common").join(install_dir);
                index.add(&dir.to_string_lossy(), &name, Library::Steam);
            }
        }
    }
}

/// Library folder paths listed in `libraryfolders.vdf`.
fn steam_library_paths(vdf: &str) -> Vec<String> {
    vdf_pairs(vdf)
        .into_iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("path"))
        .map(|(_, value)| value)
        .collect()
}

/// `(name, installdir)` from an `appmanifest_*.acf`.
fn steam_app(acf: &str) -> Option<(String, String)> {
    let pairs = vdf_pairs(acf);
    let get = |wanted: &str| {
        pairs
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(wanted))
            .map(|(_, value)| value.clone())
    };
    Some((get("name")?, get("installdir")?))
}

/// Key/value string pairs from Valve's KeyValues text format:
/// `"key" "value"` lines nested in `{ }` blocks. Nesting is ignored, which is
/// enough for the few keys we read.
fn vdf_pairs(text: &str) -> Vec<(String, String)> {
    let mut tokens: Vec<Option<String>> = Vec::new(); // None = a brace
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut value = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => {
                            if let Some(escaped) = chars.next() {
                                value.push(match escaped {
                                    'n' => '\n',
                                    't' => '\t',
                                    other => other,
                                });
                            }
                        }
                        other => value.push(other),
                    }
                }
                tokens.push(Some(value));
            }
            '{' | '}' => tokens.push(None),
            _ => {}
        }
    }
    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        if let (Some(Some(key)), Some(Some(value))) = (tokens.get(i), tokens.get(i + 1)) {
            pairs.push((key.clone(), value.clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    pairs
}

// ---- Epic ------------------------------------------------------------------

fn load_epic(index: &mut LibraryIndex) {
    let Some(program_data) = std::env::var_os("ProgramData") else {
        return;
    };
    let manifests = Path::new(&program_data).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    for file in files_with_extension(&manifests, "item") {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if let Some((name, location)) = epic_item(&text) {
            index.add(&location, &name, Library::Epic);
        }
    }
}

/// `(DisplayName, InstallLocation)` from an Epic `.item` manifest (JSON).
fn epic_item(json: &str) -> Option<(String, String)> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let field = |key: &str| value.get(key)?.as_str().map(str::to_owned);
    Some((field("DisplayName")?, field("InstallLocation")?))
}

// ---- GOG and the uninstall list ----------------------------------------------

fn load_gog(index: &mut LibraryIndex) {
    for base in [
        r"SOFTWARE\WOW6432Node\GOG.com\Games",
        r"SOFTWARE\GOG.com\Games",
    ] {
        for id in registry::subkeys(Root::LocalMachine, base) {
            let key = format!(r"{base}\{id}");
            let name = registry::read_string(Root::LocalMachine, &key, "gameName");
            let path = registry::read_string(Root::LocalMachine, &key, "path");
            if let (Some(name), Some(path)) = (name, path) {
                index.add(&path, &name, Library::Gog);
            }
        }
    }
}

fn load_installed(index: &mut LibraryIndex) {
    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL_32: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
    for (root, base) in [
        (Root::LocalMachine, UNINSTALL),
        (Root::LocalMachine, UNINSTALL_32),
        (Root::CurrentUser, UNINSTALL),
    ] {
        for id in registry::subkeys(root, base) {
            let key = format!(r"{base}\{id}");
            if registry::read_dword(root, &key, "SystemComponent") == Some(1) {
                continue; // hidden from "Apps & features"
            }
            let name = registry::read_string(root, &key, "DisplayName");
            let location = registry::read_string(root, &key, "InstallLocation");
            if let (Some(name), Some(location)) = (name, location) {
                index.add(location.trim_matches('"'), &name, Library::Installed);
            }
        }
    }
}

fn files_with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY_FOLDERS: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps" { "228980" "1" }
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}"#;

    const APP_MANIFEST: &str = r#"
"AppState"
{
	"appid"		"1086940"
	"name"		"Baldur's Gate 3"
	"installdir"		"Baldurs Gate 3"
	"UserConfig" { "language" "english" }
}"#;

    #[test]
    fn steam_files_are_parsed() {
        assert_eq!(
            steam_library_paths(LIBRARY_FOLDERS),
            vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
        assert_eq!(
            steam_app(APP_MANIFEST),
            Some(("Baldur's Gate 3".into(), "Baldurs Gate 3".into()))
        );
    }

    #[test]
    fn epic_manifest_is_parsed() {
        let json = r#"{ "DisplayName": "Fortnite", "InstallLocation": "C:\\Program Files\\Epic Games\\Fortnite", "LaunchExecutable": "x.exe" }"#;
        assert_eq!(
            epic_item(json),
            Some((
                "Fortnite".into(),
                r"C:\Program Files\Epic Games\Fortnite".into()
            ))
        );
        assert_eq!(epic_item("not json"), None);
    }

    fn index() -> LibraryIndex {
        let mut index = LibraryIndex::default();
        index.add(
            r"D:\SteamLibrary\steamapps\common\Baldurs Gate 3",
            "Baldur's Gate 3",
            Library::Steam,
        );
        index.add(r"C:/Games/Epic/Fortnite/", "Fortnite", Library::Epic);
        index.add(
            r"C:\Program Files\Mozilla Firefox",
            "Mozilla Firefox (x64 en-US)",
            Library::Installed,
        );
        index.add(r"C:\Program Files", "Too broad", Library::Installed);
        index.add(r"D:\", "Drive root", Library::Installed);
        index
    }

    #[test]
    fn exes_match_the_deepest_install_folder_containing_them() {
        let index = index();
        assert_eq!(
            index.game(r"D:\SteamLibrary\steamapps\common\Baldurs Gate 3\bin\bg3.exe"),
            Some(("Baldur's Gate 3".into(), Library::Steam))
        );
        assert_eq!(
            index.game(r"c:\games\epic\fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe"),
            Some(("Fortnite".into(), Library::Epic))
        );
        // A folder that merely starts with the same letters is not a match.
        assert_eq!(index.game(r"C:\Games\Epic\Fortnite2\x.exe"), None);
        assert_eq!(
            index
                .installed(r"C:\Program Files\Mozilla Firefox\firefox.exe")
                .as_deref(),
            Some("Mozilla Firefox (x64 en-US)")
        );
        // Installed programs never count as games.
        assert_eq!(
            index.game(r"C:\Program Files\Mozilla Firefox\firefox.exe"),
            None
        );
    }

    #[test]
    fn broad_install_folders_are_ignored() {
        let index = index();
        assert_eq!(index.len(), 3);
        assert_eq!(index.installed(r"C:\Program Files\Other\other.exe"), None);
    }

    #[test]
    fn xbox_games_take_their_folder_name() {
        assert_eq!(
            index().game(r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe"),
            Some(("Forza Horizon 5".into(), Library::Xbox))
        );
        assert_eq!(xbox_game_name(r"C:\XboxGames\GameSave.exe"), None);
    }
}
