use std::f64::consts::PI;

use serde_json::{Value, json};

use crate::{Error, NativeSession};

fn run(session: &mut NativeSession, command: &str, params: Value) -> Value {
    session
        .apply(command, &params)
        .unwrap_or_else(|error| panic!("{command} {params}: {error}"))
}

fn close_to(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.02, "{actual} != {expected}");
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap_or(0.0)
}

fn plate(session: &mut NativeSession) {
    run(
        session,
        "sketch.create",
        json!({"plane":"XY","name":"Outline"}),
    );
    assert!(session.active_sketch().is_some());
    let rectangle = run(
        session,
        "sketch.rectangle.two_point",
        json!({"p0":[1,1],"p1":[39,28]}),
    );
    let curves = rectangle["curves"].as_array().unwrap();
    run(
        session,
        "sketch.constraint.coincident",
        json!({"a":format!("{}.start", curves[0].as_str().unwrap()), "b":"origin"}),
    );
    for (edge, value) in curves.iter().zip([40, 30]) {
        run(
            session,
            "sketch.dimension",
            json!({"entities":[edge],"value":value}),
        );
    }
    assert_eq!(run(session, "sketch.solve", json!({}))["dof"], 0);
    run(session, "sketch.finish", json!({}));
    assert!(session.active_sketch().is_none());
    run(
        session,
        "solid.extrude",
        json!({"distance":10,"sketch":"Outline","name":"Slab","body_name":"Plate"}),
    );
}

fn fillet(session: &mut NativeSession) {
    run(
        session,
        "solid.fillet",
        json!({"body":"Plate","edges":[[20,0,10]],"radius":2,"name":"Round"}),
    );
}

#[test]
fn editable_sketch_extrusion_fillet_cut_and_step_round_trip() {
    let mut session = NativeSession::new();
    assert!(session.visible_meshes().unwrap().is_empty());
    plate(&mut session);
    close_to(volume(&session), 12_000.0);
    fillet(&mut session);
    let loss = 40.0 * (4.0 - PI);
    close_to(volume(&session), 12_000.0 - loss);
    run(
        &mut session,
        "timeline.edit",
        json!({"feature":"Slab","set":{"extent":{"distance":"12"}}}),
    );
    let rounded = 14_400.0 - loss;
    close_to(volume(&session), rounded);

    run(
        &mut session,
        "solid.cylinder",
        json!({"radius":3,"height":20,"base":[20,15,-3],"body_name":"Tool","operation":"new"}),
    );
    run(
        &mut session,
        "solid.combine",
        json!({"operation":"cut","target":"Plate","tools":["Tool"]}),
    );
    let expected = rounded - PI * 9.0 * 12.0;
    close_to(volume(&session), expected);

    let meshes = session.visible_meshes().unwrap();
    assert_eq!(meshes.len(), 1);
    let mesh = &meshes[0];
    assert_eq!(mesh.name, "Plate");
    assert!(!mesh.edges.is_empty() && !mesh.triangles.is_empty());
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    assert_eq!(mesh.triangles.len(), mesh.triangle_faces.len());
    assert!(
        mesh.triangles
            .iter()
            .flatten()
            .all(|index| (*index as usize) < mesh.positions.len())
    );

    let step = session.export_step_bytes().unwrap();
    let step = std::str::from_utf8(&step).unwrap();
    assert!(step.starts_with("ISO-10303-21;"));
    let imported = solidcraft_engine::kernel::step_import(step).unwrap();
    assert_eq!(imported.bodies.len(), 1);
    assert!(imported.bodies[0].closed);
    close_to(
        solidcraft_engine::kernel::measure(&imported.bodies[0].body)
            .unwrap()
            .volume,
        expected,
    );

    let bytes = session.save_bytes().unwrap();
    let mut reopened = NativeSession::default();
    reopened.load_bytes(&bytes).unwrap();
    close_to(volume(&reopened), expected);
    run(
        &mut reopened,
        "timeline.edit",
        json!({"feature":"Slab","set":{"extent.distance":"13"}}),
    );
    close_to(volume(&reopened), 15_600.0 - loss - PI * 9.0 * 13.0);
}

