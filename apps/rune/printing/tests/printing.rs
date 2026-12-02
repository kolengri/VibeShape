use std::io::{self, Cursor, Read};

use vibeshape_printing::*;

fn named<'a>(name: &'a str, triangles: &'a [Triangle]) -> Mesh<'a> {
    Mesh { name, triangles }
}

fn indexed<const V: usize, const T: usize>(
    vertices: [Point; V],
    faces: [[usize; 3]; T],
) -> [Triangle; T] {
    faces.map(|face| face.map(|vertex| vertices[vertex]))
}

fn cuboid(min: Point, max: Point) -> [Triangle; 12] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    indexed(
        [
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
        ],
        [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ],
    )
}

const TETRA: [Triangle; 4] = [
    [[0.0, 0.0, 0.0], [3.0, 17.0, 1.0], [23.0, 1.0, 2.0]],
    [[0.0, 0.0, 0.0], [23.0, 1.0, 2.0], [2.0, 4.0, 29.0]],
    [[0.0, 0.0, 0.0], [2.0, 4.0, 29.0], [3.0, 17.0, 1.0]],
    [[23.0, 1.0, 2.0], [3.0, 17.0, 1.0], [2.0, 4.0, 29.0]],
];

fn no_fins(rotation: Rotation) -> PreparationSettings {
    PreparationSettings {
        rotation,
        fins: None,
    }
}

fn printer() -> PrinterProfile {
    PrinterProfile {
        name: "Rectangular".into(),
        width_mm: 200.0,
        depth_mm: 100.0,
        height_mm: 80.0,
        margin_mm: 0.0,
    }
}

fn assert_near(actual: f64, expected: f64, epsilon: f64) {
    assert!(
        (actual - expected).abs() <= epsilon,
        "{actual} != {expected} ± {epsilon}"
    );
}

#[test]
fn build_volume_reports_current_placement_and_each_signed_side() {
    let boundary = cuboid([-100.0, -50.0, 0.0], [100.0, 50.0, 80.0]);
    let fit = check_print_volume(&[named("Boundary", &boundary)], &printer()).unwrap();
    assert!(fit.fit.fits);
    assert_eq!(fit.fit.bounds, fit.limits);
    assert_eq!(fit.fit.dimensions, [200.0, 100.0, 80.0]);
    assert_eq!(
        fit.fit.signed_outside,
        Bounds {
            min: [0.0; 3],
            max: [0.0; 3]
        }
    );

    let outside = cuboid([-102.0, -53.0, -4.0], [105.0, 56.0, 87.0]);
    let fit = check_print_volume(&[named("Outside", &outside)], &printer()).unwrap();
    assert!(!fit.fit.fits);
    assert_eq!(fit.fit.signed_outside.min, [2.0, 3.0, 4.0]);
    assert_eq!(fit.fit.signed_outside.max, [5.0, 6.0, 7.0]);
    let overruns: Vec<_> = fit
        .fit
        .overruns
        .iter()
        .map(|value| (value.axis, value.side, value.millimeters))
        .collect();
    assert_eq!(
        overruns,
        [
            (Axis::X, BoundSide::Min, 2.0),
            (Axis::X, BoundSide::Max, 5.0),
            (Axis::Y, BoundSide::Min, 3.0),
            (Axis::Y, BoundSide::Max, 6.0),
            (Axis::Z, BoundSide::Min, 4.0),
            (Axis::Z, BoundSide::Max, 7.0),
        ]
    );

    let left = cuboid([-90.0, -10.0, 0.0], [-70.0, 10.0, 20.0]);
    let right = cuboid([80.0, -20.0, 0.0], [110.0, 20.0, 30.0]);
    let fit =
        check_print_volume(&[named("Left", &left), named("Right", &right)], &printer()).unwrap();
    assert_eq!(fit.fit.dimensions, [200.0, 40.0, 30.0]);
    assert!(fit.meshes[0].fit.fits);
    assert!(!fit.meshes[1].fit.fits);
    assert_eq!(fit.meshes[1].name, "Right");
    assert_eq!(fit.meshes[1].fit.dimensions, [30.0, 40.0, 30.0]);
}

