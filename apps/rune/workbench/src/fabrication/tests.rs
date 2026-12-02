use serde_json::json;

use super::*;
use crate::ArchiveHistory;

fn proposal(session: &NativeSession, name: &str, spec: FabricationSpec) -> FabricationRequest {
    FabricationRequest {
        source_revision: session.source_revision(),
        feature: None,
        name: name.into(),
        spec,
        suppressed: None,
    }
}

fn total(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap()
}

#[test]
fn mount_tree_creates_an_exact_edited_solid_and_replays() {
    let mut session = NativeSession::new();
    let mut request = proposal(
        &session,
        "Mount connector",
        FabricationSpec::ConnectMounts(ConnectMounts {
            points: vec![[0.0, 0.0, 0.0], [40.0, 0.0, 0.0], [20.0, 30.0, 10.0]],
            node_radius: 5.0,
            strut_radius: 2.0,
            mode: ConnectionMode::Tree,
        }),
    );
    let preview = session.preview_fabrication(&request).unwrap();
    assert_eq!(preview.meshes.len(), 1);
    assert!(session.visible_meshes().unwrap().is_empty());
    let capture = session.apply_fabrication(&request).unwrap();
    let id = capture.reply.features[0].id;
    let tree = total(&session);
    request.feature = Some(id);
    request.source_revision = session.source_revision();
    let FabricationSpec::ConnectMounts(ref mut mounts) = request.spec else {
        unreachable!()
    };
    mounts.mode = ConnectionMode::Complete;
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.reply.features[0].id, id);
    assert_eq!(capture.meshes.len(), 1);
    assert!(total(&session) > tree);
    assert!(
        session
            .export_step_bytes()
            .unwrap()
            .starts_with(b"ISO-10303-21;")
    );
    let bytes = session.save_archive_bytes().unwrap();
    let (mut reopened, history) = NativeSession::from_archive_bytes(&bytes).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert!((total(&reopened) - tree).abs() < 1e-6);
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(
        reopened.fabrication_snapshot().unwrap().features[0].spec,
        request.spec
    );
}

#[test]
fn compound_retains_distinct_overlapping_bodies_and_ordered_editable_slots() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":4,"width":3,"height":2,"body_name":"Base"}),
        )
        .unwrap();
    session
        .apply(
            "solid.box",
            &json!({"length":4,"width":3,"height":2,"corner":[2,0,0],"body_name":"Panel"}),
        )
        .unwrap();
    let before = total(&session);
    let mut request = proposal(
        &session,
        "Compound",
        FabricationSpec::Compound(Compound {
            bodies: vec!["Base".into(), "Panel".into()],
        }),
    );
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.meshes.len(), 2);
    assert_eq!(total(&session), before);
    let b_rep = session
        .compound_geometry(capture.reply.features[0].id)
        .unwrap();
    assert_eq!(b_rep.material_regions().len(), 2);
    request.feature = Some(capture.reply.features[0].id);
    request.source_revision = session.source_revision();
    request.spec = FabricationSpec::Compound(Compound {
        bodies: vec!["Panel".into(), "Base".into()],
    });
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.reply.features[0].spec, request.spec);
    assert_eq!(
        capture
            .meshes
            .iter()
            .map(|mesh| mesh.name.as_str())
            .collect::<Vec<_>>(),
        ["Base", "Panel"]
    );
    let (_, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
}