#[test]
fn batch_sketch_through_extrusion_is_one_undo_redo_step() {
    let mut session = NativeSession::new();
    let steps = [
        (
            "sketch.create",
            json!({"plane":"XY","name":"Batch outline"}),
        ),
        (
            "sketch.rectangle.two_point",
            json!({"p0":[0,0],"p1":[20,15]}),
        ),
        ("sketch.finish", json!({})),
        (
            "solid.extrude",
            json!({"distance":4,"name":"Batch extrude","body_name":"Batch"}),
        ),
    ];

    let replies = session.apply_batch(&steps).unwrap();
    assert_eq!(replies.len(), steps.len());
    close_to(volume(&session), 1_200.0);

    run(&mut session, "edit.undo", json!({}));
    assert!(session.visible_meshes().unwrap().is_empty());
    assert!(session.active_sketch().is_none());
    assert!(session.apply("edit.undo", &json!({})).is_err());

    let failing = [
        (
            "solid.box",
            json!({"length":2,"width":3,"height":4,"body_name":"Temporary"}),
        ),
        (
            "solid.fillet",
            json!({"body":"Missing","edges":[[1,0,4]],"radius":1}),
        ),
    ];
    assert!(session.apply_batch(&failing).is_err());
    assert!(session.visible_meshes().unwrap().is_empty());
    run(&mut session, "edit.redo", json!({}));
    close_to(volume(&session), 1_200.0);
}

#[test]
fn failing_rebuild_and_reopen_leave_bodies_and_history_intact() {
    let mut session = NativeSession::new();
    plate(&mut session);
    fillet(&mut session);
    run(
        &mut session,
        "body.rename",
        json!({"body":"Plate","name":"Renamed"}),
    );
    run(&mut session, "edit.undo", json!({}));
    let bytes = session.save_bytes().unwrap();

    let error = session
        .apply(
            "timeline.suppress",
            &json!({"feature":"Outline","suppressed":true}),
        )
        .unwrap_err();
    assert!(matches!(error, Error::Model { .. }), "{error}");
    assert!(session.load_bytes(b"corrupt").is_err());
    assert_eq!(session.save_bytes().unwrap(), bytes);

    run(&mut session, "edit.redo", json!({}));
    assert_eq!(session.visible_meshes().unwrap()[0].name, "Renamed");
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    close_to(volume(&session), 12_000.0);
}

#[test]
fn works_with_palette_primitive_payloads_and_authored_visibility() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":40,"width":30,"height":10,"corner":[0,0,0],"body_name":"Plate","operation":"new"}),
    );
    fillet(&mut session);
    run(
        &mut session,
        "solid.cylinder",
        json!({"radius":4,"height":12,"base":[50,0,0],"body_name":"Pin","operation":"new"}),
    );
    run(
        &mut session,
        "solid.sphere",
        json!({"radius":5,"center":[65,0,8],"body_name":"Ball","operation":"new"}),
    );
    close_to(
        volume(&session),
        12_000.0 - 40.0 * (4.0 - PI) + PI * 16.0 * 12.0 + 500.0 * PI / 3.0,
    );

    run(
        &mut session,
        "appearance.assign",
        json!({"bodies":["Plate"],"color":"#b83d2d"}),
    );
    assert!(
        session
            .visible_meshes()
            .unwrap()
            .iter()
            .find(|m| m.name == "Plate")
            .unwrap()
            .color
            .is_some()
    );
    run(
        &mut session,
        "browser.visibility",
        json!({"visible":false,"items":["Ball"]}),
    );
    assert_eq!(session.visible_meshes().unwrap().len(), 2);

    let reopened = NativeSession::from_bytes(&session.save_bytes().unwrap()).unwrap();
    assert_eq!(reopened.visible_meshes().unwrap().len(), 2);
    let entries = reopened.body_entries().unwrap();
    assert_eq!(entries.len(), 3);
    assert!(!entries.iter().find(|e| e.name == "Ball").unwrap().visible);
    close_to(volume(&reopened), volume(&session));
}

#[test]
fn assembly_and_drawing_use_only_the_local_design() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":10,"width":8,"height":6,"body_name":"Part"}),
    );
    run(
        &mut session,
        "component.from_bodies",
        json!({"bodies":["Part"]}),
    );
    assert_eq!(session.visible_meshes().unwrap().len(), 1);
    let step = session.export_step_bytes().unwrap();
    assert!(step.starts_with(b"ISO-10303-21;"));

    run(
        &mut session,
        "drawing.create",
        json!({"name":"Part drawing","template":"iso-a3-assembly","standard_views":true}),
    );
    let mut reopened = NativeSession::from_bytes(&session.save_bytes().unwrap()).unwrap();
    let drawings = run(&mut reopened, "drawing.list", json!({}));
    assert_eq!(drawings["drawings"][0]["name"], "Part drawing");
}

