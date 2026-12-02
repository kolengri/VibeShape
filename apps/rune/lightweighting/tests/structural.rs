#![cfg(feature = "structural")]

use std::ops::ControlFlow;

use vibeshape_lightweighting::{TriangleMesh, structural::*};

fn box_mesh(spans: [f64; 3]) -> TriangleMesh {
    TriangleMesh {
        vertices: (0..8)
            .map(|id| {
                std::array::from_fn(|axis| {
                    let from_center = if id & (1 << (2 - axis)) == 0 {
                        -0.5
                    } else {
                        0.5
                    };
                    spans[axis] * from_center
                })
            })
            .collect(),
        triangles: vec![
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
        ],
    }
}

fn request(spans: [f64; 3]) -> StructuralSettings {
    let [x, y, z] = spans.map(|side| side * 0.5);
    StructuralSettings {
        material: StructuralMaterial {
            young_modulus_mpa: 1000.0,
            poisson_ratio: 0.0,
            yield_strength_mpa: 100.0,
            density_kg_m3: 1000.0,
        },
        safety_factor: 2.0,
        max_displacement_mm: 1.0,
        cell_size_mm: 1.0,
        supports: vec![StructuralRegion::Box(StructuralBox {
            min: [-x, -y, -z],
            max: [-x, y, z],
        })],
        load_cases: vec![StructuralLoadCase {
            name: "axial".into(),
            loads: vec![StructuralLoad {
                region: StructuralRegion::Box(StructuralBox {
                    min: [x, -y, -z],
                    max: [x, y, z],
                }),
                force_n: [10.0, 0.0, 0.0],
            }],
        }],
        preserve_regions: Vec::new(),
        obstacle_regions: Vec::new(),
        max_iterations: 0,
        objective: StructuralObjective::MinimizeMass,
        relative_performance: None,
        fdm: None,
        algorithm: None,
        voxel_grid_origin_mm: None,
        include_voxel_grid: true,
    }
}

fn compare(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 1e-8 * expected.abs().max(1.0),
        "{actual:.12} vs {expected:.12}"
    );
}

#[test]
fn matches_the_analytical_and_pinned_legacy_axial_beam() {
    let spans = [10.0, 2.0, 2.0];
    let req = request(spans);
    let result = optimize_structural(&box_mesh(spans), &req).unwrap();
    assert_eq!(result.initial_cell_count, 40);
    assert_eq!(result.final_cell_count, 40);
    assert_eq!(result.evaluations, 2);
    assert_eq!(result.optimized, result.baseline);
    let case = &result.optimized.cases[0];
    compare(case.max_von_mises_mpa, 2.5);
    compare(case.max_displacement_mm, 0.025);
    compare(case.compliance_n_mm, 0.25);
    compare(case.safety_factor, 40.0);
    compare(result.optimized.mass_kg, 0.00004);
    assert!(case.equilibrium.residual_norm_n <= case.equilibrium.residual_limit_n);
    assert_eq!(result.termination, StructuralTermination::IterationLimit);
    assert_eq!(result.voxel_grid.unwrap().occupied_cells.len(), 40);
}

fn mixed() -> (TriangleMesh, StructuralSettings) {
    let spans = [12.0, 4.0, 3.0];
    let mut settings = request(spans);
    settings.material.poisson_ratio = 0.3;
    settings.load_cases[0].name = "combined".into();
    settings.load_cases[0].loads[0].force_n = [3.0, 0.8, -1.6];
    let mut term = settings.load_cases[0].loads[0].clone();
    term.force_n = [0.4, -0.5, 0.9];
    settings.load_cases.push(StructuralLoadCase {
        name: "second".into(),
        loads: vec![term],
    });
    (box_mesh(spans), settings)
}

