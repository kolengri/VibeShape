//! Editable surface relief stored with the CAD design and evaluated on derived meshes.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use solidcraft_engine::{
    Session,
    doc::{Document, ModelBody, naming},
};

use crate::{BodyMesh, Capture, Error, NativeSession, policy, scene};

pub use vibeshape_texture::{
    Axis, Blend, BrushStroke, Direction, HeightMap, Layer, MAX_BRUSH_STROKES, MAX_IMAGE_DIMENSION,
    MAX_LAYERS, Mask, Mesh, Pattern, Projection, decode_height_map,
};
use vibeshape_texture::{MeshRef, Quality, ResolvedLayer, relief};

pub(crate) const SET: &str = "document.metadata.set";
const KEYS: [&str; 4] = [
    "org.vibeshape.texture.0",
    "org.vibeshape.texture.1",
    "org.vibeshape.texture.2",
    "org.vibeshape.texture.3",
];
const PART_LIMIT: usize = 40 * 1024;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyTarget {
    pub feature: u64,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureRequest {
    pub source_revision: u64,
    pub target: BodyTarget,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextureBody {
    pub target: BodyTarget,
    pub suggested_tile_mm: f64,
    /// Map from current tessellation face index to proven persistent face name.
    pub face_names: Vec<Option<String>>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextureSnapshot {
    pub source_revision: u64,
    pub bodies: Vec<TextureBody>,
    pub unresolved: Vec<BodyTarget>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TexturePreview {
    pub source_revision: u64,
    pub target: BodyTarget,
    pub mesh: Mesh,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stored {
    version: u8,
    pub(crate) bodies: Vec<StoredBody>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoredBody {
    pub(crate) target: BodyTarget,
    pub(crate) layers: Vec<Layer>,
}

impl NativeSession {
    pub fn picture_unavailable(&self) -> Option<String> {
        if !self.engine.doc.occurrences.is_empty() {
            return Some("Pictures of assembly occurrences are unavailable.".into());
        }
        match stored(&self.engine.doc) {
            Ok(data) => data
                .bodies
                .iter()
                .any(|entry| {
                    self.engine.body_visible(&entry.target.body)
                        && entry.layers.iter().any(|l| l.enabled)
                })
                .then(|| {
                    "Disable surface relief on visible bodies before rendering a picture."
                        .to_owned()
                }),
            Err(e) => Some(e.to_string()),
        }
    }

    pub fn texture_snapshot(&self) -> Result<TextureSnapshot, Error> {
        policy::without_files(|| texture_snapshot(&self.engine, self.source_revision()))
    }

    pub fn preview_texture(&self, request: &TextureRequest) -> Result<TexturePreview, Error> {
        self.check_texture_revision(request)?;
        policy::without_files(|| {
            let meshes = self.visible_meshes()?;
            let mesh = find_mesh(&meshes, &request.target)?;
            let state = self.engine.world_state()?;
            let body = find_body(&state.bodies, &request.target)?;
            let mesh = evaluate(
                body,
                mesh,
                &request.layers,
                Quality::preview(&request.layers),
            )?;
            Ok(TexturePreview {
                source_revision: self.source_revision(),
                target: request.target.clone(),
                mesh,
            })
        })
    }

    /// The reviewed draft becomes one authored CAD edit after manufacturing and scene preflight.
    pub fn apply_texture(
        &mut self,
        request: &TextureRequest,
    ) -> Result<Capture<TextureSnapshot>, Error> {
        self.check_texture_revision(request)?;
        self.apply_texture_stacks(&[StoredBody {
            target: request.target.clone(),
            layers: request.layers.clone(),
        }])
    }

    /// Replace the affected stacks together when a layer moves between a feature's outputs.
    pub(crate) fn apply_texture_stacks(
        &mut self,
        changes: &[StoredBody],
    ) -> Result<Capture<TextureSnapshot>, Error> {
        let mut stored = stored(&self.engine.doc)?;
        let state = self.engine.world_state()?;
        for change in changes {
            stored.bodies.retain(|entry| entry.target != change.target);
            if !change.layers.is_empty() {
                find_body(&state.bodies, &change.target)?;
                stored.bodies.push(change.clone());
            }
        }
        stored.bodies.sort_by(|a, b| a.target.cmp(&b.target));
        ensure_layer_ids(&mut stored.bodies);
        let params = encode(stored)?;
        self.apply_one(SET, &params, |candidate, _, revision| {
            let state = candidate.world_state()?;
            for change in changes
                .iter()
                .filter(|change| change.layers.iter().any(|layer| layer.enabled))
            {
                let body = find_body(&state.bodies, &change.target)?;
                let mesh = scene::body_mesh(body)?;
                evaluate(
                    body,
                    &mesh,
                    &change.layers,
                    Quality::manufacturing(&change.layers),
                )?;
            }
            scene::capture(candidate, texture_snapshot(candidate, revision)?, revision)
        })
    }

    /// Visible meshes with approved relief for STL, 3MF, OBJ, or GLB. STEP uses the exact design.
    pub fn textured_meshes(&self) -> Result<Vec<BodyMesh>, Error> {
        policy::without_files(|| {
            let mut meshes = self.visible_meshes()?;
            apply_to_meshes(&self.engine, &mut meshes, true)?;
            Ok(meshes)
        })
    }

    /// Manufacturing uses the authored parts, independently of viewport visibility.
    pub fn manufacturing_meshes(&self, selected: Option<&str>) -> Result<Vec<BodyMesh>, Error> {
        policy::without_files(|| {
            let state = self.engine.world_state()?;
            let painted = self.engine.doc.painted(&state);
            let mut meshes = painted.bodies.iter()
                .filter(|b| selected.is_none_or(|name| name == b.name))
                .map(scene::body_mesh)
                .collect::<Result<Vec<_>, _>>()?;
            if selected.is_some() && meshes.len() != 1 {
                return Err(Error::Design("The export body is missing or ambiguous.".into()));
            }
            apply_to_meshes(&self.engine, &mut meshes, true)?;
            Ok(meshes)
        })
    }

    /// Preview-quality display meshes with committed relief, including after reopen.
    pub fn display_meshes(&self) -> Result<Vec<BodyMesh>, Error> {
        policy::without_files(|| {
            let mut meshes = self.visible_meshes()?;
            apply_to_meshes(&self.engine, &mut meshes, false)?;
            Ok(meshes)
        })
    }

    fn check_texture_revision(&self, request: &TextureRequest) -> Result<(), Error> {
        if self.source_revision() != request.source_revision {
            return Err(Error::Design(
                "The source model changed. Refresh the relief draft before continuing.".into(),
            ));
        }
        Ok(())
    }
}

fn texture_snapshot(engine: &Session, source_revision: u64) -> Result<TextureSnapshot, Error> {
    let mut stored = stored(&engine.doc)?;
    ensure_layer_ids(&mut stored.bodies);
    let world = engine.world_state()?;
    let mut unresolved: BTreeSet<_> = stored
        .bodies
        .iter()
        .map(|entry| entry.target.clone())
        .collect();
    let bodies = world
        .bodies
        .iter()
        .filter(|body| eligible(body) && engine.body_visible(&body.name))
        .map(|body| {
            let target = BodyTarget {
                feature: body.feature,
                body: body.name.clone(),
            };
            let names = face_names(body);
            let layers = stored
                .bodies
                .iter()
                .find(|entry| entry.target == target)
                .map_or_else(Vec::new, |entry| entry.layers.clone());
            if layers
                .iter()
                .filter(|layer| layer.enabled)
                .flat_map(|layer| &layer.faces)
                .all(|name| names.iter().filter(|n| n.as_ref() == Some(name)).count() == 1)
            {
                unresolved.remove(&target);
            }
            let mesh = body.mesh();
            // The subdivision cost scales with squared edge length. Leave room for
            // neighboring triangles to split around shared edges on both output meshes.
            let squared_span: f64 = mesh
                .triangles
                .iter()
                .map(|tri| {
                    let p = tri.map(|i| mesh.positions[i as usize]);
                    [(0, 1), (1, 2), (2, 0)]
                        .into_iter()
                        .map(|(a, b)| {
                            (p[a].x - p[b].x).powi(2)
                                + (p[a].y - p[b].y).powi(2)
                                + (p[a].z - p[b].z).powi(2)
                        })
                        .fold(0.0, f64::max)
                })
                .sum();
            let suggested_tile_mm = (16.0 * (squared_span / 160_000.0).sqrt()).ceil().max(3.0);
            TextureBody {
                target,
                suggested_tile_mm,
                face_names: names,
                layers,
            }
        })
        .collect();
    // Hidden bodies retain their layers. Only absent bodies and missing references need repair.
    unresolved.retain(|target| {
        world
            .bodies
            .iter()
            .find(|body| has_target(body, target))
            .is_none_or(|body| engine.body_visible(&body.name))
    });
    Ok(TextureSnapshot {
        source_revision,
        bodies,
        unresolved: unresolved.into_iter().collect(),
    })
}

fn eligible(body: &ModelBody) -> bool {
    body.source_name.is_none() && !body.body.is_mesh()
}

fn has_target(body: &ModelBody, target: &BodyTarget) -> bool {
    eligible(body) && body.feature == target.feature && body.name == target.body
}

pub(crate) fn find_body<'a>(
    bodies: &'a [ModelBody],
    target: &BodyTarget,
) -> Result<&'a ModelBody, Error> {
    bodies
        .iter()
        .find(|body| has_target(body, target))
        .ok_or_else(|| Error::Design("The selected exact relief body no longer exists".into()))
}

fn find_mesh<'a>(meshes: &'a [BodyMesh], target: &BodyTarget) -> Result<&'a BodyMesh, Error> {
    meshes
        .iter()
        .find(|mesh| mesh.name == target.body && mesh.feature == target.feature)
        .ok_or_else(|| Error::Design("The selected relief body is missing or hidden".into()))
}

pub(crate) fn face_names(body: &ModelBody) -> Vec<Option<String>> {
    let names = naming::face_names(body);
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            (!name.is_empty() && naming::face_name_exact(body, index)).then(|| name.clone())
        })
        .collect()
}

