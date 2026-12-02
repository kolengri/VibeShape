use std::collections::BTreeSet;

use super::*;
use vibeshape_workbench::ArchiveHistory;

fn tool(name: &str) -> WorkbenchAdapter {
    *ADAPTERS
        .iter()
        .find(|row| row.name == name)
        .unwrap_or_else(|| panic!("No fixture tool {name}"))
}

fn apply(session: &mut NativeSession, name: &str, params: Value) -> Value {
    tool(name)
        .apply(session, params)
        .unwrap_or_else(|error| panic!("{name}: {error}"))["details"]
        .clone()
}

fn native(session: &mut NativeSession, command: &str, params: Value) -> Value {
    session
        .apply(command, &params)
        .unwrap_or_else(|error| panic!("{command}: {error}"))
}

fn box_model() -> NativeSession {
    let mut session = NativeSession::new();
    native(
        &mut session,
        "solid.box",
        json!({"body_name":"Stock","length":30,"width":20,"height":10}),
    );
    session
}

fn last(session: &NativeSession) -> u64 {
    session.history().features.last().unwrap().id
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap()
}

#[test]
fn registry_exposes_finite_native_workflows() {
    let mut seen = BTreeSet::new();
    for row in ADAPTERS {
        assert!(seen.insert(row.name), "duplicate {}", row.name);
        let schema = (row.parameters)();
        let text = schema.to_string();
        assert_eq!(schema["type"], "object", "{}", row.name);
        assert!(!text.contains("\"$ref\""), "{}", row.name);
        assert!(!text.contains("\"live\""), "{}", row.name);
        assert_eq!(
            row.specification().input_schema["required"],
            json!(["draftId", "draftRevision", "parameters"])
        );
    }
    assert!(seen.len() > 45);
}

