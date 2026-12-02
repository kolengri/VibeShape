use serde_json::{Value, json};

use super::{drawing, fabrication::FabricationEdit, texture};
use crate::drawings::DrawingFormat;
use crate::texture::{BodyTarget, Layer, TextureRequest};
use crate::{ArchiveHistory, NativeSession};

const LAYER_ID: &str = "0198ae01-1f12-70a6-8613-a25ba2059a74";

fn add_box(session: &mut NativeSession, name: &str, x: f64) -> BodyTarget {
    session
        .apply(
            "solid.box",
            &json!({"body_name":name,"length":30,"width":20,"height":5,"corner":[x,0,0]}),
        )
        .unwrap();
    let mesh = session
        .visible_meshes()
        .unwrap()
        .into_iter()
        .find(|mesh| mesh.name == name)
        .unwrap();
    BodyTarget {
        feature: mesh.feature,
        body: mesh.name,
    }
}

fn volume(session: &NativeSession) -> f64 {
    session.measurements().unwrap()["total"]["volume_mm3"]
        .as_f64()
        .unwrap()
}

fn reopened(session: &NativeSession) -> NativeSession {
    let (session, history) =
        NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
    assert_eq!(history, ArchiveHistory::Restored);
    session
}

fn fabric(session: &mut NativeSession, request: Value) -> crate::fabrication::FabricationFeature {
    serde_json::from_value::<FabricationEdit>(request)
        .unwrap()
        .apply(session)
        .unwrap()
}

#[test]
fn fabrication_candidates_have_exact_geometry_and_one_durable_undo_per_edit() {
    let mut source = NativeSession::new();
    add_box(&mut source, "Stock", 0.0);
    add_box(&mut source, "Other", 50.0);
    let baseline = source.content_fingerprint().unwrap();
    let mut draft = reopened(&source);
    let compound = fabric(
        &mut draft,
        json!({"name":"Compound","spec":{"compound":{"bodies":["Other","Stock"]}}}),
    );
    assert_eq!(
        draft
            .compound_geometry(compound.id)
            .unwrap()
            .material_regions()
            .len(),
        2
    );
    let update = fabric(
        &mut draft,
        json!({"feature":compound.id,"name":"Compound reversed","spec":{"compound":{"bodies":["Stock","Other"]}}}),
    );
    assert_eq!(update.id, compound.id);
    assert_eq!(update.steps, compound.steps);
    let fdm = json!({"name":"Print bore","spec":{"fdm":{"target":"Stock","origin":[15,10,-0.01],"axis":"z","variant":{"teardrop_hole":{"diameter":6,"depth":5.02,"roof_angle_deg":45,"flat_top":false}}}}});
    let bore = fabric(&mut draft, fdm.clone());
    assert!(volume(&draft) < volume(&source) - 140.0);
    let bore_fp = draft.content_fingerprint().unwrap();
    let mut bad = fdm.clone();
    bad["feature"] = json!(bore.id);
    bad["spec"]["fdm"]["origin"][0] = json!(1000);
    assert!(
        serde_json::from_value::<FabricationEdit>(bad)
            .unwrap()
            .apply(&mut draft)
            .is_err()
    );
    assert_eq!(draft.content_fingerprint().unwrap(), bore_fp);
    let mut suppressed = fdm;
    suppressed["feature"] = json!(bore.id);
    suppressed["suppressed"] = json!(true);
    assert_eq!(fabric(&mut draft, suppressed).id, bore.id);
    assert_eq!(volume(&draft), volume(&source));
    let mounts = json!({"name":"Mount connector","spec":{"connect_mounts":{"points":[[0,0,25],[40,0,25],[20,30,35]],"node_radius":5,"strut_radius":2,"mode":"tree"}}});
    let connector = fabric(&mut draft, mounts.clone());
    let tree = volume(&draft);
    let mut complete = mounts;
    complete["feature"] = json!(connector.id);
    complete["spec"]["connect_mounts"]["mode"] = json!("complete");
    assert_eq!(fabric(&mut draft, complete).id, connector.id);
    let head = draft.content_fingerprint().unwrap();
    assert!(volume(&draft) > tree);
    assert_eq!(source.content_fingerprint().unwrap(), baseline);

    let mut accepted = reopened(&draft);
    accepted.apply("edit.undo", &json!({})).unwrap();
    assert!((volume(&accepted) - tree).abs() < 1e-6);
    accepted.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(volume(&accepted), volume(&source));
    accepted.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(accepted.content_fingerprint().unwrap(), bore_fp);
    for _ in 0..3 {
        accepted.apply("edit.redo", &json!({})).unwrap();
    }
    assert_eq!(accepted.content_fingerprint().unwrap(), head);
}

