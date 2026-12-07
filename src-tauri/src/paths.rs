//! Where ScreenGlance keeps its files: `%APPDATA%\ScreenGlance\`.

use std::io;
use std::path::PathBuf;

pub fn data_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not set"))?;
    let dir = base.join("ScreenGlance");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn logs_dir() -> io::Result<PathBuf> {
    let dir = data_dir()?.join("logs");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn db_path() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("data.db"))
}

/// Cached app icons: `icons\<app id>.png`.
pub fn icons_dir() -> io::Result<PathBuf> {
    let dir = data_dir()?.join("icons");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