#[test]
fn fdm_teardrop_cuts_exact_stock_rejects_misses_and_retains_edit_id() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":30,"width":20,"height":5,"body_name":"Stock"}),
        )
        .unwrap();
    let stock = total(&session);
    let mut request = proposal(
        &session,
        "Print bore",
        FabricationSpec::Fdm(Fdm {
            target: Some("Stock".into()),
            origin: [15.0, 10.0, -0.01],
            axis: Axis::Z,
            variant: FdmVariant::TeardropHole {
                diameter: 6.0,
                depth: 5.02,
                roof_angle_deg: 45.0,
                flat_top: false,
            },
        }),
    );
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.meshes.len(), 1);
    assert_eq!(capture.meshes[0].name, "Stock");
    let sharp = total(&session);
    assert!(sharp < stock - 140.0 && sharp > stock - 220.0);
    request.feature = Some(capture.reply.features[0].id);
    request.source_revision = session.source_revision();
    let FabricationSpec::Fdm(ref mut spec) = request.spec else {
        unreachable!()
    };
    spec.origin[0] = 100.0;
    assert!(session.apply_fabrication(&request).is_err());
    assert_eq!(session.source_revision(), request.source_revision);
    assert_eq!(total(&session), sharp);
    let FabricationSpec::Fdm(ref mut spec) = request.spec else {
        unreachable!()
    };
    spec.origin[0] = 15.0;
    let FdmVariant::TeardropHole { flat_top, .. } = &mut spec.variant else {
        unreachable!()
    };
    *flat_top = true;
    let edited = session.apply_fabrication(&request).unwrap();
    assert_eq!(Some(edited.reply.features[0].id), request.feature);
    assert!(total(&session) > sharp);
    session.apply("edit.undo", &json!({})).unwrap();
    assert!((total(&session) - sharp).abs() < 1e-6);
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    reopened.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(reopened.visible_meshes().unwrap().len(), 1);
}

#[test]
fn calibration_coupon_holes_remove_the_analytic_cylinder_volumes() {
    let mut session = NativeSession::new();
    let request = proposal(
        &session,
        "Fit coupon",
        FabricationSpec::Fdm(Fdm {
            target: None,
            origin: [5.0, -4.0, 2.0],
            axis: Axis::Y,
            variant: FdmVariant::CalibrationCoupon {
                diameter_start: 3.0,
                diameter_step: 0.5,
                hole_count: 3,
                spacing: 10.0,
                margin: 4.0,
                thickness: 2.0,
            },
        }),
    );
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.meshes.len(), 1);
    let hole_area = [1.5_f64, 1.75, 2.0]
        .iter()
        .map(|r| r * r * std::f64::consts::PI)
        .sum::<f64>();
    assert!((total(&session) - (32.0 * 12.0 - hole_area) * 2.0).abs() < 1e-4);
}

#[test]
fn legacy_spatial_fdm_variants_produce_exact_changed_solids() {
    let cases = [
        (
            "corner",
            FdmVariant::CornerRelief {
                radius: 2.0,
                depth: 3.0,
            },
            false,
        ),
        (
            "seam",
            FdmVariant::SeamGroove {
                length: 10.0,
                width: 4.0,
                depth: 3.0,
            },
            false,
        ),
        (
            "hex",
            FdmVariant::HexSeat {
                across_flats: 6.0,
                depth: 3.0,
                compliance: 1.0,
                slot_width: 0.6,
            },
            false,
        ),
        (
            "nut",
            FdmVariant::NutPocket {
                across_flats: 6.0,
                depth: 3.0,
                clearance: 0.2,
            },
            false,
        ),
        (
            "insert",
            FdmVariant::InsertPocket {
                diameter: 5.0,
                depth: 2.0,
                clearance: 0.2,
                boss: Some([10.0, 3.0]),
            },
            true,
        ),
        (
            "lip",
            FdmVariant::EnclosureJoint {
                width: 20.0,
                length: 20.0,
                height: 3.0,
                wall: 2.0,
                clearance: 0.2,
                groove: false,
            },
            true,
        ),
        (
            "groove",
            FdmVariant::EnclosureJoint {
                width: 20.0,
                length: 20.0,
                height: 3.0,
                wall: 2.0,
                clearance: 0.2,
                groove: true,
            },
            false,
        ),
        (
            "membrane",
            FdmVariant::Membrane {
                width: 12.0,
                length: 10.0,
                thickness: 2.0,
                bridges: None,
            },
            true,
        ),
        (
            "bridges",
            FdmVariant::Membrane {
                width: 12.0,
                length: 10.0,
                thickness: 2.0,
                bridges: Some(Bridges {
                    count: 3,
                    width: 1.0,
                }),
            },
            true,
        ),
    ];
    for (name, variant, positive) in cases {
        let mut session = NativeSession::new();
        session
            .apply(
                "solid.box",
                &json!({"length":24,"width":24,"height":10,"body_name":"Stock"}),
            )
            .unwrap();
        let before = total(&session);
        let capture = session
            .apply_fabrication(&proposal(
                &session,
                name,
                FabricationSpec::Fdm(Fdm {
                    target: Some("Stock".into()),
                    origin: [12.0, 12.0, 9.0],
                    axis: Axis::Z,
                    variant,
                }),
            ))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(capture.meshes.len(), 1, "{name}");
        let delta = total(&session) - before;
        assert!(
            delta.abs() > 1e-4 && (delta > 0.0) == positive,
            "{name} volume delta {delta}"
        );
    }
}