#[test]
fn build_volume_applies_xy_margin_and_tolerates_only_small_boundary_noise() {
    let profile = PrinterProfile {
        margin_mm: 5.0,
        ..printer()
    };
    let tolerance = PRINT_VOLUME_EPSILON_MM;
    let within = cuboid([-95.0, -45.0, -tolerance / 2.0], [95.0, 45.0, 80.0]);
    let fit = check_print_volume(&[named("Within tolerance", &within)], &profile).unwrap();
    assert!(fit.fit.fits);
    assert_eq!(fit.fit.bounds.min[2], -tolerance / 2.0);
    assert_eq!(
        fit.limits,
        Bounds {
            min: [-95.0, -45.0, 0.0],
            max: [95.0, 45.0, 80.0]
        }
    );
    let below = cuboid([-10.0, -10.0, -2.0 * tolerance], [10.0, 10.0, 20.0]);
    assert!(
        !check_print_volume(&[named("Below", &below)], &profile)
            .unwrap()
            .fit
            .fits
    );
    assert_eq!(
        check_print_volume(
            &[named("Bad profile", &within)],
            &PrinterProfile {
                margin_mm: 50.0,
                ..printer()
            }
        ),
        Err(PrintError::InvalidPrinterProfile),
    );
}

#[test]
fn preparation_preserves_triangle_order_and_relative_locations() {
    let lower = cuboid([10.0, -4.0, 8.0], [20.0, 6.0, 10.0]);
    let other = cuboid([40.0, -7.0, 13.0], [50.0, 3.0, 16.0]);
    let prepared = prepare_print_meshes(
        &[named("Lower", &lower), named("Other", &other)],
        no_fins(Rotation::ZERO),
    )
    .unwrap();
    assert_eq!(
        prepared.report.bounds,
        Bounds {
            min: [-20.0, -6.5, 0.0],
            max: [20.0, 6.5, 8.0]
        }
    );
    assert_eq!(prepared.report.body_count, 2);
    assert!(prepared.fins.is_empty());
    for (source, placed) in [lower, other].into_iter().zip(&prepared.bodies) {
        assert_eq!(
            placed.triangles,
            source.map(|triangle| triangle.map(|[x, y, z]| [x - 30.0, y + 0.5, z - 8.0]))
        );
    }

    let transform = Rotation {
        x_deg: 90.0,
        y_deg: 90.0,
        z_deg: 90.0,
    };
    let prepared =
        prepare_print_meshes(&[named("Tetrahedron", &TETRA)], no_fins(transform)).unwrap();
    let [a, b, _] = prepared.bodies[0].triangles[0];
    for (actual, expected) in [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
        .into_iter()
        .zip([1.0, 17.0, -3.0])
    {
        assert_near(actual, expected, 1e-12);
    }
}

#[test]
fn lay_flat_undoes_current_rotation_and_preserves_a_bed_facing_facet() {
    let current = Rotation {
        x_deg: 29.0,
        y_deg: -57.0,
        z_deg: 113.0,
    };
    let source = [named("Asymmetric tetrahedron", &TETRA)];
    let placed = prepare_print_meshes(&source, no_fins(current)).unwrap();
    let before = placed.clone();
    for pick in 0..TETRA.len() {
        let rotation = lay_print_facet_on_bed(placed.bodies[0].as_mesh(), pick, current).unwrap();
        assert_eq!(rotation.z_deg, 0.0);
        let flat = prepare_print_meshes(&source, no_fins(rotation)).unwrap();
        for point in flat.bodies[0].triangles[pick] {
            assert_near(point[2], 0.0, 1e-12);
        }
        let [x, y, z] = flat.bodies[0].face_normals().nth(pick).unwrap();
        assert_near(x, 0.0, 1e-12);
        assert_near(y, 0.0, 1e-12);
        assert_near(z, -1.0, 1e-12);
    }
    assert_eq!(placed, before);
    assert_eq!(
        lay_print_facet_on_bed(placed.bodies[0].as_mesh(), 4, current),
        Err(PrintError::FacetOutOfRange { index: 4 }),
    );
    let mut degenerate = TETRA;
    degenerate[0][1] = degenerate[0][0];
    assert_eq!(
        lay_print_facet_on_bed(named("Degenerate", &degenerate), 0, Rotation::ZERO),
        Err(PrintError::DegenerateFacet)
    );
}

#[test]
fn tensile_fraction_uses_a_normalized_model_direction_and_print_z() {
    let cases = [
        ([0.0, 0.0, 1.0], Rotation::ZERO, 1.0),
        ([1e-300, 0.0, 0.0], Rotation::ZERO, 0.0),
        (
            [1e300, 0.0, 0.0],
            Rotation {
                y_deg: 90.0,
                z_deg: 129.0,
                ..Rotation::ZERO
            },
            1.0,
        ),
        (
            [0.0, 1.0, 0.0],
            Rotation {
                x_deg: 30.0,
                ..Rotation::ZERO
            },
            0.5,
        ),
    ];
    for (axis, rotation, expected) in cases {
        assert_near(
            tensile_across_layers_fraction(axis, rotation).unwrap(),
            expected,
            1e-12,
        );
    }
    assert_eq!(
        tensile_across_layers_fraction([0.0; 3], Rotation::ZERO),
        Err(PrintError::InvalidTensileDirection)
    );
    assert_eq!(
        tensile_across_layers_fraction([f64::NAN, 1.0, 1.0], Rotation::ZERO),
        Err(PrintError::InvalidTensileDirection)
    );
}

const READINESS: ReadinessSettings = ReadinessSettings {
    minimum_wall_mm: 1.0,
    overhang_angle_deg: 45.0,
};

#[test]
fn readiness_measures_parallel_walls_and_reports_thin_area_and_shared_bed() {
    let normal = cuboid([0.0; 3], [10.0, 10.0, 2.0]);
    let raised = cuboid([0.0, 0.0, 5.0], [10.0, 10.0, 5.4]);
    let result = analyze_print_readiness(&[named("Bed", &normal)], READINESS).unwrap();
    assert_eq!(result.status, ReadinessStatus::NoFindings);
    assert_near(result.bodies[0].minimum_thickness_mm.unwrap(), 2.0, 1e-12);
    assert_eq!(result.bodies[0].bed_contact_area_mm2, 100.0);
    let result = analyze_print_readiness(
        &[named("Bed", &normal), named("Raised", &raised)],
        READINESS,
    )
    .unwrap();
    assert_eq!(result.status, ReadinessStatus::Warnings);
    let body = &result.bodies[1];
    assert_eq!(body.topology, ReadinessTopology::Closed);
    assert_eq!(body.unknown_triangles, 0);
    assert_eq!(body.thin_triangles, [0, 1, 2, 3]);
    assert_eq!(body.overhang_triangles, [0, 1]);
    assert_eq!(body.thin_area_mm2, 200.0);
    assert_eq!(body.overhang_area_mm2, 100.0);
    assert_eq!(body.bed_contact_area_mm2, 0.0);
    assert_near(body.minimum_thickness_mm.unwrap(), 0.4, 1e-12);
}

#[test]
fn readiness_uses_rotated_wedge_normals_and_strict_overhang_threshold() {
    let wedge = indexed(
        [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [0.0, 0.0, 10.0],
            [0.0, 10.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 10.0],
        ],
        [
            [0, 1, 2],
            [3, 5, 4],
            [0, 3, 4],
            [0, 4, 1],
            [0, 2, 5],
            [0, 5, 3],
            [1, 4, 5],
            [1, 5, 2],
        ],
    );
    let prepared = prepare_print_meshes(
        &[named("Wedge", &wedge)],
        no_fins(Rotation {
            x_deg: 180.0,
            ..Rotation::ZERO
        }),
    )
    .unwrap();
    let meshes: Vec<_> = prepared.body_meshes().collect();
    let result = analyze_print_readiness(
        &meshes,
        ReadinessSettings {
            overhang_angle_deg: 40.0,
            ..READINESS
        },
    )
    .unwrap();
    assert_eq!(result.bodies[0].overhang_triangles, [6, 7]);
    assert_eq!(result.bodies[0].unknown_triangles, 0);
    assert_near(
        result.bodies[0].overhang_area_mm2,
        100.0 * 2.0f64.sqrt(),
        1e-10,
    );
    assert!(
        analyze_print_readiness(&meshes, READINESS).unwrap().bodies[0]
            .overhang_triangles
            .is_empty()
    );
}

#[test]
fn translated_meshes_weld_exact_duplicates_and_leave_cracks_unknown() {
    let translated = cuboid([1000.0; 3], [1010.0, 1010.0, 1002.0]);
    let report = analyze_print_readiness(&[named("Translated", &translated)], READINESS).unwrap();
    assert_eq!(report.status, ReadinessStatus::NoFindings);
    assert_near(report.bodies[0].minimum_thickness_mm.unwrap(), 2.0, 1e-10);
    let mut cracked = translated;
    cracked[0][0][0] += 1e-8;
    let report = analyze_print_readiness(&[named("Cracked", &cracked)], READINESS).unwrap();
    assert_eq!(report.status, ReadinessStatus::Unknown);
    assert_eq!(report.bodies[0].topology, ReadinessTopology::OpenOrInvalid);
    assert_eq!(report.bodies[0].unknown_triangles, 12);
}

#[test]
fn readiness_never_treats_invalid_or_over_budget_evidence_as_clean() {
    let source = cuboid([0.0; 3], [10.0, 10.0, 2.0]);
    let reversed = source.map(|[a, b, c]| [a, c, b]);
    let mut degenerate = source;
    degenerate[0][1] = degenerate[0][0];
    let mut nonfinite = source;
    nonfinite[0][0][2] = f64::NAN;
    let over_budget = vec![source[0]; MAX_READINESS_TRIANGLES + 1];
    for (triangles, topology, issue) in [
        (&source[1..], ReadinessTopology::OpenOrInvalid, None),
        (&reversed, ReadinessTopology::OpenOrInvalid, None),
        (&degenerate, ReadinessTopology::OpenOrInvalid, None),
        (
            &nonfinite,
            ReadinessTopology::OpenOrInvalid,
            Some(MeshIssue::NonFiniteCoordinate),
        ),
        (
            &over_budget,
            ReadinessTopology::ComplexityLimit,
            Some(MeshIssue::ComplexityLimit),
        ),
        (
            &[],
            ReadinessTopology::OpenOrInvalid,
            Some(MeshIssue::TooFewTriangles),
        ),
    ] {
        let report = analyze_print_readiness(
            &[named("Valid", &source), named("Bad", triangles)],
            READINESS,
        )
        .unwrap();
        assert_eq!(report.status, ReadinessStatus::Unknown);
        assert_eq!(report.bodies[0].bed_contact_area_mm2, 100.0);
        assert_eq!(report.bodies[1].topology, topology);
        assert_eq!(report.bodies[1].issue, issue);
        assert_eq!(report.bodies[1].unknown_triangles, triangles.len());
        assert!(report.bodies[1].minimum_thickness_mm.is_none());
    }
    assert_eq!(
        analyze_print_readiness(&[], READINESS).unwrap().status,
        ReadinessStatus::Unknown
    );
}

#[test]
fn closed_mesh_with_missed_wall_rays_remains_unknown() {
    let thin = cuboid([0.0; 3], [1.0, 1.0, 1.25e-6]);
    let report = analyze_print_readiness(&[named("Sub-sampling wall", &thin)], READINESS).unwrap();
    assert_eq!(report.status, ReadinessStatus::Unknown);
    let body = &report.bodies[0];
    assert_eq!(body.topology, ReadinessTopology::Closed);
    assert_eq!(body.unknown_triangles, 4);
    assert_eq!(body.bed_contact_area_mm2, 1.0);
}

// Each pair of axes follows the outward orientation of the source fixture.
fn dense_box(n: usize) -> Vec<Triangle> {
    let mut triangles = Vec::new();
    for (normal, positive, u, v) in [
        (0, false, 2, 1),
        (0, true, 1, 2),
        (1, false, 0, 2),
        (1, true, 2, 0),
        (2, false, 1, 0),
        (2, true, 0, 1),
    ] {
        let point = |i: usize, j: usize| {
            let mut point = [0.0; 3];
            point[normal] = f64::from(positive);
            point[u] = i as f64 / n as f64;
            point[v] = j as f64 / n as f64;
            [10.0 * point[0], 10.0 * point[1], 2.0 * point[2]]
        };
        for i in 0..n {
            for j in 0..n {
                let [a, b, c, d] = [
                    point(i, j),
                    point(i + 1, j),
                    point(i, j + 1),
                    point(i + 1, j + 1),
                ];
                triangles.extend([[a, b, c], [b, d, c]]);
            }
        }
    }
    triangles
}

#[test]
fn readiness_batches_dense_closed_mesh_and_returns_a_report_once() {
    let dense = dense_box(10);
    let input = [named("Dense", &dense)];
    let mut canceled = ReadinessAnalysis::new(&input, READINESS).unwrap();
    assert!(canceled.advance().is_none());
    assert_eq!(
        canceled.progress(),
        ReadinessProgress {
            completed: READINESS_BATCH_SIZE,
            total: dense.len()
        }
    );
    drop(canceled);

    let mut session = ReadinessAnalysis::new(&input, READINESS).unwrap();
    let output = loop {
        let previous = session.progress().completed;
        let result = session.advance();
        assert!(session.progress().completed - previous <= READINESS_BATCH_SIZE);
        if let Some(output) = result {
            break output;
        }
    };
    assert!(session.advance().is_none());
    assert_eq!(session.progress().completed, dense.len());
    assert_eq!(output, analyze_print_readiness(&input, READINESS).unwrap());
    assert_eq!(output.status, ReadinessStatus::NoFindings);
    assert_near(output.bodies[0].minimum_thickness_mm.unwrap(), 2.0, 1e-12);
    assert_near(output.bodies[0].bed_contact_area_mm2, 100.0, 1e-9);
}

#[test]
fn preparation_rejects_malformed_rotation_profiles_and_input_bounds() {
    let valid = cuboid([0.0; 3], [20.0; 3]);
    let source = [named("Body", &valid)];
    for rotation in [
        Rotation {
            x_deg: 180.001,
            ..Rotation::ZERO
        },
        Rotation {
            y_deg: f64::INFINITY,
            ..Rotation::ZERO
        },
        Rotation {
            z_deg: f64::NAN,
            ..Rotation::ZERO
        },
    ] {
        assert_eq!(
            prepare_print_meshes(&source, no_fins(rotation)),
            Err(PrintError::InvalidRotation)
        );
    }
    assert_eq!(
        prepare_print_meshes(
            &source,
            PreparationSettings {
                fins: Some(FinSettings {
                    spacing_mm: 0.01,
                    ..FinSettings::default()
                }),
                ..PreparationSettings::default()
            }
        ),
        Err(PrintError::InvalidFinSettings),
    );
    assert_eq!(
        prepare_print_meshes(&[], PreparationSettings::default()),
        Err(PrintError::MeshCount {
            count: 0,
            maximum: 8
        })
    );
    assert_eq!(
        analyze_print_readiness(&[source[0]; 9], READINESS),
        Err(PrintError::MeshCount {
            count: 9,
            maximum: 8
        })
    );
    assert_eq!(
        analyze_print_readiness(
            &source,
            ReadinessSettings {
                minimum_wall_mm: 0.0,
                ..READINESS
            }
        ),
        Err(PrintError::InvalidReadinessSettings)
    );
    assert_eq!(
        analyze_print_readiness(
            &source,
            ReadinessSettings {
                overhang_angle_deg: 91.0,
                ..READINESS
            }
        ),
        Err(PrintError::InvalidReadinessSettings)
    );
    let invalid = cuboid([0.0; 3], [100_001.0, 1.0, 1.0]);
    assert_eq!(
        check_print_volume(&[named("Invalid", &invalid)], &printer()),
        Err(PrintError::InvalidMesh {
            index: 0,
            issue: MeshIssue::CoordinateOutOfRange
        }),
    );
    let overrun = cuboid([-70_000.0, 0.0, 0.0], [70_000.0, 1.0, 1.0]);
    assert_eq!(
        prepare_print_meshes(&[named("Overrun", &overrun)], no_fins(Rotation::ZERO)),
        Err(PrintError::PlacedBoundsOutOfRange)
    );
}

#[test]
fn fins_are_bounded_closed_and_layer_aligned() {
    let source = cuboid([0.0; 3], [20.0; 3]);
    let input = [named("Cube", &source)];
    let default = prepare_print_meshes(&input, PreparationSettings::default()).unwrap();
    assert_eq!(default.report.fin_count, 2);
    assert!(default.report.contact_count > 0);
    assert_eq!(
        default.report.warnings,
        [PreparationWarning::PartialCoverage]
    );
    assert_eq!(default.report.bounds.min[2], 0.0);
    assert_eq!(
        default,
        prepare_print_meshes(&input, PreparationSettings::default()).unwrap()
    );

    for (angle, expected_contacts) in [(15.0, 4), (30.0, 6), (45.0, 9), (60.0, 11), (75.0, 11)] {
        let settings = PreparationSettings {
            rotation: Rotation {
                x_deg: angle,
                ..Rotation::ZERO
            },
            fins: Some(FinSettings {
                layer_height_mm: 0.3,
                spacing_mm: 2.0,
                ..FinSettings::default()
            }),
        };
        let prepared = prepare_print_meshes(&input, settings).unwrap();
        assert_eq!(
            prepared.report.fin_count, 2,
            "angle {angle}: {:?}",
            prepared.report
        );
        assert_eq!(
            prepared.report.contact_count, expected_contacts,
            "angle {angle}"
        );
        for fin in &prepared.fins {
            assert_closed(fin);
            for point in fin.triangles.iter().flatten() {
                assert_near(point[2] / 0.3, (point[2] / 0.3).round(), 1e-9);
            }
        }
    }
}

#[test]
fn fins_preserve_bodies_and_report_unsafe_or_unsupported_cases() {
    let source = cuboid([0.0; 3], [20.0; 3]);
    let settings = PreparationSettings::default();
    let input = [named("Cube", &source), named("Other", &source)];
    let multibody = prepare_print_meshes(&input, settings).unwrap();
    assert_eq!(multibody.bodies.len(), 2);
    assert!(multibody.fins.is_empty());
    assert_eq!(
        multibody.report.warnings,
        [PreparationWarning::MultipleBodies]
    );
    let reversed = source.map(|[a, b, c]| [a, c, b]);
    let dented = source
        .map(|triangle| triangle.map(|point| if point == [20.0; 3] { [10.0; 3] } else { point }));
    for triangles in [&source[1..], &reversed, &dented] {
        let result = prepare_print_meshes(&[named("Mesh", triangles)], settings).unwrap();
        assert_eq!(
            result.report.warnings,
            [PreparationWarning::NonconvexOrOpen]
        );
        assert_eq!(result.bodies[0].triangles.len(), triangles.len());
        assert!(result.fins.is_empty());
    }
    let flat = prepare_print_meshes(
        &input[..1],
        PreparationSettings {
            rotation: Rotation::ZERO,
            ..settings
        },
    )
    .unwrap();
    assert_eq!(flat.report.warnings, [PreparationWarning::NoSuitableFacet]);
    let tiny = cuboid([0.0; 3], [0.1; 3]);
    let result = prepare_print_meshes(&[named("Too short", &tiny)], settings).unwrap();
    assert_eq!(result.report.warnings, [PreparationWarning::NoSafeContacts]);
    let dense = dense_box(22);
    let result = prepare_print_meshes(&[named("Dense", &dense)], settings).unwrap();
    assert_eq!(
        result.report.warnings,
        [PreparationWarning::ComplexityLimit]
    );
}

#[test]
fn placed_exports_contain_the_same_body_and_fin_geometry() {
    let cube = cuboid([0.0; 3], [20.0; 3]);
    let prepared = prepare_print_meshes(
        &[named("Cube & <fixture>", &cube)],
        PreparationSettings::default(),
    )
    .unwrap();
    let meshes: Vec<_> = prepared.meshes().collect();
    let expected_triangles: usize = meshes.iter().map(|mesh| mesh.triangles.len()).sum();

    let mut bytes = Vec::new();
    prepared.export(PrintExportFormat::Stl, &mut bytes).unwrap();
    assert_eq!(bytes.len(), 84 + 50 * expected_triangles);
    let stl = stl_io::read_stl(&mut Cursor::new(bytes)).unwrap();
    assert_eq!(stl.faces.len(), expected_triangles);
    stl.validate().unwrap();
    assert!(
        stl.faces
            .iter()
            .all(|face| face.normal[0] == 0.0 && face.normal[1] == 0.0 && face.normal[2] == 0.0)
    );
    for axis in 0..3 {
        assert_near(
            stl.vertices
                .iter()
                .map(|point| f64::from(point[axis]))
                .reduce(f64::min)
                .unwrap(),
            prepared.report.bounds.min[axis],
            1e-5,
        );
        assert_near(
            stl.vertices
                .iter()
                .map(|point| f64::from(point[axis]))
                .reduce(f64::max)
                .unwrap(),
            prepared.report.bounds.max[axis],
            1e-5,
        );
    }

    let mut bytes = Vec::new();
    prepared
        .export(PrintExportFormat::ThreeMf, &mut bytes)
        .unwrap();
    let mut repeat = Vec::new();
    prepared
        .export(PrintExportFormat::ThreeMf, &mut repeat)
        .unwrap();
    assert_eq!(bytes, repeat);
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 3);
    let mut read = |name| {
        let mut contents = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut contents)
            .unwrap();
        contents
    };
    let types_xml = read("[Content_Types].xml");
    let types = roxmltree::Document::parse(&types_xml).unwrap();
    assert!(types.descendants().any(|node| node.attribute("ContentType")
        == Some("application/vnd.ms-package.3dmanufacturing-3dmodel+xml")));
    let rel_xml = read("_rels/.rels");
    let rel = roxmltree::Document::parse(&rel_xml).unwrap();
    let target = rel
        .root_element()
        .first_element_child()
        .unwrap()
        .attribute("Target")
        .unwrap();
    assert_eq!(target, "/3D/3dmodel.model");
    let xml = read(target.trim_start_matches('/'));
    let model = roxmltree::Document::parse(&xml).unwrap();
    let root = model.root_element();
    const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
    assert!(root.has_tag_name((CORE, "model")));
    assert_eq!(root.attribute("unit"), Some("millimeter"));
    let resources: Vec<_> = root
        .descendants()
        .filter(|node| node.has_tag_name((CORE, "object")))
        .collect();
    assert_eq!(resources.len(), meshes.len() + 1);
    for (resource, expected) in resources.iter().zip(&meshes) {
        assert_eq!(resource.attribute("name"), Some(expected.name));
        let vertices: Vec<Point> = resource
            .descendants()
            .filter(|node| node.has_tag_name((CORE, "vertex")))
            .map(|node| ["x", "y", "z"].map(|axis| node.attribute(axis).unwrap().parse().unwrap()))
            .collect();
        let triangles: Vec<_> = resource
            .descendants()
            .filter(|node| node.has_tag_name((CORE, "triangle")))
            .map(|node| {
                ["v1", "v2", "v3"]
                    .map(|field| vertices[node.attribute(field).unwrap().parse::<usize>().unwrap()])
            })
            .collect();
        assert_eq!(triangles, expected.triangles);
    }
    let components = resources.last().unwrap();
    let references: Vec<_> = components
        .descendants()
        .filter(|node| node.has_tag_name((CORE, "component")))
        .map(|node| node.attribute("objectid").unwrap())
        .collect();
    assert_eq!(references, ["1", "2", "3"]);
    let build = root
        .descendants()
        .find(|node| node.has_tag_name((CORE, "item")))
        .unwrap();
    assert_eq!(build.attribute("objectid"), components.attribute("id"));
}

