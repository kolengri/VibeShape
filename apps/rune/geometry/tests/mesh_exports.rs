use std::io::{self, Cursor, Read};

use vibeshape_geometry::{ExportFormat, Solid, Triangle, extrude, mesh_export};

const PROFILE: [[f64; 2]; 4] = [[10.0, 20.0], [14.0, 20.0], [14.0, 23.0], [10.0, 23.0]];
const MODEL_MIN: [f64; 3] = [10.0, 20.0, -2.5];
const MODEL_MAX: [f64; 3] = [14.0, 23.0, 0.0];
const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";

#[test]
fn obj_keeps_z_up_millimeters_and_omits_authored_normals() {
    let solid = prism();
    let mut bytes = Vec::new();
    mesh_export::export(ExportFormat::Obj, solid.triangles(), &mut bytes).unwrap();
    let text = std::str::from_utf8(&bytes).unwrap();
    assert!(text.contains("# Units: millimeters. Axes: right-handed, Z up."));
    let options = tobj::LoadOptions {
        single_index: true,
        triangulate: true,
        ..Default::default()
    };
    let (objects, materials) = tobj::load_obj_buf(&mut Cursor::new(bytes), &options, |_| {
        panic!("a standalone OBJ must not reference external materials");
    })
    .unwrap();
    assert!(materials.unwrap().is_empty());
    assert_eq!(objects.len(), 1);
    let mesh = &objects[0].mesh;
    assert!(mesh.normals.is_empty());
    assert!(mesh.texcoords.is_empty());
    let (positions, trailing) = mesh.positions.as_chunks::<3>();
    let (faces, trailing_indices) = mesh.indices.as_chunks::<3>();
    assert!(trailing.is_empty() && trailing_indices.is_empty());
    assert_mesh(positions, faces, MODEL_MIN, MODEL_MAX, solid.volume());
}

#[test]
fn glb_uses_y_up_meters_float32_bounds_and_implicit_flat_normals() {
    let solid = prism();
    let bytes = encode(&solid, ExportFormat::Glb);
    let u32_at = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    assert_eq!(&bytes[..4], b"glTF");
    assert_eq!(u32_at(4), 2);
    assert_eq!(u32_at(8) as usize, bytes.len());
    let json_length = u32_at(12) as usize;
    assert_eq!(json_length % 4, 0);
    assert_eq!(&bytes[16..20], b"JSON");
    let binary_header = 20 + json_length;
    assert_eq!(&bytes[binary_header + 4..binary_header + 8], b"BIN\0");
    assert_eq!(
        u32_at(binary_header) as usize,
        bytes.len() - binary_header - 8
    );

    let model = gltf::Gltf::from_slice(&bytes).unwrap();
    assert_eq!(model.nodes().count(), 1);
    assert_eq!(model.meshes().count(), 1);
    assert_eq!(model.default_scene().unwrap().nodes().count(), 1);
    let mesh = model.meshes().next().unwrap();
    assert_eq!(mesh.primitives().count(), 1);
    let primitive = mesh.primitives().next().unwrap();
    assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
    let aabb = primitive.bounding_box();
    assert_eq!(aabb.min, [0.01, -0.0025, -0.023]);
    assert_eq!(aabb.max, [0.014, 0.0, -0.02]);
    let reader = primitive.reader(|buffer| {
        assert_eq!(buffer.index(), 0);
        model.blob.as_deref()
    });
    assert!(reader.read_normals().is_none());
    let positions: Vec<_> = reader
        .read_positions()
        .unwrap()
        .map(|point| point.map(f64::from))
        .collect();
    let indices: Vec<_> = reader.read_indices().unwrap().into_u32().collect();
    let (faces, trailing) = indices.as_chunks::<3>();
    assert!(trailing.is_empty());
    assert_mesh(
        &positions,
        faces,
        aabb.min.map(f64::from),
        aabb.max.map(f64::from),
        solid.volume() * 1e-9,
    );
}

