use crate::viewport::scene::{Ray, SurfaceHit};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use vibeshape_workbench::component_library::{
    ComponentEdit, ComponentLibrarySnapshot, ComponentSource,
};
use vibeshape_workbench::fabrication::{FabricationRequest, FabricationSnapshot};
use vibeshape_workbench::inspection::{BodySummary, Element, Reference};
use vibeshape_workbench::texture::{TexturePreview, TextureRequest, TextureSnapshot};
use vibeshape_workbench::{ARCHIVE_MAGIC, ArchiveHistory, BodyMesh, NativeSession};

#[derive(Serialize, Deserialize)]
pub(super) enum Request {
    Recipe(super::recipes::Request),
    ApplyPrint(vibeshape_workbench::print_optimization::PrintOptimizationStage),
    Apply {
        command: String,
        parameters: String,
    },
    Recover(Vec<u8>, Box<Request>),
    Import(vibeshape_exchange::ImportRequest),
    Drawing {
        command: Option<(String, String)>,
        sheet: Option<String>,
    },
    DrawingExport(vibeshape_workbench::DrawingFormat, Option<String>),
    Pick(Ray, bool, Option<usize>),
    SelectionStack(Ray),
    PlanDelete(Vec<u64>),
    Project {
        repair_link: Option<String>,
        body: String,
        face_point: [f64; 3],
        edge: Option<u32>,
    },
    Open(Vec<u8>),
    Template(Vec<u8>),
    Save,
    Export(vibeshape_geometry::ExportFormat, Option<String>),
    Assembly,
    ComponentSnapshot,
    ComponentCapture(ComponentSource),
    ComponentApply(ComponentEdit),
    InspectBody(String),
    InspectElement(Reference),
    FabricationSnapshot,
    FabricationPreview(FabricationRequest),
    FabricationApply(FabricationRequest),
    TextureSnapshot,
    TexturePreview(TextureRequest),
    TextureApply(TextureRequest),
    OriginalMeshes,
    EditFeatures {
        commands: Vec<(String, String)>,
        preview: bool,
    },
}

#[derive(Serialize, Deserialize)]
pub(super) struct Body {
    pub feature: u64,
    pub name: String,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub color: Option<[f32; 3]>,
    pub finish: Option<[f64; 3]>,
    pub opacity: f32,
    pub closed: bool,
    pub triangle_faces: Vec<u32>,
    pub triangles: Vec<[u32; 3]>,
    pub edges: Vec<Vec<[f64; 3]>>,
}

