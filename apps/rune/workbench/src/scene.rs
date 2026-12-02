use std::collections::BTreeMap;

use serde_json::{Value, json};
use solidcraft_engine::{Session, doc::ModelBody};

use crate::Error;

/// One visible body in world millimeters. Face and triangle indices belong to this mesh snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyMesh {
    pub name: String,
    pub feature: u64,
    pub color: Option<[f32; 3]>,
    /// Metallicity, perceptual roughness and dielectric IOR of an authored opaque finish.
    pub finish: Option<[f64; 3]>,
    pub opacity: f32,
    pub closed: bool,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub triangle_faces: Vec<u32>,
    pub edges: Vec<Vec<[f64; 3]>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct BodyEntry {
    pub feature: u64,
    pub name: String,
    pub visible: bool,
    pub look_name: Option<String>,
    pub look_color: Option<[u8; 3]>,
}

impl crate::NativeSession {
    pub fn body_entries(&self) -> Result<Vec<BodyEntry>, Error> {
        let state = self.engine.world_state()?;
        Ok(state
            .bodies
            .iter()
            .map(|body| {
                let look = self
                    .engine
                    .doc
                    .appearances
                    .bodies
                    .get(body.definition_name());
                BodyEntry {
                    feature: body.feature,
                    name: body.name.clone(),
                    visible: self.engine.body_visible(&body.name),
                    look_name: look.map(|v| v.name.clone()),
                    look_color: look.map(|v| v.color),
                }
            })
            .collect())
    }
}

/// A command reply and the scene sampled from its exact accepted source revision.
#[derive(Debug)]
pub struct Capture<T> {
    pub reply: T,
    pub meshes: Vec<BodyMesh>,
    pub measurements: Value,
    pub active_sketch: Option<Value>,
    pub source_revision: u64,
}

pub(crate) fn capture<T>(
    engine: &Session,
    reply: T,
    source_revision: u64,
) -> Result<Capture<T>, Error> {
    let mut meshes = visible_meshes(engine)?;
    crate::texture::apply_to_meshes(engine, &mut meshes, false)?;
    Ok(Capture {
        reply,
        meshes,
        measurements: measurements(engine)?,
        active_sketch: active_sketch(engine)?,
        source_revision,
    })
}

pub(crate) fn visible_meshes(engine: &Session) -> Result<Vec<BodyMesh>, Error> {
    let state = engine.world_state()?;
    let painted = engine.doc.painted(&state);
    painted
        .bodies
        .iter()
        .filter(|body| engine.body_visible(&body.name))
        .map(|body| {
            let mut mesh = body_mesh(body)?;
            mesh.finish = engine
                .doc
                .model_body_look(body)
                .and_then(|look| look.pbr)
                .map(|pbr| [pbr.metallic(), pbr.roughness(), pbr.dielectric_ior()]);
            Ok(mesh)
        })
        .collect()
}

pub(crate) fn body_mesh(body: &ModelBody) -> Result<BodyMesh, Error> {
    let mesh = body.mesh();
    // The upstream display cache substitutes an empty mesh when tessellation fails.
    if mesh.triangles.is_empty()
        || mesh.positions.len() != mesh.normals.len()
        || mesh.triangles.len() != mesh.tri_face.len()
        || mesh
            .triangles
            .iter()
            .flatten()
            .any(|i| (*i as usize) >= mesh.positions.len())
    {
        return Err(Error::Engine(format!(
            "Display mesh unavailable for {}",
            body.name
        )));
    }

    Ok(BodyMesh {
        name: body.name.clone(),
        feature: body.feature,
        color: body.body.color(),
        finish: None,
        opacity: body.body.paint().map_or(1.0, |paint| paint.opacity),
        closed: body.is_closed(),
        positions: mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect(),
        normals: mesh.normals.iter().map(|n| [n.x, n.y, n.z]).collect(),
        triangles: mesh.triangles.clone(),
        triangle_faces: mesh.tri_face.clone(),
        edges: mesh
            .edges
            .iter()
            .map(|edge| edge.iter().map(|p| [p.x, p.y, p.z]).collect())
            .collect(),
    })
}

pub(crate) fn measurements(engine: &Session) -> Result<Value, Error> {
    Ok(engine.scratch().execute("inspect.measure", &json!({}))?)
}

/// The engine's inspection plus renderer-ready points sampled from its solved curves.
pub(crate) fn active_sketch(engine: &Session) -> Result<Option<Value>, Error> {
    let Some(id) = engine.active_sketch else {
        return Ok(None);
    };
    let mut scratch = engine.scratch();
    let mut reply = scratch.execute("sketch.inspect", &json!({"sketch": id}))?;
    let state = scratch.world_state()?;
    let solved = state
        .sketch(id)
        .ok_or_else(|| Error::Engine(format!("Sketch {id} has no solved geometry")))?;
    let by_id: BTreeMap<_, _> = solved
        .sketch
        .curves
        .iter()
        .enumerate()
        .map(|(index, curve)| (curve.id.as_str(), index))
        .collect();
    let curves = reply["curves"]
        .as_array_mut()
        .ok_or_else(|| Error::Engine("Sketch inspection omitted its curves".into()))?;
    for curve in curves {
        let index = curve["id"]
            .as_str()
            .and_then(|id| by_id.get(id))
            .ok_or_else(|| Error::Engine("Sketch inspection returned an unknown curve".into()))?;
        let points: Vec<_> = solved
            .sketch
            .polyline(*index)
            .into_iter()
            .map(|point| [point.x, point.y])
            .collect();
        curve["polyline"] = json!(points);
    }
    if let Some(inference) =
        crate::sketch_inference::Geometry::from_session(&scratch, &state, solved)
    {
        reply["inference"] =
            serde_json::to_value(inference).map_err(|error| Error::Engine(error.to_string()))?;
    }
    Ok(Some(reply))
}
