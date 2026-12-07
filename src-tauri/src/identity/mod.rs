//! App identity (SPEC §5): display names, icons and categories.
//!
//! Resolved on its own thread with its own database connection, so the
//! tracker never waits on the disk, the registry or the shell. At startup it
//! re-checks every app's name (milliseconds each), so updates and newly
//! installed launchers are picked up; icons are only extracted when missing.
//! After that it handles each new app the tracker reports.
//!
//! Name priority: your rename (never touched here) → a few built-in names →
//! game library (Steam, Epic, GOG, Xbox) → Store app name → the exe's version
//! info → the "Apps & features" list → the exe's file name.

pub mod categories;
mod image;
mod libraries;
pub mod names;
mod packages;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::db::queries::{self, AppIdentity, AppInfo, IdentityUpdate};
use crate::platform::exe_file_name;
use crate::platform::windows::shell::{self, ComApartment};
use crate::platform::windows::version_info;
use crate::{lock, unix_now};
use libraries::LibraryIndex;
use packages::PackagedApp;

/// Requested icon size; the shell returns the closest it has.
const ICON_SIZE: i32 = 256;
/// Re-read the game libraries before resolving new apps if older than this.
const LIBRARY_MAX_AGE: Duration = Duration::from_secs(5 * 60);

/// Turns a picture the user picked (any format Windows can read) into an
/// icon PNG at `path`: scaled to fit 256 px, empty margins trimmed, and
/// centred on a square. Needs a [`ComApartment`] on this thread.
pub fn save_custom_icon(bytes: &[u8], path: &Path) -> Result<(), String> {
    let bitmap = shell::decode_image(bytes, ICON_SIZE as u32).map_err(|e| {
        log::info!("couldn't read a picture picked as an icon: {e}");
        "Couldn't read that picture. Try a PNG, JPG, ICO or BMP file.".to_owned()
    })?;
    let image = image::prepare(bitmap.width, bitmap.height, bitmap.bgra)
        .ok_or("That picture is empty (fully transparent).")?;
    let image = image::square(image);
    let temp = path.with_extension("png.tmp");
    shell::save_png(&temp, image.width, image.height, &image.bgra)
        .map_err(|e| e.to_string())
        .and_then(|()| std::fs::rename(&temp, path).map_err(|e| e.to_string()))
        .map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            log::error!("couldn't save a custom icon: {e}");
            format!("Couldn't save the icon: {e}")
        })
}

/// Where a display name came from, as stored in `apps.name_source`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameSource {
    BuiltIn,
    Library,
    Package,
    Version,
    Installed,
    Exe,
}

impl NameSource {
    pub fn as_str(self) -> &'static str {
        match self {
            NameSource::BuiltIn => "builtin",
            NameSource::Library => "library",
            NameSource::Package => "package",
            NameSource::Version => "version",
            NameSource::Installed => "installed",
            NameSource::Exe => "exe",
        }
    }
}

enum Msg {
    Resolve(Vec<i64>),
    Shutdown,
}

