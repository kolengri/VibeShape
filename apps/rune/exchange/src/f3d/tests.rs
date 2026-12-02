use super::*;
use crate::ImportFormat;
use std::io::{Read, Write};

const BOX: &[u8] =
    include_bytes!("../../../../../packages/formats/tests/fixtures/f3d/synthetic-box.f3d");
const STANDARD: &[u8] = include_bytes!("../../tests/fixtures/f3d/tetra-and-sheet.f3d");

#[test]
fn original_f3d_fixture_preserves_exact_body_sketch_parameters_and_diagnostics() {
    let prepared = prepare(BOX, "synthetic-box").unwrap();
    assert_eq!(prepared.body_count, 1);
    assert!(prepared.cylinder.is_none());
    assert_eq!(prepared.sketches.len(), 1);
    assert_eq!(prepared.parameters.len(), 1);
    assert_eq!(prepared.parameters[0].name, "width");
    assert_eq!(prepared.parameters[0].value, 15.);
    assert_eq!(prepared.parameters[0].unit, "mm");
    assert!(matches!(
        prepared.sketches[0].curves.as_slice(),
        [Curve::Circle { radius: 5., .. }]
    ));
    assert!(
        prepared
            .report
            .unsupported
            .iter()
            .any(|issue| issue.name == "Unsupported1")
    );

    let request = request(BOX.to_vec());
    let mut session = Session::new(doc::Document::new("F3D fixture"));
    let reply = request.execute(&mut session).unwrap();
    assert_eq!(reply["source_name"], "synthetic-box.f3d");
    assert_eq!(reply["source_sha256"], sha256_hex(BOX));
    assert_eq!(reply["f3d_report"]["recovered_bodies"], 1);
    assert_eq!(reply["f3d_report"]["editable_sketches"], 1);
    assert_eq!(reply["f3d_report"]["numeric_parameters"], 1);
    assert_eq!(reply["recovered_step_sha256"], sha256_hex(&prepared.step));
    assert_ne!(reply["recovered_step_sha256"], sha256_hex(BOX));
    let measured = measurements(&session, &reply, 1).unwrap();
    assert!((measured[0].volume - 1_000_000.).abs() < 1e-4);
    assert_eq!(measured[0].merged.faces, 6);
    assert_eq!(measured[0].merged.edges, 12);
    assert_eq!(measured[0].merged.vertices, 8);
    let check = |actual: [f64; 3], expected: [f64; 3]| {
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 1e-6)
        );
    };
    check(measured[0].bbox.min.into(), [0.; 3]);
    check(measured[0].bbox.max.into(), [100.; 3]);
    assert_eq!(session.undo.len(), 1);
    let undo = command(&mut session, "edit.undo", json!({})).unwrap();
    assert_eq!(undo["undone"], "Import Fusion F3D");
    assert!(session.doc.features.is_empty());
    assert!(session.doc.params.is_empty());
    assert!(session.world_state().unwrap().bodies.is_empty());
    command(&mut session, "edit.redo", json!({})).unwrap();
    assert_eq!(session.world_state().unwrap().bodies.len(), 1);
    assert_eq!(session.doc.params.len(), 1);
}

#[test]
fn worker_wire_roundtrip_keeps_selected_bytes_and_f3d_format() {
    let request = request(BOX.to_vec());
    let transport = postcard::to_allocvec(&request).unwrap();
    let decoded: ImportRequest = postcard::from_bytes(&transport).unwrap();
    assert_eq!(request, decoded);
    assert!(decoded.validate_envelope().is_ok());
    assert_eq!(decoded.format.maximum_bytes(), 64 * 1024 * 1024);
    assert!(ImportRequest::new(ImportFormat::F3d, "wrong.step".into(), BOX.to_vec()).is_err());
}