#[test]
fn placed_3mf_rejects_open_and_multi_shell_named_meshes() {
    let cube = cuboid([0.0; 3], [20.0; 3]);
    let other = cuboid([30.0, 0.0, 0.0], [40.0, 20.0, 20.0]);
    let compound = [cube, other].concat();
    for triangles in [&cube[1..], &compound] {
        let prepared =
            prepare_print_meshes(&[named("Invalid", triangles)], no_fins(Rotation::ZERO)).unwrap();
        let mut output = Vec::new();
        assert_eq!(
            prepared
                .export(PrintExportFormat::ThreeMf, &mut output)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(output.is_empty());
    }
}

fn assert_closed(mesh: &PlacedMesh) {
    let mut edges = std::collections::BTreeMap::<_, (usize, i32)>::new();
    let mut signed_volume = 0.0;
    for &[a, b, c] in &mesh.triangles {
        let [x, y, z] = a;
        signed_volume += (x * (b[1] * c[2] - b[2] * c[1])
            + y * (b[2] * c[0] - b[0] * c[2])
            + z * (b[0] * c[1] - b[1] * c[0]))
            / 6.0;
        let [a, b, c] = [a, b, c].map(|point| {
            point.map(|component| {
                if component == 0.0 {
                    0
                } else {
                    component.to_bits()
                }
            })
        });
        for (start, end) in [(a, b), (b, c), (c, a)] {
            let edge = edges.entry((start.min(end), start.max(end))).or_default();
            edge.0 += 1;
            edge.1 += if start < end { 1 } else { -1 };
        }
    }
    assert!(signed_volume > 0.0);
    assert!(edges.values().all(|use_count| *use_count == (2, 0)));
}
