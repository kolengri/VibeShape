use std::collections::{BTreeMap, HashMap};
#[cfg(not(target_family = "wasm"))]
use std::fs;
use std::io::Cursor;

use ruststep::ast::{EntityInstance, Name, Parameter};
use truck_modeling::{Curve, InnerSpace, Surface};

use super::*;
use crate::mesh_export::triangle_normal;

const RECTANGLE: [[f64; 2]; 4] = [[2.5, -3.25], [9.75, -3.25], [9.75, 0.25], [2.5, 0.25]];

#[test]
fn sweeps_rectangles_of_different_dimensions_and_windings() {
    for (width, depth, height) in [(7.25, 3.5, 2.75), (400.0, 0.025, -8.0), (0.25, 50.0, 10.0)] {
        let [x, y] = RECTANGLE[0];
        let rectangle = [
            [x, y],
            [x + width, y],
            [x + width, y + depth],
            [x, y + depth],
        ];
        for profile in [
            rectangle,
            [rectangle[0], rectangle[3], rectangle[2], rectangle[1]],
        ] {
            let solid = extrude(&profile, height).unwrap();
            assert_prism(&solid, 4, width * depth * height.abs());
            assert_eq!(solid.triangles().len(), 12);
            assert_bounds(
                solid.triangles().iter().flatten().copied(),
                [x, y, height.min(0.0)],
                [x + width, y + depth, height.max(0.0)],
            );
        }
    }
}

#[test]
fn tessellates_a_concave_closed_profile_with_a_collinear_vertex() {
    let profile = [
        [0.25, 0.125],
        [4.25, 1.125],
        [8.25, 2.125],
        [7.25, 6.125],
        [3.75, 3.75],
        [-0.75, 4.125],
        [0.25, 0.125],
    ];
    let solid = extrude(&profile, -2.0).unwrap();
    assert_prism(&solid, 6, 56.0);
}

#[test]
fn respects_modeling_bounds_and_retains_small_translated_details() {
    let x = MAX_COORDINATE_MM;
    let rectangle = [
        [x - 3e-6, -x],
        [x, -x],
        [x, -x + 4e-6],
        [x - 3e-6, -x + 4e-6],
    ];
    let width = rectangle[1][0] - rectangle[0][0];
    let depth = rectangle[2][1] - rectangle[1][1];
    let solid = extrude(&rectangle, MIN_FEATURE_MM).unwrap();
    assert_prism(&solid, 4, width * depth * MIN_FEATURE_MM);

    let square = [[0.0, 0.0], [1e-6, 0.0], [1e-6, 1e-6], [0.0, 1e-6]];
    let solid = extrude(&square, MAX_COORDINATE_MM).unwrap();
    assert_prism(&solid, 4, 1e-6);
}