#[test]
fn matches_pinned_legacy_multicase_greedy_search_and_keepout_baseline() {
    let (mesh, mut settings) = mixed();
    settings.max_iterations = 8;
    settings.objective = StructuralObjective::MaximizeStiffness {
        retained_mass_fraction: 0.92,
    };
    let result = optimize_structural(&mesh, &settings).unwrap();
    eprintln!("Target {:?}", result.optimized);
    assert_eq!(result.initial_cell_count, 144);
    assert_eq!(result.target_cell_count, Some(133));
    assert_eq!(result.final_cell_count, 138);
    assert_eq!(
        result.termination,
        StructuralTermination::ConstraintsOrTopology
    );
    compare(
        result.baseline.cases[0].max_von_mises_mpa,
        4.0198531664486215,
    );
    compare(
        result.baseline.cases[0].max_displacement_mm,
        0.10605152734427274,
    );
    compare(
        result.baseline.cases[0].compliance_n_mm,
        0.18906439898106778,
    );
    compare(
        result.baseline.cases[1].max_von_mises_mpa,
        2.2135159291837607,
    );
    compare(
        result.baseline.cases[1].compliance_n_mm,
        0.058908295035731126,
    );
    compare(
        result.optimized.cases[0].max_von_mises_mpa,
        4.019833554492088,
    );
    compare(
        result.optimized.cases[0].compliance_n_mm,
        0.19063115240140163,
    );
    compare(
        result.optimized.cases[1].max_von_mises_mpa,
        2.2135199627206847,
    );
    compare(
        result.optimized.cases[1].compliance_n_mm,
        0.06106061963390105,
    );

    settings.obstacle_regions = vec![StructuralBox {
        min: [0.25, 0.25, 0.75],
        max: [0.75, 0.75, 1.25],
    }];
    let result = optimize_structural(&mesh, &settings).unwrap();
    eprintln!("Keep-out {:?}", result.optimized);
    assert_eq!(result.initial_cell_count, 143);
    assert_eq!(result.final_cell_count, 137);
    compare(
        result.baseline.cases[0].compliance_n_mm,
        0.19120498420686963,
    );
    compare(
        result.optimized.cases[0].compliance_n_mm,
        0.19276191549250574,
    );
    compare(
        result.optimized.cases[1].compliance_n_mm,
        0.06143870947176107,
    );
    assert!(
        !result
            .voxel_grid
            .unwrap()
            .occupied_cells
            .contains(&[6, 2, 2])
    );
}

#[test]
fn maps_selected_source_triangles_and_applies_compound_traction() {
    let (mesh, mut settings) = mixed();
    settings.supports = vec![StructuralRegion::Surface {
        triangle_indices: vec![0, 1],
        depth_mm: 0.25,
    }];
    settings.load_cases.truncate(1);
    let region = StructuralRegion::Surface {
        triangle_indices: vec![2, 3],
        depth_mm: 0.25,
    };
    settings.load_cases[0].loads = vec![
        StructuralLoad {
            region: region.clone(),
            force_n: [3.0, 0.0, 0.0],
        },
        StructuralLoad {
            region,
            force_n: [0.0, 0.8, -1.6],
        },
    ];
    let result = optimize_structural(&mesh, &settings).unwrap();
    compare(
        result.optimized.cases[0].compliance_n_mm,
        0.18906439898106778,
    );
    compare(
        result.optimized.cases[0].max_von_mises_mpa,
        4.0198531664486215,
    );
    assert_eq!(result.final_cell_count, 144);
    settings.obstacle_regions = vec![StructuralBox {
        min: [-6.0, -0.5, -0.5],
        max: [-5.0, 0.5, 0.5],
    }];
    assert_eq!(
        optimize_structural(&mesh, &settings).unwrap_err().code,
        StructuralErrorCode::InvalidInput
    );
}