#[test]
fn three_mf_has_a_core_print_object_and_required_opc_parts() {
    let solid = prism();
    let bytes = encode(&solid, ExportFormat::ThreeMf);
    assert_eq!(bytes, encode(&solid, ExportFormat::ThreeMf));
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 3);
    let mut read = |name| {
        let mut xml = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        xml
    };

    let content_types_xml = read("[Content_Types].xml");
    let content_types = roxmltree::Document::parse(&content_types_xml).unwrap();
    assert!(content_types.root_element().has_tag_name((
        "http://schemas.openxmlformats.org/package/2006/content-types",
        "Types"
    )));
    let media_types: Vec<_> = content_types
        .root_element()
        .children()
        .filter(roxmltree::Node::is_element)
        .map(|node| {
            (
                node.attribute("Extension").unwrap(),
                node.attribute("ContentType").unwrap(),
            )
        })
        .collect();
    assert_eq!(
        media_types,
        [
            (
                "rels",
                "application/vnd.openxmlformats-package.relationships+xml"
            ),
            (
                "model",
                "application/vnd.ms-package.3dmanufacturing-3dmodel+xml"
            ),
        ]
    );

    let relationships_xml = read("_rels/.rels");
    let relationships = roxmltree::Document::parse(&relationships_xml).unwrap();
    let relationship = relationships.root_element().first_element_child().unwrap();
    assert!(relationship.has_tag_name((
        "http://schemas.openxmlformats.org/package/2006/relationships",
        "Relationship"
    )));
    assert_eq!(
        relationship.attribute("Type"),
        Some("http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel")
    );
    let model_part = relationship.attribute("Target").unwrap();
    assert_eq!(model_part, "/3D/3dmodel.model");

    let model_xml = read(model_part.trim_start_matches('/'));
    let model = roxmltree::Document::parse(&model_xml).unwrap();
    let root = model.root_element();
    assert!(root.has_tag_name((CORE, "model")));
    assert_eq!(root.attribute("unit"), Some("millimeter"));
    let object = only_descendant(root, "object");
    assert_eq!(object.attribute("type"), Some("model"));
    let build = only_descendant(root, "build");
    let item = only_descendant(build, "item");
    assert_eq!(item.attribute("objectid"), object.attribute("id"));
    assert!(item.attribute("transform").is_none());
    assert!(
        !root
            .descendants()
            .any(|node| node.has_tag_name((CORE, "components")))
    );

    let mesh = only_descendant(object, "mesh");
    let points: Vec<_> = mesh
        .descendants()
        .filter(|node| node.has_tag_name((CORE, "vertex")))
        .map(|node| ["x", "y", "z"].map(|axis| node.attribute(axis).unwrap().parse().unwrap()))
        .collect();
    let faces: Vec<_> = mesh
        .descendants()
        .filter(|node| node.has_tag_name((CORE, "triangle")))
        .map(|node| ["v1", "v2", "v3"].map(|index| node.attribute(index).unwrap().parse().unwrap()))
        .collect();
    assert_mesh(&points, &faces, MODEL_MIN, MODEL_MAX, solid.volume());
}

