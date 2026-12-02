#![cfg(not(target_arch = "wasm32"))]

use std::fs;
use std::sync::{Arc, Barrier};

use tempfile::tempdir;
use vibeshape_document::{Dimensions, Document, Variable};
use vibeshape_projects::{
    Catalog, Error, LoadedProject, Operation, ProjectData, ProjectKind, ProjectStore, Reply,
};

const GENERAL_ARCHIVE: &[u8] = include_bytes!("fixtures/box.archive");
const GENERAL_ZIP: &[u8] = include_bytes!("fixtures/box.zip");

fn catalog(store: &ProjectStore, operation: Operation) -> Catalog {
    match store.execute(operation).unwrap() {
        Reply::Catalog(catalog) => catalog,
        reply => panic!("expected a project catalog, got {reply:?}"),
    }
}

fn load(store: &ProjectStore, operation: Operation) -> LoadedProject {
    match store.execute(operation).unwrap() {
        Reply::Loaded {
            project: Some(project),
            ..
        } => project,
        reply => panic!("expected a project, got {reply:?}"),
    }
}

fn create(store: &ProjectStore, name: &str, data: ProjectData) -> Catalog {
    catalog(
        store,
        Operation::Create {
            name: name.into(),
            data,
        },
    )
}

fn template(document: &Document) -> ProjectData {
    ProjectData::template(document).unwrap()
}

fn width(value: f64) -> Document {
    Document::new(Dimensions {
        width: value,
        depth: 40.0,
        height: 20.0,
    })
    .unwrap()
}

#[test]
fn the_store_accepts_a_verified_journal_larger_than_one_replay_page() {
    use sha2::{Digest, Sha256};
    let head_len = u32::from_le_bytes(GENERAL_ARCHIVE[8..12].try_into().unwrap()) as usize;
    let checksum_at = 44 + head_len;
    let mut file = GENERAL_ARCHIVE[..GENERAL_ARCHIVE.len() - 1].to_vec();
    // Trailing JSON whitespace in the fixture’s box command changes its serialized size only.
    file.resize(file.len() + 16 * 1024 * 1024, b' ');
    file.push(b'\n');
    let checksum = Sha256::digest(&file[checksum_at + 32..]);
    file[checksum_at..checksum_at + 32].copy_from_slice(&checksum);
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let saved = create(&store, "Large journal", ProjectData::general(file.clone()))
        .active
        .unwrap();
    assert_eq!(load(&store, Operation::Load(saved)).bytes, file);
}

#[test]
fn duplicates_the_verified_head_and_deletes_only_an_inactive_matching_revision() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let initial = create(&store, "Bracket", template(&width(10.0)));
    let source = initial.projects[0].version();
    let updated = catalog(
        &store,
        Operation::Save {
            version: source,
            data: template(&width(22.0)),
        },
    );
    let head = updated.projects[0].version();
    assert!(matches!(
        store.execute(Operation::Duplicate {
            version: source,
            name: "Stale copy".into()
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        store.execute(Operation::Delete(head)),
        Err(Error::ActiveProject)
    ));
    let copied = catalog(
        &store,
        Operation::Duplicate {
            version: head,
            name: "Bracket copy".into(),
        },
    );
    assert_eq!(copied.active, Some(head.id));
    let copy = copied
        .projects
        .iter()
        .find(|p| p.name == "Bracket copy")
        .unwrap();
    assert!(copy.modified_at.is_some());
    let saved = load(&store, Operation::Load(copy.id));
    assert_eq!(
        Document::from_bytes(&saved.bytes)
            .unwrap()
            .dimensions()
            .width,
        22.0
    );
    catalog(&store, Operation::Activate(copy.version()));
    assert!(matches!(
        store.execute(Operation::Delete(source)),
        Err(Error::StaleRevision)
    ));
    let deleted = catalog(&store, Operation::Delete(head));
    assert_eq!(deleted.active, Some(copy.id));
    assert!(deleted.project(head.id).is_none());
    assert!(matches!(
        store.execute(Operation::Load(head.id)),
        Err(Error::MissingProject)
    ));
    assert_eq!(load(&store, Operation::Load(copy.id)).bytes, saved.bytes);
}

#[test]
fn opens_multiple_named_projects_and_restores_active_history() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    assert!(matches!(
        store.execute(Operation::LoadActive),
        Ok(Reply::Loaded { project: None, .. })
    ));
    let mut document = Document::default();
    document
        .set_parameters(
            ["#size".into(), "30 mm".into(), "10 mm".into()],
            vec![Variable {
                name: "size".into(),
                expression: "2 in".into(),
            }],
        )
        .unwrap();
    assert!(document.undo());
    let user_template = create(&store, "Template bracket", template(&document))
        .active
        .unwrap();
    let general = create(
        &store,
        "General bracket",
        ProjectData::general(GENERAL_ARCHIVE.to_vec()),
    )
    .active
    .unwrap();
    assert_ne!(user_template, general);
    let reopened = ProjectStore::at(root.path().to_owned());
    let loaded = load(&reopened, Operation::LoadActive);
    assert_eq!(loaded.version.id, general);
    assert_eq!(loaded.summary.kind, ProjectKind::General);
    assert_eq!(loaded.bytes, GENERAL_ARCHIVE);

    let loaded = load(&reopened, Operation::Load(user_template));
    assert_eq!(Document::from_bytes(&loaded.bytes).unwrap(), document);
    assert_eq!(catalog(&reopened, Operation::List).active, Some(general));
    let activated = catalog(&reopened, Operation::Activate(loaded.version));
    assert_eq!(activated.active, Some(user_template));
    let renamed = catalog(
        &reopened,
        Operation::Rename {
            id: user_template,
            name: " Adjustable bracket ".into(),
        },
    );
    assert_eq!(
        renamed.project(user_template).unwrap().name,
        "Adjustable bracket"
    );
    let loaded = load(
        &ProjectStore::at(root.path().to_owned()),
        Operation::LoadActive,
    );
    let mut restored = Document::from_bytes(&loaded.bytes).unwrap();
    assert!(restored.redo());
    assert_eq!(restored.dimension_expressions()[0], "#size");
    assert_eq!(restored.dimensions().width, 50.8);
}