pub struct IdentityHandle {
    tx: Sender<Msg>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl IdentityHandle {
    /// A callback for the tracker: "these app ids were just created".
    pub fn notifier(&self) -> Box<dyn Fn(Vec<i64>) + Send> {
        let tx = self.tx.clone();
        Box::new(move |ids| {
            let _ = tx.send(Msg::Resolve(ids));
        })
    }

    /// Stops after the app being resolved right now. Safe to call twice.
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Msg::Shutdown);
        if let Some(thread) = lock(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

/// Called with each newly seen app once its name and icon are resolved.
pub type NewAppListener = Box<dyn Fn(AppInfo) + Send>;

pub fn spawn(
    conn: Connection,
    icons_dir: PathBuf,
    on_new_app: NewAppListener,
) -> std::io::Result<IdentityHandle> {
    let (tx, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let thread = thread::Builder::new()
        .name("identity".into())
        .spawn(move || run(conn, icons_dir, &rx, &worker_stop, &on_new_app))?;
    Ok(IdentityHandle {
        tx,
        stop,
        thread: Mutex::new(Some(thread)),
    })
}

fn run(
    conn: Connection,
    icons_dir: PathBuf,
    rx: &Receiver<Msg>,
    stop: &AtomicBool,
    on_new_app: &NewAppListener,
) {
    // Holding `com` keeps COM initialized on this thread until `run` returns.
    let com = ComApartment::init()
        .inspect_err(|e| log::warn!("COM unavailable; app icons disabled: {e}"))
        .ok();
    let mut worker = Worker {
        conn,
        icons_dir,
        icons_enabled: com.is_some(),
        libraries: LibraryIndex::default(),
        libraries_at: None,
    };
    worker.refresh_libraries();

    match queries::app_identities(&worker.conn, None) {
        Ok(apps) => {
            let started = Instant::now();
            for app in &apps {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                worker.resolve_safely(app);
            }
            log::info!(
                "checked names and icons of {} apps in {} ms",
                apps.len(),
                started.elapsed().as_millis()
            );
        }
        Err(e) => log::error!("could not list apps: {e}"),
    }

    while let Ok(Msg::Resolve(ids)) = rx.recv() {
        if worker
            .libraries_at
            .is_none_or(|at| at.elapsed() > LIBRARY_MAX_AGE)
        {
            worker.refresh_libraries();
        }
        for id in ids {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            match queries::app_identities(&worker.conn, Some(id)) {
                Ok(apps) => apps.iter().for_each(|app| worker.resolve_safely(app)),
                Err(e) => log::error!("could not load app {id}: {e}"),
            }
            match queries::app_info(&worker.conn, id) {
                Ok(Some(info)) => on_new_app(info),
                Ok(None) => {}
                Err(e) => log::error!("could not load app {id}: {e}"),
            }
        }
    }
}

struct Worker {
    conn: Connection,
    icons_dir: PathBuf,
    icons_enabled: bool,
    libraries: LibraryIndex,
    libraries_at: Option<Instant>,
}

impl Worker {
    fn refresh_libraries(&mut self) {
        let started = Instant::now();
        self.libraries = libraries::load();
        self.libraries_at = Some(Instant::now());
        log::debug!(
            "read {} library entries in {} ms",
            self.libraries.len(),
            started.elapsed().as_millis()
        );
    }

    fn icon_file(&self, app_id: i64) -> PathBuf {
        self.icons_dir.join(format!("{app_id}.png"))
    }

    /// A bug in one app's lookup must not stop the rest.
    fn resolve_safely(&mut self, app: &AppIdentity) {
        if catch_unwind(AssertUnwindSafe(|| self.resolve(app))).is_err() {
            log::error!("resolving {} panicked", exe_file_name(&app.exe_path));
        }
    }

    fn resolve(&mut self, app: &AppIdentity) {
        let exe = app.exe_path.as_str();
        let package = packages::find(exe);
        let game = self.libraries.game(exe);
        let (name, source) = self.pick_name(exe, package.as_ref(), game.as_ref().map(|g| &g.0));

        let icon_file = self.icon_file(app.id);
        let keep_icon = app.resolved && app.icon_path.is_some() && icon_file.exists();
        let icon = if keep_icon {
            Some(icon_file)
        } else {
            self.extract_icon(exe, package.as_ref(), &icon_file)
        };

        let category = app.category.is_none().then(|| {
            if game.is_some() {
                Some(categories::GAMES)
            } else {
                categories::built_in(exe_file_name(exe))
            }
        });
        let icon_path = icon.as_ref().map(|path| path.to_string_lossy());
        let update = IdentityUpdate {
            display_name: &name,
            name_source: source.as_str(),
            icon_path: icon_path.as_deref(),
            icon_changed: !keep_icon,
            category: category.flatten(),
        };
        match queries::save_identity(&self.conn, app.id, &update, unix_now()) {
            Ok(()) => log::debug!(
                "{} → {name} ({}{})",
                exe_file_name(exe),
                source.as_str(),
                if icon.is_some() { ", icon" } else { "" }
            ),
            Err(e) => log::error!("could not save identity of {}: {e}", exe_file_name(exe)),
        }
    }

    fn pick_name(
        &self,
        exe: &str,
        package: Option<&PackagedApp>,
        game: Option<&String>,
    ) -> (String, NameSource) {
        let built_in = || names::built_in(exe_file_name(exe)).map(str::to_owned);
        let from_game = || game.and_then(|name| names::clean(name));
        let from_package = || {
            let name = shell::item_display_name(&package?.shell_path()).ok()?;
            names::clean(&name)
        };
        let from_version = || {
            let info = version_info::read(exe)?;
            info.file_description
                .as_deref()
                .and_then(names::clean)
                .or_else(|| info.product_name.as_deref().and_then(names::clean))
        };
        let from_installed = || names::clean(&self.libraries.installed(exe)?);

        built_in()
            .map(|n| (n, NameSource::BuiltIn))
            .or_else(|| from_game().map(|n| (n, NameSource::Library)))
            .or_else(|| from_package().map(|n| (n, NameSource::Package)))
            .or_else(|| from_version().map(|n| (n, NameSource::Version)))
            .or_else(|| from_installed().map(|n| (n, NameSource::Installed)))
            .unwrap_or_else(|| (names::from_exe(exe), NameSource::Exe))
    }

    /// Saves the app's icon as a PNG; `None` if it has no icon of its own.
    fn extract_icon(
        &self,
        exe: &str,
        package: Option<&PackagedApp>,
        icon_file: &Path,
    ) -> Option<PathBuf> {
        if !self.icons_enabled {
            return None;
        }
        let source = match package {
            Some(package) => package.shell_path(),
            None if shell::exe_has_icon(exe) => exe.to_owned(),
            None => {
                let _ = std::fs::remove_file(icon_file);
                return None;
            }
        };
        let bitmap = shell::item_icon(&source, ICON_SIZE)
            .inspect_err(|e| log::debug!("no icon for {}: {e}", exe_file_name(exe)))
            .ok()?;
        let image = image::prepare(bitmap.width, bitmap.height, bitmap.bgra)?;

        // Write to a temporary file, then swap it in, so the dashboard never
        // reads a half-written icon.
        let temp = icon_file.with_extension("png.tmp");
        let saved = shell::save_png(&temp, image.width, image.height, &image.bgra)
            .map_err(|e| e.to_string())
            .and_then(|()| std::fs::rename(&temp, icon_file).map_err(|e| e.to_string()));
        match saved {
            Ok(()) => Some(icon_file.to_owned()),
            Err(e) => {
                log::warn!("could not save icon for {}: {e}", exe_file_name(exe));
                let _ = std::fs::remove_file(&temp);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes through Windows' real codecs: a wide picture becomes a square
    /// icon of at most 256 px, and junk bytes are refused politely.
    #[test]
    fn a_picked_picture_becomes_a_square_icon() {
        let _com = ComApartment::init().unwrap();
        let dir =
            std::env::temp_dir().join(format!("screenglance-icon-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (width, height) = (600, 300);
        let pixels: Vec<u8> = [40, 120, 220, 255].repeat(width * height);
        let source = dir.join("wide.png");
        shell::save_png(&source, width as u32, height as u32, &pixels).unwrap();

        let icon = dir.join("icon.png");
        save_custom_icon(&std::fs::read(&source).unwrap(), &icon).unwrap();
        let saved = shell::decode_image(&std::fs::read(&icon).unwrap(), 1024).unwrap();
        assert_eq!((saved.width, saved.height), (256, 256));
        // The top rows are padding, the middle is the picture.
        assert_eq!(saved.bgra[3], 0);
        let middle = (128 * 256 + 128) * 4;
        assert_eq!(&saved.bgra[middle..middle + 4], &[40, 120, 220, 255]);

        assert!(save_custom_icon(b"not a picture", &icon).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
