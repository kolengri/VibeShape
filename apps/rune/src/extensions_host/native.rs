use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use vibeshape_extensions::Store;

use super::Change;

const MAX_BYTES: u64 = 1_100_000;

pub(super) fn read() -> Result<Store, String> {
    let path = profile()?.join("installed-ui-plugins.json");
    read_path(&path)
}

pub(super) fn mutate(change: Change) -> Result<Store, String> {
    let folder = profile()?;
    fs::create_dir_all(&folder).map_err(message)?;
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(folder.join("installed-ui-plugins.lock"))
        .map_err(message)?;
    guard.lock().map_err(message)?;
    let path = folder.join("installed-ui-plugins.json");
    let next = change.apply(|| read_path(&path))?;
    if let Some(store) = next {
        let data = store.to_storage().map_err(message)?;
        let mut temporary = tempfile::NamedTempFile::new_in(&folder).map_err(message)?;
        temporary.write_all(data.as_bytes()).map_err(message)?;
        temporary.as_file().sync_all().map_err(message)?;
        temporary.persist(&path).map_err(message)?;
        Ok(store)
    } else {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(message(error)),
        }
        Ok(Store::default())
    }
}

fn read_path(path: &Path) -> Result<Store, String> {
    let mut raw = String::new();
    match File::open(path) {
        Ok(file) => file
            .take(MAX_BYTES + 1)
            .read_to_string(&mut raw)
            .map_err(message)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Store::default()),
        Err(error) => return Err(message(error)),
    };
    Store::from_storage(Some(&raw)).map_err(message)
}

fn profile() -> Result<PathBuf, String> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let folder = home().map(|path| path.join("Library").join("Application Support"));
    #[cfg(target_os = "windows")]
    let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let folder = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home().map(|path| path.join(".local").join("share")));
    folder
        .filter(|path| path.is_absolute())
        .map(|path| path.join("VibeShape"))
        .ok_or("The application data directory is unavailable".into())
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}
