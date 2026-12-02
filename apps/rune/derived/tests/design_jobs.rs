use std::ops::ControlFlow;
use vibeshape_derived::{
    self as jobs, BodyTarget, ExportFormat, TriangleMesh, print_study, printing, structural,
};
use vibeshape_workbench::NativeSession;

fn box_design() -> (NativeSession, BodyTarget, TriangleMesh) {
    let mut engine = NativeSession::new();
    engine.apply("solid.box", &serde_json::json!({"body_name":"Beam","length":24,"width":12,"height":8,"corner":[-8,3,7]})).unwrap();
    let body = engine.visible_meshes().unwrap().remove(0);
    (
        engine,
        BodyTarget {
            feature: body.feature,
            body: body.name,
        },
        TriangleMesh {
            vertices: body.positions,
            triangles: body.triangles,
        },
    )
}

fn bottom(mesh: &TriangleMesh) -> Vec<u32> {
    let z = mesh
        .vertices
        .iter()
        .map(|p| p[2])
        .fold(f64::INFINITY, f64::min);
    mesh.triangles
        .iter()
        .enumerate()
        .filter(|(_, tri)| {
            tri.iter()
                .all(|&i| (mesh.vertices[i as usize][2] - z).abs() < 1e-8)
        })
        .map(|(i, _)| i as u32)
        .collect()
}

#[test]
fn jobs_use_the_current_design_and_preserve_its_history() {
    let (engine, mut target, _) = box_design();
    let archive = engine.save_archive_bytes().unwrap();
    assert_eq!(jobs::selected_body(&engine, &target).unwrap().name, "Beam");
    target.feature += 1;
    assert!(jobs::selected_body(&engine, &target).is_err());
    let report = jobs::readiness(&engine, printing::ReadinessSettings::default(), |_| {
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(
        report.bodies[0].topology,
        printing::ReadinessTopology::Closed
    );
    assert!((report.bodies[0].bed_contact_area_mm2 - 288.).abs() < 1e-6);
    assert!(
        jobs::readiness(&engine, printing::ReadinessSettings::default(), |_| {
            ControlFlow::Break(())
        })
        .is_err()
    );
    assert!(
        jobs::export_model(&engine, ExportFormat::Step)
            .unwrap()
            .starts_with(b"ISO-10303-21")
    );
    assert!(
        jobs::export_model(&engine, ExportFormat::Glb)
            .unwrap()
            .starts_with(b"glTF")
    );
    assert_eq!(archive, engine.save_archive_bytes().unwrap());
}

#[test]
fn verification_reuses_all_original_support_and_load_facets() {
    let (_, _, mesh) = box_design();
    let options = print_study::PrintOptions {
        max_iterations: 0,
        ..Default::default()
    };
    let selected = bottom(&mesh);
    assert_eq!(selected.len(), 2);
    let case = print_study::prepare(&mesh, &selected, &[], &options).unwrap();
    assert!(case.mesh.vertices.iter().all(|p| p[2] >= -1e-8));
    let settings = structural::StructuralSettings {
        algorithm: None,
        ..case.settings
    };
    let baseline = structural::optimize_structural(&case.mesh, &settings).unwrap();
    let check = structural::verify_reconstruction(
        &case.mesh,
        &case.mesh,
        &settings,
        &baseline.baseline,
        |_| ControlFlow::Continue(()),
    )
    .unwrap();
    assert_eq!(
        check
            .metrics
            .cases
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Axial tension", "Bending 1", "Bending 2", "Torsion"]
    );
    assert!((check.metrics.volume_mm3 - 2304.).abs() < 1e-7);
    let mut moved = case.mesh.clone();
    for p in &mut moved.vertices {
        p[0] += 2.;
    }
    assert!(
        structural::verify_reconstruction(
            &case.mesh,
            &moved,
            &settings,
            &baseline.baseline,
            |_| ControlFlow::Continue(())
        )
        .is_err()
    );
    let mut invalid = selected.clone();
    invalid.push(selected[0]);
    assert!(print_study::prepare(&mesh, &invalid, &[], &options).is_err());
}

#[test]
fn print_optimization_preserves_the_original_solid_and_stages_a_verified_step() {
    let mut engine = NativeSession::new();
    engine.apply("solid.box", &serde_json::json!({"body_name":"Beam","length":16,"width":8,"height":8,"corner":[0,0,0]})).unwrap();
    let body = engine.visible_meshes().unwrap().remove(0);
    let face_on = |axis: usize| {
        let i = body
            .triangles
            .iter()
            .position(|t| {
                t.iter()
                    .all(|&v| body.positions[v as usize][axis].abs() < 1e-8)
            })
            .unwrap();
        body.triangle_faces[i]
    };
    let request = print_study::Selection {
        bed_face: face_on(2),
        preserve_faces: vec![face_on(0)],
        body: BodyTarget {
            body: body.name,
            feature: body.feature,
        },
        options: print_study::PrintOptions {
            cell_size_mm: 1.,
            min_feature_size_mm: 1.,
            material: structural::StructuralMaterial {
                young_modulus_mpa: 2300.,
                poisson_ratio: 0.35,
                yield_strength_mpa: 51.,
                density_kg_m3: 1240.,
            },
            ..Default::default()
        },
    };
    let before = engine.save_archive_bytes().unwrap();
    let verified =
        print_study::optimize_print(&engine, &request, |_| ControlFlow::Continue(())).unwrap();
    assert_eq!(before, engine.save_archive_bytes().unwrap());
    assert_eq!(verified.verification.metrics.cases.len(), 4);
    assert_eq!(verified.stage.preserved_face_count, 1);
    assert!((verified.stage.source_volume_mm3 - 1024.).abs() < 1e-6);
    assert!(verified.stage.volume_mm3 > 0. && verified.stage.volume_mm3 < 1024.);
    let capture = engine.apply_print_optimization(&verified.stage).unwrap();
    assert_eq!(capture.meshes.len(), 2);
    assert!(engine.apply_print_optimization(&verified.stage).is_err());
    engine.apply("edit.undo", &serde_json::json!({})).unwrap();
    assert_eq!(engine.visible_meshes().unwrap().len(), 1);
    eprintln!(
        "Verified exact solid: {} → {} mm³, {} remaining load cases",
        verified.stage.source_volume_mm3,
        verified.stage.volume_mm3,
        verified.verification.metrics.cases.len()
    );
}
