#![cfg(feature = "cad")]

use serde_json::{Value, json};
use vibeshape_automation::{
    adapter::{PreparedFile, WorkbenchAdapter, WorkbenchHandler},
    local::{LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession},
    wire,
};
use vibeshape_projects::{LoadedProject, ProjectKind, ProjectSummary};

const ARCHIVE: &[u8] = include_bytes!("../../projects/tests/fixtures/box.archive");

fn fixture() -> LoadedProject {
    let summary = ProjectSummary {
        id: 8,
        name: "Private fixture".into(),
        kind: ProjectKind::General,
        revision: 1,
        modified_at: Some(1234),
    };
    LoadedProject {
        version: summary.version(),
        summary,
        bytes: ARCHIVE.to_vec(),
    }
}

fn grant(access: LocalAccess) -> LocalGrant {
    LocalGrant {
        generation: 42,
        project_id: 8,
        kind: ProjectKind::General,
        access,
        expires_at_ms: 60_000,
    }
}

fn operation(tool: &str, input: Value) -> LocalOperation {
    LocalOperation {
        tool: tool.into(),
        input,
    }
}

fn value(outcome: LocalOutcome) -> Value {
    let LocalOutcome::Value(value) = outcome else {
        panic!("expected a tool value")
    };
    value
}

#[test]
fn worker_grant_pins_review_and_exact_candidate_publication() {
    let project = fixture();
    let mut session = LocalSession::new(grant(LocalAccess::Edit)).unwrap();
    let info = value(
        session
            .dispatch(42, 0, &project, operation("model_info", json!({})))
            .unwrap(),
    );
    let row = &info["model"]["measurements"]["bodies"][0];
    assert_eq!(row["volume_mm3"], 48_000.0);
    assert_eq!(row["faces"], 6);
    assert_eq!(info["model"]["contentSha256"].as_str().unwrap().len(), 64);
    let created = value(
        session
            .dispatch(
                42,
                0,
                &project,
                operation("create_draft", json!({"projectId":8,"baseRevision":1})),
            )
            .unwrap(),
    );
    let proposed = value(session.dispatch(42, 0, &project, operation("create_box", json!({"draftId":created["draftId"],"draftRevision":0,"widthMm":10,"depthMm":7,"heightMm":5}))).unwrap());
    let reference =
        json!({"draftId":proposed["draftId"],"draftRevision":proposed["draftRevision"]});
    let preview = value(
        session
            .dispatch(
                42,
                1,
                &project,
                operation("preview_draft", reference.clone()),
            )
            .unwrap(),
    );
    assert_eq!(preview["geometry"]["measurements"]["bodyCount"], 2);
    assert_ne!(
        preview["geometry"]["contentSha256"],
        info["model"]["contentSha256"]
    );
    let LocalOutcome::Review(review) = session
        .dispatch(
            42,
            2,
            &project,
            operation("commit_draft", reference.clone()),
        )
        .unwrap()
    else {
        panic!("expected a host review")
    };
    assert_eq!(review.project.modified_at, Some(1234));
    assert!(
        session
            .resolve_review(43, 3, review.id, project.version, true)
            .is_err()
    );
    assert!(
        session
            .resolve_review(42, 3, review.id + 1, project.version, true)
            .is_err()
    );
    let mut stale = project.version;
    stale.head_revision = 2;
    stale.loaded_revision = 2;
    assert!(
        session
            .resolve_review(42, 3, review.id, stale, true)
            .is_err()
    );
    let LocalOutcome::Review(retry) = session
        .dispatch(42, 4, &project, operation("commit_draft", reference))
        .unwrap()
    else {
        panic!("expected a new review")
    };
    assert_ne!(review.id, retry.id);
    let publication = session
        .resolve_review(42, 5, retry.id, project.version, true)
        .unwrap()
        .unwrap();
    assert_eq!(publication.expected, project.version);
    assert_eq!(publication.sha256, preview["sha256"]);
    assert_eq!(wire::digest(&publication.data.bytes), publication.sha256);
    assert_eq!(project.bytes, ARCHIVE);
    assert!(
        session
            .resolve_review(42, 6, retry.id, project.version, true)
            .is_err()
    );
    let summary = ProjectSummary {
        revision: 2,
        ..project.summary
    };
    assert_eq!(
        session
            .finish_publication(42, retry.id, Ok(summary))
            .unwrap()
            .revision,
        2
    );
    assert!(session.revoke(42));
    assert_eq!(
        session
            .dispatch(42, 7, &fixture(), operation("model_info", json!({})))
            .unwrap_err()
            .code,
        "not-paired"
    );
}

