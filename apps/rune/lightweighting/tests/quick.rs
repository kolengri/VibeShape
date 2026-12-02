use std::ops::ControlFlow;

use vibeshape_lightweighting::{
    QuickCell, QuickErrorCode, QuickMode, QuickPhase, QuickSettings, TriangleMesh, generate_quick,
    generate_quick_with_progress,
};

fn cube(origin: [f64; 3], spans: [f64; 3]) -> TriangleMesh {
    let vertices = vec![
        [0, 0, 0],
        [0, 0, 1],
        [0, 1, 0],
        [0, 1, 1],
        [1, 0, 0],
        [1, 0, 1],
        [1, 1, 0],
        [1, 1, 1],
    ]
    .into_iter()
    .map(|axis| std::array::from_fn(|i| origin[i] + f64::from(axis[i]) * spans[i]))
    .collect();
    let triangles = vec![
        [0, 1, 3],
        [0, 3, 2],
        [4, 6, 7],
        [4, 7, 5],
        [0, 4, 5],
        [0, 5, 1],
        [2, 3, 7],
        [2, 7, 6],
        [0, 2, 6],
        [0, 6, 4],
        [1, 5, 7],
        [1, 7, 3],
    ];
    TriangleMesh {
        vertices,
        triangles,
    }
}

fn settings(mode: QuickMode, cell_type: QuickCell, samples: usize) -> QuickSettings {
    let detail = 10.0 / 32.0;
    let default = if cell_type == QuickCell::SchwarzD {
        12
    } else {
        6
    };
    QuickSettings {
        mode,
        cell_type,
        removal_percent: 50.0,
        cell_size_mm: detail,
        skin_thickness_mm: if mode == QuickMode::PreserveExterior {
            2.0 * detail
        } else {
            0.0
        },
        lattice_cell_size_mm: (samples != default).then_some(samples as f64 * detail),
    }
}

fn volume(mesh: &TriangleMesh) -> f64 {
    let origin = mesh.vertices[0];
    mesh.triangles
        .iter()
        .map(|triangle| {
            let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] = triangle.map(|index| {
                let point = mesh.vertices[index as usize];
                std::array::from_fn(|axis| point[axis] - origin[axis])
            });
            (ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx)) / 6.0
        })
        .sum()
}

fn rounded(mesh: &TriangleMesh) -> TriangleMesh {
    TriangleMesh {
        vertices: mesh
            .vertices
            .iter()
            .map(|p| p.map(|x| f64::from(x as f32)))
            .collect(),
        triangles: mesh.triangles.clone(),
    }
}

