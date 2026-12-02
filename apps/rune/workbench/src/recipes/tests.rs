use serde_json::json;

use super::*;

fn sphere_recipe(radius: Value, variables: Vec<Value>) -> Recipe {
    let mm = |value| {
        json!({"schemaVersion":0, "dimension":"length", "value":value, "unit":"mm",
        "source":{"value":value, "unit":"mm", "expression":null}})
    };
    Recipe::from_json(
        &serde_json::to_vec(&json!({
            "format":"vibeshape.recipe", "version":1, "name":"Sphere family",
            "displayUnits":{"length":"mm","angle":"deg"}, "variables":variables, "sketches":[],
            "features":[{"schemaVersion":1, "id":"a", "label":"Sphere",
                "type":{"moduleId":LEGACY_PART,"moduleVersion":"0.1.0","schemaVersion":1,
                        "typeId":"org.vibeshape.feature.part-design.sphere"},
                "parameters":{"radius":radius, "origin":{"x":mm(20),"y":mm(0),"z":mm(3)}},
                "dependencies":[], "references":[], "semanticInputs":[], "suppressed":false}],
            "history":[{"kind":"feature","id":"a"}]
        }))
        .unwrap(),
    )
    .unwrap()
}

fn run(session: &mut NativeSession, command: &str, params: Value) -> Value {
    session.apply(command, &params).unwrap()
}

#[test]
fn legacy_preview_renames_variables_and_commits_one_durable_edit() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "parameters.add",
        json!({"name":"radius","expression":"10 mm","unit":"mm"}),
    );
    let recipe = sphere_recipe(
        json!({"schemaVersion":0,"dimension":"length","value":3,"unit":"mm",
            "source":{"value":3,"unit":"mm","expression":"#radius"}}),
        vec![json!({"schemaVersion":0,"id":"var-a","name":"radius","expression":"3 mm"})],
    );
    let preview = session.preview_recipe(&recipe).unwrap();
    assert!(session.visible_meshes().unwrap().is_empty());
    assert_eq!(preview.meshes.len(), 1);
    assert_eq!(
        preview.reply.summary.variable_renames,
        [("radius".into(), "radius_2".into())]
    );
    session.apply_recipe(&preview.reply).unwrap();
    let head = session.content_fingerprint().unwrap();
    let authored = serde_json::to_value(session.engine.design().as_ref()).unwrap();
    assert!(session.apply_recipe(&preview.reply).is_err());
    let bytes = session.save_archive_bytes().unwrap();
    let (mut reopened, history) = NativeSession::from_archive_bytes(&bytes).unwrap();
    assert_eq!(history, crate::ArchiveHistory::Restored);
    assert!(reopened.apply_recipe(&preview.reply).is_err());
    run(&mut reopened, "edit.undo", json!({}));
    assert!(reopened.visible_meshes().unwrap().is_empty());
    run(&mut reopened, "edit.redo", json!({}));
    assert_eq!(
        serde_json::to_value(reopened.engine.design().as_ref()).unwrap(),
        authored
    );
    assert_eq!(reopened.content_fingerprint().unwrap(), head);
}

#[test]
fn identity_recording_closes_sketch_dependency_and_replay_stays_independent() {
    let mut session = NativeSession::new();
    run(
        &mut session,
        "sketch.create",
        json!({"name":"Outline","plane":"XY"}),
    );
    run(
        &mut session,
        "sketch.rectangle.two_point",
        json!({"p0":[0,0],"p1":[5,7]}),
    );
    run(&mut session, "sketch.finish", json!({}));
    let recording = session.start_recipe_recording().unwrap();
    run(
        &mut session,
        "solid.extrude",
        json!({"name":"Slab","sketch":"Outline","distance":3}),
    );
    let recorded = session.stop_recipe_recording(&recording).unwrap();
    assert_eq!(recorded.recorded, 1);
    assert_eq!(recorded.dependencies, 1);
    let source = recorded.recipe.to_typescript().unwrap();
    let recipe = Recipe::from_source_data(&source).unwrap();
    let preview = session.preview_recipe(&recipe).unwrap();
    assert_eq!(preview.meshes.len(), 2);
    session.apply_recipe(&preview.reply).unwrap();
    let history = session.history();
    assert_eq!(
        history
            .features
            .iter()
            .filter(|item| item.kind == "sketch")
            .count(),
        2
    );
    assert_eq!(session.visible_meshes().unwrap().len(), 2);
    let (_, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, crate::ArchiveHistory::Restored);
}