#[test]
fn texture_identity_and_pixels_survive_archive_undo_while_reads_omit_binary() {
    let mut source = NativeSession::new();
    let target = add_box(&mut source, "Relief", 0.0);
    let baseline = source.content_fingerprint().unwrap();
    let mut draft = reopened(&source);
    let layer = Layer {
        size_mm: [20.0, 20.0],
        ..Layer::default()
    };
    let mut layer = serde_json::to_value(layer).unwrap();
    layer["map"] = json!({"image":{"width":2,"height":2,"pixels":"AP8A/w=="}});
    let edit: texture::TextureEdit = serde_json::from_value(
        json!({"operation":"create","target":target,"layerId":LAYER_ID,"layer":layer}),
    )
    .unwrap();
    let created = edit.apply(&mut draft).unwrap();
    assert_eq!(created.layer_id, LAYER_ID);
    assert_eq!(
        created.map,
        texture::MapSummary::Image {
            width: 2,
            height: 2,
            pixel_count: 4
        }
    );
    assert!(
        !serde_json::to_string(&created)
            .unwrap()
            .contains("AP8A/w==")
    );
    let after_create = draft.content_fingerprint().unwrap();
    assert!(edit.apply(&mut draft).is_err());
    let edit_from = |value| serde_json::from_value::<texture::TextureEdit>(value).unwrap();
    let illegal =
        edit_from(json!({"operation":"update","layerId":LAYER_ID,"patch":{"faces":["0"]}}));
    assert!(illegal.apply(&mut draft).is_err());
    let stroke =
        json!({"center":[15,10,5],"normal":[0,0,1],"radius_mm":3,"hardness":0.5,"erase":true});
    let conflict = edit_from(json!({"operation":"update","layerId":LAYER_ID,
        "patch":{"mask":{"base":true,"strokes":[]}},"appendMaskStrokes":[stroke]}));
    assert!(conflict.apply(&mut draft).is_err());
    assert_eq!(draft.content_fingerprint().unwrap(), after_create);
    let update = edit_from(
        json!({"operation":"update","layerId":LAYER_ID,"patch":{"heightMm":0.4},"appendMaskStrokes":[stroke]}),
    );
    assert_eq!(update.apply(&mut draft).unwrap().mask_stroke_count, 1);
    assert_eq!(
        texture::read(&draft, Some(target.feature)).unwrap()[0].height_mm,
        0.4
    );
    assert!(
        draft.textured_meshes().unwrap()[0].triangles.len()
            > source.visible_meshes().unwrap()[0].triangles.len()
    );
    assert_eq!(source.content_fingerprint().unwrap(), baseline);
    assert!(texture::read(&source, None).unwrap().is_empty());
    let remove = edit_from(json!({"operation":"remove","layerId":LAYER_ID}));
    assert_eq!(remove.apply(&mut draft).unwrap().layer_id, LAYER_ID);
    assert!(texture::read(&draft, None).unwrap().is_empty());
    let mut accepted = reopened(&draft);
    accepted.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(
        texture::read(&accepted, None).unwrap()[0].mask_stroke_count,
        1
    );
    accepted.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(texture::read(&accepted, None).unwrap(), [created]);
    accepted.apply("edit.redo", &json!({})).unwrap();
    accepted.apply("edit.redo", &json!({})).unwrap();
    assert!(texture::read(&accepted, None).unwrap().is_empty());
}

#[test]
fn texture_layers_from_the_editor_remain_editable_after_reopen() {
    let mut session = NativeSession::new();
    let target = add_box(&mut session, "Existing", 0.0);
    session
        .apply_texture(&TextureRequest {
            source_revision: session.source_revision(),
            target: target.clone(),
            layers: vec![Layer {
                size_mm: [20.0, 20.0],
                ..Layer::default()
            }],
        })
        .unwrap();
    let identity = texture::read(&session, None).unwrap().remove(0).layer_id;
    assert!(Layer::valid_id(&identity, b'8'));
    let mut session = reopened(&session);
    assert_eq!(texture::read(&session, None).unwrap()[0].layer_id, identity);
    session
        .apply(
            "browser.visibility",
            &json!({"items":[target.body],"visible":false}),
        )
        .unwrap();
    assert!(session.visible_meshes().unwrap().is_empty());
    texture::TextureEdit::Update {
        layer_id: identity.clone(),
        patch: texture::LayerPatch {
            enabled: Some(false),
            ..Default::default()
        },
        append_mask_strokes: None,
    }
    .apply(&mut session)
    .unwrap();
    let updated = texture::read(&reopened(&session), Some(target.feature)).unwrap();
    assert_eq!(updated[0].layer_id, identity);
    assert!(!updated[0].enabled);
}