#[test]
fn worker_read_only_grant_shares_adapter_catalog_and_revokes_prepared_bytes() {
    let project = fixture();
    let export = WorkbenchAdapter {
        name: "prepare_fixture_step",
        description: "Export exact fixture geometry.",
        parameters: || json!({"type":"object","properties":{},"additionalProperties":false}),
        handler: WorkbenchHandler::SavedExport(|design, _| {
            Ok(PreparedFile {
                name: "fixture.step".into(),
                mime_type: "model/step".into(),
                bytes: design.export_step_bytes().unwrap(),
            })
        }),
    };
    let mut session = LocalSession::with_adapters(grant(LocalAccess::ReadOnly), &[export]).unwrap();
    assert!(
        session
            .catalog()
            .iter()
            .any(|tool| tool.name == export.name)
    );
    assert!(
        session
            .catalog()
            .iter()
            .all(|tool| tool.name != "commit_draft")
    );
    assert_eq!(
        session
            .dispatch(
                42,
                1,
                &project,
                operation("create_draft", json!({"projectId":8,"baseRevision":1}))
            )
            .unwrap_err()
            .code,
        "permission-denied"
    );
    let file = value(
        session
            .dispatch(
                42,
                2,
                &project,
                operation(
                    export.name,
                    json!({"projectId":8,"revision":1,"parameters":{}}),
                ),
            )
            .unwrap(),
    );
    assert_eq!(file["fileName"], "fixture.step");
    assert!(session.revoke(42));
    let read = operation(
        "read_export_chunk",
        json!({"exportId":file["exportId"],"offset":0,"length":32}),
    );
    assert_eq!(
        session.dispatch_cached(42, 3, read).unwrap_err().code,
        "not-paired"
    );
}

#[test]
fn ordered_draft_is_one_review_and_one_durable_undo() {
    let source = fixture();
    let mut session = LocalSession::new(grant(LocalAccess::Edit)).unwrap();
    let mut call = |name, params| {
        value(
            session
                .dispatch(42, 1, &source, operation(name, params))
                .unwrap(),
        )
    };
    let id = call("create_draft", json!({"projectId":8,"baseRevision":1}))["draftId"].clone();
    for (revision, length) in [(0, 2.), (1, 3.)] {
        let reply = call(
            "create_box",
            json!({"draftId":id,"draftRevision":revision,"widthMm":length,"depthMm":2,"heightMm":1}),
        );
        assert_eq!(reply["commandCount"], revision + 1);
    }
    let reference = json!({"draftId":id,"draftRevision":2});
    let preview = call("preview_draft", reference.clone());
    assert_eq!(preview["geometry"]["volumeMm3"], 48010.);
    assert_eq!(
        preview["geometry"]["operations"].as_array().unwrap().len(),
        2
    );
    let params = json!({"quality":"overview","views":["front","top"]});
    let image = call(
        "render_preview",
        json!({"source":"draft","draftId":id,"draftRevision":2,"parameters":params}),
    );
    assert_eq!(image["bodyCount"], 3);
    assert_eq!(image["image"]["views"], json!(["front", "top"]));
    assert!(
        image["image"]["base64"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR")
    );
    let LocalOutcome::Review(review) = session
        .dispatch(42, 2, &source, operation("commit_draft", reference))
        .unwrap()
    else {
        panic!("expected review")
    };
    let publication = session
        .resolve_review(42, 3, review.id, source.version, true)
        .unwrap()
        .unwrap();
    let (mut committed, history) =
        vibeshape_workbench::NativeSession::from_archive_bytes(&publication.data.bytes).unwrap();
    assert_eq!(history, vibeshape_workbench::ArchiveHistory::Restored);
    committed.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        committed.measurements().unwrap()["total"]["volume_mm3"],
        48000.
    );
    committed.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(
        committed.measurements().unwrap()["total"]["volume_mm3"],
        48010.
    );
}

