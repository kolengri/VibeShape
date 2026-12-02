#![cfg(all(unix, feature = "cad"))]

use serde_json::{Value, json};
use vibeshape_automation::{
    adapter::WorkbenchHandler,
    assembly_adapter,
    component_library_adapter::{self as library, Plan},
    local::{LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession},
};
use vibeshape_projects::{
    LoadedProject, Operation, ProjectData, ProjectKind, ProjectStore, Reply,
    components::{ComponentOp, ComponentReply},
};
use vibeshape_workbench::NativeSession;

fn plate(length: f64) -> NativeSession {
    let mut model = NativeSession::new();
    model
        .apply(
            "solid.box",
            &json!({"body_name":"Plate","length":length,"width":4,"height":3}),
        )
        .unwrap();
    model
}

fn seed(store: &ProjectStore, mut source: NativeSession) -> LoadedProject {
    source
        .apply("component.from_bodies", &json!({"bodies":["Plate"]}))
        .unwrap();
    let Reply::Catalog(catalog) = store
        .execute(Operation::Create {
            name: "Assembly".into(),
            data: ProjectData::general(source.save_archive_bytes().unwrap()),
        })
        .unwrap()
    else {
        panic!("expected a project catalog")
    };
    let Reply::Loaded {
        project: Some(project),
        ..
    } = store
        .execute(Operation::Load(catalog.active.unwrap()))
        .unwrap()
    else {
        panic!("expected the saved project")
    };
    project
}

fn read(name: &str, model: &NativeSession, args: Value) -> Value {
    let adapter = assembly_adapter::TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .unwrap();
    let WorkbenchHandler::SavedRead(handler) = adapter.handler else {
        panic!("expected an assembly read")
    };
    handler(model, args).unwrap()
}

fn edit(name: &str, model: &mut NativeSession, args: Value) -> Value {
    let adapter = assembly_adapter::TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .unwrap();
    let WorkbenchHandler::DraftEdit(handler) = adapter.handler else {
        panic!("expected an assembly edit")
    };
    handler(model, args).unwrap()
}

