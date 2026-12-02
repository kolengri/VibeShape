use serde_json::{Value, json};

use super::*;
use crate::ArchiveHistory;

fn apply(session: &mut NativeSession, command: &str, data: Value) -> Value {
    session
        .apply(command, &data)
        .unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn box_source(length: u32) -> Vec<u8> {
    let mut source = NativeSession::new();
    apply(
        &mut source,
        "solid.box",
        json!({
            "length": length, "width": 4, "height": 3, "body_name": "Plate"
        }),
    );
    apply(
        &mut source,
        "solid.box",
        json!({
            "length": 2, "width": 2, "height": 2, "body_name": "Unrelated"
        }),
    );
    let head = source.save_bytes().unwrap();
    let revision = source.source_revision();
    let frozen = source
        .capture_component(&ComponentSource::Body("Plate".into()))
        .unwrap();
    assert_eq!(source.source_revision(), revision);
    assert_eq!(source.save_bytes().unwrap(), head);
    let rebuilt = read_source(&frozen).unwrap();
    let body = &rebuilt.engine.model.state().bodies;
    assert_eq!(body.len(), 1);
    assert_eq!(body[0].name, "Plate");
    assert_eq!(volume(&rebuilt), f64::from(length * 4 * 3));
    frozen
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap()
}

fn pin(version: u32) -> LibraryBinding {
    LibraryBinding {
        item: [0x22; 16],
        version,
    }
}

#[test]
fn pinned_and_copied_components_reopen_and_undo_without_the_catalog() {
    let version_one = box_source(6);
    let version_two = box_source(9);
    let mut assembly = NativeSession::new();
    let insert = |assembly: &mut NativeSession, name: &str, binding| {
        assembly
            .apply_component(&ComponentEdit::Insert {
                name: name.into(),
                source: version_one.clone(),
                binding,
            })
            .unwrap()
    };
    let pinned = insert(&mut assembly, "Reference", Some(pin(1)));
    let copied = insert(&mut assembly, "Copy", None);
    let definition = pinned["component"].as_u64().unwrap();
    let placed = pinned["occurrence"].as_u64().unwrap();
    assert_ne!(pinned["component"], copied["component"]);
    assert_eq!(volume(&assembly), 144.0);
    let initial = assembly.component_library_snapshot().unwrap();
    assert_eq!(initial.references.len(), 1);
    assert_eq!(initial.references[0].binding, pin(1));
    let found = assembly.assembly_snapshot().unwrap();
    assert!(
        found
            .components
            .iter()
            .flat_map(|c| &c.occurrences)
            .all(|o| o.grounded)
    );
    let copied_occurrence = copied["occurrence"].as_u64().unwrap();
    apply(
        &mut assembly,
        "occurrence.ground",
        json!({
            "occurrence": copied_occurrence, "grounded": false
        }),
    );
    apply(
        &mut assembly,
        "joint.as_built",
        json!({
            "type":"slider", "a":placed, "b":copied_occurrence, "name":"Travel"
        }),
    );
    let before = assembly.assembly_snapshot().unwrap();
    let update = ComponentEdit::Update {
        definition,
        source: version_two,
        binding: pin(2),
    };
    assembly.apply_component(&update).unwrap();
    let after = assembly.assembly_snapshot().unwrap();
    assert_eq!(before.joints[0].id, after.joints[0].id);
    let occurrences = |model: &crate::assembly::Assembly| {
        model
            .components
            .iter()
            .flat_map(|component| component.occurrences.iter().map(|o| (component.id, o.id)))
            .collect::<Vec<_>>()
    };
    assert_eq!(occurrences(&before), occurrences(&after));
    assert_eq!(
        after
            .components
            .iter()
            .find(|c| c.id == definition)
            .unwrap()
            .occurrences[0]
            .id,
        placed
    );
    assert_eq!(volume(&assembly), 180.0);
    assert_eq!(
        assembly.component_library_snapshot().unwrap().references[0].binding,
        pin(2)
    );

    assembly
        .apply_component(&ComponentEdit::Detach { definition })
        .unwrap();
    assert!(
        assembly
            .component_library_snapshot()
            .unwrap()
            .references
            .is_empty()
    );
    assert_eq!(volume(&assembly), 180.0);
    let source = assembly
        .capture_component(&ComponentSource::Definition(definition))
        .unwrap();
    assert_eq!(volume(&read_source(&source).unwrap()), 108.0);
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&assembly.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert!(
        reopened
            .component_library_snapshot()
            .unwrap()
            .references
            .is_empty()
    );
    apply(&mut reopened, "edit.undo", json!({}));
    assert_eq!(
        reopened.component_library_snapshot().unwrap().references[0].binding,
        pin(2)
    );
    apply(&mut reopened, "edit.undo", json!({}));
    assert_eq!(
        reopened.component_library_snapshot().unwrap().references[0].binding,
        pin(1)
    );
    assert_eq!(volume(&reopened), 144.0);
    apply(&mut reopened, "edit.redo", json!({}));
    assert_eq!(volume(&reopened), 180.0);
    assert_eq!(
        reopened.assembly_snapshot().unwrap().joints[0].id,
        before.joints[0].id
    );
    apply(&mut reopened, "edit.redo", json!({}));
    assert!(
        reopened
            .component_library_snapshot()
            .unwrap()
            .references
            .is_empty()
    );
}

#[test]
fn rejects_a_damaged_source_or_wrong_item_without_an_edit() {
    let source = box_source(6);
    let mut assembly = NativeSession::new();
    let placed = assembly
        .apply_component(&ComponentEdit::Insert {
            name: "Link".into(),
            source: source.clone(),
            binding: Some(pin(1)),
        })
        .unwrap();
    let definition = placed["component"].as_u64().unwrap();
    let before = assembly.save_bytes().unwrap();
    for edit in [
        ComponentEdit::Update {
            definition,
            source: vec![0, 1, 2],
            binding: pin(2),
        },
        ComponentEdit::Update {
            definition,
            source,
            binding: LibraryBinding {
                item: [3; 16],
                version: 2,
            },
        },
    ] {
        assert!(assembly.apply_component(&edit).is_err());
        assert_eq!(assembly.save_bytes().unwrap(), before);
    }
    apply(&mut assembly, "edit.undo", json!({}));
    assert!(
        !assembly
            .assembly_snapshot()
            .unwrap()
            .components
            .iter()
            .any(|c| c.id == definition)
    );
}

#[test]
fn copies_an_imported_triangle_mesh_in_its_original_representation() {
    let mut document = doc::Document::new("Imported scan");
    let mesh = doc::MeshData {
        name: "Scan".into(),
        positions: vec![0., 0., 0., 5., 0., 0., 0., 5., 0., 0., 0., 5.].into(),
        triangles: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3].into(),
        corner_normals: Vec::new().into(),
        color: None,
    };
    document
        .add_feature(
            doc::FeatureKind::MeshImport {
                file: "scan.stl".into(),
                meshes: vec![mesh.clone()],
            },
            Some("Imported scan"),
        )
        .unwrap();
    let source =
        NativeSession::from_bytes(&io::write_design_container(&document).unwrap()).unwrap();
    let body = source.engine.model.state().bodies[0].name.clone();
    let frozen = source
        .capture_component(&ComponentSource::Body(body))
        .unwrap();
    let mut target = NativeSession::new();
    target
        .apply_component(&ComponentEdit::Insert {
            name: "Scanned insert".into(),
            source: frozen,
            binding: None,
        })
        .unwrap();
    let stable = target.engine.frozen_source_meshes().unwrap().unwrap();
    let corners = |mesh: &doc::MeshData| {
        mesh.triangles
            .iter()
            .flat_map(|&i| mesh.positions[i as usize * 3..][..3].iter().copied())
            .collect::<Vec<_>>()
    };
    assert_eq!(corners(&stable[0]), corners(&mesh));
    let reopened = NativeSession::from_archive_bytes(&target.save_archive_bytes().unwrap())
        .unwrap()
        .0;
    assert_eq!(
        reopened.engine.frozen_source_meshes().unwrap().unwrap(),
        stable
    );
}