#[test]
fn matches_pinned_legacy_cube_matrix() {
    use QuickCell::{Gyroid, SchwarzD, SchwarzP};
    use QuickMode::{OpenOrganic, PreserveExterior};

    // Captured by artifacts/rune-lightweighting/reference.ts using the pinned
    // Pyodide/NumPy/SciPy/Trimesh wheels and the production TypeScript client.
    let cases = [
        (
            Gyroid,
            PreserveExterior,
            6,
            Some((28.11545765668193, 51212, 1)),
        ),
        (
            Gyroid,
            PreserveExterior,
            12,
            Some((24.932684142852867, 26484, 1)),
        ),
        (Gyroid, OpenOrganic, 6, Some((50.40442942059236, 70184, 1))),
        (Gyroid, OpenOrganic, 12, Some((50.16099751497076, 35980, 1))),
        (
            SchwarzP,
            PreserveExterior,
            6,
            Some((19.150622080896472, 34796, 1)),
        ),
        (
            SchwarzP,
            PreserveExterior,
            12,
            Some((33.148851694702174, 24084, 1)),
        ),
        (
            SchwarzP,
            OpenOrganic,
            6,
            Some((50.15694986088495, 40928, 1)),
        ),
        (SchwarzP, OpenOrganic, 12, Some((40.454936857474, 18768, 2))),
        (SchwarzD, PreserveExterior, 6, None),
        (
            SchwarzD,
            PreserveExterior,
            12,
            Some((20.57835584278408, 30676, 1)),
        ),
        (
            SchwarzD,
            OpenOrganic,
            6,
            Some((40.52441739721399, 67540, 2)),
        ),
        (
            SchwarzD,
            OpenOrganic,
            12,
            Some((49.854320863832804, 42420, 1)),
        ),
    ];
    let source = cube([0.0; 3], [10.0; 3]);
    for (cell, mode, period, expected) in cases {
        let result = generate_quick(&source, settings(mode, cell, period));
        let label = format!("{cell:?}/{mode:?}/{period}");
        let Some((removal, triangles, attempts)) = expected else {
            assert_eq!(
                result.unwrap_err().code,
                QuickErrorCode::DisconnectedMesh,
                "{label}"
            );
            eprintln!("{label} disconnected-mesh");
            continue;
        };
        let result = result.unwrap_or_else(|error| panic!("{label}: {error}"));
        let report = result.report;
        eprintln!(
            "{label} {:.9}% {} triangles, {:.8} mm³, threshold {:.9}, {} candidate(s)",
            report.removed_percent,
            result.mesh.triangles.len(),
            report.result_volume_mm3,
            report.threshold,
            report.candidate_attempts
        );
        assert!(
            (report.removed_percent - removal).abs() < 0.0001,
            "{label}: {report:?}"
        );
        assert_eq!(result.mesh.triangles.len(), triangles, "{label}");
        assert_eq!(report.candidate_attempts, attempts, "{label}");
        assert_eq!(report.source_volume_mm3, 1000.0, "{label}");
        assert_eq!(
            report.lattice_cell_size_mm,
            period as f64 * report.cell_size_mm,
            "{label}"
        );
        assert!(
            (volume(&result.mesh) - report.result_volume_mm3).abs() < 1e-8,
            "{label}"
        );
        let rounded_removal =
            100.0 * (1.0 - volume(&rounded(&result.mesh)) / volume(&rounded(&source)));
        assert!(
            (rounded_removal - report.serialized_removed_percent).abs() < 1e-8,
            "{label}"
        );
        if mode == PreserveExterior {
            assert!(
                result.mesh.vertices.starts_with(&source.vertices),
                "{label}"
            );
            assert!(
                result.mesh.triangles.starts_with(&source.triangles),
                "{label}"
            );
        }
        let start = if mode == PreserveExterior {
            source.vertices.len()
        } else {
            0
        };
        assert!(
            result.mesh.vertices[start..].iter().all(|p| {
                p.iter()
                    .all(|&x| x >= report.skin_thickness_mm && x <= 10.0 - report.skin_thickness_mm)
            }),
            "{label}"
        );
    }
}

#[test]
fn validates_triangle_soup_and_preserves_a_translated_exterior() {
    let source = cube([123.125, -56.75, 41.5], [12.0, 9.0, 8.0]);
    let triangles: Vec<_> = source
        .triangles
        .iter()
        .map(|triangle| triangle.map(|index| source.vertices[index as usize]))
        .collect();
    let soup = TriangleMesh::from_triangles(&triangles).unwrap();
    assert_eq!(soup.triangles.first(), Some(&[0, 1, 2]));
    assert_eq!(soup.vertices.len(), source.triangles.len() * 3);
    let mut request = settings(QuickMode::PreserveExterior, QuickCell::SchwarzP, 12);
    request.removal_percent = 15.0;
    let result = generate_quick(&soup, request).unwrap();
    assert!(result.mesh.vertices.starts_with(&soup.vertices));
    assert!(result.mesh.triangles.starts_with(&soup.triangles));
    assert!((result.report.source_volume_mm3 - 864.0).abs() < 1e-9);
    assert!((volume(&result.mesh) - result.report.result_volume_mm3).abs() < 1e-8);
    let bounds = [[123.125, -56.75, 41.5], [135.125, -47.75, 49.5]];
    assert!(
        result.mesh.vertices[soup.vertices.len()..]
            .iter()
            .all(
                |vertex| vertex.iter().enumerate().all(|(axis, &coordinate)| {
                    coordinate >= bounds[0][axis] + request.skin_thickness_mm
                        && coordinate <= bounds[1][axis] - request.skin_thickness_mm
                })
            )
    );
}