#[test]
fn file_network_and_nested_action_inputs_are_refused() {
    let mut session = NativeSession::new();
    let bytes = session.save_bytes().unwrap();
    for command in [
        "doc.open",
        "file.export",
        "plugin.run",
        "script.run",
        "component.insert_design",
        "sketch.insert_svg",
        "timeline.replace",
        "DRAWING.CREATE",
    ] {
        assert!(matches!(
            session.apply(command, &json!({"path":"host/private.sc"})),
            Err(Error::CommandNotAllowed(_))
        ));
    }
    for (command, params) in [
        (
            "drawing.create",
            json!({"source":"https://example.invalid/private.sc"}),
        ),
        ("drawing.create", json!({"template":"host/private.scdwg"})),
        (
            "timeline.edit",
            json!({"feature":1,"set":{"type":"import","path":"host/private.step"}}),
        ),
    ] {
        assert!(matches!(
            session.apply(command, &params),
            Err(Error::InvalidParams(_))
        ));
    }
    assert_eq!(session.save_bytes().unwrap(), bytes);
}

#[test]
fn selection_survives_queries_and_rejected_commands() {
    let mut session = NativeSession::new();
    for (name, x) in [("First", 0), ("Second", 10)] {
        run(
            &mut session,
            "solid.box",
            json!({"length":4,"width":4,"height":4,"corner":[x,0,0],"body_name":name}),
        );
    }
    let first = run(
        &mut session,
        "select.set",
        json!({"items":[{"type":"body","name":"First"}]}),
    );
    assert_eq!(first["selected"], 1);
    assert!(
        session
            .apply("solid.fillet", &json!({"radius":-1}))
            .is_err()
    );
    run(&mut session, "document.inspect", json!({}));
    let second = run(
        &mut session,
        "select.set",
        json!({"add":true,"items":[{"type":"body","name":"Second"}]}),
    );
    assert_eq!(second["selected"], 2);
}

#[test]
fn external_drawing_source_is_rejected_when_opening_bytes() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":4,"width":4,"height":4}),
    );
    run(
        &mut session,
        "drawing.create",
        json!({"name":"Local drawing"}),
    );
    let bytes = session.save_bytes().unwrap();
    let mut linked = solidcraft_engine::io::read_design(&bytes).unwrap();
    let drawing = std::sync::Arc::make_mut(&mut linked.drawings[0]);
    drawing.sources[0].path = Some("https://example.invalid/private.sc".into());
    let linked = solidcraft_engine::io::write_design_container(&linked).unwrap();
    assert!(matches!(session.load_bytes(&linked), Err(Error::Design(_))));
    assert_eq!(session.save_bytes().unwrap(), bytes);
}

#[test]
fn captured_revision_includes_visibility_and_fingerprint_tracks_saved_content() {
    let mut session = NativeSession::new();
    let created = session
        .apply_with_capture(
            "solid.box",
            &json!({"length":4,"width":4,"height":4,"body_name":"Body"}),
        )
        .unwrap();
    assert_eq!(created.source_revision, 1);
    assert_eq!(created.meshes.len(), 1);
    assert_eq!(created.measurements["bodies"][0]["name"], "Body");
    let saved = session.content_fingerprint().unwrap();

    run(&mut session, "document.inspect", json!({}));
    run(
        &mut session,
        "select.set",
        json!({"items":[{"type":"body","name":"Body"}]}),
    );
    assert_eq!(session.source_revision(), 1);
    assert_eq!(session.content_fingerprint().unwrap(), saved);

    let hidden = session
        .apply_with_capture(
            "browser.visibility",
            &json!({"items":["Body"],"visible":false}),
        )
        .unwrap();
    assert_eq!(hidden.source_revision, 2);
    assert!(hidden.meshes.is_empty());
    assert_ne!(session.content_fingerprint().unwrap(), saved);
    let restored = session.apply_with_capture("edit.undo", &json!({})).unwrap();
    assert_eq!(restored.source_revision, 3);
    assert_eq!(restored.meshes.len(), 1);
    assert_eq!(session.content_fingerprint().unwrap(), saved);
}

#[test]
fn net_noop_batch_keeps_redo_and_does_not_dirty_the_source() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":4,"width":4,"height":4,"body_name":"Body"}),
    );
    run(
        &mut session,
        "browser.visibility",
        json!({"items":["Body"],"visible":false}),
    );
    run(&mut session, "edit.undo", json!({}));
    let before = session.source_revision();
    let fingerprint = session.content_fingerprint().unwrap();

    session
        .apply_batch_with_capture(&[
            (
                "browser.visibility",
                json!({"items":["Body"],"visible":false}),
            ),
            (
                "browser.visibility",
                json!({"items":["Body"],"visible":true}),
            ),
        ])
        .unwrap();
    assert_eq!(session.source_revision(), before);
    assert_eq!(session.content_fingerprint().unwrap(), fingerprint);
    run(&mut session, "edit.redo", json!({}));
    assert!(session.visible_meshes().unwrap().is_empty());
}

