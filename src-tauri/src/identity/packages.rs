//! Store (MSIX/UWP) apps live in `C:\Program Files\WindowsApps\<package>\`.
//! Their exe often has a bare name (`CalculatorApp.exe`); the real name and
//! logo belong to the package. We find the app's id in the package manifest,
//! then ask the shell for `shell:AppsFolder\<family>!<app id>`, the same item
//! the Start menu shows.

use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct PackagedApp {
    /// Application User Model ID, e.g. `Microsoft.WindowsCalculator_8wekyb3d8bbwe!App`.
    pub app_user_model_id: String,
}

impl PackagedApp {
    pub fn shell_path(&self) -> String {
        format!(r"shell:AppsFolder\{}", self.app_user_model_id)
    }
}

pub fn find(exe_path: &str) -> Option<PackagedApp> {
    let (package_dir, folder, relative_exe) = split_package_path(exe_path)?;
    let family = family_name(folder)?;
    let manifest = std::fs::read_to_string(Path::new(package_dir).join("AppxManifest.xml")).ok()?;
    let app_id = application_id(&manifest, relative_exe)?;
    Some(PackagedApp {
        app_user_model_id: format!("{family}!{app_id}"),
    })
}

/// `C:\Program Files\WindowsApps\Pkg_1.0_x64__id\sub\app.exe` →
/// (`C:\Program Files\WindowsApps\Pkg_1.0_x64__id`, `Pkg_1.0_x64__id`, `sub\app.exe`).
fn split_package_path(exe_path: &str) -> Option<(&str, &str, &str)> {
    const MARKER: &str = "\\windowsapps\\";
    // ASCII lowercasing keeps byte offsets identical to the original string.
    let at = exe_path.to_ascii_lowercase().find(MARKER)? + MARKER.len();
    let (folder, relative) = exe_path.get(at..)?.split_once('\\')?;
    Some((exe_path.get(..at + folder.len())?, folder, relative))
}

/// Package folder `Name_Version_Arch_ResourceId_PublisherId` →
/// family name `Name_PublisherId`.
fn family_name(folder: &str) -> Option<String> {
    let parts: Vec<&str> = folder.split('_').collect();
    match parts.as_slice() {
        [name, _version, _arch, _resource, publisher]
            if !name.is_empty() && !publisher.is_empty() =>
        {
            Some(format!("{name}_{publisher}"))
        }
        _ => None,
    }
}

/// The `Id` of the `<Application>` whose `Executable` is this exe. A package
/// with a single application needs no match.
fn application_id(manifest: &str, relative_exe: &str) -> Option<String> {
    let mut apps: Vec<(String, Option<String>)> = Vec::new();
    let mut rest = manifest;
    while let Some(start) = rest.find("<Application ") {
        let tag_and_rest = rest.get(start..)?;
        let end = tag_and_rest.find('>')?;
        let tag = tag_and_rest.get(..end)?;
        if let Some(id) = attribute(tag, "Id") {
            apps.push((id, attribute(tag, "Executable")));
        }
        rest = tag_and_rest.get(end..)?;
    }
    let wanted = relative_exe.replace('/', "\\");
    let matched = apps.iter().find(|(_, exe)| {
        exe.as_deref()
            .is_some_and(|exe| exe.replace('/', "\\").eq_ignore_ascii_case(&wanted))
    });
    match (matched, apps.as_slice()) {
        (Some((id, _)), _) => Some(id.clone()),
        (None, [(id, _)]) => Some(id.clone()),
        _ => None,
    }
}

/// The value of `name="..."` in an XML tag, where the attribute name is
/// preceded by whitespace (so `Id` doesn't match `ResourceId`).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let pattern = format!("{name}=\"");
    tag.match_indices(&pattern).find_map(|(at, _)| {
        let preceded_by_space = tag
            .get(..at)?
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
        if !preceded_by_space {
            return None;
        }
        let value = tag.get(at + pattern.len()..)?;
        Some(value.get(..value.find('"')?)?.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe\CalculatorApp.exe";

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package>
  <Applications>
    <Application Id="App"
      Executable="CalculatorApp.exe"
      EntryPoint="CalculatorApp.App">
      <uap:VisualElements DisplayName="ms-resource:AppName" />
    </Application>
    <Application Id="Widget" Executable="tools\Widget.exe" uap10:ResourceId="x">
    </Application>
  </Applications>
</Package>"#;

    #[test]
    fn package_paths_split_into_folder_and_family() {
        let (dir, folder, relative) = split_package_path(EXE).unwrap();
        assert!(dir.ends_with("8wekyb3d8bbwe"));
        assert_eq!(relative, "CalculatorApp.exe");
        assert_eq!(
            family_name(folder).as_deref(),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe")
        );
        assert_eq!(split_package_path(r"C:\Program Files\App\app.exe"), None);
        assert_eq!(family_name("NotAPackage"), None);
    }

    #[test]
    fn the_application_is_matched_by_its_executable() {
        assert_eq!(
            application_id(MANIFEST, "CalculatorApp.exe").as_deref(),
            Some("App")
        );
        assert_eq!(
            application_id(MANIFEST, "TOOLS/widget.exe").as_deref(),
            Some("Widget")
        );
        assert_eq!(application_id(MANIFEST, "other.exe"), None);
        let single = r#"<Application Id="Only" Executable="a.exe">"#;
        assert_eq!(application_id(single, "b.exe").as_deref(), Some("Only"));
    }

    #[test]
    fn shell_path_uses_the_apps_folder() {
        let app = PackagedApp {
            app_user_model_id: "Fam_pub!App".into(),
        };
        assert_eq!(app.shell_path(), r"shell:AppsFolder\Fam_pub!App");
    }
}