#[test]
fn cancels_the_iterative_fem_solve() {
    let (mesh, settings) = mixed();
    let error = optimize_structural_with_progress(&mesh, &settings, |event| {
        if event.phase == StructuralPhase::Baseline && event.total > 1000 && event.completed == 4 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .unwrap_err();
    assert_eq!(error.code, StructuralErrorCode::Cancelled);
}

#[test]
fn study_keeps_order_ranks_worst_case_and_records_failed_scenarios() {
    let (mesh, mut analysis) = mixed();
    analysis.max_iterations = 0;
    let input = StudySettings {
        materials: vec![
            StudyMaterial {
                id: " light ".into(),
                name: " Light ".into(),
                material: analysis.material,
            },
            StudyMaterial {
                id: "heavy".into(),
                name: "Heavy".into(),
                material: StructuralMaterial {
                    density_kg_m3: 3000.0,
                    ..analysis.material
                },
            },
            StudyMaterial {
                id: "weak".into(),
                name: "Weak".into(),
                material: StructuralMaterial {
                    yield_strength_mpa: 0.1,
                    ..analysis.material
                },
            },
        ],
        retained_mass_fractions: vec![0.92, 1.0],
        analysis,
    };
    let original = input.clone();
    let mut stages = Vec::new();
    let result = generate_structural_designs_with_progress(&mesh, &input, |event| {
        if matches!(event.stage, StudyStage::Preparing | StudyStage::Complete) {
            stages.push((event.scenario.id, event.completed, event.total, event.stage));
        }
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(input, original);
    assert_eq!(result.candidates.len(), 4);
    assert!(
        result.candidates[..2]
            .iter()
            .all(|candidate| candidate.pareto)
    );
    assert!(
        result.candidates[2..]
            .iter()
            .all(|candidate| !candidate.pareto)
    );
    assert_eq!(result.candidates[0].scenario.material_id, "light");
    assert_eq!(
        result.candidates[1].duplicate_of.as_deref(),
        Some("material-1-target-1")
    );
    assert_eq!(
        result.candidates[3].duplicate_of.as_deref(),
        Some("material-2-target-1")
    );
    assert!(result.candidates[2].duplicate_of.is_none());
    assert_eq!(result.failures.len(), 2);
    assert!(
        result
            .failures
            .iter()
            .all(|failure| failure.error.code == StructuralErrorCode::InfeasibleBaseline)
    );
    assert_eq!(result.failures[1].scenario.id, "material-3-target-2");
    assert_eq!(stages.len(), 12);
    for (index, events) in stages.as_slice().as_chunks::<2>().0.iter().enumerate() {
        assert_eq!(events[0].0, events[1].0);
        assert_eq!((events[0].1, events[1].1), (index, index + 1));
        assert_eq!(events[0].2, 6);
        assert_eq!(events[0].3, StudyStage::Preparing);
        assert_eq!(events[1].3, StudyStage::Complete);
    }
    let error = generate_structural_designs_with_progress(&mesh, &input, |event| {
        if event.stage == StudyStage::Complete {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .unwrap_err();
    assert_eq!(error.code, StructuralErrorCode::Cancelled);
}

#[test]
fn matches_reference_fdm_axes_and_rejects_thin_baselines() {
    let source = box_mesh([2.0; 3]);
    let mut settings = request([2.0; 3]);
    for (direction, plate) in [
        (BuildDirection::PositiveX, -1.0),
        (BuildDirection::NegativeX, 1.0),
        (BuildDirection::PositiveY, -1.0),
        (BuildDirection::NegativeY, 1.0),
        (BuildDirection::PositiveZ, -1.0),
        (BuildDirection::NegativeZ, 1.0),
    ] {
        settings.fdm = Some(FdmSettings {
            build_direction: direction,
            support_mode: SupportMode::Forbidden,
            ..FdmSettings::default()
        });
        let result = optimize_structural(&source, &settings).unwrap();
        let fdm = result.fdm.unwrap();
        assert_eq!(fdm.minimum_feature_cube_cells, 2);
        compare(fdm.horizontal_reach_mm, 0.2);
        compare(fdm.build_plate_coordinate_mm, plate);
        for metrics in [fdm.baseline, fdm.optimized] {
            assert_eq!(
                metrics,
                FdmMetrics {
                    unsupported_area_mm2: 0.0,
                    requires_supports: false,
                    min_feature_size_bound_mm: 2.0,
                    build_height_mm: 2.0,
                }
            );
        }
    }

    for spans in [[4.0, 1.0, 4.0], [10.0, 1.0, 1.0]] {
        let mut settings = request(spans);
        settings.fdm = Some(FdmSettings::default());
        let error = optimize_structural(&box_mesh(spans), &settings).unwrap_err();
        assert_eq!(error.code, StructuralErrorCode::InfeasibleBaseline);
        assert!(error.message.contains("minimum-feature coverage"));
    }
}

fn captured_l_shape() -> TriangleMesh {
    let cubes = [[0_i32, 0, 0], [0, 0, 1], [1, 0, 1]];
    let source = box_mesh([1.0; 3]);
    let mut triangles = Vec::new();
    for cell in cubes {
        for triangle in &source.triangles {
            let points = triangle.map(|index| source.vertices[index as usize]);
            let axis = (0..3)
                .find(|&axis| {
                    points[0][axis] == points[1][axis] && points[0][axis] == points[2][axis]
                })
                .unwrap();
            let mut neighbor = cell;
            neighbor[axis] += if points[0][axis] < 0.0 { -1 } else { 1 };
            if !cubes.contains(&neighbor) {
                triangles.push(points.map(|point| {
                    std::array::from_fn(|i| {
                        point[i] + f64::from(cell[i]) + if i == 1 { 0.0 } else { -0.5 }
                    })
                }));
            }
        }
    }
    TriangleMesh::from_triangles(&triangles).unwrap()
}

#[test]
fn matches_reference_overhang_and_support_policy() {
    let source = captured_l_shape();
    let mut settings = request([2.0, 1.0, 2.0]);
    settings.load_cases[0].loads[0].force_n = [1.0, 0.0, 0.0];
    let permissive = FdmSettings {
        min_feature_size_mm: 1.0,
        ..FdmSettings::default()
    };
    settings.fdm = Some(permissive);
    let allowed = optimize_structural(&source, &settings)
        .unwrap()
        .fdm
        .unwrap();
    let measured = allowed.optimized.unsupported_area_mm2;
    compare(measured, 1.0 - 0.2 / std::f64::consts::SQRT_2);
    assert!(allowed.optimized.requires_supports);
    assert_eq!(allowed.baseline, allowed.optimized);

    let support_free = FdmSettings {
        support_mode: SupportMode::Forbidden,
        ..permissive
    };
    settings.fdm = Some(support_free);
    assert_eq!(
        optimize_structural(&source, &settings).unwrap_err().code,
        StructuralErrorCode::InfeasibleBaseline
    );
    settings.fdm = Some(FdmSettings {
        build_direction: BuildDirection::NegativeZ,
        ..support_free
    });
    let flipped = optimize_structural(&source, &settings)
        .unwrap()
        .fdm
        .unwrap();
    assert_eq!(flipped.optimized.unsupported_area_mm2, 0.0);

    settings.fdm = Some(FdmSettings {
        max_overhang_angle_deg: 0.0,
        ..permissive
    });
    let zero = optimize_structural(&source, &settings)
        .unwrap()
        .fdm
        .unwrap();
    assert_eq!(zero.optimized.unsupported_area_mm2, 1.0);
}

#[test]
fn matches_reference_float32_minimum_feature_and_layer_height() {
    let spans = [10.0, 2.0, 2.0];
    let mut source = box_mesh(spans);
    let mut settings = request(spans);
    let move_point = |point: &mut [f64; 3]| {
        for (i, value) in point.iter_mut().enumerate() {
            *value += 0.1 + spans[i] * 0.5;
        }
    };
    source.vertices.iter_mut().for_each(move_point);
    for region in [
        &mut settings.supports[0],
        &mut settings.load_cases[0].loads[0].region,
    ] {
        let StructuralRegion::Box(region) = region else {
            panic!("Expected a box")
        };
        move_point(&mut region.min);
        move_point(&mut region.max);
    }
    let defaults = FdmSettings {
        min_feature_size_mm: 1.0,
        ..FdmSettings::default()
    };
    settings.fdm = Some(defaults);
    let fdm = optimize_structural(&source, &settings)
        .unwrap()
        .fdm
        .unwrap();
    assert_eq!(fdm.minimum_feature_cube_cells, 2);
    assert!(fdm.optimized.min_feature_size_bound_mm >= 1.0);
    settings.fdm = Some(FdmSettings {
        min_feature_size_mm: 0.999999,
        ..defaults
    });
    let fdm = optimize_structural(&source, &settings)
        .unwrap()
        .fdm
        .unwrap();
    assert_eq!(fdm.minimum_feature_cube_cells, 1);
    assert!((0.999999..1.0).contains(&fdm.optimized.min_feature_size_bound_mm));
    settings.fdm = Some(FdmSettings {
        layer_height_mm: 1.0,
        ..defaults
    });
    let error = optimize_structural(&source, &settings).unwrap_err();
    assert_eq!(error.code, StructuralErrorCode::InvalidInput);
    assert!(error.message.contains("float32 build-axis slice"));
}

fn implicit_case(spans: [f64; 3], axial: f64, bending: f64) -> (TriangleMesh, StructuralSettings) {
    let source = box_mesh(spans);
    let mut settings = request(spans);
    settings.max_iterations = 6;
    settings.load_cases[0].loads[0].force_n = [axial, 0.0, 0.0];
    let load = StructuralLoad {
        region: settings.load_cases[0].loads[0].region.clone(),
        force_n: [0.0, 0.0, bending],
    };
    settings.load_cases.push(StructuralLoadCase {
        name: "bending".into(),
        loads: vec![load],
    });
    (source, settings)
}

#[test]
fn matches_pinned_simp_projection_and_protected_budget_fallback() {
    let (source, mut settings) = implicit_case([10.0, 2.0, 2.0], 1.0, 0.1);
    let simp = SimpSettings {
        volume_fraction: 0.8,
        filter_radius_mm: 1.5,
        penalty: 3.0,
    };
    settings.algorithm = Some(StructuralAlgorithm::Simp(simp));
    let result = optimize_structural(&source, &settings).unwrap();
    let Some(AlgorithmEvidence::Simp(evidence)) = result.algorithm.as_ref() else {
        panic!("Expected SIMP evidence")
    };
    eprintln!(
        "SIMP cells {}, passes {}, change {}, compliances {:?}",
        result.final_cell_count,
        evidence.projection_evaluations,
        evidence.max_density_change,
        result
            .optimized
            .cases
            .iter()
            .map(|case| case.compliance_n_mm)
            .collect::<Vec<_>>()
    );
    assert_eq!(evidence.density_iterations, 6);
    assert_eq!(evidence.target_cell_count, 32);
    assert_eq!(evidence.achieved_cell_count, 38);
    assert_eq!(evidence.projection_evaluations, 5);
    compare(evidence.max_density_change, 0.09706369194228581);
    compare(
        result.optimized.cases[0].compliance_n_mm,
        0.0044001735868653465,
    );
    compare(
        result.optimized.cases[1].compliance_n_mm,
        0.002412969270841531,
    );
    assert_eq!(result.evaluations, 13);

    settings
        .preserve_regions
        .push(StructuralRegion::Box(StructuralBox {
            min: [-5.0, -1.0, -1.0],
            max: [5.0, 1.0, 1.0],
        }));
    let protected = optimize_structural(&source, &settings).unwrap();
    let Some(AlgorithmEvidence::Simp(evidence)) = protected.algorithm else {
        panic!("Expected SIMP evidence")
    };
    assert_eq!(evidence.density_iterations, 0);
    assert_eq!(evidence.achieved_cell_count, 40);
    assert!(
        protected
            .warnings
            .iter()
            .any(|message| message.contains("adjustable density budget"))
    );
    assert_eq!(protected.baseline, protected.optimized);

    settings.objective = StructuralObjective::MaximizeStiffness {
        retained_mass_fraction: 0.9,
    };
    assert_eq!(
        optimize_structural(&source, &settings).unwrap_err().code,
        StructuralErrorCode::InvalidInput
    );
}

#[test]
fn matches_pinned_adaptive_fields_cells_and_verified_geometry() {
    use vibeshape_lightweighting::QuickCell::{Gyroid, SchwarzD, SchwarzP};
    let (source, mut settings) = implicit_case([10.0, 8.0, 8.0], 0.01, 1.0);
    for (lattice, field, skin, cells, passes, wall, compliance) in [
        (
            Gyroid,
            GradingField::StrainEnergy,
            0.0,
            542,
            2,
            2.019926188920594,
            0.0022892213504557353,
        ),
        (
            SchwarzP,
            GradingField::StrainEnergy,
            0.0,
            451,
            2,
            2.019926188920594,
            0.00665489258154717,
        ),
        (
            SchwarzD,
            GradingField::StrainEnergy,
            0.0,
            630,
            6,
            2.019926188920594,
            0.001369003111202239,
        ),
        (
            SchwarzP,
            GradingField::VonMises,
            0.0,
            369,
            1,
            2.176432927045463,
            0.021567143902095857,
        ),
        (
            Gyroid,
            GradingField::StrainEnergy,
            1.0,
            604,
            2,
            2.019926188920594,
            0.001436555744001111,
        ),
    ] {
        settings.algorithm = Some(StructuralAlgorithm::AdaptiveLattice(
            AdaptiveLatticeSettings {
                lattice,
                cell_period_mm: 12.0,
                min_wall_thickness_mm: 2.0,
                max_wall_thickness_mm: 3.0,
                skin_thickness_mm: skin,
                field,
                gamma: 1.0,
            },
        ));
        let output = optimize_structural(&source, &settings).unwrap();
        let Some(AlgorithmEvidence::AdaptiveLattice(evidence)) = output.algorithm else {
            panic!("Expected adaptive lattice evidence")
        };
        eprintln!(
            "{lattice:?}/{field:?}/{skin} cells {}, passes {}, minimum wall {}, bending compliance {}",
            output.final_cell_count,
            evidence.threshold_passes,
            evidence.requested_wall_min_mm,
            output.optimized.cases[1].compliance_n_mm
        );
        assert_eq!(output.initial_cell_count, 640);
        assert_eq!(
            output.final_cell_count, cells,
            "{lattice:?}/{field:?}/{skin}"
        );
        assert_eq!(evidence.threshold_passes, passes);
        assert_eq!(evidence.minimum_feature_size_bound_mm, 2.0);
        compare(evidence.requested_wall_min_mm, wall);
        compare(output.optimized.cases[1].compliance_n_mm, compliance);
        assert!(
            output
                .optimized
                .cases
                .iter()
                .all(|case| case.equilibrium.residual_norm_n <= case.equilibrium.residual_limit_n)
        );
    }
}

#[test]
fn generative_study_keeps_simp_targets_in_sync() {
    let (source, mut analysis) = implicit_case([10.0, 2.0, 2.0], 1.0, 0.1);
    analysis.max_iterations = 0;
    analysis.algorithm = Some(StructuralAlgorithm::Simp(SimpSettings {
        volume_fraction: 0.8,
        filter_radius_mm: 1.5,
        penalty: 3.0,
    }));
    let original = analysis.clone();
    let output = generate_structural_designs(
        &source,
        &StudySettings {
            materials: vec![StudyMaterial {
                id: "sample".into(),
                name: "Sample".into(),
                material: analysis.material,
            }],
            retained_mass_fractions: vec![0.9, 1.0],
            analysis,
        },
    )
    .unwrap();
    assert!(output.failures.is_empty());
    assert_eq!(output.candidates.len(), 2);
    for (candidate, fraction) in output.candidates.iter().zip([0.9, 1.0]) {
        let Some(StructuralAlgorithm::Simp(simp)) = candidate.input.algorithm else {
            panic!("Expected SIMP settings")
        };
        let Some(AlgorithmEvidence::Simp(evidence)) = &candidate.result.algorithm else {
            panic!("Expected SIMP evidence")
        };
        assert_eq!(simp.volume_fraction, fraction);
        assert_eq!(evidence.settings.volume_fraction, fraction);
    }
    assert!(
        matches!(original.algorithm, Some(StructuralAlgorithm::Simp(simp)) if simp.volume_fraction == 0.8)
    );
}

#[test]
fn cancels_simp_during_density_solve_without_publishing_a_projection() {
    let (source, mut settings) = implicit_case([10.0, 2.0, 2.0], 1.0, 0.1);
    settings.algorithm = Some(StructuralAlgorithm::Simp(SimpSettings {
        volume_fraction: 0.8,
        filter_radius_mm: 1.5,
        penalty: 3.0,
    }));
    let error = optimize_structural_with_progress(&source, &settings, |event| {
        if event.phase == StructuralPhase::Density && event.completed == 4 && event.total > 40 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
    .unwrap_err();
    assert_eq!(error.code, StructuralErrorCode::Cancelled);
}

#[test]
fn matches_reference_fdm_policy_changes_to_accepted_removal() {
    let spans = [10.0, 2.0, 2.0];
    let source = box_mesh(spans);
    let mut settings = request(spans);
    settings.max_iterations = 4;
    settings.load_cases[0].loads[0].force_n = [1.0, 0.0, 0.0];
    settings.objective = StructuralObjective::MaximizeStiffness {
        retained_mass_fraction: 0.95,
    };
    let allowed = FdmSettings {
        build_direction: BuildDirection::PositiveX,
        min_feature_size_mm: 1.0,
        ..FdmSettings::default()
    };
    settings.fdm = Some(allowed);
    let result = optimize_structural(&source, &settings).unwrap();
    assert_eq!(result.final_cell_count, 38);
    let proof = result.fdm.unwrap();
    assert!(!proof.baseline.requires_supports);
    assert!(proof.optimized.requires_supports);

    settings.fdm = Some(FdmSettings {
        support_mode: SupportMode::Forbidden,
        ..allowed
    });
    let result = optimize_structural(&source, &settings).unwrap();
    assert_eq!(result.final_cell_count, 40);
    assert_eq!(
        result.termination,
        StructuralTermination::ConstraintsOrTopology
    );
    assert!(!result.fdm.unwrap().optimized.requires_supports);

    settings.fdm = Some(FdmSettings::default());
    let result = optimize_structural(&source, &settings).unwrap();
    assert_eq!(result.final_cell_count, 40);
    assert_eq!(result.fdm.unwrap().optimized.min_feature_size_bound_mm, 2.0);
}
