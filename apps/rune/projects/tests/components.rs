#![cfg(not(target_arch = "wasm32"))]

use std::fs;

use tempfile::tempdir;
use vibeshape_projects::components::{ComponentOp, ComponentReply, Item, Pin};
use vibeshape_projects::{Error, Operation, ProjectStore, Reply};

const SOURCE: &[u8] = include_bytes!("fixtures/box.zip");

fn execute(store: &ProjectStore, op: ComponentOp) -> Result<ComponentReply, Error> {
    match store.execute(Operation::Components(op))? {
        Reply::Components(reply) => Ok(reply),
        other => panic!("unexpected catalog reply {other:?}"),
    }
}

fn items(store: &ProjectStore, op: ComponentOp) -> Vec<Item> {
    match execute(store, op).unwrap() {
        ComponentReply::Items(items) | ComponentReply::Published { items, .. } => items,
        reply => panic!("unexpected component reply {reply:?}"),
    }
}

#[test]
fn stale_metadata_cannot_publish_and_versions_survive_reopen() {
    let directory = tempdir().unwrap();
    let store = ProjectStore::at(directory.path().to_owned());
    let publish = |item| ComponentOp::Publish {
        item,
        name: "Mount".into(),
        tags: vec!["bracket".into(), "fixture".into()],
        source: SOURCE.to_vec(),
    };
    let first = items(&store, publish(None)).pop().unwrap();
    assert_eq!((first.latest, first.metadata_revision), (1, 1));
    let second = items(&store, publish(Some((first.id, 1)))).pop().unwrap();
    assert_eq!((second.latest, second.metadata_revision), (2, 2));
    assert!(matches!(
        execute(&store, publish(Some((first.id, 1)))),
        Err(Error::StaleRevision)
    ));
    let renamed = items(
        &store,
        ComponentOp::Rename {
            item: first.id,
            expected: 2,
            name: "Housing mount".into(),
            tags: vec!["housing".into()],
        },
    )
    .pop()
    .unwrap();
    assert_eq!((renamed.latest, renamed.metadata_revision), (2, 3));

    let reopened = ProjectStore::at(directory.path().to_owned());
    assert_eq!(items(&reopened, ComponentOp::List), vec![renamed]);
    for version in [1, 2] {
        let pin = Pin {
            item: first.id,
            version,
        };
        let ComponentReply::Source { pin: read, source } =
            execute(&reopened, ComponentOp::Load(pin)).unwrap()
        else {
            panic!("expected immutable version");
        };
        assert_eq!(pin, read);
        assert_eq!(source, SOURCE);
    }
    let one = Pin {
        item: first.id,
        version: 1,
    };
    let path = directory
        .path()
        .join(format!("component-{}-1.sc", first.id));
    let mut corrupt = SOURCE.to_vec();
    corrupt[30] ^= 0x80;
    fs::write(&path, corrupt).unwrap();
    assert!(matches!(
        execute(&reopened, ComponentOp::Load(one)),
        Err(Error::InvalidData(_))
    ));
    assert!(execute(&reopened, ComponentOp::Load(Pin { version: 2, ..one })).is_ok());
    fs::remove_file(path).unwrap();
    assert!(matches!(
        execute(&reopened, ComponentOp::Load(one)),
        Err(Error::InvalidData(_))
    ));
}