#[test]
fn rejects_invalid_profiles_and_heights_before_sweeping() {
    use GeometryError::*;

    for height in [0.0, -0.0, f64::INFINITY, f64::NAN, 1e-7, -1_000_001.0] {
        assert_eq!(extrude(&RECTANGLE, height).unwrap_err(), InvalidHeight);
    }
    let cases: &[(&[[f64; 2]], GeometryError)] = &[
        (&[], TooFewVertices),
        (&[[0.0, 0.0], [1.0, 0.0], [0.0, 0.0]], TooFewVertices),
        (
            &[[0.0, 0.0], [f64::NAN, 0.0], [0.0, 1.0]],
            NonFiniteCoordinate,
        ),
        (
            &[[0.0, 0.0], [1.0, 0.0], [0.0, f64::INFINITY]],
            NonFiniteCoordinate,
        ),
        (
            &[[0.0, 0.0], [1e100, 0.0], [0.0, 1.0]],
            CoordinateOutOfRange,
        ),
        (
            &[[0.0, 0.0], [1.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            DegenerateEdge,
        ),
        (
            &[[0.0, 0.0], [3.0, 0.0], [2.0, 0.0], [0.0, 1.0]],
            NonSimpleProfile,
        ),
        (&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]], NonSimpleProfile),
        (
            &[[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [3.0, 0.0]],
            NonSimpleProfile,
        ),
        (
            &[[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [2.0, 0.0], [0.0, 3.0]],
            NonSimpleProfile,
        ),
        (
            &[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 0.0], [0.0, 2.0]],
            NonSimpleProfile,
        ),
        (&[[0.0, 0.0], [1e-8, 0.0], [0.0, 1.0]], BelowResolution),
        (&[[0.0, 0.0], [2.0, 0.0], [1.0, 1e-8]], BelowResolution),
    ];
    for &(profile, expected) in cases {
        assert_eq!(extrude(profile, 1.0).unwrap_err(), expected, "{profile:?}");
    }
}

#[test]
fn exports_an_analytic_step_brep_with_millimeter_dimensions() {
    let solid = extrude(&RECTANGLE, -2.75).unwrap();
    let mut bytes = Vec::new();
    solid.export(ExportFormat::Step, &mut bytes).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let step = ruststep::parser::parse(&text).unwrap();
    assert!(text.contains("FILE_SCHEMA(('AUTOMOTIVE_DESIGN'))"));
    assert!(text.contains("SI_UNIT(.MILLI.,.METRE.)"));
    assert!(text.contains("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.0E-6),"));
    assert_eq!(step.data.len(), 1);
    let records: HashMap<_, _> = step.data[0]
        .entities
        .iter()
        .filter_map(|entity| match entity {
            EntityInstance::Simple { id, record } => Some((*id, record)),
            _ => None,
        })
        .collect();
    for (name, count) in [
        ("MANIFOLD_SOLID_BREP", 1),
        ("CLOSED_SHELL", 1),
        ("ADVANCED_FACE", 6),
        ("FACE_OUTER_BOUND", 6),
        ("PLANE", 6),
        ("LINE", 12),
        ("EDGE_CURVE", 12),
        ("VERTEX_POINT", 8),
    ] {
        assert_eq!(
            records
                .values()
                .filter(|record| record.name == name)
                .count(),
            count,
            "{name}"
        );
    }
    let points = records
        .values()
        .filter(|record| record.name == "VERTEX_POINT")
        .map(|record| {
            let Parameter::List(vertex) = &record.parameter else {
                panic!("expected vertex fields")
            };
            let Parameter::Ref(Name::Entity(point_id)) = vertex[1] else {
                panic!("expected point reference")
            };
            let point = records[&point_id];
            assert_eq!(point.name, "CARTESIAN_POINT");
            let Parameter::List(fields) = &point.parameter else {
                panic!("expected point fields")
            };
            let Parameter::List(coordinates) = &fields[1] else {
                panic!("expected point coordinates")
            };
            assert_eq!(coordinates.len(), 3);
            std::array::from_fn(|axis| match coordinates[axis] {
                Parameter::Real(value) => value,
                ref value => panic!("expected a real coordinate, got {value:?}"),
            })
        });
    assert_bounds(points, [2.5, -3.25, -2.75], [9.75, 0.25, 0.0]);
}

#[test]
fn exports_stl_with_a_closed_outward_mesh() {
    let solid = extrude(&RECTANGLE, 2.75).unwrap();
    let mut bytes = Vec::new();
    solid.export(ExportFormat::Stl, &mut bytes).unwrap();
    let mesh = stl_io::read_stl(&mut Cursor::new(bytes)).unwrap();
    mesh.validate().unwrap();
    assert_eq!(mesh.vertices.len(), 8);
    assert_eq!(mesh.faces.len(), 12);
    let as_f64 = |point: stl_io::Vertex| [point[0] as f64, point[1] as f64, point[2] as f64];
    let triangles = mesh.faces.iter().map(|face| {
        let triangle = face.vertices.map(|index| as_f64(mesh.vertices[index]));
        assert_eq!(triangle_normal(&triangle).unwrap(), as_f64(face.normal));
        triangle
    });
    let triangles: Vec<_> = triangles.collect();
    assert_bounds(
        triangles.iter().flatten().copied(),
        [2.5, -3.25, 0.0],
        [9.75, 0.25, 2.75],
    );
    assert_volume(signed_mesh_volume(&triangles), solid.volume());
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn failed_encoding_leaves_the_previous_file_and_cleans_up() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("prism.step");
    fs::write(&path, b"previous export").unwrap();
    let error = write_export(&path, |writer| {
        writer.write_all(b"partial output")?;
        writer.flush()?;
        Err(io::Error::other("encoder failed"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "encoder failed");
    assert_eq!(fs::read(path).unwrap(), b"previous export");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn failed_persist_leaves_an_existing_directory_and_cleans_up() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("prism.step");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("marker"), b"keep").unwrap();

    let solid = extrude(&RECTANGLE, 1.0).unwrap();
    for format in [
        ExportFormat::Step,
        ExportFormat::Stl,
        ExportFormat::Obj,
        ExportFormat::Glb,
        ExportFormat::ThreeMf,
    ] {
        assert!(solid.export_file(format, &path).is_err());
    }
    assert_eq!(fs::read(path.join("marker")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn file_export_atomically_replaces_an_existing_file_with_writer_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("prism.3mf");
    fs::write(&path, "previous export").unwrap();
    let solid = extrude(&RECTANGLE, 2.75).unwrap();
    let mut bytes = Vec::new();
    solid.export(ExportFormat::ThreeMf, &mut bytes).unwrap();
    solid.export_file(ExportFormat::ThreeMf, &path).unwrap();
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

fn assert_prism(solid: &Solid, sides: usize, volume: f64) {
    assert_eq!(solid.brep.boundaries().len(), 1);
    let shell = &solid.brep.boundaries()[0];
    assert_eq!(shell.shell_condition(), ShellCondition::Closed);
    assert!(shell.is_connected());
    assert!(shell.singular_vertices().is_empty());
    assert!(solid.brep.is_geometric_consistent());
    let compressed = solid.brep.compress();
    let shell = &compressed.boundaries[0];
    assert_eq!(shell.vertices.len(), 2 * sides);
    assert_eq!(shell.edges.len(), 3 * sides);
    assert_eq!(shell.faces.len(), sides + 2);
    assert!(
        shell
            .edges
            .iter()
            .all(|edge| matches!(edge.curve, Curve::Line(_)))
    );
    assert!(
        shell
            .faces
            .iter()
            .all(|face| matches!(face.surface, Surface::Plane(_)))
    );
    assert_volume(solid.volume(), volume);
    assert_volume(signed_mesh_volume(solid.triangles()), volume);
    assert_closed_mesh(solid.triangles());
}

fn assert_closed_mesh(triangles: &[Triangle]) {
    let mut edges = BTreeMap::<_, (usize, i32)>::new();
    let point_key =
        |point: [f64; 3]| point.map(|value| if value == 0.0 { 0 } else { value.to_bits() });
    for &triangle in triangles {
        let keys = triangle.map(point_key);
        for (start, end) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
            let (edge, sense) = if start < end {
                ((start, end), 1)
            } else {
                ((end, start), -1)
            };
            let incidence = edges.entry(edge).or_default();
            incidence.0 += 1;
            incidence.1 += sense;
        }
    }
    for (edge, incidence) in edges {
        assert_eq!(incidence, (2, 0), "unclosed mesh edge {edge:?}");
    }
}

fn signed_mesh_volume(triangles: &[Triangle]) -> f64 {
    let origin = Point3::from(triangles[0][0]);
    triangles
        .iter()
        .map(|triangle| {
            let [a, b, c] = triangle.map(|point| Point3::from(point) - origin);
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

fn assert_volume(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= expected * 1e-9,
        "volume {actual} instead of {expected}"
    );
}

fn assert_bounds(points: impl IntoIterator<Item = [f64; 3]>, minimum: [f64; 3], maximum: [f64; 3]) {
    let mut actual_minimum = [f64::INFINITY; 3];
    let mut actual_maximum = [f64::NEG_INFINITY; 3];
    for point in points {
        for axis in 0..3 {
            actual_minimum[axis] = actual_minimum[axis].min(point[axis]);
            actual_maximum[axis] = actual_maximum[axis].max(point[axis]);
        }
    }
    assert_eq!(actual_minimum, minimum);
    assert_eq!(actual_maximum, maximum);
}