impl From<BodyMesh> for Body {
    fn from(b: BodyMesh) -> Self {
        Self {
            feature: b.feature,
            name: b.name,
            positions: b.positions,
            normals: b.normals,
            color: b.color,
            finish: b.finish,
            opacity: b.opacity,
            closed: b.closed,
            triangle_faces: b.triangle_faces,
            triangles: b.triangles,
            edges: b.edges,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Scene {
    pub source_revision: u64,
    pub history: vibeshape_workbench::history::History,
    pub fingerprint: [u8; 32],
    pub bodies: Vec<Body>,
    pub body_entries: Vec<vibeshape_workbench::BodyEntry>,
    pub volume: Option<f64>,
    pub picture_unavailable: Option<String>,
    pub units: vibeshape_document::units::DisplayUnits,
    pub sketch: Option<crate::sketch_ui::Sketch>,
    pub result: String,
    pub changed: bool,
    pub recovery: Option<Result<Vec<u8>, String>>,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Output {
    Recipe(super::recipes::Output),
    Pick(Option<SurfaceHit>),
    SelectionStack(Vec<SurfaceHit>),
    DeletePlan(u64, vibeshape_workbench::history::repair::DeletePlan),
    ComponentSnapshot(ComponentLibrarySnapshot),
    ComponentSource(Vec<u8>),
    InspectBody(String, BodySummary),
    InspectElement(Element),
    FabricationSnapshot(FabricationSnapshot),
    FabricationPreview(FabricationSnapshot, Vec<Body>),
    TextureSnapshot(TextureSnapshot),
    TexturePreview(TexturePreview),
    OriginalMeshes(Vec<Body>),
    FeaturePreview(Vec<Body>),
    Scene(Scene),
    Bytes(Vec<u8>),
    Drawing(
        vibeshape_workbench::DrawingSnapshot,
        [u8; 32],
        Option<Result<Vec<u8>, String>>,
    ),
    Assembly(vibeshape_workbench::assembly::Assembly),
}

pub(super) type Response = Result<Output, String>;

fn scene(
    engine: &NativeSession,
    meshes: Vec<BodyMesh>,
    measurements: Value,
    inspection: Option<Value>,
    result: String,
    changed: bool,
    recovery: Option<Result<Vec<u8>, String>>,
) -> Response {
    let bodies = meshes.into_iter().map(Body::from).collect();
    let volume = measurements["total"]["volume_mm3"].as_f64();
    let sketch = inspection
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| format!("Invalid sketch inspection: {e}"))?;
    Ok(Output::Scene(Scene {
        source_revision: engine.source_revision(),
        history: engine.history(),
        body_entries: engine.body_entries().map_err(|e| e.to_string())?,
        fingerprint: engine.content_fingerprint().map_err(|e| e.to_string())?,
        bodies,
        picture_unavailable: engine.picture_unavailable(),
        units: engine.display_units().map_err(|e| e.to_string())?,
        volume,
        result,
        changed,
        recovery,
        sketch,
    }))
}

fn captured_scene(
    engine: &NativeSession,
    capture: vibeshape_workbench::Capture<impl serde::Serialize>,
    previous: u64,
) -> Response {
    captured_scene_with_checkpoint(engine, capture, previous, false)
}

fn captured_scene_with_checkpoint(
    engine: &NativeSession,
    capture: vibeshape_workbench::Capture<impl serde::Serialize>,
    previous: u64,
    checkpoint: bool,
) -> Response {
    let note = serde_json::to_string_pretty(&capture.reply).map_err(|e| e.to_string())?;
    let changed = capture.source_revision != previous;
    scene(
        engine,
        capture.meshes,
        capture.measurements,
        capture.active_sketch,
        note,
        changed,
        (changed || checkpoint).then(|| engine.save_archive_bytes().map_err(|e| e.to_string())),
    )
}

pub(super) fn handle(engine: &mut NativeSession, req: Request) -> Response {
    match req {
        Request::ApplyPrint(stage) => {
            let previous = engine.source_revision();
            let capture = engine
                .apply_print_optimization(&stage)
                .map_err(|e| e.to_string())?;
            captured_scene(engine, capture, previous)
        }
        Request::Recipe(request) => {
            let previous = engine.source_revision();
            match super::recipes::dispatch(engine, request)? {
                super::recipes::Evaluated::Reply(output) => Ok(Output::Recipe(output)),
                super::recipes::Evaluated::Applied(capture) => {
                    captured_scene(engine, capture, previous)
                }
            }
        }
        Request::Apply {
            command,
            parameters,
        } => {
            let params = serde_json::from_str(&parameters)
                .map_err(|e| format!("Invalid parameters: {e}"))?;
            let previous = engine.source_revision();
            let open_sketch = engine.active_sketch();
            let capture = engine
                .apply_with_capture(&command, &params)
                .map_err(|e| e.to_string())?;
            let closed_sketch = open_sketch.is_some() && engine.active_sketch().is_none();
            captured_scene_with_checkpoint(engine, capture, previous, closed_sketch)
        }
        Request::EditFeatures { commands, preview } => {
            let previous = engine.source_revision();
            let commands = commands
                .iter()
                .map(|(id, params)| {
                    serde_json::from_str(params)
                        .map(|p| (id.as_str(), p))
                        .map_err(|e| e.to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            if preview {
                return engine
                    .preview_batch(&commands)
                    .map(|meshes| {
                        Output::FeaturePreview(meshes.into_iter().map(Body::from).collect())
                    })
                    .map_err(|e| e.to_string());
            }
            let capture = engine
                .apply_batch_with_capture(&commands)
                .map_err(|e| e.to_string())?;
            captured_scene(engine, capture, previous)
        }
        Request::Import(request) => {
            let previous = engine.source_revision();
            let capture = engine
                .import_with_capture(&request)
                .map_err(|e| e.to_string())?;
            captured_scene(engine, capture, previous)
        }
        Request::Recover(bytes, next) => {
            if bytes.starts_with(&ARCHIVE_MAGIC) {
                engine
                    .load_archive_bytes(&bytes)
                    .map_err(|e| format!("Could not restore the last edit: {e}"))?;
            } else {
                engine
                    .load_bytes(&bytes)
                    .map_err(|e| format!("Could not restore the design: {e}"))?;
            }
            handle(engine, *next)
        }
        Request::Project {
            repair_link,
            body,
            face_point,
            edge,
        } => {
            let reference = if let Some(index) = edge {
                let edge = engine
                    .inspect_element(Reference {
                        body: body.clone(),
                        kind: vibeshape_workbench::inspection::Kind::Edge,
                        index: index as usize,
                    })
                    .map_err(|e| e.to_string())?;
                let midpoint = edge
                    .points
                    .iter()
                    .find(|p| p.label == "Midpoint")
                    .ok_or("The edge midpoint is unavailable.")?;
                serde_json::json!({"edge":midpoint.xyz,"body":body})
            } else {
                serde_json::json!({"face":face_point,"body":body})
            };
            let before = engine.source_revision();
            let (cmd, params) = if let Some(link) = repair_link {
                (
                    "sketch.repair_link",
                    serde_json::json!({"link":link,"ref":reference}),
                )
            } else {
                (
                    "sketch.project",
                    serde_json::json!({"refs":[reference],"construction":true,"projection_link":true}),
                )
            };
            let capture = engine
                .apply_with_capture(cmd, &params)
                .map_err(|e| e.to_string())?;
            captured_scene(engine, capture, before)
        }
        Request::PlanDelete(ids) => engine.plan_delete(&ids).map(|p|Output::DeletePlan(engine.source_revision(), p)).map_err(|e|e.to_string()),
        Request::SelectionStack(ray) => engine
            .pick_face_stack(ray.origin, ray.dir)
            .map(Output::SelectionStack)
            .map_err(|e| e.to_string()),
        Request::Pick(ray, mount, position) => {
            let reply = engine
                .pick_at_history(position, &serde_json::json!({"rays":[ray]}))
                .map_err(|e| e.to_string())?;
            let mut hit: Option<SurfaceHit> =
                serde_json::from_value(reply["hits"][0].clone()).map_err(|e| e.to_string())?;
            if mount && let Some(h) = &mut hit {
                h.point = engine
                    .mount_face_center(&h.body, h.face)
                    .map_err(|e| e.to_string())?;
            }
            Ok(Output::Pick(hit))
        }
        Request::Template(bytes) => {
            let doc =
                vibeshape_document::Document::from_bytes(&bytes).map_err(|e| e.to_string())?;
            let mut next = NativeSession::new();
            let expr = |s: &str| s.replace('#', "");
            let dims = doc.dimensions();
            let [w, d, h] = doc.dimension_expressions().map(|s| expr(&s));
            let mut cmds = Vec::new();
            for (p, unit) in doc.ordered_variables().map_err(|e| e.to_string())? {
                cmds.push((
                    "parameters.add",
                    serde_json::json!({"name":p.name,"expression":expr(&p.expression),"unit":unit}),
                ));
            }
            cmds.extend([
                ("sketch.create",serde_json::json!({"plane":"XY","name":"Rectangle sketch"})),
                ("sketch.draw.dimensioned",serde_json::json!({"command":"sketch.rectangle.two_point","params":{"p0":[0,0],"p1":[dims.width,dims.depth]},"dimensions":{"width":w,"height":d},"locate":true})),
                ("sketch.finish",serde_json::json!({})),
                ("solid.extrude",serde_json::json!({"distance":h,"name":"Extrusion","body_name":"Body","operation":"new"}))
            ]);
            if !doc.display_units().is_default() {
                cmds.push(vibeshape_workbench::units::command(doc.display_units()));
            }
            let before = next.source_revision();
            let capture = next
                .apply_batch_with_capture(&cmds)
                .map_err(|e| e.to_string())?;
            let expected = dims.width * dims.depth * dims.height;
            let actual = capture.measurements["total"]["volume_mm3"]
                .as_f64()
                .ok_or("Could not measure the converted model.")?;
            if (expected - actual).abs() > 1e-8 * expected.max(1.) {
                return Err("The converted design did not reproduce the template volume.".into());
            }
            let response = captured_scene(&next, capture, before)?;
            *engine = next;
            Ok(response)
        }
        Request::Open(bytes) => {
            let (next, history) = if bytes.starts_with(&ARCHIVE_MAGIC) {
                NativeSession::from_archive_bytes(&bytes).map_err(|e| e.to_string())?
            } else {
                (
                    NativeSession::from_bytes(&bytes).map_err(|e| e.to_string())?,
                    ArchiveHistory::Restored,
                )
            };
            let note = match history {
                ArchiveHistory::Restored => String::new(),
                ArchiveHistory::HeadOnly { reason } => {
                    format!("Restored the saved design. Undo history unavailable: {reason}")
                }
            };
            let response = scene(
                &next,
                next.display_meshes().map_err(|e| e.to_string())?,
                next.measurements().map_err(|e| e.to_string())?,
                next.inspect_active_sketch().map_err(|e| e.to_string())?,
                note,
                false,
                Some(Ok(bytes)),
            )?;
            *engine = next;
            Ok(response)
        }
        Request::Save => engine
            .save_archive_bytes()
            .map(Output::Bytes)
            .map_err(|e| e.to_string()),
        Request::Drawing { command, sheet } => {
            let previous = engine.source_revision();
            let snap = match command {
                Some((command, params)) => {
                    let params = serde_json::from_str(&params).map_err(|e| e.to_string())?;
                    engine.apply_drawing(&command, &params, sheet.as_deref())
                }
                None => engine.drawing_snapshot(sheet.as_deref()),
            }
            .map_err(|e| e.to_string())?;
            let bytes = (previous != snap.source_revision)
                .then(|| engine.save_archive_bytes().map_err(|e| e.to_string()));
            Ok(Output::Drawing(
                snap,
                engine.content_fingerprint().map_err(|e| e.to_string())?,
                bytes,
            ))
        }
        Request::DrawingExport(format, sheet) => engine
            .export_drawing_bytes(format, sheet.as_deref())
            .map(Output::Bytes)
            .map_err(|e| e.to_string()),
        Request::ComponentSnapshot => engine
            .component_library_snapshot()
            .map(Output::ComponentSnapshot)
            .map_err(|e| e.to_string()),
        Request::ComponentCapture(source) => engine
            .capture_component(&source)
            .map(Output::ComponentSource)
            .map_err(|e| e.to_string()),
        Request::ComponentApply(edit) => {
            let previous = engine.source_revision();
            let capture = engine
                .apply_component_with_capture(&edit)
                .map_err(|e| e.to_string())?;
            captured_scene(engine, capture, previous)
        }
        Request::InspectBody(name) => engine
            .inspect_body(&name)
            .map(|summary| Output::InspectBody(name, summary))
            .map_err(|e| e.to_string()),
        Request::InspectElement(r) => engine
            .inspect_element(r)
            .map(Output::InspectElement)
            .map_err(|e| e.to_string()),
        Request::FabricationSnapshot => engine
            .fabrication_snapshot()
            .map(Output::FabricationSnapshot)
            .map_err(|e| e.to_string()),
        Request::FabricationPreview(req) => {
            let capture = engine
                .preview_fabrication(&req)
                .map_err(|e| e.to_string())?;
            Ok(Output::FabricationPreview(
                capture.reply,
                capture.meshes.into_iter().map(Body::from).collect(),
            ))
        }
        Request::FabricationApply(req) => {
            let previous = engine.source_revision();
            let capture = engine.apply_fabrication(&req).map_err(|e| e.to_string())?;
            captured_scene(engine, capture, previous)
        }
        Request::TextureSnapshot => engine
            .texture_snapshot()
            .map(Output::TextureSnapshot)
            .map_err(|e| e.to_string()),
        Request::TexturePreview(request) => engine
            .preview_texture(&request)
            .map(Output::TexturePreview)
            .map_err(|e| e.to_string()),
        Request::TextureApply(request) => {
            let previous = engine.source_revision();
            let capture = engine.apply_texture(&request).map_err(|e| e.to_string())?;
            scene(
                engine,
                capture.meshes,
                capture.measurements,
                capture.active_sketch,
                String::new(),
                capture.source_revision != previous,
                (capture.source_revision != previous)
                    .then(|| engine.save_archive_bytes().map_err(|e| e.to_string())),
            )
        }
        Request::OriginalMeshes => engine
            .visible_meshes()
            .map(|bodies| Output::OriginalMeshes(bodies.into_iter().map(Body::from).collect()))
            .map_err(|e| e.to_string()),
        Request::Assembly => engine
            .assembly_snapshot()
            .map(Output::Assembly)
            .map_err(|e| e.to_string()),
        Request::Export(format, body) => {
            vibeshape_derived::export_parts(engine, format, body.as_deref()).map(Output::Bytes)
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn execute_workbench(bytes: &[u8]) -> Result<Vec<u8>, wasm_bindgen::JsValue> {
    use std::cell::RefCell;
    thread_local! { static SESSION: RefCell<NativeSession> = RefCell::new(NativeSession::new()); }
    let req =
        postcard::from_bytes(bytes).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))?;
    let response = SESSION.with(|s| handle(&mut s.borrow_mut(), req));
    postcard::to_allocvec(&response).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))
}

#[cfg(test)]
mod worker_payload_tests {
    use super::*;
    use vibeshape_workbench::fabrication::{Compound, FabricationSpec};
    use vibeshape_workbench::texture::{BodyTarget, Layer};

    #[test]
    fn finishing_a_sketch_autosaves_the_closed_editor_without_dirtying_its_design() {
        let mut session = NativeSession::new();
        let apply = |session: &mut NativeSession, command: &str, parameters: serde_json::Value| {
            let response = handle(
                session,
                Request::Apply {
                    command: command.into(),
                    parameters: parameters.to_string(),
                },
            )
            .unwrap();
            let Output::Scene(scene) = response else {
                panic!("expected scene");
            };
            scene
        };
        apply(
            &mut session,
            "sketch.create",
            serde_json::json!({"plane":"XY"}),
        );
        let authored = apply(
            &mut session,
            "sketch.line",
            serde_json::json!({"points":[[2,3],[6,9]]}),
        );
        let finished = apply(&mut session, "sketch.finish", serde_json::json!({}));
        assert_eq!(finished.source_revision, authored.source_revision);
        assert_eq!(finished.fingerprint, authored.fingerprint);
        assert!(!finished.changed && finished.sketch.is_none());
        let bytes = finished.recovery.unwrap().unwrap();
        let (reopened, _) = NativeSession::from_archive_bytes(&bytes).unwrap();
        assert!(reopened.active_sketch().is_none());
    }

    #[test]
    fn optional_authoring_fields_survive_the_browser_worker_protocol() {
        let materials = TextureRequest {
            source_revision: 2,
            target: BodyTarget {
                feature: 3,
                body: "Body1".into(),
            },
            layers: vec![
                Layer::default(),
                Layer {
                    id: Some("018f2282-ba82-7310-916b-4619e376edc4".into()),
                    ..Layer::default()
                },
            ],
        };
        let request = Request::TexturePreview(materials.clone());
        let bytes = postcard::to_allocvec(&request).unwrap();
        let Request::TexturePreview(restored) = postcard::from_bytes(&bytes).unwrap() else {
            panic!("expected relief draft")
        };
        assert_eq!(restored, materials);
        for suppressed in [None, Some(false), Some(true)] {
            let edit = FabricationRequest {
                source_revision: 2,
                feature: None,
                name: "Compound".into(),
                spec: FabricationSpec::Compound(Compound {
                    bodies: vec!["Body1".into(), "Body2".into()],
                }),
                suppressed,
            };
            let bytes = postcard::to_allocvec(&Request::FabricationPreview(edit.clone())).unwrap();
            let Request::FabricationPreview(restored) = postcard::from_bytes(&bytes).unwrap()
            else {
                panic!("expected fabrication draft")
            };
            assert_eq!(restored, edit);
        }
    }
}