#[test]
fn revision_scoped_inspection_measures_named_edges_and_follows_sketch_inputs() {
    use vibeshape_workbench::NativeSession;
    let mut design = NativeSession::new();
    design
        .apply(
            "parameters.add",
            &json!({"name":"wall","expression":"3 mm","unit":"mm"}),
        )
        .unwrap();
    design
        .apply(
            "parameters.add",
            &json!({"name":"depth","expression":"2 * wall","unit":"mm"}),
        )
        .unwrap();
    let sketch = design
        .apply("sketch.create", &json!({"plane":"XY","name":"Profile"}))
        .unwrap()["sketch"]
        .clone();
    design
        .apply(
            "sketch.rectangle.two_point",
            &json!({"p0":[0,0],"p1":[4,8]}),
        )
        .unwrap();
    design.apply("sketch.finish", &json!({})).unwrap();
    design
        .apply(
            "solid.extrude",
            &json!({"distance":"depth","body_name":"Slab","operation":"new"}),
        )
        .unwrap();
    let mut source = fixture();
    source.bytes = design.save_archive_bytes().unwrap();
    let mut session = LocalSession::new(grant(LocalAccess::Edit)).unwrap();
    let mut call = |name, args| {
        value(
            session
                .dispatch(42, 1, &source, operation(name, args))
                .unwrap(),
        )
    };
    let saved = |params| json!({"projectId":8,"revision":1,"parameters":params});
    let parts = call("model_parts", saved(json!({})));
    let item = &parts["data"]["items"][0];
    assert_eq!(item["body"], "Slab");
    let deps = call(
        "model_dependencies",
        saved(json!({"featureId":item["feature"],"direction":"dependencies"})),
    );
    assert_eq!(deps["data"]["items"][0]["feature"], sketch);
    let sketch_info = call("model_sketch_solution", saved(json!({"sketchId":sketch})));
    assert_eq!(sketch_info["data"]["curves"].as_array().unwrap().len(), 4);
    let usage = call(
        "model_variable_usage",
        saved(json!({"name":"wall","transitive":true})),
    );
    assert!(
        usage["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["variable"] == "depth")
    );
    let edge_request = json!({"body":"Slab","page":{"limit":1}});
    let edges = call("model_edges", saved(edge_request.clone()));
    assert_eq!(edges["data"]["total"], 12);
    assert_eq!(edges["data"]["nextOffset"], 1);
    let edge = &edges["data"]["items"][0];
    let targets = json!([{"kind":"Edge","body":"Slab","name":edge["name"],"point":0},{"kind":"Edge","body":"Slab","index":edge["index"],"point":1}]);
    let measured = call(
        "measure_model",
        json!({"source":"model","projectId":8,"revision":1,"parameters":{"targets":targets}}),
    );
    let distance = measured["data"]["pair"]["pointDistanceMm"]
        .as_f64()
        .unwrap();
    assert!((distance * 2.0 - edge["length"].as_f64().unwrap()).abs() < 1e-8);
    let id = call("create_draft", json!({"projectId":8,"baseRevision":1}))["draftId"].clone();
    call(
        "create_box",
        json!({"draftId":id,"draftRevision":0,"widthMm":1,"depthMm":2,"heightMm":1}),
    );
    call("preview_draft", json!({"draftId":id,"draftRevision":1}));
    let preview = call(
        "draft_edges",
        json!({"draftId":id,"draftRevision":1,"parameters":edge_request}),
    );
    assert_eq!(preview["data"], edges["data"]);
    let solved = call(
        "draft_sketch_solution",
        json!({"draftId":id,"draftRevision":1,"parameters":{"sketchId":sketch}}),
    );
    assert_eq!(solved["data"]["status"], sketch_info["data"]["status"]);
    let stale = session.dispatch(
        42,
        1,
        &source,
        operation(
            "measure_model",
            json!({"source":"model","projectId":8,"revision":2,"parameters":{"targets":targets}}),
        ),
    );
    assert!(stale.is_err());
}