#[test]
fn independent_sleeve_and_bore_ribs_keep_one_exact_solid() {
    let mut placed = NativeSession::new();
    let sleeve = proposal(
        &placed,
        "Sleeve",
        FabricationSpec::Fdm(Fdm {
            target: None,
            origin: [0.0; 3],
            axis: Axis::Z,
            variant: FdmVariant::FlexibleSleeve {
                inner_diameter: 10.0,
                outer_diameter: 14.0,
                length: 20.0,
                slot_width: 1.0,
                slot_length: 15.0,
                count: 6,
            },
        }),
    );
    assert_eq!(placed.apply_fabrication(&sleeve).unwrap().meshes.len(), 1);
    let unslotted = std::f64::consts::PI * (49.0 - 25.0) * 20.0;
    assert!((0.8 * unslotted..unslotted).contains(&total(&placed)));

    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":24,"width":24,"height":10,"body_name":"Stock"}),
        )
        .unwrap();
    let pocket = proposal(
        &session,
        "Through bore",
        FabricationSpec::Fdm(Fdm {
            target: Some("Stock".into()),
            origin: [12.0, 12.0, -0.01],
            axis: Axis::Z,
            variant: FdmVariant::CornerRelief {
                radius: 5.0,
                depth: 10.02,
            },
        }),
    );
    session.apply_fabrication(&pocket).unwrap();
    let before = total(&session);
    let rib = proposal(
        &session,
        "Ribs",
        FabricationSpec::Fdm(Fdm {
            target: Some("Stock".into()),
            origin: [12.0, 12.0, 1.0],
            axis: Axis::Z,
            variant: FdmVariant::CrushRibs {
                hole_diameter: 10.0,
                rib_height: 0.4,
                rib_width: 0.8,
                depth: 3.0,
                count: 6,
            },
        }),
    );
    assert_eq!(session.apply_fabrication(&rib).unwrap().meshes.len(), 1);
    assert!(total(&session) > before + 5.0);
}

#[test]
fn web_and_rib_use_saved_nonconstruction_lines() {
    for rib in [false, true] {
        let mut session = NativeSession::new();
        session
            .apply(
                "solid.box",
                &json!({"length":24,"width":24,"height":4,"corner":[0,0,-3.5],"body_name":"Stock"}),
            )
            .unwrap();
        let id = session
            .apply(
                "sketch.create",
                &json!({"plane":"XY","name":"Reinforcement"}),
            )
            .unwrap()["sketch"]
            .as_u64()
            .unwrap();
        session
            .apply(
                "sketch.line",
                &json!({"points":[[5,5],[15,5]],"ids":["rail"]}),
            )
            .unwrap();
        session.apply("sketch.finish", &json!({})).unwrap();
        let before = total(&session);
        let request = proposal(
            &session,
            if rib { "Rib" } else { "Web" },
            FabricationSpec::Fdm(Fdm {
                target: Some("Stock".into()),
                origin: [0.0; 3],
                axis: Axis::Z,
                variant: FdmVariant::Web {
                    sketch: id,
                    lines: vec!["rail".into()],
                    thickness: 2.0,
                    depth: 4.0,
                    reverse: false,
                    rib,
                    extend_to_walls: false,
                    stop_plane: None,
                },
            }),
        );
        let capture = session.apply_fabrication(&request).unwrap();
        assert_eq!(capture.meshes.len(), 1);
        assert!(total(&session) > before + 5.0);
    }
}