#[test]
fn uses_revision_checks_and_retains_the_verified_predecessor_when_recovering() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let catalog1 = create(&store, "Bracket", template(&width(10.0)));
    let id = catalog1.active.unwrap();
    let first = catalog1.project(id).unwrap().version();
    let duplicate = catalog(
        &store,
        Operation::Save {
            version: first,
            data: template(&width(10.0)),
        },
    );
    assert_eq!(duplicate, catalog1);
    let catalog2 = catalog(
        &store,
        Operation::Save {
            version: first,
            data: template(&width(20.0)),
        },
    );
    assert_eq!(catalog2.project(id).unwrap().revision, 2);
    assert!(matches!(
        store.execute(Operation::Save {
            version: first,
            data: template(&width(11.0))
        }),
        Err(Error::StaleRevision)
    ));
    assert!(matches!(
        store.execute(Operation::Activate(first)),
        Err(Error::StaleRevision)
    ));
    fs::write(
        root.path().join(format!("project-{id}-2.bin")),
        b"truncated",
    )
    .unwrap();
    let head = catalog2.project(id).unwrap().version();
    assert!(
        matches!(store.execute(Operation::LoadHead(head)), Err(Error::Unrecoverable(actual)) if actual == id)
    );
    let recovered = load(&store, Operation::LoadActive);
    assert!(recovered.recovered());
    assert_eq!(
        (
            recovered.version.head_revision,
            recovered.version.loaded_revision
        ),
        (2, 1)
    );
    assert_eq!(
        Document::from_bytes(&recovered.bytes)
            .unwrap()
            .dimensions()
            .width,
        10.0
    );
    let corrected = catalog(
        &store,
        Operation::Save {
            version: recovered.version,
            data: template(&width(15.0)),
        },
    );
    assert_eq!(corrected.project(id).unwrap().revision, 3);
    assert!(!root.path().join(format!("project-{id}-2.bin")).exists());
    fs::remove_file(root.path().join(format!("project-{id}-3.bin"))).unwrap();
    assert_eq!(
        load(&store, Operation::LoadActive).version.loaded_revision,
        1
    );
    fs::remove_file(root.path().join(format!("project-{id}-1.bin"))).unwrap();
    assert!(
        matches!(store.execute(Operation::LoadActive), Err(Error::Unrecoverable(actual)) if actual == id)
    );
    assert_eq!(catalog(&store, Operation::List).active, Some(id));
}

#[test]
fn validates_real_workbench_envelopes_and_preserves_binary_bytes() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    for (name, bytes) in [("Archive", GENERAL_ARCHIVE), ("ZIP", GENERAL_ZIP)] {
        let active = create(&store, name, ProjectData::general(bytes.to_vec()))
            .active
            .unwrap();
        let loaded = load(&store, Operation::Load(active));
        assert_eq!(loaded.bytes, bytes);
    }
    let original = catalog(&store, Operation::List);
    let mut bad_digest = GENERAL_ARCHIVE.to_vec();
    bad_digest[12] ^= 1;
    let invalid = [
        GENERAL_ARCHIVE[..GENERAL_ARCHIVE.len() - 1].to_vec(),
        GENERAL_ARCHIVE[..20].to_vec(),
        GENERAL_ZIP[..GENERAL_ZIP.len() - 1].to_vec(),
        bad_digest,
    ];
    for bytes in invalid {
        assert!(matches!(
            store.execute(Operation::Create {
                name: "Broken".into(),
                data: ProjectData::general(bytes)
            }),
            Err(Error::InvalidData(_))
        ));
    }
    assert_eq!(catalog(&store, Operation::List), original);
}

