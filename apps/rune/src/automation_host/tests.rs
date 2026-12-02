use serde_json::json;
use vibeshape_projects::{Error, LoadedProject, ProjectStore};
use vibeshape_workbench::{ArchiveHistory, NativeSession};

use super::{
    Attachment, Editor, Grant, Operation, Ordering, ProjectData, ProjectKind, ProjectVersion,
    StoreReply, ValidatedCandidate, now_ms, scoped, wire,
};

fn archive(length: f64) -> Vec<u8> {
    let mut design = NativeSession::new();
    design
        .apply("solid.box", &json!({"length":length,"width":4,"height":3}))
        .unwrap();
    design.save_archive_bytes().unwrap()
}

fn store_document(store: &ProjectStore, bytes: Vec<u8>) -> ProjectVersion {
    let StoreReply::Catalog(catalog) = store
        .execute(Operation::Create {
            name: "Reviewed publication fixture".into(),
            data: ProjectData::general(bytes),
        })
        .unwrap()
    else {
        panic!("expected a project catalog")
    };
    catalog.project(catalog.active.unwrap()).unwrap().version()
}

fn reopened(directory: &std::path::Path, head: ProjectVersion) -> LoadedProject {
    let StoreReply::Loaded {
        project: Some(project),
        ..
    } = ProjectStore::at(directory.to_owned())
        .execute(Operation::LoadHead(head))
        .unwrap()
    else {
        panic!("expected the saved design")
    };
    project
}

fn validate_on_thread(bytes: Vec<u8>) -> Result<ValidatedCandidate, String> {
    std::thread::spawn(move || ValidatedCandidate::validate(bytes))
        .join()
        .unwrap()
}

fn attach_fixture(editor: &mut Editor, version: ProjectVersion) {
    editor.automation_host.generation += 1;
    editor.automation_host.attachment = Some(Attachment {
        embedded: false,
        project: version.id,
        kind: ProjectKind::General,
        owner: None,
        approved: Some(version),
        watch: None,
        expires: now_ms() + 10_000.0,
    });
}

#[test]
fn stop_unblocks_editing_and_late_validation_cannot_clear_a_new_operation() {
    use std::sync::mpsc;

    let directory = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(directory.path().to_owned());
    let original = archive(6.0);
    let version = store_document(&store, original.clone());
    let mut editor = Editor::new(false);
    attach_fixture(&mut editor, version);
    let (respond, reply) = mpsc::channel();
    let old = editor
        .automation_host
        .begin_validation(Box::new(move |message, _| respond.send(message).unwrap()))
        .unwrap();
    assert!(!editor.project_navigation_available());

    let old_job = old.clone();
    let (working, started) = mpsc::channel();
    let (deliver, wait) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        // Model a multi-page rebuild that has processed one sealed page when Stop arrives.
        working.send(()).unwrap();
        wait.recv().unwrap();
        assert!(old_job.0.load(Ordering::Relaxed));
        old_job
    });
    started.recv().unwrap();
    editor.stop_automation_pair();
    assert!(editor.project_navigation_available());
    assert!(matches!(
        reply.try_recv().unwrap(),
        wire::Reply::Error { .. }
    ));
    assert_eq!(reopened(directory.path(), version).bytes, original);

    attach_fixture(&mut editor, version);
    let fresh = editor
        .automation_host
        .begin_validation(Box::new(|_, _| {}))
        .unwrap();
    deliver.send(()).unwrap();
    let late = worker.join().unwrap();
    assert!(editor.automation_host.finish_validation(&late).is_none());
    assert!(!editor.project_navigation_available());
    assert!(!fresh.0.load(Ordering::Relaxed));
    assert!(editor.automation_host.finish_validation(&fresh).is_some());
    assert!(editor.project_navigation_available());
    assert_eq!(reopened(directory.path(), version).bytes, original);
}