#[test]
fn base_edit_preserves_the_hole_and_survives_reopen_with_undo_and_redo() {
    let mut session = box_model();
    let base = last(&session);
    apply(
        &mut session,
        "create_hole",
        json!({"position":[12,10,10],"diameter":4,"depth":5,"targets":["Stock"],"name":"Drill"}),
    );
    let hole = last(&session);
    let before = volume(&session);
    let failed =
        tool("update_sphere").apply(&mut session, json!({"featureId":base,"set":{"radius":5}}));
    assert!(failed.is_err());
    assert!(
        tool("update_box")
            .apply(
                &mut session,
                json!({"featureId":base,"set":{"type":"sphere"}})
            )
            .is_err()
    );
    let replacement = apply(
        &mut session,
        "update_box",
        json!({"featureId":base,"set":{"length":40}}),
    );
    assert_eq!(replacement["feature"], base);
    assert_eq!(last(&session), hole);
    assert!((volume(&session) - before - 2000.0).abs() < 1e-6);
    let after_box = volume(&session);
    apply(
        &mut session,
        "update_hole",
        json!({"featureId":hole,"set":{"diameter":"5 mm"}}),
    );
    assert!(volume(&session) < after_box);
    let expected = session.content_fingerprint().unwrap();
    let (mut session, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    native(&mut session, "edit.undo", json!({}));
    assert!((volume(&session) - after_box).abs() < 1e-6);
    native(&mut session, "edit.redo", json!({}));
    assert_eq!(session.content_fingerprint().unwrap(), expected);
}

#[test]
fn modifiers_rebuild_existing_features_with_real_geometry() {
    let scenarios = [
        (
            "create_fillet",
            "update_fillet",
            json!({"body":"Stock","edges":[[15,0,10]],"radius":1}),
            json!({"radius":2}),
        ),
        (
            "create_chamfer",
            "update_chamfer",
            json!({"body":"Stock","edges":[[15,0,10]],"distance":1}),
            json!({"distance":2}),
        ),
        (
            "create_shell",
            "update_shell",
            json!({"body":"Stock","faces":[[15,10,10]],"thickness":1}),
            json!({"thickness":2}),
        ),
        (
            "create_reference_split",
            "update_reference_split",
            json!({"body":"Stock","plane":{"origin":[12,0,0],"normal":[1,0,0]}}),
            json!({"plane":{"plane":{"origin":[14,0,0]}}}),
        ),
        (
            "create_reference_mirror",
            "update_reference_mirror",
            json!({"bodies":["Stock"],"plane":{"origin":[-10,0,0],"normal":[1,0,0]}}),
            json!({"plane":{"plane":{"origin":[-13,0,0]}}}),
        ),
        (
            "create_body_pattern",
            "update_body_pattern",
            json!({"kind":"rectangular","pattern":{"bodies":["Stock"],"dir1":[1,0,0],"count1":2,"spacing1":36}}),
            json!({"pattern":{"count1":3}}),
        ),
        (
            "create_press_pull",
            "update_press_pull",
            json!({"body":"Stock","face":[15,10,10],"distance":2}),
            json!({"extent":{"distance":3}}),
        ),
    ];
    let mut failures = Vec::new();
    for (creation, update, params, set) in scenarios {
        let mut session = box_model();
        let baseline = session.content_fingerprint().unwrap();
        if let Err(error) = tool(creation).apply(&mut session, params) {
            failures.push(format!("{creation}: {error}"));
            continue;
        }
        let feature = last(&session);
        let count = session.history().features.len();
        let created = session.content_fingerprint().unwrap();
        assert_ne!(baseline, created);
        if let Err(error) = tool(update).apply(&mut session, json!({"featureId":feature,"set":set}))
        {
            failures.push(format!("{update}: {error}"));
            continue;
        }
        assert_ne!(session.content_fingerprint().unwrap(), created, "{update}");
        assert_eq!(last(&session), feature, "{update}");
        assert_eq!(session.history().features.len(), count, "{update}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn sketch(
    session: &mut NativeSession,
    name: &str,
    plane: Value,
    command: &str,
    params: Value,
) -> u64 {
    native(session, "sketch.create", json!({"name":name,"plane":plane}));
    let id = last(session);
    native(session, command, params);
    native(session, "sketch.finish", json!({}));
    id
}

#[test]
fn apex_and_text_edits_keep_the_existing_native_references() {
    let mut session = NativeSession::new();
    let base = sketch(
        &mut session,
        "Base",
        json!("XY"),
        "sketch.rectangle.two_point",
        json!({"p0":[0,0],"p1":[12,10]}),
    );
    let apex_args = |z| json!({"origin":[0,0,z],"x_dir":[1,0,0],"y_dir":[0,1,0]});
    let apex = sketch(
        &mut session,
        "Apex",
        apex_args(9),
        "sketch.point",
        json!({"point":[6,5],"id":"apex"}),
    );
    let other = sketch(
        &mut session,
        "Higher",
        apex_args(15),
        "sketch.point",
        json!({"point":[6,5],"id":"apex"}),
    );
    apply(
        &mut session,
        "create_pyramid",
        json!({"baseSketchId":base,"apexSketchId":apex,"apexPoint":"apex"}),
    );
    let pyramid = last(&session);
    assert!((volume(&session) - 360.0).abs() < 1e-6);
    apply(
        &mut session,
        "update_pyramid",
        json!({"featureId":pyramid,"baseSketchId":base,"apexSketchId":other,"apexPoint":"apex"}),
    );
    assert!((volume(&session) - 600.0).abs() < 1e-6);
    assert_eq!(last(&session), pyramid);

    let label = sketch(
        &mut session,
        "Label",
        json!("XY"),
        "sketch.point",
        json!({"point":[2,3],"id":"anchor"}),
    );
    let text = apply(
        &mut session,
        "create_sketch_text",
        json!({"sketchId":label,"text":{"text":"AB","at":[5,5],"height":4}}),
    );
    let link = text["changes"][0]["link"].clone();
    assert!(link.is_string(), "{text}");
    let before_text = session.content_fingerprint().unwrap();
    assert!(
        tool("update_sketch_text")
            .apply(
                &mut session,
                json!({"sketchId":label,"text":{"link":link,"font":"/tmp/load.ttf"}})
            )
            .is_err()
    );
    apply(
        &mut session,
        "update_sketch_text",
        json!({"sketchId":label,"text":{"link":link,"text":"AC"}}),
    );
    assert_eq!(last(&session), label);
    native(&mut session, "edit.undo", json!({}));
    assert_eq!(session.content_fingerprint().unwrap(), before_text);

    let before_detach = session
        .apply("sketch.inspect", &json!({"sketch":label}))
        .unwrap();
    apply(
        &mut session,
        "detach_sketch_text",
        json!({"sketchId":label,"link":link}),
    );
    let detached = session
        .apply("sketch.inspect", &json!({"sketch":label}))
        .unwrap();
    assert_eq!(
        before_detach["curves"].as_array().unwrap().len(),
        detached["curves"].as_array().unwrap().len()
    );
    assert!(
        tool("update_sketch_text")
            .apply(
                &mut session,
                json!({"sketchId":label,"text":{"link":link,"text":"AD"}})
            )
            .is_err()
    );
}

#[test]
fn planar_and_path_features_rebuild_on_reference_updates() {
    let mut surface = box_model();
    native(
        &mut surface,
        "surface.offset",
        json!({"body":"Stock","faces":[[15,10,10]],"distance":3}),
    );
    let sheet = surface
        .visible_meshes()
        .unwrap()
        .into_iter()
        .find(|mesh| mesh.name != "Stock")
        .unwrap()
        .name;
    apply(
        &mut surface,
        "create_thicken",
        json!({"bodies":[sheet],"thickness":2}),
    );
    let thickened = last(&surface);
    let before = volume(&surface);
    apply(
        &mut surface,
        "update_thicken",
        json!({"featureId":thickened,"set":{"thickness":3}}),
    );
    assert_eq!(last(&surface), thickened);
    assert!((volume(&surface) - before - 600.0).abs() < 1e-6);

    let mut swept = NativeSession::new();
    let profile = sketch(
        &mut swept,
        "Disk",
        json!("XY"),
        "sketch.circle.center",
        json!({"center":[0,0],"radius":2}),
    );
    let path = sketch(
        &mut swept,
        "Path",
        json!("XZ"),
        "sketch.line",
        json!({"points":[[0,0],[0,20]],"ids":["leg"]}),
    );
    apply(
        &mut swept,
        "create_sweep",
        json!({"sketch":profile,"path_sketch":path,"path":["leg"]}),
    );
    let sweep = last(&swept);
    let before = volume(&swept);
    apply(
        &mut swept,
        "update_sweep",
        json!({"featureId":sweep,"set":{"scale":1.2}}),
    );
    assert_eq!(last(&swept), sweep);
    assert!(volume(&swept) > before);

    let mut stock = NativeSession::new();
    native(
        &mut stock,
        "solid.box",
        json!({"corner":[-20,-20,0],"length":40,"width":40,"height":20,"body_name":"Stock"}),
    );
    let revolve_profile = sketch(
        &mut stock,
        "Ring",
        json!("XZ"),
        "sketch.circle.center",
        json!({"center":[6,-20],"radius":1}),
    );
    let before = volume(&stock);
    apply(
        &mut stock,
        "create_body_revolve",
        json!({"sketch":revolve_profile,"axis":"Z","operation":"cut","targets":["Stock"]}),
    );
    let revolve = last(&stock);
    let cut = volume(&stock);
    assert!(cut < before);
    apply(
        &mut stock,
        "update_body_revolve",
        json!({"featureId":revolve,"set":{"angle":"180 deg"}}),
    );
    assert_eq!(last(&stock), revolve);
    assert!(volume(&stock) > cut);
}

#[test]
fn dimension_and_corners_keep_the_extrusion_and_sketch_ids() {
    let mut session = NativeSession::new();
    native(
        &mut session,
        "sketch.create",
        json!({"name":"Profile","plane":"XY"}),
    );
    let profile = last(&session);
    native(
        &mut session,
        "sketch.draw.dimensioned",
        json!({
            "command":"sketch.rectangle.two_point","params":{"p0":[0,0],"p1":[12,8]},
            "dimensions":{"width":"12 mm","height":"8 mm"},"locate":true
        }),
    );
    let inspected = native(&mut session, "sketch.inspect", json!({"sketch":profile}));
    let dimension = inspected["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|constraint| {
            constraint["param"].is_string()
                && constraint["value"]
                    .as_f64()
                    .is_some_and(|value| (value - 12.0).abs() < 1e-6)
        })
        .unwrap_or_else(|| panic!("no 12 mm driving dimension in {inspected}"))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    native(&mut session, "sketch.finish", json!({}));
    native(
        &mut session,
        "solid.extrude",
        json!({"sketch":profile,"distance":4}),
    );
    let extrude = last(&session);
    let before = volume(&session);
    apply(
        &mut session,
        "update_sketch",
        json!({"sketchId":profile,"dimensions":{(dimension):"15 mm"}}),
    );
    assert_eq!(last(&session), extrude);
    assert!((volume(&session) - before - 96.0).abs() < 1e-5);
    let counts = session.history().features.len();
    let inspected = native(&mut session, "sketch.inspect", json!({"sketch":profile}));
    let first = inspected["curves"][0]["id"].as_str().unwrap();
    apply(
        &mut session,
        "treat_sketch_corner",
        json!({"sketchId":profile,"kind":"fillet","corner":{"point":format!("{first}.end"),"radius":1}}),
    );
    assert!(volume(&session) < before + 96.0);
    assert_eq!(last(&session), extrude);
    assert_eq!(session.history().features.len(), counts);
}

#[test]
fn draft_coil_thread_and_referenced_extrude_edits_evaluate() {
    let mut turned = NativeSession::new();
    native(
        &mut turned,
        "solid.cylinder",
        json!({"radius":10,"height":20,"body_name":"Stock"}),
    );
    apply(
        &mut turned,
        "create_face_draft",
        json!({"faces":[[10,0,10]],"angle":"5 deg","neutral":"XY","body":"Stock"}),
    );
    let draft = last(&turned);
    let drafted = volume(&turned);
    apply(
        &mut turned,
        "update_face_draft",
        json!({"featureId":draft,"set":{"angle":"7 deg"}}),
    );
    assert!(volume(&turned) < drafted);
    assert_eq!(last(&turned), draft);

    let mut coil = NativeSession::new();
    apply(
        &mut coil,
        "create_coil",
        json!({"diameter":40,"revolutions":2,"height":16,"section_size":4}),
    );
    let spring = last(&coil);
    let shorter = volume(&coil);
    apply(
        &mut coil,
        "update_coil",
        json!({"featureId":spring,"set":{"turns":3}}),
    );
    assert!(volume(&coil) > shorter);
    assert_eq!(last(&coil), spring);

    let mut screw = NativeSession::new();
    native(
        &mut screw,
        "solid.cylinder",
        json!({"radius":4,"height":20,"body_name":"Shaft"}),
    );
    let shaft = volume(&screw);
    apply(
        &mut screw,
        "create_thread",
        json!({"face":[4,0,10],"designation":"M8","length":10,"from":[4,0,0],"modeled":true}),
    );
    let thread = last(&screw);
    let threaded = volume(&screw);
    assert!(threaded < shaft);
    apply(
        &mut screw,
        "update_thread",
        json!({"featureId":thread,"set":{"length":12}}),
    );
    assert!(volume(&screw) < threaded);
    assert_eq!(last(&screw), thread);

    let mut model = NativeSession::new();
    native(
        &mut model,
        "solid.box",
        json!({"length":40,"width":40,"height":10,"corner":[0,0,30],"body_name":"Roof"}),
    );
    let profile = sketch(
        &mut model,
        "Profile",
        json!("XY"),
        "sketch.rectangle.two_point",
        json!({"p0":[5,5],"p1":[15,15]}),
    );
    apply(
        &mut model,
        "create_face_extent_extrude",
        json!({"sketch":profile,"to":[20,20,30],"body_name":"Post"}),
    );
    let post = last(&model);
    let to_roof = volume(&model);
    apply(
        &mut model,
        "update_face_extent_extrude",
        json!({"featureId":post,"set":{"extent":{"to":null,"distance":25}}}),
    );
    assert!((volume(&model) - to_roof + 500.0).abs() < 1e-6);
    assert_eq!(last(&model), post);
}

#[test]
fn default_dispatch_preserves_source_until_exact_review_approval() {
    use crate::{
        local::{LocalAccess, LocalGrant, LocalOperation, LocalOutcome, LocalSession},
        wire,
    };
    use vibeshape_projects::{LoadedProject, ProjectKind, ProjectSummary};

    let session = box_model();
    let stock = last(&session);
    let summary = ProjectSummary {
        id: 8,
        name: "Modeling fixture".into(),
        kind: ProjectKind::General,
        revision: 1,
        modified_at: Some(1),
    };
    let project = LoadedProject {
        version: summary.version(),
        summary,
        bytes: session.save_archive_bytes().unwrap(),
    };
    let mut local = LocalSession::new(LocalGrant {
        generation: 9,
        project_id: 8,
        kind: ProjectKind::General,
        access: LocalAccess::Edit,
        expires_at_ms: 30_000,
    })
    .unwrap();
    let run = |api: &mut LocalSession, time, tool: &str, input| {
        api.dispatch(
            9,
            time,
            &project,
            LocalOperation {
                tool: tool.into(),
                input,
            },
        )
        .unwrap()
    };
    assert!(local.catalog().iter().any(|tool| tool.name == "update_box"));
    let LocalOutcome::Value(draft) = run(
        &mut local,
        0,
        "create_draft",
        json!({"projectId":8,"baseRevision":1}),
    ) else {
        panic!("expected private draft")
    };
    let LocalOutcome::Value(staged) = run(
        &mut local,
        1,
        "update_box",
        json!({"draftId":draft["draftId"],"draftRevision":draft["draftRevision"],"parameters":{"featureId":stock,"set":{"length":45}}}),
    ) else {
        panic!("expected staged update")
    };
    let reference = json!({"draftId":staged["draftId"],"draftRevision":staged["draftRevision"]});
    let LocalOutcome::Value(preview) = run(&mut local, 2, "preview_draft", reference.clone())
    else {
        panic!("expected candidate preview")
    };
    let LocalOutcome::Review(denied) = run(&mut local, 3, "commit_draft", reference.clone()) else {
        panic!("expected review")
    };
    assert!(
        local
            .resolve_review(9, 4, denied.id, project.version, false)
            .unwrap()
            .is_none()
    );
    let LocalOutcome::Review(approved) = run(&mut local, 5, "commit_draft", reference) else {
        panic!("expected next review")
    };
    let publication = local
        .resolve_review(9, 6, approved.id, project.version, true)
        .unwrap()
        .unwrap();
    assert_eq!(publication.sha256, preview["sha256"]);
    assert_eq!(wire::digest(&publication.data.bytes), publication.sha256);
    let (mut committed, history) =
        NativeSession::from_archive_bytes(&publication.data.bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert_eq!(last(&committed), stock);
    assert_eq!(volume(&committed), 9_000.0);
    assert_eq!(volume(&session), 6_000.0);
    native(&mut committed, "edit.undo", json!({}));
    assert_eq!(volume(&committed), volume(&session));
}
