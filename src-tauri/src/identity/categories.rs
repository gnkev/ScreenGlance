//! App categories (SPEC §6) and the built-in guesses for well-known apps.
//! Anything found in a game library is a game; everything else starts
//! uncategorized ("Other") until the user picks one.

pub const GAMES: &str = "Games";
pub const OTHER: &str = "Other";

/// Every category, in the order the UI lists them.
pub const ALL: &[&str] = &[
    GAMES,
    "Coding",
    "Social",
    "Browsing",
    "Entertainment",
    "Productivity",
    OTHER,
];

/// Exe file names (lowercase) of well-known apps.
const BUILT_IN: &[(&str, &str)] = &[
    // Coding
    ("code.exe", "Coding"),
    ("code - insiders.exe", "Coding"),
    ("cursor.exe", "Coding"),
    ("windsurf.exe", "Coding"),
    ("zed.exe", "Coding"),
    ("devenv.exe", "Coding"),
    ("idea64.exe", "Coding"),
    ("pycharm64.exe", "Coding"),
    ("clion64.exe", "Coding"),
    ("rider64.exe", "Coding"),
    ("webstorm64.exe", "Coding"),
    ("goland64.exe", "Coding"),
    ("rustrover64.exe", "Coding"),
    ("studio64.exe", "Coding"),
    ("sublime_text.exe", "Coding"),
    ("notepad++.exe", "Coding"),
    ("windowsterminal.exe", "Coding"),
    ("powershell.exe", "Coding"),
    ("pwsh.exe", "Coding"),
    ("cmd.exe", "Coding"),
    ("githubdesktop.exe", "Coding"),
    ("postman.exe", "Coding"),
    ("docker desktop.exe", "Coding"),
    // Social
    ("discord.exe", "Social"),
    ("slack.exe", "Social"),
    ("telegram.exe", "Social"),
    ("whatsapp.exe", "Social"),
    ("whatsapp.root.exe", "Social"),
    ("signal.exe", "Social"),
    ("ms-teams.exe", "Social"),
    ("teams.exe", "Social"),
    ("messenger.exe", "Social"),
    ("zoom.exe", "Social"),
    ("skype.exe", "Social"),
    // Browsing
    ("chrome.exe", "Browsing"),
    ("msedge.exe", "Browsing"),
    ("firefox.exe", "Browsing"),
    ("brave.exe", "Browsing"),
    ("opera.exe", "Browsing"),
    ("vivaldi.exe", "Browsing"),
    ("arc.exe", "Browsing"),
    ("zen.exe", "Browsing"),
    ("librewolf.exe", "Browsing"),
    // Entertainment
    ("spotify.exe", "Entertainment"),
    ("vlc.exe", "Entertainment"),
    ("mpc-hc64.exe", "Entertainment"),
    ("potplayermini64.exe", "Entertainment"),
    ("itunes.exe", "Entertainment"),
    ("applemusic.exe", "Entertainment"),
    ("plex.exe", "Entertainment"),
    ("wmplayer.exe", "Entertainment"),
    ("microsoft.media.player.exe", "Entertainment"),
    // Productivity
    ("winword.exe", "Productivity"),
    ("excel.exe", "Productivity"),
    ("powerpnt.exe", "Productivity"),
    ("outlook.exe", "Productivity"),
    ("olk.exe", "Productivity"),
    ("onenote.exe", "Productivity"),
    ("notion.exe", "Productivity"),
    ("obsidian.exe", "Productivity"),
    ("figma.exe", "Productivity"),
    ("acrobat.exe", "Productivity"),
    ("acrord32.exe", "Productivity"),
    ("explorer.exe", "Productivity"),
    ("notepad.exe", "Productivity"),
    // Game launchers and stores
    ("steam.exe", GAMES),
    ("steamwebhelper.exe", GAMES),
    ("epicgameslauncher.exe", GAMES),
    ("battle.net.exe", GAMES),
    ("galaxyclient.exe", GAMES),
    ("eadesktop.exe", GAMES),
    ("upc.exe", GAMES),
    ("ubisoftconnect.exe", GAMES),
    ("riotclientservices.exe", GAMES),
    ("riotclientux.exe", GAMES),
    ("leagueclientux.exe", GAMES),
    ("league of legends.exe", GAMES),
    ("valorant-win64-shipping.exe", GAMES),
    ("robloxplayerbeta.exe", GAMES),
    ("xboxpcapp.exe", GAMES),
    ("minecraft.windows.exe", GAMES),
];

/// The built-in category for an exe file name, if it is a well-known app.
pub fn built_in(exe_file_name: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .find(|(exe, _)| exe.eq_ignore_ascii_case(exe_file_name))
        .map(|(_, category)| *category)
}

pub fn is_valid(category: &str) -> bool {
    ALL.contains(&category)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_apps_are_matched_ignoring_case() {
        assert_eq!(built_in("Code.exe"), Some("Coding"));
        assert_eq!(built_in("DISCORD.EXE"), Some("Social"));
        assert_eq!(built_in("unknown.exe"), None);
    }

    #[test]
    fn every_built_in_category_is_a_real_one() {
        assert!(BUILT_IN.iter().all(|(_, category)| is_valid(category)));
    }
}