#[test]
fn rejects_stale_draft_and_unsupported_external_model_content() {
    let mut session = NativeSession::new();
    let recipe = sphere_recipe(
        json!({"schemaVersion":0,"dimension":"length","value":3,"unit":"mm",
            "source":{"value":3,"unit":"mm","expression":null}}),
        Vec::new(),
    );
    let draft = session.preview_recipe(&recipe).unwrap().reply;
    run(
        &mut session,
        "solid.box",
        json!({"height":2,"width":2,"length":2,"body_name":"Tagged"}),
    );
    assert!(session.export_recipe().is_err());
    let head = session.content_fingerprint().unwrap();
    assert!(session.apply_recipe(&draft).is_err());
    assert_eq!(session.content_fingerprint().unwrap(), head);
}

fn quantity(value: f64, expression: Option<&str>) -> Value {
    json!({
        "schemaVersion": 0, "dimension": "length", "value": value, "unit": "mm",
        "source": {"value":value, "unit":"mm", "expression":expression}
    })
}

fn legacy_profile_recipe() -> Recipe {
    let entities: Vec<_> = [["p0", "p1"], ["p1", "p2"], ["p2", "p3"], ["p3", "p0"]]
        .into_iter()
        .enumerate()
        .map(|(i, [start, end])| {
            json!({"schemaVersion":0,"type":"line","id":format!("edge{i}"),"construction":false,
                "startPointId":start,"endPointId":end})
        })
        .chain(
            ([
                ["p0", "8", "0"],
                ["p1", "18", "0"],
                ["p2", "18", "5"],
                ["p3", "8", "5"],
            ])
            .into_iter()
            .map(|[id, x, y]| {
                json!({"schemaVersion":0,"id":id,"type":"point",
                "construction":false,"x":x.parse::<f64>().unwrap(),"y":y.parse::<f64>().unwrap()})
            }),
        )
        .collect();
    let mut constraints = vec![
        json!({"schemaVersion":0,"id":"fixed","type":"fixed","pointId":"p0"}),
        json!({"schemaVersion":0,"id":"dim-x","type":"horizontal-distance","firstPointId":"p0","secondPointId":"p1",
            "value":quantity(10.0,Some("#span"))}),
        json!({"schemaVersion":0,"id":"dim-y","type":"vertical-distance","firstPointId":"p1","secondPointId":"p2",
            "value":quantity(5.0,None)}),
    ];
    constraints.extend(["horizontal","vertical","horizontal","vertical"].into_iter().enumerate().map(|(i, kind)| {
        json!({"schemaVersion":0,"id":format!("direction{i}"), "type":kind, "lineId":format!("edge{i}")})
    }));
    let profiles = json!({"schemaVersion":0,"profiles":[{"schemaVersion":0, "sketchId":"profile",
        "outerBoundaryEntityIds":["edge0","edge1","edge2","edge3"], "holeBoundaryEntityIds":[]}]});
    let feature = |id: &str, label: &str, kind: &str, parameters| {
        json!({
            "schemaVersion":1,"id":id,"label":label,"type":{"moduleId":LEGACY_PART,
                "moduleVersion":"0.1.0","typeId":format!("org.vibeshape.feature.part-design.{kind}"),"schemaVersion":8},
            "parameters":parameters,"dependencies":[],"references":[],
            "semanticInputs":[{"kind":"sketch","id":"profile"}],"suppressed":false
        })
    };
    let encoded = json!({
        "format":"vibeshape.recipe","version":1,"name":"Adjustable profile",
        "displayUnits":{"length":"mm","angle":"deg"},
        "variables":[{"schemaVersion":0,"id":"variable","name":"span","expression":"10 mm",
            "customizer":{"dimension":"length","min":8,"max":14,"step":1,
                "group":"Fit","configurations":{"Wide":12}}}],
        "sketches":[{"schemaVersion":0,"id":"profile","label":"Outer rectangle","plane":"xy","entities":entities,
            "constraints":constraints}],
        "features":[feature("plate","Plate","extrusion",json!({
            "profiles":profiles, "distance":quantity(3.0,None), "operation":"new","symmetric":false,
            "reversed":false,"secondDistance":null,"targetBody":null,
            "startOffset":quantity(0.0,None),"draftAngle":{"schemaVersion":0,"dimension":"angle","value":0,
                "unit":"rad","source":{"value":0,"unit":"deg","expression":null}},
            "endCondition":{"kind":"distance"}
        })), feature("ring","Ring","revolve",json!({
            "profiles":profiles,"axis":{"kind":"origin-axis","axis":"y"},"angle":{
                "schemaVersion":0,"dimension":"angle","value":std::f64::consts::TAU,"unit":"rad",
                "source":{"value":360,"unit":"deg","expression":null}},
            "operation":"new","symmetric":false,"reversed":false,"secondAngle":null,"targetBody":null,
            "endCondition":{"kind":"angle"}
        }))],
        "history":[{"kind":"sketch","id":"profile"},{"kind":"feature","id":"plate"},{"kind":"feature","id":"ring"}]
    }).to_string();
    Recipe::from_json(encoded.as_bytes()).unwrap()
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap_or_default()
}