#[test]
fn rejects_malformed_catalog_and_checkpoint_without_republishing_them() {
    let root = tempdir().unwrap();
    let pathname = root.path().join("catalog.json");
    let store = ProjectStore::at(root.path().to_owned());
    let original = create(&store, "Original", template(&width(30.0)));
    let first = original
        .project(original.active.unwrap())
        .unwrap()
        .version();
    let malformed = ProjectData {
        kind: ProjectKind::Template,
        bytes: br#"{"format":"vibeshape-rune""#.to_vec(),
    };
    assert!(matches!(
        store.execute(Operation::Save {
            version: first,
            data: malformed
        }),
        Err(Error::InvalidData(_))
    ));
    assert_eq!(catalog(&store, Operation::List), original);
    let bytes = fs::read(&pathname).unwrap();
    for invalid in [
        bytes[..bytes.len() - 1].to_vec(),
        b"{}".to_vec(),
        Vec::new(),
        vec![b' '; 256 * 1024 + 1],
    ] {
        fs::write(&pathname, &invalid).unwrap();
        assert!(matches!(
            store.execute(Operation::List),
            Err(Error::InvalidCatalog(_))
        ));
        assert!(matches!(
            store.execute(Operation::Create {
                name: "New".into(),
                data: template(&width(31.0))
            }),
            Err(Error::InvalidCatalog(_))
        ));
        assert_eq!(fs::read(&pathname).unwrap(), invalid);
    }
}

#[test]
fn concurrent_editors_cannot_both_publish_the_same_revision() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let original = create(&store, "Original", template(&width(30.0)));
    let first = original
        .project(original.active.unwrap())
        .unwrap()
        .version();
    let start = Arc::new(Barrier::new(2));
    let writers: Vec<_> = [31.0, 32.0]
        .into_iter()
        .map(|value| {
            let start = Arc::clone(&start);
            let store = store.clone();
            std::thread::spawn(move || {
                start.wait();
                store.execute(Operation::Save {
                    version: first,
                    data: template(&width(value)),
                })
            })
        })
        .collect();
    let results: Vec<_> = writers
        .into_iter()
        .map(|writer| writer.join().unwrap())
        .collect();
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|result| matches!(result, Err(Error::StaleRevision)))
            .count(),
        1
    );
    assert_eq!(load(&store, Operation::LoadActive).version.head_revision, 2);
}

#[test]
fn scoped_projects_use_their_own_heads_despite_another_tabs_selection() {
    let root = tempdir().unwrap();
    let store = ProjectStore::at(root.path().to_owned());
    let first = create(&store, "First", template(&width(10.0)));
    let id = first.active.unwrap();
    let version = first.project(id).unwrap().version();
    let second = create(&store, "Second", template(&width(12.0)));
    let other_id = second.active.unwrap();
    let other_version = second.project(other_id).unwrap().version();
    let save = |version| Operation::CompareHeadAndSave {
        version,
        data: template(&width(20.0)),
    };
    assert_eq!(
        catalog(&store, Operation::CompareHeadAndList(version)),
        second
    );
    let saved = catalog(&store, save(version));
    assert_eq!(saved.project(id).unwrap().revision, 2);
    assert_eq!(saved.active, Some(other_id));
    assert_eq!(saved.project(other_id).unwrap().revision, 1);
    assert!(matches!(
        store.execute(Operation::LoadHead(version)),
        Err(Error::StaleRevision)
    ));
    let first_head = saved.project(id).unwrap().version();
    catalog(&store, Operation::Activate(first_head));
    let both = catalog(&store, save(other_version));
    assert_eq!(both.active, Some(id));
    assert_eq!(both.project(other_id).unwrap().revision, 2);
    assert_eq!(
        load(&store, Operation::LoadHead(first_head)).version,
        first_head
    );
    assert!(matches!(
        store.execute(save(version)),
        Err(Error::StaleRevision)
    ));
    let mut recovered = first_head;
    recovered.loaded_revision = 1;
    assert!(matches!(
        store.execute(save(recovered)),
        Err(Error::StaleRevision)
    ));
}
