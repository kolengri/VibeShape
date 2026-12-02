use solidcraft_engine::io::vfs;

use crate::ImportError;

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn with_bytes<T>(
    label: &str,
    extension: &str,
    bytes: &[u8],
    execute: impl FnOnce(&str) -> Result<T, ImportError>,
) -> Result<T, ImportError> {
    let directory = tempfile::Builder::new()
        .prefix("vibeshape-import-")
        .tempdir_in(vfs::temp_dir())
        .map_err(ImportError::Stage)?;
    let scope = vfs::PathScope::new([directory.path().to_owned()]);
    let path = directory.path().join(staged_name(label, extension));
    let name = path.to_str().ok_or(ImportError::InvalidName)?;
    std::fs::write(&path, bytes).map_err(ImportError::Stage)?;
    vfs::scoped(Some(scope), || execute(name))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn with_bytes<T>(
    label: &str,
    extension: &str,
    bytes: &[u8],
    execute: impl FnOnce(&str) -> Result<T, ImportError>,
) -> Result<T, ImportError> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);

    struct Staged(String);
    impl Drop for Staged {
        fn drop(&mut self) {
            let _ = vfs::remove(&self.0);
        }
    }
    let path = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = format!(
            "{}/vibeshape-import-{id}/{}",
            vfs::BROWSER_TEMP,
            staged_name(label, extension)
        );
        if !vfs::exists(&path) {
            break Staged(path);
        }
    };
    vfs::insert(&path.0, bytes.to_vec());
    execute(&path.0)
}

fn staged_name(label: &str, extension: &str) -> String {
    let label = &label[..label.floor_char_boundary(230)];
    let clean = label.replace(['<', '>', ':', '"', '/', '\\', '|', '?', '*'], "_");
    let clean = clean.trim_matches([' ', '.']);
    let clean = if clean.is_empty() || vfs::is_windows_device_name(clean) {
        "Source"
    } else {
        clean
    };
    format!("{clean}.{extension}")
}