#[test]
fn legacy_constrained_profile_extrudes_and_revolves_with_editable_customizer() {
    let recipe = legacy_profile_recipe();
    let mut session = NativeSession::new();
    run(
        &mut session,
        "parameters.add",
        json!({"name":"span","unit":"mm","expression":"2 mm"}),
    );
    let preview = session.preview_recipe(&recipe).unwrap();
    assert_eq!(preview.meshes.len(), 2);
    assert_eq!(
        preview.reply.summary.variable_renames,
        [("span".into(), "span_2".into())]
    );
    assert!(session.visible_meshes().unwrap().is_empty());
    session.apply_recipe(&preview.reply).unwrap();
    let expected = 150.0 + 1_300.0 * std::f64::consts::PI;
    assert!(
        (volume(&session) - expected).abs() < 0.02,
        "actual {}",
        volume(&session)
    );
    let sliders = customizer::read(&session.engine.doc).unwrap();
    assert_eq!(sliders["span_2"].group, "Fit");
    assert_eq!(sliders["span_2"].configurations["Wide"], 12.0);
    run(
        &mut session,
        "parameters.change",
        json!({"name":"span_2","expression":"12 mm"}),
    );
    let wider = 180.0 + 1_680.0 * std::f64::consts::PI;
    assert!(
        (volume(&session) - wider).abs() < 0.02,
        "actual {}",
        volume(&session)
    );
    let captured = session.export_recipe().unwrap();
    let mut destination = NativeSession::new();
    let preview = destination.preview_recipe(&captured).unwrap();
    destination.apply_recipe(&preview.reply).unwrap();
    assert!((volume(&destination) - wider).abs() < 0.02);
    assert_eq!(customizer::read(&destination.engine.doc).unwrap(), sliders);

    let archive = session.save_archive_bytes().unwrap();
    let (mut reopened, history) = NativeSession::from_archive_bytes(&archive).unwrap();
    assert_eq!(history, crate::ArchiveHistory::Restored);
    run(&mut reopened, "edit.undo", json!({}));
    run(&mut reopened, "edit.undo", json!({}));
    assert!(reopened.visible_meshes().unwrap().is_empty());
    assert!(customizer::read(&reopened.engine.doc).unwrap().is_empty());
    run(&mut reopened, "edit.redo", json!({}));
    assert_eq!(customizer::read(&reopened.engine.doc).unwrap(), sliders);
}

#[test]
fn legacy_recipe_rejects_foreign_boundary_and_wrong_slider_dimension() {
    let mut recipe = legacy_profile_recipe();
    let session = NativeSession::new();
    let prior = session.content_fingerprint().unwrap();
    recipe.features[0].parameters["profiles"]["profiles"][0]["outerBoundaryEntityIds"][0] =
        json!("foreign");
    assert!(session.preview_recipe(&recipe).is_err());
    recipe = legacy_profile_recipe();
    recipe.variables[0]["customizer"]["dimension"] = json!("angle");
    assert!(session.preview_recipe(&recipe).is_err());
    assert_eq!(session.content_fingerprint().unwrap(), prior);
}