#[test]
fn rejects_bad_settings_mesh_clearance_and_float32_collapse() {
    let mut source = cube([0.0; 3], [10.0; 3]);
    let request = settings(QuickMode::PreserveExterior, QuickCell::Gyroid, 6);
    let invalid_period = QuickSettings {
        lattice_cell_size_mm: Some(5.0 * request.cell_size_mm),
        ..request
    };
    assert_eq!(
        generate_quick(&source, invalid_period).unwrap_err().code,
        QuickErrorCode::InvalidInput
    );
    let impossible_skin = QuickSettings {
        skin_thickness_mm: 100.0,
        ..request
    };
    let mut saw_sampling = false;
    let error = generate_quick_with_progress(&source, impossible_skin, |event| {
        saw_sampling |= event.phase == QuickPhase::Sampling;
        ControlFlow::Continue(())
    })
    .unwrap_err();
    assert_eq!(error.code, QuickErrorCode::NoRemovableMaterial);
    assert!(
        error
            .message
            .contains("Source bounds limit interior clearance")
    );
    assert!(!saw_sampling);
    let resource = QuickSettings {
        cell_size_mm: 1e-12,
        skin_thickness_mm: 1e-11,
        ..request
    };
    assert_eq!(
        generate_quick(&source, resource).unwrap_err().code,
        QuickErrorCode::ResourceExhausted
    );
    source.triangles[0][0] = 10000;
    assert_eq!(
        generate_quick(&source, request).unwrap_err().code,
        QuickErrorCode::InvalidInput
    );
    source.triangles.remove(0);
    assert_eq!(
        generate_quick(&source, request).unwrap_err().code,
        QuickErrorCode::InvalidMesh
    );

    let too_precise = cube([99_999.0; 3], [0.001; 3]);
    let precise = QuickSettings {
        cell_size_mm: 0.001 / 32.0,
        skin_thickness_mm: 0.002 / 32.0,
        ..request
    };
    assert_eq!(
        generate_quick(&too_precise, precise).unwrap_err().code,
        QuickErrorCode::SerializationPrecision
    );
}

#[test]
fn can_cancel_after_each_computation_phase_has_started() {
    let source = cube([0.0; 3], [10.0; 3]);
    let request = settings(QuickMode::PreserveExterior, QuickCell::Gyroid, 6);
    for phase in [
        QuickPhase::Preparation,
        QuickPhase::Sampling,
        QuickPhase::Fitting,
        QuickPhase::Validation,
    ] {
        let error = generate_quick_with_progress(&source, request, |event| {
            assert!(event.completed <= event.total);
            if event.phase == phase && event.completed > 0 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        })
        .unwrap_err();
        assert_eq!(error.code, QuickErrorCode::Cancelled, "{phase:?}");
    }
}