#[test]
fn web_spans_finite_cavity_walls_to_an_explicit_stop_plane() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":40,"width":30,"height":10,"body_name":"Frame"}),
        )
        .unwrap();
    session
        .apply(
            "solid.box",
            &json!({"length":30,"width":20,"height":12,"corner":[5,5,-1],"body_name":"Void"}),
        )
        .unwrap();
    session
        .apply(
            "solid.combine",
            &json!({"target":"Frame","tools":["Void"],"operation":"cut"}),
        )
        .unwrap();
    let sketch = session
        .apply("sketch.create", &json!({"plane":"XY","name":"Cavity rail"}))
        .unwrap()["sketch"]
        .as_u64()
        .unwrap();
    session
        .apply(
            "sketch.line",
            &json!({"points":[[12,15],[28,15]],"ids":["crossbar"]}),
        )
        .unwrap();
    session.apply("sketch.finish", &json!({})).unwrap();
    let before = total(&session);
    let request = proposal(
        &session,
        "Cavity Web",
        FabricationSpec::Fdm(Fdm {
            target: Some("Frame".into()),
            origin: [0.0; 3],
            axis: Axis::Z,
            variant: FdmVariant::Web {
                sketch,
                lines: vec!["crossbar".into()],
                thickness: 2.0,
                depth: 3.0,
                reverse: false,
                rib: false,
                extend_to_walls: true,
                stop_plane: Some(WebStopPlane::Explicit {
                    point: [0.0, 0.0, 5.0],
                    normal: [0.0, 0.0, 1.0],
                }),
            },
        }),
    );
    let capture = session.apply_fabrication(&request).unwrap();
    assert_eq!(capture.meshes.len(), 1);
    assert!((total(&session) - before - 300.0).abs() < 1e-4);
    let step = capture.reply.features[0].id;
    session
        .apply(
            "timeline.suppress",
            &json!({"feature":step,"suppressed":true}),
        )
        .unwrap();
    assert!((total(&session) - before).abs() < 1e-5);
    session
        .apply(
            "timeline.suppress",
            &json!({"feature":step,"suppressed":false}),
        )
        .unwrap();
    assert!((total(&session) - before - 300.0).abs() < 1e-4);
}

#[test]
fn mount_selection_copies_the_picked_faces_centroid() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":20,"width":16,"height":10,"body_name":"Stock"}),
        )
        .unwrap();
    let revision = session.source_revision();
    let hit = session
        .apply(
            "view.pick",
            &json!({"rays":[{"origin":[3,4,20],"dir":[0,0,-1]}]}),
        )
        .unwrap();
    let face = hit["hits"][0]["face"].as_u64().unwrap() as u32;
    let centre = session.mount_face_center("Stock", face).unwrap();
    assert!(
        centre
            .into_iter()
            .zip([10.0, 8.0, 10.0])
            .all(|(a, b)| (a - b).abs() < 1e-8)
    );
    assert_eq!(session.source_revision(), revision);
}

#[test]
fn editing_the_upstream_reinforcement_line_updates_the_web() {
    let mut session = NativeSession::new();
    session
        .apply(
            "solid.box",
            &json!({"length":24,"width":24,"height":4,"corner":[0,0,-3.5],"body_name":"Stock"}),
        )
        .unwrap();
    let sketch = session
        .apply("sketch.create", &json!({"plane":"XY","name":"Rail"}))
        .unwrap()["sketch"]
        .as_u64()
        .unwrap();
    session
        .apply(
            "sketch.line",
            &json!({"points":[[5,5],[15,5]],"ids":["rail"]}),
        )
        .unwrap();
    session.apply("sketch.finish", &json!({})).unwrap();
    let request = proposal(
        &session,
        "Linked web",
        FabricationSpec::Fdm(Fdm {
            target: Some("Stock".into()),
            origin: [0.0; 3],
            axis: Axis::Z,
            variant: FdmVariant::Web {
                sketch,
                lines: vec!["rail".into()],
                thickness: 2.0,
                depth: 4.0,
                reverse: false,
                rib: false,
                extend_to_walls: false,
                stop_plane: None,
            },
        }),
    );
    session.apply_fabrication(&request).unwrap();
    let short = total(&session);
    session
        .apply("sketch.edit", &json!({"sketch":sketch}))
        .unwrap();
    session
        .apply(
            "sketch.move_point",
            &json!({"point":"rail.end","to":[20,5]}),
        )
        .unwrap();
    session.apply("sketch.finish", &json!({})).unwrap();
    let long = total(&session);
    assert!((long - short - 35.0).abs() < 1e-4);
    let (mut reopened, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    assert!((total(&reopened) - long).abs() < 1e-5);
    reopened.apply("edit.undo", &json!({})).unwrap();
    assert!(
        reopened.inspect_active_sketch().unwrap().is_some()
            || (total(&reopened) - short).abs() < 1e-5
    );
}