#[test]
fn legacy_body_roles_chain_subtract_union_scale_and_placement() {
    let point = |x, y, z| json!({"x":quantity(x,None),"y":quantity(y,None),"z":quantity(z,None)});
    let box_at = |x, y, z, size| {
        json!({"width":quantity(size,None),"depth":quantity(size,None),
        "height":quantity(size,None),"centered":false,"origin":point(x,y,z)})
    };
    let body = |id| json!({"schemaVersion":0,"featureId":id,"outputRole":"result"});
    let angle = |degrees: f64| {
        json!({"schemaVersion":0,"dimension":"angle","value":degrees.to_radians(),
        "unit":"rad","source":{"value":degrees,"unit":"deg","expression":null}})
    };
    let feature = |id: &str, ty, version, dependencies, parameters| {
        json!({
            "schemaVersion":1,"id":id,"label":id,"type":{"moduleId":LEGACY_PART,"moduleVersion":"0.1.0",
                "typeId":format!("org.vibeshape.feature.part-design.{ty}"),"schemaVersion":version},
            "dependencies":dependencies,"references":[],"semanticInputs":[],"suppressed":false,"parameters":parameters
        })
    };
    let features = vec![
        feature("Stock", "box", 1, vec![], box_at(0.0, 0.0, 0.0, 10.0)),
        feature("Bore", "box", 1, vec![], box_at(1.0, 1.0, 1.0, 2.0)),
        feature(
            "Subtract",
            "boolean",
            2,
            vec!["Stock", "Bore"],
            json!({
                "operation":"subtract","targetBody":body("Stock"),"toolBody":body("Bore"),"keepTools":false
            }),
        ),
        feature("Flange", "box", 1, vec![], box_at(5.0, 0.0, 0.0, 10.0)),
        feature(
            "Union",
            "union",
            2,
            vec!["Subtract", "Flange"],
            json!({"bodies":[body("Subtract"),body("Flange")]}),
        ),
        feature(
            "Scale",
            "scale",
            1,
            vec!["Union"],
            json!({"targetBody":body("Union"),
            "factor":{"schemaVersion":0,"dimension":"scalar","value":2.0,"unit":"1",
                "source":{"value":2.0,"unit":"1","expression":null}},"center":{"kind":"bounding-box-center"}}),
        ),
        feature(
            "Place",
            "placement",
            1,
            vec!["Scale"],
            json!({
                "targetBody":body("Scale"),"translation":point(10.0,20.0,30.0),
                "rotation":{"x":angle(0.0),"y":angle(0.0),"z":angle(90.0)}
            }),
        ),
    ];
    let history: Vec<_> = features
        .iter()
        .map(|feature| json!({"kind":"feature","id":feature["id"]}))
        .collect();
    let recipe = Recipe::from_json(json!({
        "format":"vibeshape.recipe","version":1,"name":"Body roles",
        "displayUnits":{"length":"mm","angle":"deg"},"variables":[],"sketches":[],"features":features,"history":history
    }).to_string().as_bytes()).unwrap();
    let mut session = NativeSession::new();
    let preview = session.preview_recipe(&recipe).unwrap();
    assert_eq!(preview.meshes.len(), 1);
    let bounds = preview.meshes[0].positions.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(lo, hi), p| {
            (
                std::array::from_fn(|i| lo[i].min(p[i])),
                std::array::from_fn(|i| hi[i].max(p[i])),
            )
        },
    );
    let span: [f64; 3] = std::array::from_fn(|i| bounds.1[i] - bounds.0[i]);
    assert!(
        span.iter()
            .zip([20.0, 30.0, 20.0])
            .all(|(a, b)| (a - b).abs() < 1e-6)
    );
    session.apply_recipe(&preview.reply).unwrap();
    assert!((volume(&session) - 11_936.0).abs() < 0.02);
    let saved = session.export_recipe().unwrap();
    let mut source = NativeSession::new();
    let copy = source.preview_recipe(&saved).unwrap();
    source.apply_recipe(&copy.reply).unwrap();
    assert!((volume(&source) - 11_936.0).abs() < 0.02);
}