#[test]
fn assembly_reads_and_draft_preview_use_exact_saved_definitions_and_occurrences() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(dir.path().into());
    let saved = seed(&store, plate(6.0));
    let mut local = LocalSession::with_adapters(
        LocalGrant {
            generation: 1,
            project_id: saved.version.id,
            kind: ProjectKind::General,
            access: LocalAccess::Edit,
            expires_at_ms: 30_000,
        },
        assembly_adapter::TOOLS,
    )
    .unwrap();
    let mut time = 0;
    let mut call = |tool: &str, input| {
        time += 1;
        local
            .dispatch(
                1,
                time,
                &saved,
                LocalOperation {
                    tool: tool.into(),
                    input,
                },
            )
            .unwrap()
    };
    let binding = json!({"projectId":saved.version.id,"revision":saved.version.head_revision,"parameters":{}});
    let LocalOutcome::Value(initial) = call("model_assembly", binding.clone()) else {
        panic!("expected saved assembly")
    };
    let definition = initial["data"]["definitions"][0]["id"].as_u64().unwrap();
    let LocalOutcome::Value(draft) = call(
        "create_assembly_draft",
        json!({"projectId":saved.version.id,"baseRevision":saved.version.head_revision}),
    ) else {
        panic!("expected draft")
    };
    let LocalOutcome::Value(staged) = call(
        "create_assembly_instance",
        json!({
            "draftId":draft["draftId"],"draftRevision":draft["draftRevision"],
            "parameters":{"definitionId":definition,"translationMm":[15,0,0]},
        }),
    ) else {
        panic!("expected staged occurrence")
    };
    let LocalOutcome::Value(preview) = call(
        "preview_assembly_draft",
        json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]}),
    ) else {
        panic!("expected exact preview")
    };
    assert_eq!(preview["geometry"]["volumeMm3"], 144.0);
    let LocalOutcome::Value(still_saved) = call("model_assembly", binding) else {
        panic!("expected saved assembly")
    };
    assert_eq!(initial, still_saved);

    let (mut design, _) = NativeSession::from_archive_bytes(&saved.bytes).unwrap();
    let original = initial["data"]["definitions"][0]["occurrences"][0]["id"]
        .as_u64()
        .unwrap();
    let copied = edit(
        "create_assembly_instance",
        &mut design,
        json!({"definitionId":definition,"translationMm":[18,0,0]}),
    );
    let copy = copied["occurrence"].as_u64().unwrap();
    edit(
        "update_assembly_instance",
        &mut design,
        json!({"instanceId":original,"grounded":true}),
    );
    edit(
        "update_assembly_instance",
        &mut design,
        json!({"instanceId":copy,"grounded":false}),
    );
    let joint = edit(
        "create_assembly_joint",
        &mut design,
        json!({"name":"Travel","kind":"slider","firstInstanceId":original,"secondInstanceId":copy}),
    );
    let joint_id = joint["joint"].as_u64().unwrap();
    let study = edit(
        "create_assembly_motion_study",
        &mut design,
        json!({"name":"Travel check","steps":10,"tracks":[{"jointId":joint_id,"points":[[0,0],[10,5]]}]}),
    );
    let study_id = study["study"].as_u64().unwrap();
    let saved_pose = design.save_archive_bytes().unwrap();
    let sampled = read(
        "sample_assembly_motion_study",
        &design,
        json!({"studyId":study_id,"steps":[0,10]}),
    );
    assert_eq!(sampled["samples"].as_array().unwrap().len(), 2);
    let clearance = read(
        "inspect_motion_clearance",
        &design,
        json!({"studyId":study_id,"instanceIds":[original,copy],"sampleCount":3}),
    );
    assert_eq!(clearance["study"], "Travel check");
    assert_eq!(clearance["pairs"], 1);
    assert_eq!(design.save_archive_bytes().unwrap(), saved_pose);
    assert_eq!(
        read("model_assembly_bom", &design, json!({}))["rows"][0]["count"],
        2
    );
    edit(
        "update_assembly_motion_study",
        &mut design,
        json!({"studyId":study_id,"name":"Revised travel","steps":8,"tracks":[{"jointId":joint_id,"points":[[0,0],[8,3]]}]}),
    );
    assert_eq!(
        read("model_assembly", &design, json!({}))["motionStudies"][0]["name"],
        "Revised travel"
    );
    edit(
        "remove_assembly_motion_study",
        &mut design,
        json!({"studyId":study_id}),
    );
    edit(
        "remove_assembly_joint",
        &mut design,
        json!({"jointId":joint_id}),
    );
    edit(
        "remove_assembly_instance",
        &mut design,
        json!({"instanceId":copy}),
    );
    assert_eq!(
        read("model_assembly", &design, json!({}))["definitions"][0]["occurrences"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    edit(
        "remove_assembly_definition",
        &mut design,
        json!({"definitionId":definition,"cascade":true}),
    );
    let remaining = read("model_assembly", &design, json!({}));
    assert!(remaining["definitions"].as_array().unwrap().is_empty());
    assert!(remaining["motionStudies"].as_array().unwrap().is_empty());
}

fn component_response(store: &ProjectStore, op: ComponentOp) -> ComponentReply {
    let Reply::Components(reply) = store.execute(Operation::Components(op)).unwrap() else {
        panic!("expected component reply")
    };
    reply
}

fn publish(
    store: &ProjectStore,
    model: &NativeSession,
    previous: Option<(&str, u64)>,
) -> (String, u32) {
    let mut parameters =
        json!({"name":"Stock plate","tags":["Fixture"],"source":{"kind":"part","body":"Plate"}});
    if let Some((id, revision)) = previous {
        parameters["itemId"] = json!(id);
        parameters["expectedMetadataRevision"] = json!(revision);
    }
    let request = library::prepare(
        "save_library_definition",
        json!({"projectId":1,"revision":1,"parameters":parameters}),
    )
    .unwrap();
    let Plan::StoreWrite(write) = request.plan else {
        panic!("expected library publication")
    };
    let before = model.source_revision();
    let review = write.prepare_review(model).unwrap();
    assert_eq!(review.summary["name"], "Stock plate");
    assert_eq!(review.summary["contentDigest"].as_str().unwrap().len(), 64);
    assert_eq!(model.source_revision(), before);
    let ComponentReply::Published { pin, items } =
        component_response(store, review.into_approved_operation())
    else {
        panic!("expected published item")
    };
    let item = items.iter().find(|item| item.id == pin.item).unwrap();
    assert_eq!(item.latest, pin.version);
    (pin.item.to_string(), pin.version)
}

fn machine_library_edit(
    store: &ProjectStore,
    design: &mut NativeSession,
    name: &str,
    parameters: Value,
) -> Value {
    let request = library::prepare(name,json!({"draftId":"55b4b2da-0ea5-40db-ab8f-7c8ec0cb37c0","draftRevision":0,"parameters":parameters})).unwrap();
    let Plan::DraftEdit(edit) = request.plan else {
        panic!("expected a draft edit")
    };
    let reply = edit.operation().map(|op| component_response(store, op));
    edit.resolve(reply).unwrap().apply(design).unwrap()
}

#[test]
fn library_tools_verify_frozen_versions_and_relink_real_occurrences_without_the_store() {
    let dir = tempfile::tempdir().unwrap();
    let store = ProjectStore::at(dir.path().into());
    let (item, v1) = publish(&store, &plate(6.0), None);
    let (_, v2) = publish(&store, &plate(9.0), Some((&item, 1)));
    assert_eq!((v1, v2), (1, 2));
    let request = library::prepare(
        "library_version",
        json!({"projectId":1,"revision":1,"parameters":{"itemId":item,"version":1}}),
    )
    .unwrap();
    let Plan::Read(version_read) = request.plan else {
        panic!("expected explicit version read")
    };
    let reply = component_response(&store, version_read.operation());
    assert_eq!(version_read.complete(reply).unwrap()["version"], 1);

    let mut design = NativeSession::new();
    let placed = machine_library_edit(
        &store,
        &mut design,
        "insert_library_version",
        json!({"itemId":item,"version":1,"mode":"reference","definitionName":"Pinned"}),
    );
    let definition = placed["details"]["component"].as_u64().unwrap();
    let occurrence = placed["details"]["occurrence"].as_u64().unwrap();
    machine_library_edit(
        &store,
        &mut design,
        "insert_library_version",
        json!({"itemId":item,"version":1,"mode":"copy","definitionName":"Copy"}),
    );
    assert_eq!(design.measurements().unwrap()["total"]["volume_mm3"], 144.0);
    machine_library_edit(
        &store,
        &mut design,
        "relink_library_definition",
        json!({"itemId":item,"version":2,"definitionId":definition}),
    );
    assert_eq!(design.measurements().unwrap()["total"]["volume_mm3"], 180.0);
    assert_eq!(
        read(
            "inspect_assembly",
            &design,
            json!({"kind":"occurrence","id":occurrence})
        )["definitionId"],
        definition
    );
    machine_library_edit(
        &store,
        &mut design,
        "detach_library_definition",
        json!({"definitionId":definition}),
    );
    drop(dir);
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&design.save_archive_bytes().unwrap()).unwrap();
    assert!(matches!(
        history,
        vibeshape_workbench::ArchiveHistory::Restored
    ));
    assert!(
        reopened
            .component_library_snapshot()
            .unwrap()
            .references
            .is_empty()
    );
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        reopened.component_library_snapshot().unwrap().references[0]
            .binding
            .version,
        2
    );
    assert_eq!(
        reopened.measurements().unwrap()["total"]["volume_mm3"],
        180.0
    );
}

#[test]
fn malformed_library_requests_cannot_supply_a_path_or_an_implicit_version() {
    let item = "9ef2ff36-336d-4c7a-89c9-3618baec1d93";
    for mut parameters in [
        json!({"itemId":item}),
        json!({"itemId":item,"version":0}),
        json!({"itemId":item,"version":1,"path":"component.sc"}),
    ] {
        let error = library::prepare(
            "library_version",
            json!({"projectId":1,"revision":0,"parameters":parameters.take()}),
        )
        .unwrap_err();
        assert_eq!(error.code, "invalid-arguments");
    }
}