#[test]
fn stop_retains_the_lock_for_an_already_issued_write() {
    let mut editor = Editor::new(false);
    let version = ProjectVersion {
        id: 1,
        head_revision: 1,
        loaded_revision: 1,
    };
    attach_fixture(&mut editor, version);
    let ticket = editor
        .automation_host
        .begin_validation(Box::new(|_, _| {}))
        .unwrap();
    drop(editor.automation_host.finish_validation(&ticket).unwrap());
    editor.automation_host.publishing = true;

    editor.stop_automation_pair();
    assert!(editor.automation_host.blocks_edits());
    assert!(editor.automation_host.finish_validation(&ticket).is_none());
    assert!(editor.automation_host.blocks_edits());
    editor.automation_host.publishing = false;
    assert!(editor.project_navigation_available());
}

fn head_end(archive: &[u8]) -> usize {
    44 + u32::from_le_bytes(archive[8..12].try_into().unwrap()) as usize
}

#[test]
fn checksum_valid_but_unreadable_candidate_keeps_the_prior_durable_head() {
    let unreadable = include_bytes!("fixtures/unreadable.archive").to_vec();
    // The store-only framing check admits the fixture into an independent temporary library.
    let framing_dir = tempfile::tempdir().unwrap();
    let framing_store = ProjectStore::at(framing_dir.path().to_owned());
    let framing_head = store_document(&framing_store, unreadable.clone());
    assert_eq!(reopened(framing_dir.path(), framing_head).bytes, unreadable);
    assert!(NativeSession::from_archive_bytes(&unreadable).is_err());

    let directory = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(directory.path().to_owned());
    let original = archive(6.0);
    let expected = store_document(&store, original.clone());
    let approved = Grant {
        version: expected.into(),
        digest: wire::digest(&unreadable),
        expires: now_ms() + 10_000.0,
    };
    assert!(approved.matches_candidate(expected, &unreadable));
    let result = validate_on_thread(unreadable)
        .map(|candidate| store.execute(candidate.into_save(expected).0));
    assert!(result.is_err());

    let saved = reopened(directory.path(), expected);
    assert_eq!(saved.version, expected);
    assert_eq!(saved.bytes, original);
    let (design, history) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert_eq!(design.measurements().unwrap()["total"]["volume_mm3"], 72.0);
}

#[test]
fn reviewed_publication_refuses_divergent_history_and_scoped_open_accepts_raw_designs() {
    let original = archive(6.0);
    let other = archive(7.0);
    let original_head = &original[..head_end(&original)];
    let mut divergent = original_head.to_vec();
    divergent.extend_from_slice(&other[head_end(&other)..]);
    let (design, history) = NativeSession::from_archive_bytes(&divergent).unwrap();
    assert!(matches!(history, ArchiveHistory::HeadOnly { .. }));
    assert_eq!(design.measurements().unwrap()["total"]["volume_mm3"], 72.0);

    let directory = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(directory.path().to_owned());
    let version = store_document(&store, original.clone());
    let decision = validate_on_thread(divergent)
        .map(|candidate| store.execute(candidate.into_save(version).0));
    assert!(matches!(decision, Err(message) if message.contains("reviewed history")));
    assert_eq!(reopened(directory.path(), version).bytes, original);

    let raw = &original_head[44..];
    scoped::validate_project(ProjectKind::General, raw).unwrap();
    assert!(validate_on_thread(raw.to_vec()).is_err());
}

#[test]
fn validated_candidate_publishes_exact_bytes_and_cannot_override_a_newer_head() {
    let directory = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(directory.path().to_owned());
    let expected = store_document(&store, archive(6.0));
    let review = archive(7.0);
    let approved = Grant {
        version: expected.into(),
        digest: wire::digest(&review),
        expires: now_ms() + 10_000.0,
    };
    let late = validate_on_thread(archive(8.0)).unwrap();
    let checked = validate_on_thread(review.clone()).unwrap();
    assert!(approved.matches_candidate(expected, &checked.0));
    assert!(!approved.matches_candidate(expected, &late.0));
    let (write, install) = checked.into_save(expected);
    let StoreReply::Catalog(catalog) = store.execute(write).unwrap() else {
        panic!("expected the published revision")
    };
    let head = catalog.project(expected.id).unwrap().version();
    assert_eq!(head.head_revision, expected.head_revision + 1);
    assert_eq!(reopened(directory.path(), head).bytes, review);
    assert_eq!(install, review);
    assert!(matches!(
        store.execute(late.into_save(expected).0),
        Err(Error::StaleRevision)
    ));
    assert_eq!(reopened(directory.path(), head).bytes, review);
}
