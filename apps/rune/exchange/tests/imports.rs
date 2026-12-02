use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use solidcraft_engine::{Session, doc, io};
use vibeshape_exchange::{
    ImportError, ImportFormat, ImportPlane, ImportRequest, MAX_MESH_TRIANGLES, SourceUnit,
};

fn request(format: ImportFormat, name: &str, bytes: Vec<u8>) -> ImportRequest {
    ImportRequest::new(format, name.to_owned(), bytes).unwrap()
}

fn new_session() -> Session {
    Session::new(doc::Document::new("Exchange test"))
}

fn box_session() -> Session {
    let mut session = new_session();
    session
        .execute(
            "solid.box",
            &json!({"length": 12, "width": 7, "height": 3, "body_name": "Plate"}),
        )
        .unwrap();
    session
}

fn accept(session: &mut Session, request: &ImportRequest) -> Value {
    let mut candidate = session.scratch();
    let reply = request.execute(&mut candidate).unwrap();
    assert!(
        candidate
            .model
            .results
            .iter()
            .all(|feature| feature.error.is_none())
    );
    session.accept_computed(candidate).unwrap();
    reply
}

fn assert_receipt(reply: &Value, request: &ImportRequest) {
    assert_eq!(reply["source_name"], request.name);
    assert_eq!(reply["source_format"], json!(request.format));
    assert_eq!(reply["source_bytes"], request.bytes.len());
    assert_eq!(
        reply["source_sha256"],
        Sha256::digest(&request.bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    assert!(reply.get("path").is_none());
}

fn assert_dimensions(session: &Session) {
    let world = session.world_state().unwrap();
    let body = &world.bodies[0].body;
    let out = io::export_mesh(body).unwrap();
    for (axis, expect) in [12.0, 7.0, 3.0].into_iter().enumerate() {
        let coordinates = out
            .positions
            .iter()
            .map(|point| [point.x, point.y, point.z][axis]);
        let min = coordinates.clone().reduce(f64::min).unwrap();
        let max = coordinates.reduce(f64::max).unwrap();
        assert!(((max - min) - expect).abs() < 1e-5, "axis {axis}");
    }
}

#[test]
fn external_ascii_brep_is_embedded_as_an_exact_closed_mm_solid() {
    let bytes = include_bytes!("fixtures/brep/block.brep");
    let request = request(ImportFormat::Brep, "Box.BREP", bytes.to_vec());
    let mut session = new_session();
    let imported = accept(&mut session, &request);
    assert_receipt(&imported, &request);
    assert_eq!(imported["source_unit"], "millimeter");
    assert_eq!(
        imported["recovered_step_sha256"],
        imported["content_sha256"]
    );
    assert_ne!(imported["source_sha256"], imported["content_sha256"]);
    assert!(session.doc.links.is_empty());
    let world = session.world_state().unwrap();
    assert_eq!(world.bodies.len(), 1);
    let body = &world.bodies[0].body;
    assert!(!body.is_mesh());
    assert_eq!(body.face_count(), 6);
    assert!((body.volume_at(1e-6).unwrap() - 6000.0).abs() < 1e-5);
    let bounds = body.exact_bounds().unwrap();
    assert_eq!(
        [bounds.max.x, bounds.max.y, bounds.max.z],
        [10.0, 20.0, 30.0]
    );
    session.execute("edit.undo", &json!({})).unwrap();
    assert!(session.world_state().unwrap().bodies.is_empty());
    session.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(session.world_state().unwrap().bodies.len(), 1);
}

#[test]
fn binary_truncated_and_loose_edge_brep_do_not_change_the_document() {
    let bytes: [&[u8]; 3] = [
        b"OpenCASCADE Topology V4, (c) Open Cascade\x00\xff",
        b"DBRep_DrawableShape\nCASCADE Topology V3, (c) Open Cascade\nLocations 1\n",
        include_bytes!("fixtures/brep/edged_block.brep"),
    ];
    let mut session = box_session();
    let before = session.doc.clone();
    for contents in bytes {
        let request = request(ImportFormat::Brep, "Bad.brep", contents.to_vec());
        assert!(request.execute(&mut session).is_err());
        assert_eq!(session.doc.features, before.features);
        assert_eq!(session.world_state().unwrap().bodies.len(), 1);
    }
}

fn three_mf_package(model: &str, target_mode: &str) -> Vec<u8> {
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let relationships = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model" TargetMode="{target_mode}"/></Relationships>"#
    );
    for (name, data) in [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#,
        ),
        ("_rels/.rels", &relationships),
        ("3D/3dmodel.model", model),
    ] {
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const PLACED_3MF: &str = r#"<model xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" unit="centimeter">
 <resources>
   <object id="1" type="model" name="Tetra"><mesh><vertices>
     <vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/>
   </vertices><triangles>
     <triangle v1="0" v2="2" v3="1"/><triangle v1="0" v2="1" v3="3"/>
     <triangle v1="1" v2="2" v3="3"/><triangle v1="0" v2="3" v3="2"/>
   </triangles></mesh></object>
   <object id="2" name="Placed"><components><component objectid="1" transform="0 1 0 -1 0 0 0 0 1 2 3 4"/></components></object>
 </resources>
 <build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 5 -1 2"/>
   <item objectid="2" transform="-1 0 0 0 1 0 0 0 1 15 0 0"/></build>
</model>"#;

#[test]
fn native_3mf_ingress_keeps_mm_placement_and_mirrored_winding_as_meshes() {
    let request = request(
        ImportFormat::ThreeMf,
        "Assembly.3MF",
        three_mf_package(PLACED_3MF, "Internal"),
    );
    let mut session = new_session();
    let reply = accept(&mut session, &request);
    assert_receipt(&reply, &request);
    let world = session.world_state().unwrap();
    assert_eq!(world.bodies.len(), 2);
    let mut minima = Vec::new();
    for row in &world.bodies {
        assert!(row.body.is_mesh());
        let mesh = io::export_mesh(&row.body).unwrap();
        let bounds = row.body.exact_bounds().unwrap();
        let min = [bounds.min.x, bounds.min.y, bounds.min.z];
        let max = [bounds.max.x, bounds.max.y, bounds.max.z];
        assert_eq!(
            max.map(|p| p as i64),
            std::array::from_fn(|i| min[i] as i64 + 10)
        );
        minima.push(min.map(|p| p as i64));
        assert_eq!(mesh.triangles.len(), 4);
    }
    minima.sort();
    assert_eq!(minima, [[60, 20, 60], [130, 30, 40]]);
    session.execute("edit.undo", &json!({})).unwrap();
    assert!(session.world_state().unwrap().bodies.is_empty());
    session.execute("edit.redo", &json!({})).unwrap();
    assert_eq!(session.world_state().unwrap().bodies.len(), 2);
}

#[test]
fn three_mf_rejects_external_relationships_cycles_and_open_meshes() {
    let open = PLACED_3MF.replace("<triangle v1=\"0\" v2=\"3\" v3=\"2\"/>", "");
    let cycle = PLACED_3MF.replace("<component objectid=\"1\"", "<component objectid=\"2\"");
    let mut session = box_session();
    let before = session.doc.features.len();
    for (model, targets) in [
        (PLACED_3MF, "External"),
        (&open, "Internal"),
        (&cycle, "Internal"),
    ] {
        let request = request(
            ImportFormat::ThreeMf,
            "Invalid.3mf",
            three_mf_package(model, targets),
        );
        assert!(request.execute(&mut session).is_err());
        assert_eq!(session.doc.features.len(), before);
        assert_eq!(session.world_state().unwrap().bodies.len(), 1);
    }
}

#[test]
fn neutral_step_round_trips_as_an_exact_or_tessellated_body() {
    let source = box_session();
    let state = source.world_state().unwrap();
    let bytes =
        io::export_with_metadata(&state, &[], io::Format::Step, "Plate", &source.doc.metadata)
            .unwrap();
    for (format, is_mesh) in [(ImportFormat::Step, false), (ImportFormat::StepMesh, true)] {
        let request = request(format, "Plate Variant.StP", bytes.clone());
        let mut session = new_session();
        let reply = accept(&mut session, &request);
        assert_receipt(&reply, &request);
        assert_eq!(request.bytes, bytes);
        assert!(session.doc.links.is_empty());
        let world = session.world_state().unwrap();
        assert_eq!(world.bodies.len(), 1);
        assert_eq!(world.bodies[0].body.is_mesh(), is_mesh);
        assert_dimensions(&session);
        if !is_mesh {
            let measurement = session.execute("inspect.measure", &json!({})).unwrap();
            let volume = measurement["total"]["volume_mm3"].as_f64().unwrap();
            assert!((volume - 252.0).abs() < 1e-5);
            assert_eq!(reply["content_sha256"], reply["source_sha256"]);
        }
        session.execute("edit.undo", &json!({})).unwrap();
        assert!(session.world_state().unwrap().bodies.is_empty());
        session.execute("edit.redo", &json!({})).unwrap();
        assert_dimensions(&session);
    }
}

#[test]
fn binary_and_ascii_stl_and_obj_round_trip_as_millimeter_meshes() {
    let source = box_session();
    let world = source.world_state().unwrap();
    let mesh = io::export_mesh(&world.bodies[0].body).unwrap();
    let inputs = [
        (
            ImportFormat::Stl,
            "Binary.STL",
            io::stl_binary(std::slice::from_ref(&mesh), "Plate"),
        ),
        (
            ImportFormat::Stl,
            "ASCII.stl",
            io::stl_ascii(std::slice::from_ref(&mesh), "Plate").into_bytes(),
        ),
        (
            ImportFormat::Obj,
            "Mesh.obj",
            io::obj(&[("Plate".to_owned(), mesh)]).into_bytes(),
        ),
    ];
    for (format, name, bytes) in inputs {
        let request = request(format, name, bytes);
        let mut session = new_session();
        let reply = accept(&mut session, &request);
        assert_receipt(&reply, &request);
        let world = session.world_state().unwrap();
        assert_eq!(world.bodies.len(), 1);
        assert!(world.bodies[0].body.is_mesh());
        assert_dimensions(&session);
    }
}

const SVG: &[u8] =
    br#"<svg xmlns="http://www.w3.org/2000/svg" width="12mm" height="7mm" viewBox="0 0 12 7">
<path d="M0 0H12V7H0Z"/></svg>"#;

const DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n90\n4\n70\n1\n10\n0\n20\n0\n10\n12\n20\n0\n10\n12\n20\n7\n10\n0\n20\n7\n0\nENDSEC\n0\nEOF\n";

#[test]
fn svg_and_dxf_land_as_editable_extrudable_sketches() {
    for (format, name, bytes) in [
        (ImportFormat::Dxf, "Plane.dxf", DXF.as_bytes().to_vec()),
        (ImportFormat::Svg, "Plane.svg", SVG.to_vec()),
    ] {
        let mut session = new_session();
        let request = request(format, name, bytes);
        let reply = accept(&mut session, &request);
        assert_receipt(&reply, &request);
        assert_eq!(reply["curves"], 4);
        let sketch = reply["sketch"].as_u64().unwrap();
        assert_eq!(reply["created_sketch"], sketch);
        assert_eq!(session.active_sketch, Some(sketch));
        session.execute("sketch.finish", &json!({})).unwrap();
        session
            .execute("solid.extrude", &json!({"sketch": sketch, "distance": 3}))
            .unwrap();
        assert_dimensions(&session);
        let measurement = session.execute("inspect.measure", &json!({})).unwrap();
        let volume = measurement["total"]["volume_mm3"].as_f64().unwrap();
        assert!(
            (volume - 252.0).abs() < 1e-5,
            "{format:?} volume = {volume}"
        );
    }
}

#[test]
fn planar_intake_can_extend_an_existing_sketch() {
    let mut session = new_session();
    session
        .execute("sketch.create", &json!({"plane":"XY","name":"Existing"}))
        .unwrap();
    let existing = session.active_sketch.unwrap();
    let reply = accept(
        &mut session,
        &request(ImportFormat::Svg, "Plane.svg", SVG.to_vec()),
    );
    assert!(reply["created_sketch"].is_null());
    assert_eq!(reply["sketch"], existing);
    assert_eq!(session.active_sketch, Some(existing));
}

#[test]
fn failed_intake_leaves_the_live_document_and_history_intact() {
    let mut session = box_session();
    let before = session.design();
    let undo = session.undo.len();
    let redo = session.redo.len();
    for (format, name, bytes) in [
        (
            ImportFormat::Step,
            "Bad.step",
            b"ISO-10303-21;\nDATA;\nENDSEC;\nEND-ISO-10303-21;".as_slice(),
        ),
        (ImportFormat::StepMesh, "Bad.step", b"garbage"),
        (
            ImportFormat::Stl,
            "Bad.stl",
            b"solid broken\nvertex 0 0 0\nendfacet",
        ),
        (ImportFormat::Obj, "Bad.obj", b"v 0 0 0\nf 1 4 5"),
        (ImportFormat::Dxf, "Bad.dxf", b"not a DXF"),
        (ImportFormat::Svg, "Bad.svg", b"<svg><rect"),
    ] {
        let request = request(format, name, bytes.to_vec());
        let mut candidate = session.scratch();
        assert!(request.execute(&mut candidate).is_err(), "{format:?}");
        assert_eq!(session.design(), before);
        assert_eq!(session.undo.len(), undo);
        assert_eq!(session.redo.len(), redo);
        assert_dimensions(&session);
    }
    session.execute("edit.undo", &json!({})).unwrap();
    assert!(session.world_state().unwrap().bodies.is_empty());
}

#[test]
fn validates_the_worker_envelope_and_preflights_mesh_complexity() {
    assert!(matches!(
        ImportRequest::new(ImportFormat::Stl, "../unsafe.stl".into(), vec![1]),
        Err(ImportError::InvalidName)
    ));
    assert!(matches!(
        ImportRequest::new(ImportFormat::Step, "spoof.obj".into(), vec![1]),
        Err(ImportError::WrongExtension { .. })
    ));
    assert!(matches!(
        ImportRequest::new(ImportFormat::Svg, "empty.svg".into(), Vec::new()),
        Err(ImportError::EmptySource)
    ));
    assert!(matches!(
        ImportRequest::new(
            ImportFormat::Svg,
            "huge.svg".into(),
            vec![0; ImportFormat::Svg.maximum_bytes() + 1]
        ),
        Err(ImportError::SourceTooLarge { .. })
    ));
    let unvalidated: ImportRequest =
        serde_json::from_value(json!({"format":"step","name":"../wrong.step","bytes":[0]}))
            .unwrap();
    assert!(matches!(
        unvalidated.execute(&mut new_session()),
        Err(ImportError::InvalidName)
    ));

    let count = MAX_MESH_TRIANGLES + 1;
    let mut bytes = vec![0; 84 + 50 * count];
    bytes[80..84].copy_from_slice(&(count as u32).to_le_bytes());
    let oversized = request(ImportFormat::Stl, "Too many.stl", bytes);
    assert!(matches!(
        oversized.execute(&mut new_session()),
        Err(ImportError::ComplexityLimit(_))
    ));
}

#[test]
fn explicit_units_scale_mesh_and_exact_brep_coordinates_once() {
    let source = box_session();
    let world = source.world_state().unwrap();
    let mesh = io::export_mesh(&world.bodies[0].body).unwrap();
    let stl = io::stl_binary(std::slice::from_ref(&mesh), "Plate");
    let obj = io::obj(&[("Plate".to_owned(), mesh)]).into_bytes();
    for (format, name, bytes, unit, expected) in [
        (
            ImportFormat::Stl,
            "Plate.stl",
            stl,
            SourceUnit::Inch,
            [304.8, 177.8, 76.2],
        ),
        (
            ImportFormat::Obj,
            "Plate.obj",
            obj.clone(),
            SourceUnit::Inch,
            [304.8, 177.8, 76.2],
        ),
        (
            ImportFormat::Obj,
            "Plate.obj",
            obj,
            SourceUnit::Micrometer,
            [0.012, 0.007, 0.003],
        ),
        (
            ImportFormat::Brep,
            "Block.brep",
            include_bytes!("fixtures/brep/block.brep").to_vec(),
            SourceUnit::Inch,
            [254., 508., 762.],
        ),
    ] {
        let mut request = request(format, name, bytes);
        request.options.source_unit = Some(unit);
        let mut session = new_session();
        let reply = accept(&mut session, &request);
        assert_receipt(&reply, &request);
        let world = session.world_state().unwrap();
        let body = &world.bodies[0].body;
        assert_eq!(body.is_mesh(), format != ImportFormat::Brep);
        let bounds = body.exact_bounds().unwrap();
        let d = bounds.max - bounds.min;
        for (got, want) in [d.x, d.y, d.z].into_iter().zip(expected) {
            assert!((got - want).abs() < 3e-5, "{format:?} {got} {want}");
        }
    }
}

#[test]
fn explicit_plane_imports_editable_curves_even_with_a_different_sketch_active() {
    for (format, name, data) in [
        (
            ImportFormat::Svg,
            "drawing.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0H2V1H0Z"/></svg>"#.as_slice(),
        ),
        (ImportFormat::Dxf, "drawing.dxf", DXF.as_bytes()),
    ] {
        for plane in [ImportPlane::Xy, ImportPlane::Xz, ImportPlane::Yz] {
            let mut session = new_session();
            session
                .execute("sketch.create", &json!({"plane":"XY","name":"Earlier"}))
                .unwrap();
            let previous = session.active_sketch.unwrap();
            let mut request = request(format, name, data.to_vec());
            request.options.plane = Some(plane);
            request.options.source_unit = Some(SourceUnit::Inch);
            let receipt = accept(&mut session, &request);
            let sketch = receipt["sketch"].as_u64().unwrap();
            assert_ne!(previous, sketch);
            assert_eq!(receipt["created_sketch"], sketch);
            assert_eq!(receipt["curves"], 4);
            session.execute("sketch.finish", &json!({})).unwrap();
            session
                .execute("solid.extrude", &json!({"sketch":sketch,"distance":3}))
                .unwrap();
            let world = session.world_state().unwrap();
            let body = &world.bodies[0].body;
            assert_eq!(body.face_count(), 6);
            let bounds = body.exact_bounds().unwrap();
            let d = bounds.max - bounds.min;
            let (width, height) = if format == ImportFormat::Dxf {
                (304.8, 177.8)
            } else {
                (50.8, 25.4)
            };
            let expected = match plane {
                ImportPlane::Xy => [width, height, 3.],
                ImportPlane::Xz => [width, 3., height],
                ImportPlane::Yz => [3., width, height],
            };
            for (got, want) in [d.x, d.y, d.z].into_iter().zip(expected) {
                assert!(
                    (got - want).abs() < 1e-6,
                    "{format:?} {plane:?} {got} {want}"
                );
            }
            assert!((body.volume_at(1e-6).unwrap() - width * height * 3.).abs() < 1e-5);
        }
    }
}

#[test]
fn explicit_dxf_declaration_requires_physical_header_units() {
    let unitless = DXF.replace("$INSUNITS\n70\n4", "$INSUNITS\n70\n0");
    let mut request = request(ImportFormat::Dxf, "unitless.dxf", unitless.into_bytes());
    request.options.source_unit = Some(SourceUnit::Declared);
    assert!(request.execute(&mut new_session()).is_err());
    request.options.source_unit = Some(SourceUnit::Foot);
    assert_eq!(accept(&mut new_session(), &request)["curves"], 4);
}