#[test]
fn texture_retarget_is_one_edit_between_outputs_of_the_same_feature() {
    let mut session = NativeSession::new();
    let other = add_box(&mut session, "Other", 50.0);
    let seed = add_box(&mut session, "Seed", 0.0);
    session
        .apply(
            "solid.pattern.rectangular",
            &json!({"bodies":[seed.body],"dir1":[0,1,0],"count1":3,"spacing1":25}),
        )
        .unwrap();
    let halves: Vec<_> = session
        .visible_meshes()
        .unwrap()
        .into_iter()
        .filter(|mesh| mesh.feature != other.feature && mesh.feature != seed.feature)
        .map(|mesh| BodyTarget {
            feature: mesh.feature,
            body: mesh.name,
        })
        .collect();
    assert_eq!(halves.len(), 2);
    assert_eq!(halves[0].feature, halves[1].feature);
    let layer = Layer {
        enabled: false,
        ..Layer::default()
    };
    texture::TextureEdit::Create {
        target: halves[0].clone(),
        layer_id: LAYER_ID.into(),
        layer,
    }
    .apply(&mut session)
    .unwrap();
    let before = session.content_fingerprint().unwrap();
    let retarget = |target| texture::TextureEdit::Update {
        layer_id: LAYER_ID.into(),
        patch: texture::LayerPatch {
            target: Some(target),
            ..Default::default()
        },
        append_mask_strokes: None,
    };
    assert!(retarget(other).apply(&mut session).is_err());
    assert_eq!(session.content_fingerprint().unwrap(), before);
    let moved = retarget(halves[1].clone()).apply(&mut session).unwrap();
    assert_eq!(moved.target, halves[1]);
    let mut session = reopened(&session);
    session.apply("edit.undo", &json!({})).unwrap();
    assert_eq!(session.content_fingerprint().unwrap(), before);
    assert_eq!(texture::read(&session, None).unwrap()[0].target, halves[0]);
    session.apply("edit.redo", &json!({})).unwrap();
    assert_eq!(texture::read(&session, None).unwrap(), [moved]);
}

#[test]
fn pure_drawing_export_preserves_active_sheet_and_has_real_vector_output() {
    let mut session = NativeSession::new();
    let stock = add_box(&mut session, "Stock", 0.0);
    add_box(&mut session, "Other", 300.0);
    session
        .apply("drawing.create", &json!({"name":"Existing drawing"}))
        .unwrap();
    let before = session.content_fingerprint().unwrap();
    let revision = session.source_revision();
    let settings = json!({"views":["front","top","right","isometric"], "sheetSize":"us-letter",
        "orientation":"portrait","projection":"third-angle","units":"in",
        "settingsIgnored":null});
    assert!(
        serde_json::from_value::<drawing::DrawingRequest>(
            json!({"format":"svg","settings":settings})
        )
        .is_err()
    );
    let settings = json!({"views":["front","top","right","isometric"], "sheetSize":"us-letter",
        "orientation":"portrait","projection":"third-angle","units":"in",
        "titleBlock":{"title":"ADAPTER STOCK", "drawingNumber":"DRAFT-01"}});
    for format in [DrawingFormat::Svg, DrawingFormat::Dxf, DrawingFormat::Pdf] {
        let req =
            serde_json::from_value(json!({"format":format,"target":stock,"settings":settings}))
                .unwrap();
        let output = drawing::prepare(&session, &req).unwrap();
        assert_eq!(output.format, format);
        assert!(output.fits);
        match format {
            DrawingFormat::Svg => {
                let xml = std::str::from_utf8(&output.bytes).unwrap();
                assert!(xml.contains("<svg") && xml.contains("stroke"));
                assert!(xml.contains("data-kind=\"dimension\""));
            }
            DrawingFormat::Dxf => {
                let dxf = std::str::from_utf8(&output.bytes).unwrap();
                assert!(dxf.contains("ENTITIES") && dxf.contains("LINE") && dxf.contains("EOF"));
            }
            DrawingFormat::Pdf => {
                assert!(output.bytes.starts_with(b"%PDF-"));
                assert!(output.bytes.windows(8).any(|window| window == b"/Count 1"));
            }
        }
    }
    for invalid in [
        json!({"format":"svg","target":{"feature":stock.feature,"body":"Other"}}),
        json!({"format":"svg","settings":{"views":["front","front"]}}),
        json!({"format":"svg","settings":{"scale":{"mode":"explicit","numerator":0,"denominator":1}}}),
    ] {
        assert!(drawing::prepare(&session, &serde_json::from_value(invalid).unwrap()).is_err());
    }
    assert_eq!(session.content_fingerprint().unwrap(), before);
    assert_eq!(session.source_revision(), revision);
    let drawings = session.drawing_snapshot(None).unwrap().drawings;
    assert_eq!(drawings.len(), 1);
    assert_eq!(drawings[0].name, "Existing drawing");
}