fn evaluate(
    body: &ModelBody,
    mesh: &BodyMesh,
    layers: &[Layer],
    quality: Quality,
) -> Result<Mesh, Error> {
    validate_layers(layers)?;
    let names = face_names(body);
    let resolve = |layer: &Layer| -> Result<Option<Vec<u32>>, Error> {
        if layer.faces.is_empty() {
            return Ok(None);
        }
        layer
            .faces
            .iter()
            .map(|face| {
                let mut indices = names
                    .iter()
                    .enumerate()
                    .filter(|(_, name)| name.as_ref() == Some(face));
                let exact = indices.next().filter(|_| indices.next().is_none());
                exact.map(|(index, _)| index as u32).ok_or_else(|| {
                    Error::Design(format!("Relief face {face} on {} needs repair", body.name))
                })
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    };
    let active = || layers.iter().filter(|layer| layer.enabled);
    let ids = active().map(resolve).collect::<Result<Vec<_>, _>>()?;
    let layers: Vec<_> = active()
        .zip(&ids)
        .map(|(layer, ids)| ResolvedLayer {
            layer,
            face_ids: ids.as_deref(),
        })
        .collect();
    let source = MeshRef {
        positions: &mesh.positions,
        normals: &mesh.normals,
        triangles: &mesh.triangles,
        triangle_faces: &mesh.triangle_faces,
    };
    relief(source, &layers, quality).map_err(|error| Error::Design(error.to_string()))
}

pub(crate) fn apply_to_meshes(
    engine: &Session,
    meshes: &mut [BodyMesh],
    manufacturing: bool,
) -> Result<(), Error> {
    let stored = stored(&engine.doc)?;
    if stored.bodies.is_empty() {
        return Ok(());
    }
    let world = engine.world_state()?;
    for mesh in meshes {
        let Some(entry) = stored
            .bodies
            .iter()
            .find(|entry| entry.target.feature == mesh.feature && entry.target.body == mesh.name)
        else {
            continue;
        };
        if !entry.layers.iter().any(|layer| layer.enabled) {
            continue;
        }
        let body = find_body(&world.bodies, &entry.target)?;
        let quality = if manufacturing {
            Quality::manufacturing(&entry.layers)
        } else {
            Quality::preview(&entry.layers)
        };
        let result = evaluate(body, mesh, &entry.layers, quality);
        let textured = match result {
            Ok(textured) => textured,
            // A geometry edit may invalidate face names or relief dimensions. Keep original
            // model display available for repair and fail the explicit relief export.
            Err(_) if !manufacturing => continue,
            Err(error) => return Err(error),
        };
        mesh.positions = textured.positions;
        mesh.normals = textured.normals;
        mesh.triangles = textured.triangles;
        mesh.triangle_faces = textured.triangle_faces;
    }
    Ok(())
}

fn validate_layers(layers: &[Layer]) -> Result<(), Error> {
    if layers.len() > MAX_LAYERS {
        return Err(Error::Design(
            "A body can have up to four relief layers".into(),
        ));
    }
    for layer in layers {
        layer
            .validate()
            .map_err(|error| Error::Design(error.to_string()))?;
        if layer.faces.iter().collect::<BTreeSet<_>>().len() != layer.faces.len() {
            return Err(Error::Design(
                "Relief face references must be unique".into(),
            ));
        }
    }
    Ok(())
}

fn encode(stored: Stored) -> Result<Value, Error> {
    validate_stored(&stored)?;
    let mut parts = Map::new();
    let text = if stored.bodies.is_empty() {
        String::new()
    } else {
        serde_json::to_string(&Stored {
            version: 1,
            ..stored
        })
        .map_err(|error| Error::Design(error.to_string()))?
    };
    let mut tail = text.as_str();
    for key in KEYS {
        let mut at = tail.len().min(PART_LIMIT);
        while !tail.is_char_boundary(at) {
            at -= 1;
        }
        let (part, rest) = tail.split_at(at);
        parts.insert(
            key.into(),
            if part.is_empty() {
                Value::Null
            } else {
                json!({"part":part})
            },
        );
        tail = rest;
    }
    if !tail.is_empty() {
        return Err(Error::Design(
            "Saved texture layers exceed the 160 KiB design metadata budget".into(),
        ));
    }
    Ok(json!({"values": parts}))
}

fn decode(parts: &Map<String, Value>) -> Result<Stored, Error> {
    let invalid = || Error::Design("Invalid saved relief layer record".into());
    let mut text = String::new();
    let mut ended = false;
    for key in KEYS {
        let Some(part) = parts.get(key).filter(|value| !value.is_null()) else {
            ended = true;
            continue;
        };
        let part = part
            .as_object()
            .filter(|fields| fields.len() == 1)
            .and_then(|fields| fields.get("part"))
            .and_then(Value::as_str)
            .filter(|part| !part.is_empty() && part.len() <= PART_LIMIT && !ended)
            .ok_or_else(invalid)?;
        text.push_str(part);
    }
    if text.is_empty() {
        return Ok(Stored::default());
    }
    let data: Stored = serde_json::from_str(&text).map_err(|_| invalid())?;
    if data.version != 1 || data.bodies.is_empty() {
        return Err(invalid());
    }
    validate_stored(&data)?;
    Ok(data)
}

fn validate_stored(data: &Stored) -> Result<(), Error> {
    let mut targets = BTreeSet::new();
    let mut layer_ids = BTreeSet::new();
    for entry in &data.bodies {
        if entry.layers.is_empty()
            || entry.target.body.is_empty()
            || entry.target.body.len() > 1024
            || !targets.insert(&entry.target)
        {
            return Err(Error::Design("Invalid saved relief body record".into()));
        }
        validate_layers(&entry.layers)?;
        if !entry
            .layers
            .iter()
            .filter_map(|layer| layer.id.as_ref())
            .all(|id| layer_ids.insert(id))
        {
            return Err(Error::Design(
                "Relief layer IDs must be unique in the design".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn stored(document: &Document) -> Result<Stored, Error> {
    decode(&document.metadata.0)
}

/// Old files and new UI layers without IDs get deterministic UUIDv8 identities. Preserve
/// every persisted ID so editing or reordering a layer keeps its identity.
pub(crate) fn ensure_layer_ids(bodies: &mut [StoredBody]) {
    let mut used: BTreeSet<_> = bodies
        .iter()
        .flat_map(|body| body.layers.iter())
        .filter_map(|layer| layer.id.clone())
        .collect();
    for body in bodies {
        for (index, layer) in body.layers.iter_mut().enumerate() {
            layer.id.get_or_insert_with(|| {
                for salt in 0u64.. {
                    let mut hash = Sha256::new();
                    hash.update(b"VibeShape legacy relief layer\0");
                    hash.update(body.target.feature.to_be_bytes());
                    hash.update((index as u64).to_be_bytes());
                    hash.update(salt.to_be_bytes());
                    hash.update(body.target.body.as_bytes());
                    let mut bytes = hash.finalize();
                    bytes[6] = 0x80 | (bytes[6] & 0x0f);
                    bytes[8] = 0x80 | (bytes[8] & 0x3f);
                    let id = [0..4, 4..6, 6..8, 8..10, 10..16]
                        .map(|group| {
                            bytes[group]
                                .iter()
                                .map(|b| format!("{b:02x}"))
                                .collect::<String>()
                        })
                        .join("-");
                    if used.insert(id.clone()) {
                        return id;
                    }
                }
                unreachable!("bounded layer count cannot exhaust the ID space")
            });
        }
    }
}

pub(crate) fn validate_change(params: &Value) -> Result<(), Error> {
    let invalid =
        || Error::InvalidParams("Only typed VibeShape surface relief metadata is available".into());
    let object = params
        .as_object()
        .filter(|fields| fields.len() == 1)
        .ok_or_else(invalid)?;
    let values = object
        .get("values")
        .and_then(Value::as_object)
        .filter(|values| {
            values.len() == KEYS.len() && KEYS.iter().all(|key| values.contains_key(*key))
        })
        .ok_or_else(invalid)?;
    decode(values).map(|_| ())
}

pub(crate) fn validate_document(document: &Document) -> Result<(), Error> {
    stored(document).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ArchiveHistory;

    #[test]
    fn editable_face_relief_previews_exports_and_replays_undo_and_redo() {
        let mut session = NativeSession::new();
        session
            .apply(
                "solid.box",
                &json!({"length":6,"width":6,"height":6,"body_name":"Plate"}),
            )
            .unwrap();
        let original = session.visible_meshes().unwrap();
        let exact_step = session.export_step_bytes().unwrap();
        let snapshot = session.texture_snapshot().unwrap();
        let body = &snapshot.bodies[0];
        let pick = session
            .apply(
                "view.pick",
                &json!({"rays":[{"origin":[3,3,20],"dir":[0,0,-1]}]}),
            )
            .unwrap();
        let face = pick["hits"][0]["face"].as_u64().unwrap() as usize;
        let name = body.face_names[face].clone().expect("stable box face");
        let layer = Layer {
            faces: vec![name],
            size_mm: [6.0, 6.0],
            height_mm: 0.2,
            ..Layer::default()
        };
        let request = TextureRequest {
            source_revision: snapshot.source_revision,
            target: body.target.clone(),
            layers: vec![layer.clone()],
        };
        let preview = session.preview_texture(&request).unwrap();
        assert_eq!(session.source_revision(), snapshot.source_revision);
        assert!(preview.mesh.positions.iter().any(|p| p[2] > 6.01));
        let capture = session.apply_texture(&request).unwrap();
        assert_eq!(capture.source_revision, snapshot.source_revision + 1);
        assert!(capture.meshes[0].triangles.len() > original[0].triangles.len());
        assert_eq!(session.visible_meshes().unwrap(), original);
        let step = session.export_step_bytes().unwrap();
        let content = |bytes: Vec<u8>| {
            let text = String::from_utf8(bytes).unwrap();
            text.split_once("DATA;").unwrap().1.to_owned()
        };
        assert_eq!(content(step), content(exact_step));
        let manufacturing = session.textured_meshes().unwrap();
        assert!(manufacturing[0].positions.iter().any(|p| p[2] > 6.01));
        assert!(manufacturing[0].triangles.len() >= capture.meshes[0].triangles.len());

        let (mut reopened, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, ArchiveHistory::Restored);
        let reopened_layers = reopened.texture_snapshot().unwrap().bodies.remove(0).layers;
        assert_eq!(reopened_layers, capture.reply.bodies[0].layers);
        assert!(reopened_layers[0].id.is_some());
        assert_eq!(
            Layer {
                id: None,
                ..reopened_layers[0].clone()
            },
            layer
        );
        reopened.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(
            reopened.texture_snapshot().unwrap().bodies[0].layers,
            vec![]
        );
        assert_eq!(reopened.textured_meshes().unwrap(), original);
        reopened.apply("edit.redo", &json!({})).unwrap();
        assert_eq!(reopened.textured_meshes().unwrap(), manufacturing);
        assert!(reopened.apply_texture(&request).is_err());
        assert!(
            reopened
                .apply(
                    "document.metadata.set",
                    &json!({"key":"title","value":"Not allowed"})
                )
                .is_err()
        );
    }
}