#[test]
fn capture_failure_discards_the_candidate_and_preserves_history() {
    let mut session = NativeSession::new();
    let params = json!({"length":4,"width":4,"height":4});
    run(&mut session, "solid.box", params.clone());
    run(&mut session, "edit.undo", json!({}));
    let revision = session.source_revision();
    let error = session.apply_one("solid.box", &params, |_, _, _| {
        Err::<(), _>(Error::Engine("simulated capture failure".into()))
    });
    assert!(error.is_err());
    assert_eq!(session.source_revision(), revision);
    assert!(session.visible_meshes().unwrap().is_empty());
    run(&mut session, "edit.redo", json!({}));

    let revision = session.source_revision();
    let error = session.apply_one("edit.undo", &json!({}), |_, _, _| {
        Err::<(), _>(Error::Engine("simulated capture failure".into()))
    });
    assert!(error.is_err());
    assert_eq!(session.source_revision(), revision);
    close_to(volume(&session), 64.0);
    run(&mut session, "edit.undo", json!({}));
    assert!(session.visible_meshes().unwrap().is_empty());
}

#[test]
fn active_sketch_capture_contains_solved_curve_samples() {
    let mut session = NativeSession::new();
    assert!(session.inspect_active_sketch().unwrap().is_none());
    session
        .apply_with_capture("sketch.create", &json!({"plane":"XY","name":"Draft"}))
        .unwrap();
    let captured = session
        .apply_with_capture("sketch.circle.center", &json!({"center":[2,1],"radius":3}))
        .unwrap();
    let sketch = captured.active_sketch.unwrap();
    assert!(sketch["dof"].is_u64());
    assert_eq!(sketch["curves"][0]["type"], "circle");
    let points = sketch["curves"][0]["polyline"].as_array().unwrap();
    assert!(points.len() > 8);
    for point in points {
        let x = point[0].as_f64().unwrap() - 2.0;
        let y = point[1].as_f64().unwrap() - 1.0;
        assert!((x.hypot(y) - 3.0).abs() < 1e-8);
    }
    assert_eq!(session.inspect_active_sketch().unwrap().unwrap(), sketch);
    assert!(
        session
            .apply_with_capture("sketch.finish", &json!({}))
            .unwrap()
            .active_sketch
            .is_none()
    );
}

#[test]
fn view_pick_returns_the_nearest_surface_for_one_ray_without_changing_history() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":10,"width":8,"height":6,"body_name":"Target"}),
    );
    let revision = session.source_revision();
    let pick = run(
        &mut session,
        "view.pick",
        json!({"rays":[{"origin":[5,4,50],"dir":[0,0,-1]}]}),
    );
    let hit = &pick["hits"][0];
    assert_eq!(hit["body"], "Target");
    assert!(hit["face"].is_u64());
    assert_eq!(hit["point"], json!([5.0, 4.0, 6.0]));
    assert_eq!(session.source_revision(), revision);
    assert!(session.apply("view.pick", &json!({"rays":[]})).is_err());

    run(&mut session, "edit.undo", json!({}));
    assert!(session.visible_meshes().unwrap().is_empty());
}

#[test]
fn preview_selected_face_thickness_preserves_the_committed_head_and_redo() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "solid.box",
        json!({"length":10,"width":8,"height":3,"body_name":"Plate","operation":"new"}),
    );
    run(
        &mut session,
        "solid.sphere",
        json!({"radius":2,"operation":"new"}),
    );
    run(&mut session, "edit.undo", json!({}));
    let archive = session.save_archive_bytes().unwrap();
    let commands = [
        (
            "surface.offset",
            json!({"faces":[[5,4,3]],"body":"Plate","distance":0,"body_name":"Patch"}),
        ),
        (
            "surface.thicken",
            json!({"bodies":["Patch"],"thickness":"2 mm","operation":"new","body_name":"Wall"}),
        ),
    ];
    let candidate = session.preview_batch(&commands).unwrap();
    assert!(candidate.iter().any(|b| b.name == "Wall"));
    assert_eq!(session.save_archive_bytes().unwrap(), archive);
    assert!(session.history().can_redo);
    session.apply_batch(&commands).unwrap();
    close_to(volume(&session), 400.);
    let (reopened, _) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    close_to(volume(&reopened), 400.);
    run(&mut session, "edit.undo", json!({}));
    close_to(volume(&session), 240.);
}

#[test]
fn the_viewport_face_stack_reaches_the_back_face_and_preserves_history() {
    let mut model = NativeSession::new();
    model.apply("solid.box", &json!({"length":10,"width":10,"height":10})).unwrap();
    let revision = model.source_revision();
    let rows = model.pick_face_stack([5.0,5.0,20.0], [0.0,0.0,-1.0]).unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_ne!(rows[0].face, rows[1].face);
    assert_eq!(rows[0].point[2], 10.0);
    assert_eq!(rows[1].point[2], 0.0);
    assert_eq!(model.source_revision(),revision);
}