#[test]
fn rejects_placement_records_before_touching_candidate() {
    for unsupported in [
        "56225BC7-69B7-446A-9AEA-6AA25BC7806E",
        "CE2913AA-CFE0-4F04-9102-24424ED3BCFA",
        "64E40C8E-E564-469C-8690-5C4E77C1B02C",
    ] {
        let bytes = rewrite(|name, bytes| {
            if name.ends_with("/MetaStream.dat") {
                let id = b"00000000-0000-4000-8000-000000000900";
                let start = bytes
                    .windows(id.len())
                    .position(|candidate| candidate == id)
                    .unwrap();
                bytes[start..start + id.len()].copy_from_slice(unsupported.as_bytes());
            }
        });
        let mut candidate = Session::new(doc::Document::new("Existing model"));
        command(
            &mut candidate,
            "solid.box",
            json!({"length":4, "width":3, "height":2}),
        )
        .unwrap();
        let before = candidate.doc.features.len();
        assert!(matches!(
            request(bytes).execute(&mut candidate),
            Err(ImportError::InvalidSource(design::PLACEMENT))
        ));
        assert_eq!(candidate.doc.features.len(), before);
        assert!(candidate.doc.params.is_empty());
        assert_eq!(candidate.world_state().unwrap().bodies.len(), 1);
    }
}

#[test]
fn rejects_corrupt_archives_and_hidden_only_body() {
    assert!(prepare(&BOX[..BOX.len() - 3], "truncated").is_err());
    let bytes = rewrite(|name, bytes| {
        if name.ends_with("/BulkStream.dat") {
            let first_name_len = u32::from_le_bytes(bytes[15..19].try_into().unwrap()) as usize;
            bytes[19 + first_name_len + 23] = 0;
        }
    });
    assert!(
        matches!(prepare(&bytes, "hidden"), Err(ImportError::InvalidSource(message)) if message.contains("no supported") || message.contains("No supported"))
    );
    let corruption = rewrite(|_, _| {});
    let mut untrusted = corruption.clone();
    let start = untrusted
        .windows(4)
        .position(|bytes| bytes == b"PK\x03\x04")
        .unwrap();
    let name = u16::from_le_bytes(untrusted[start + 26..start + 28].try_into().unwrap()) as usize;
    let extra = u16::from_le_bytes(untrusted[start + 28..start + 30].try_into().unwrap()) as usize;
    untrusted[start + 30 + name + extra] ^= 0x80;
    assert!(
        matches!(prepare(&untrusted, "corrupt"), Err(ImportError::InvalidSource(message)) if message.contains("checksum"))
    );
}

#[test]
fn cadmpeg_manifest_archive_recovers_an_exact_solid() {
    let mut candidate = Session::new(doc::Document::new("Standard F3D"));
    let reply = request(STANDARD.to_vec()).execute(&mut candidate).unwrap();
    assert_eq!(reply["f3d_report"]["recovered_bodies"], 1);
    assert!(
        reply["f3d_report"]["unsupported"]
            .as_array()
            .unwrap()
            .iter()
            .any(|issue| {
                issue["reason"]
                    .as_str()
                    .unwrap_or_default()
                    .contains("Unsupported F3D body type")
            })
    );
    let measured = measurements(&candidate, &reply, 1).unwrap();
    assert!((measured[0].volume - 1000. / 6.).abs() < 1e-5);
    assert_eq!(measured[0].merged.faces, 4);
}

#[test]
fn cylinder_promotion_checks_exact_geometry_and_rejects_mismatches() {
    let mut session = Session::new(doc::Document::new("F3D cylinder evidence"));
    let expected = Cylinder {
        name: "Extrude1".to_owned(),
        center: [2., 3.],
        radius: 5.,
        distance: 18.,
    };
    let reply = command(
        &mut session,
        "solid.cylinder",
        json!({
            "base": [2., 3., 0.], "radius": 5., "height": 18.,
        }),
    )
    .unwrap();
    let observed = measurements(&session, &reply, 1).unwrap();
    assert!(expected.matches(&observed[0]));
    assert!(
        !Cylinder {
            distance: 17.,
            ..expected
        }
        .matches(&observed[0])
    );
}

fn request(bytes: Vec<u8>) -> ImportRequest {
    ImportRequest::new(ImportFormat::F3d, "synthetic-box.f3d".into(), bytes).unwrap()
}

fn rewrite(mut manipulate: impl FnMut(&str, &mut [u8])) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(Cursor::new(BOX)).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..old.len() {
        let mut source = old.by_index(index).unwrap();
        let name = source.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        source.read_to_end(&mut bytes).unwrap();
        manipulate(&name, &mut bytes);
        new.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        new.write_all(&bytes).unwrap();
    }
    new.finish().unwrap().into_inner()
}