#[test]
fn mesh_export_rejects_invalid_and_open_meshes() {
    let solid = prism();
    let mut inward = solid.triangles().to_vec();
    inward.iter_mut().for_each(|triangle| triangle.swap(1, 2));
    for triangles in [&solid.triangles()[1..], &inward] {
        let error = mesh_export::export(ExportFormat::ThreeMf, triangles, Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
    let error = mesh_export::export(ExportFormat::Step, solid.triangles(), Vec::new()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    let invalid = [[[f64::NAN, 1.0, 2.0], [2.0, 0.0, 1.0], [1.0, 2.0, 3.0]]];
    for format in [ExportFormat::Obj, ExportFormat::Glb, ExportFormat::ThreeMf] {
        let error = mesh_export::export(format, &invalid, Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}

#[test]
#[cfg(not(target_family = "wasm"))]
fn glb_preserves_previous_file_on_precision_loss() {
    let x = 1_000_000.0;
    let width = 0.00001;
    let narrow = [[x - width, 0.0], [x, 0.0], [x, 1.0], [x - width, 1.0]];
    let solid = extrude(&narrow, 1.0).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("model.glb");
    std::fs::write(&path, "previous export").unwrap();
    let error = solid.export_file(ExportFormat::Glb, &path).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(std::fs::read(path).unwrap(), b"previous export");
}

fn prism() -> Solid {
    extrude(&PROFILE, -2.5).unwrap()
}

fn encode(solid: &Solid, format: ExportFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    solid.export(format, &mut bytes).unwrap();
    bytes
}

fn only_descendant<'document, 'input>(
    node: roxmltree::Node<'document, 'input>,
    name: &str,
) -> roxmltree::Node<'document, 'input> {
    let mut nodes = node
        .descendants()
        .filter(|node| node.has_tag_name((CORE, name)));
    let first = nodes.next().unwrap();
    assert!(nodes.next().is_none());
    first
}

fn assert_mesh(
    vertices: &[[f64; 3]],
    faces: &[[u32; 3]],
    min: [f64; 3],
    max: [f64; 3],
    volume: f64,
) {
    assert_eq!(vertices.len(), 8);
    assert_eq!(faces.len(), 12);
    for axis in 0..3 {
        assert_eq!(
            vertices.iter().map(|point| point[axis]).reduce(f64::min),
            Some(min[axis])
        );
        assert_eq!(
            vertices.iter().map(|point| point[axis]).reduce(f64::max),
            Some(max[axis])
        );
    }
    let mut edges = std::collections::BTreeMap::<_, (usize, i32)>::new();
    let mut measured_volume = 0.0;
    for &[a, b, c] in faces {
        let triangle = [a, b, c].map(|index| vertices[index as usize]);
        measured_volume += triangle_volume(triangle, vertices[0]);
        for (start, end) in [(a, b), (b, c), (c, a)] {
            assert_ne!(start, end);
            let entry = edges.entry((start.min(end), start.max(end))).or_default();
            entry.0 += 1;
            entry.1 += if start < end { 1 } else { -1 };
        }
    }
    assert!(edges.values().all(|edge| *edge == (2, 0)));
    assert!(
        (measured_volume - volume).abs() <= volume * 1e-6,
        "volume {measured_volume} instead of {volume}"
    );
}

fn triangle_volume(triangle: Triangle, origin: [f64; 3]) -> f64 {
    let [[a, b, c], [d, e, f], [g, h, i]] =
        triangle.map(|point| std::array::from_fn(|axis| point[axis] - origin[axis]));
    (a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)) / 6.0
}

#[test]
fn separate_coincident_occurrences_keep_names_and_colors_in_mesh_exports() {
    let shape = prism();
    let parts = [
        mesh_export::Part {
            name: "Base & mount",
            color: Some([0.25, 0.5, 1.]),
            triangles: shape.triangles(),
        },
        mesh_export::Part {
            name: "Second",
            color: None,
            triangles: shape.triangles(),
        },
    ];
    let mut bytes = Vec::new();
    mesh_export::export_parts(ExportFormat::ThreeMf, &parts, &mut bytes).unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    let mut xml = String::new();
    zip.by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    let model = roxmltree::Document::parse(&xml).unwrap();
    let objs = model
        .descendants()
        .filter(|n| n.has_tag_name((CORE, "object")))
        .collect::<Vec<_>>();
    assert_eq!(objs.len(), 2);
    assert_eq!(objs[0].attribute("name"), Some("Base & mount"));
    assert_eq!(objs[1].attribute("name"), Some("Second"));
    assert_eq!(
        model
            .descendants()
            .filter(|n| n.has_tag_name((CORE, "item")))
            .count(),
        2
    );
    let base = model
        .descendants()
        .find(|n| n.has_tag_name((CORE, "basematerials")))
        .unwrap();
    assert_eq!(objs[0].attribute("pid"), base.attribute("id"));
    assert_eq!(objs[1].attribute("pid"), None);
    bytes.clear();
    mesh_export::export_parts(ExportFormat::Glb, &parts, &mut bytes).unwrap();
    let glb = gltf::Gltf::from_slice(&bytes).unwrap();
    assert_eq!(glb.nodes().count(), 2);
    let mesh = glb.meshes().next().unwrap();
    let mat = mesh.primitives().next().unwrap().material();
    assert_eq!(
        mat.pbr_metallic_roughness().base_color_factor(),
        [0.25, 0.5, 1., 1.]
    );
    bytes.clear();
    mesh_export::export_parts(ExportFormat::Obj, &parts, &mut bytes).unwrap();
    let (objs, _) = tobj::load_obj_buf(
        &mut Cursor::new(bytes),
        &tobj::LoadOptions::default(),
        |_| unreachable!(),
    )
    .unwrap();
    assert_eq!(
        objs.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(),
        ["Base & mount", "Second"]
    );
    assert_eq!(objs[0].mesh.indices.len(), objs[1].mesh.indices.len());
}