fn concave_source() -> TriangleMesh {
    let outline = [
        [0.0, 0.0],
        [12.0, 0.0],
        [12.0, 6.0],
        [6.0, 6.0],
        [6.0, 10.0],
        [0.0, 10.0],
    ];
    let vertices = [0.0, 8.0]
        .into_iter()
        .flat_map(|z| outline.map(|[x, y]| [x + 123.125, y - 56.75, z + 41.5]))
        .collect();
    let mut triangles = Vec::new();
    for [a, b, c] in [[0, 1, 3], [1, 2, 3], [0, 3, 5], [3, 4, 5]] {
        triangles.extend([[c, b, a], [a + 6, b + 6, c + 6]]);
    }
    for a in 0..6 {
        let b = (a + 1) % 6;
        triangles.extend([[a, b, b + 6], [a, b + 6, a + 6]]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

#[test]
fn respects_the_reentrant_boundary_of_a_translated_solid() {
    let source = concave_source();
    let request = QuickSettings {
        cell_type: QuickCell::Gyroid,
        mode: QuickMode::OpenOrganic,
        removal_percent: 30.0,
        cell_size_mm: 0.3,
        skin_thickness_mm: 0.0,
        lattice_cell_size_mm: Some(2.4),
    };
    let result = generate_quick(&source, request).unwrap();
    let report = &result.report;
    eprintln!(
        "Translated concave organic {:.9}% {} triangles, {:.8} mm³, threshold {:.9}, {} candidate(s)",
        report.removed_percent,
        result.mesh.triangles.len(),
        report.result_volume_mm3,
        report.threshold,
        report.candidate_attempts
    );
    assert!((report.source_volume_mm3 - 768.0).abs() < 1e-8);
    assert!((report.removed_percent - 33.341780362119245).abs() < 0.0001);
    assert_eq!(result.mesh.triangles.len(), 9560);
    assert!((volume(&result.mesh) - result.report.result_volume_mm3).abs() < 1e-8);
    assert!(result.mesh.vertices.iter().all(|[x, y, z]| {
        (123.125..135.125).contains(x)
            && (-56.75..-46.75).contains(y)
            && (41.5..49.5).contains(z)
            && (*x < 129.125 || *y < -50.75)
    }));
}

#[test]
fn evaluates_preserved_skin_at_reentrant_faces() {
    let source = concave_source();
    let request = QuickSettings {
        cell_type: QuickCell::SchwarzP,
        mode: QuickMode::PreserveExterior,
        removal_percent: 18.0,
        cell_size_mm: 0.3,
        skin_thickness_mm: 0.65,
        lattice_cell_size_mm: Some(2.4),
    };
    let result = generate_quick(&source, request).unwrap();
    eprintln!(
        "Translated concave preserved {:.9}% {} triangles, {:.8} mm³, threshold {:.9}, {} candidate(s)",
        result.report.removed_percent,
        result.mesh.triangles.len(),
        result.report.result_volume_mm3,
        result.report.threshold,
        result.report.candidate_attempts
    );
    assert!(result.mesh.vertices.starts_with(&source.vertices));
    assert!(result.mesh.triangles.starts_with(&source.triangles));
    assert!((result.report.removed_percent - 17.779268781).abs() < 0.0001);
    assert!((volume(&result.mesh) - result.report.result_volume_mm3).abs() < 1e-8);
    assert!(
        result.mesh.vertices[source.vertices.len()..]
            .iter()
            .all(|[x, y, _]| {
                let corner_distance = (129.125 - x).max(0.0).hypot((-50.75 - y).max(0.0));
                corner_distance >= request.skin_thickness_mm
            })
    );
}

fn cylinder() -> TriangleMesh {
    const SIDES: u32 = 64;
    let mut vertices = vec![[0.0, 0.0, -5.0], [0.0, 0.0, 5.0]];
    for z in [-5.0, 5.0] {
        for i in 0..SIDES {
            let angle = f64::from(i) * std::f64::consts::TAU / f64::from(SIDES);
            vertices.push([5.0 * angle.cos(), 5.0 * angle.sin(), z]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..SIDES {
        let a = 2 + i;
        let b = 2 + (i + 1) % SIDES;
        let (c, d) = (a + SIDES, b + SIDES);
        triangles.extend([[0, b, a], [1, c, d], [a, b, d], [a, d, c]]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

#[test]
fn matches_pinned_legacy_cylinder_results() {
    let source = cylinder();
    let cases = [
        (QuickMode::PreserveExterior, 23.7971874242905, 33552, 1),
        (QuickMode::OpenOrganic, 31.248195058970353, 27572, 3),
    ];
    for (mode, removal, count, attempts) in cases {
        let mut request = settings(mode, QuickCell::Gyroid, 6);
        if mode == QuickMode::PreserveExterior {
            request.skin_thickness_mm = 25.0 / 32.0;
        }
        let result = generate_quick(&source, request).unwrap();
        let report = &result.report;
        eprintln!(
            "Cylinder/{mode:?} {:.9}% {} triangles, {:.8} mm³, threshold {:.9}, {} candidate(s)",
            report.removed_percent,
            result.mesh.triangles.len(),
            report.result_volume_mm3,
            report.threshold,
            report.candidate_attempts
        );
        assert!((report.source_volume_mm3 - 784.137122636485).abs() < 1e-8);
        assert!((volume(&result.mesh) - report.result_volume_mm3).abs() < 1e-8);
        assert!((report.removed_percent - removal).abs() < 0.0001);
        assert_eq!(result.mesh.triangles.len(), count);
        assert_eq!(report.candidate_attempts, attempts);
    }
}

#[test]
fn explains_sampled_clearance_when_source_bounds_are_inconclusive() {
    let source = TriangleMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
        ],
        triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
    };
    let request = QuickSettings {
        cell_size_mm: 0.7,
        skin_thickness_mm: 1.4,
        ..settings(QuickMode::PreserveExterior, QuickCell::Gyroid, 6)
    };
    let error = generate_quick(&source, request).unwrap_err();
    assert_eq!(error.code, QuickErrorCode::NoRemovableMaterial);
    assert!(error.message.contains("Maximum sampled interior clearance"));
    assert!(error.message.contains("sampling margin"));
}

#[test]
fn round_trips_owned_worker_request_and_result() {
    let source = cube([10.0, -20.0, 5.0], [10.0; 3]);
    let request = settings(QuickMode::OpenOrganic, QuickCell::Gyroid, 6);
    let task_json = serde_json::to_string(&(source.clone(), request)).unwrap();
    let task: (TriangleMesh, QuickSettings) = serde_json::from_str(&task_json).unwrap();
    assert_eq!(task, (source, request));

    let result = generate_quick(&task.0, task.1).unwrap();
    let wire = serde_json::to_string(&result).unwrap();
    let decoded: vibeshape_lightweighting::QuickResult = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded.mesh.triangles, result.mesh.triangles);
    assert_eq!(decoded.report.mode, request.mode);
    assert_eq!(decoded.report.cell_type, request.cell_type);
    assert_eq!(decoded.report.warnings, result.report.warnings);
    assert!((decoded.report.removed_percent - result.report.removed_percent).abs() <= 1e-12);
    assert!((volume(&decoded.mesh) - result.report.result_volume_mm3).abs() <= 1e-8);
}
