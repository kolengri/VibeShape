use super::*;
use rune::{Env, FileDialogKind, PathAction, PathRequest, Runtime};
use std::fs;

fn runtime() -> Runtime<Editor> {
    let update = Update {
        version: semver::Version::new(0, 1, 0),
        file_name: "VibeShape-Rune-0.1.0-mac-arm64.dmg".into(),
        size: 3,
        sha256: "a".repeat(64),
        download_url: String::new(),
        release_url: String::new(),
    };
    let mut editor = Editor::new(false);
    editor.updates.available = Some(update);
    let mut rt = Runtime::new(
        editor,
        |s, _| controls(s, s.updates.available.as_ref().unwrap()),
        (640.0, 480.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<Editor>, key: &str) {
    let (x, y) = rt.find(key).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
}

#[test]
fn occupied_selection_reopens_save_in_same_folder_and_dismissal_discards_late_answer() {
    let mut rt = runtime();
    press(&mut rt, "rune-update-download");
    let (kind, options) = rt.file_dialog().unwrap();
    assert_eq!(kind, FileDialogKind::Save);
    assert_eq!(
        options.file_name.as_deref(),
        Some("VibeShape-Rune-0.1.0-mac-arm64.dmg")
    );
    assert_eq!(
        options.filters,
        [("Rune installer".into(), vec!["dmg".into()])]
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("previous installer.dmg");
    fs::write(&path, "original installer").unwrap();
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.updates.download.busy());
    assert!(rt.state.updates.download.worker.is_none());
    assert_eq!(
        rt.state.updates.status,
        "A file already exists at that location. Choose another name."
    );
    assert_eq!(fs::read(&path).unwrap(), b"original installer");
    rt.update(crate::settings::show_about);
    press(&mut rt, "rune-update-download");
    let (kind, options) = rt.file_dialog().unwrap();
    assert_eq!(kind, FileDialogKind::Save);
    assert_eq!(options.directory.as_deref(), Some(dir.path()));
    rt.update(crate::settings::toggle);
    assert!(!rt.state.settings.open());
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.updates.download.busy());
    assert!(rt.state.updates.download.retry_directory.is_none());
    assert_eq!(fs::read(&path).unwrap(), b"original installer");
}

#[test]
fn completed_download_offers_explicit_native_reveal() {
    let mut rt = runtime();
    assert!(rt.find("rune-update-reveal").is_none());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("selected installer.dmg");
    fs::write(&path, "verified fixture").unwrap();
    rt.update(|s, _| s.updates.download.completed = Some(path.clone()));
    rt.frame(1.0 / 60.0);
    assert!(rt.take_path_requests().is_empty());
    press(&mut rt, "rune-update-reveal");
    assert_eq!(
        rt.take_path_requests(),
        [PathRequest {
            path,
            action: PathAction::Reveal
        }]
    );
}
