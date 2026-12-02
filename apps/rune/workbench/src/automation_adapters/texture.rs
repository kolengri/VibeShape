//! Bounded surface relief mutations using the editable Workbench layer stack.

use serde::{Deserialize, Serialize};

use crate::texture::{
    self, Axis, Blend, BodyTarget, BrushStroke, Direction, HeightMap, Layer, Mask, Pattern,
    Projection, StoredBody,
};
use crate::{Error, NativeSession};

use super::invalid;

#[derive(Clone, Debug, Deserialize)]
#[serde(
    tag = "operation",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TextureEdit {
    Create {
        target: BodyTarget,
        layer_id: String,
        layer: Layer,
    },
    Update {
        layer_id: String,
        #[serde(default)]
        patch: LayerPatch,
        append_mask_strokes: Option<Vec<BrushStroke>>,
    },
    Remove {
        layer_id: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayerPatch {
    /// Move to another exact output of the same producing feature.
    pub target: Option<BodyTarget>,
    pub enabled: Option<bool>,
    pub faces: Option<Vec<String>>,
    pub map: Option<HeightMap>,
    pub projection: Option<Projection>,
    pub axis: Option<Axis>,
    pub height_mm: Option<f64>,
    pub size_mm: Option<[f64; 2]>,
    pub offset_mm: Option<[f64; 2]>,
    pub rotation_deg: Option<f64>,
    pub direction: Option<Direction>,
    pub invert: Option<bool>,
    pub boundary_fade_mm: Option<f64>,
    pub blend: Option<Blend>,
    pub mask: Option<Mask>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum MapSummary {
    Builtin {
        pattern: Pattern,
    },
    Image {
        width: u16,
        height: u16,
        pixel_count: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureLayerSummary {
    pub target: BodyTarget,
    pub layer_id: String,
    pub order: usize,
    pub enabled: bool,
    pub faces: Vec<String>,
    pub map: MapSummary,
    pub projection: Projection,
    pub axis: Axis,
    pub height_mm: f64,
    pub size_mm: [f64; 2],
    pub offset_mm: [f64; 2],
    pub rotation_deg: f64,
    pub direction: Direction,
    pub invert: bool,
    pub boundary_fade_mm: f64,
    pub blend: Blend,
    pub mask_base: bool,
    pub mask_stroke_count: usize,
}

impl TextureEdit {
    /// Evaluate the exact layer change on the draft candidate as one undoable edit.
    pub fn apply(&self, candidate: &mut NativeSession) -> Result<TextureLayerSummary, Error> {
        let mut stored = layers_with_id(candidate)?;
        let layer_id = match self {
            Self::Create { layer_id, .. } => {
                if !Layer::valid_id(layer_id, b'7') {
                    return Err(invalid("New texture layers require a lowercase UUIDv7"));
                }
                layer_id
            }
            Self::Update { layer_id, .. } | Self::Remove { layer_id } => {
                if !Layer::valid_id(layer_id, b'7') && !Layer::valid_id(layer_id, b'8') {
                    return Err(invalid("Invalid surface relief layer ID"));
                }
                layer_id
            }
        };
        let existing = stored.iter_mut().find_map(|body| {
            let index = body
                .layers
                .iter()
                .position(|layer| layer.id.as_ref() == Some(layer_id))?;
            Some((body, index))
        });
        let (changes, summary) = match self {
            Self::Create { target, layer, .. } => {
                if existing.is_some() || layer.id.is_some() {
                    return Err(invalid(
                        "The texture layer ID is already in use or supplied twice",
                    ));
                }
                validate_target(candidate, target, &layer.faces)?;
                let mut layers = stored
                    .into_iter()
                    .find(|body| &body.target == target)
                    .map_or_else(Vec::new, |body| body.layers);
                let layer = Layer {
                    id: Some(layer_id.clone()),
                    ..layer.clone()
                };
                let summary = summarize(target, layers.len(), &layer);
                layers.push(layer);
                (
                    vec![StoredBody {
                        target: target.clone(),
                        layers,
                    }],
                    summary,
                )
            }
            Self::Update {
                patch,
                append_mask_strokes,
                ..
            } => {
                let (body, index) =
                    existing.ok_or_else(|| invalid("The texture layer does not exist"))?;
                if patch.mask.is_some() && append_mask_strokes.is_some() {
                    return Err(invalid(
                        "Replace the mask or append strokes in one texture edit",
                    ));
                }
                let before = &body.layers[index];
                let mut layer = before.clone();
                patch.apply(&mut layer);
                let append_mask_strokes = append_mask_strokes.as_deref().unwrap_or_default();
                if append_mask_strokes.len()
                    > vibeshape_texture::MAX_BRUSH_STROKES.saturating_sub(layer.mask.strokes.len())
                {
                    return Err(invalid("The texture mask stroke budget was exceeded"));
                }
                layer
                    .mask
                    .strokes
                    .extend(append_mask_strokes.iter().cloned());
                let destination = patch.target.as_ref().unwrap_or(&body.target);
                if destination.feature != body.target.feature {
                    return Err(invalid(
                        "Relief layers can only move between outputs of their producing feature",
                    ));
                }
                if &layer == before && destination == &body.target {
                    return Err(invalid("The texture update has no changes"));
                }
                validate_target(candidate, destination, &layer.faces)?;
                if destination == &body.target {
                    let summary = summarize(&body.target, index, &layer);
                    body.layers[index] = layer;
                    (vec![body.clone()], summary)
                } else {
                    let destination = destination.clone();
                    body.layers.remove(index);
                    let source = body.clone();
                    let mut target = stored
                        .into_iter()
                        .find(|entry| entry.target == destination)
                        .unwrap_or_else(|| StoredBody {
                            target: destination.clone(),
                            layers: Vec::new(),
                        });
                    let summary = summarize(&destination, target.layers.len(), &layer);
                    target.layers.push(layer);
                    (vec![source, target], summary)
                }
            }
            Self::Remove { .. } => {
                let (body, index) =
                    existing.ok_or_else(|| invalid("The texture layer does not exist"))?;
                let layer = body.layers.remove(index);
                let summary = summarize(&body.target, index, &layer);
                (vec![body.clone()], summary)
            }
        };
        candidate.apply_texture_stacks(&changes)?;
        Ok(summary)
    }
}

/// Read committed settings, including hidden or unresolved bodies. Image pixels and brush
/// stroke coordinates stay in the document.
pub fn read(
    session: &NativeSession,
    feature: Option<u64>,
) -> Result<Vec<TextureLayerSummary>, Error> {
    if feature == Some(0) {
        return Err(invalid("Relief feature IDs must be positive"));
    }
    Ok(layers_with_id(session)?
        .into_iter()
        .filter(|body| feature.is_none_or(|feature| feature == body.target.feature))
        .flat_map(|body| {
            body.layers
                .into_iter()
                .enumerate()
                .map(move |(order, layer)| summarize(&body.target, order, &layer))
        })
        .collect())
}

fn validate_target(
    session: &NativeSession,
    target: &BodyTarget,
    faces: &[String],
) -> Result<(), Error> {
    let state = session.engine.world_state()?;
    let body = texture::find_body(&state.bodies, target)?;
    if !faces.is_empty() {
        let names = texture::face_names(body);
        if faces.iter().any(|face| {
            names
                .iter()
                .filter(|name| name.as_ref() == Some(face))
                .count()
                != 1
        }) {
            return Err(invalid(
                "Texture faces must be exact persistent names on the target body",
            ));
        }
    }
    Ok(())
}

fn layers_with_id(session: &NativeSession) -> Result<Vec<texture::StoredBody>, Error> {
    let mut bodies = texture::stored(&session.engine.doc)?.bodies;
    texture::ensure_layer_ids(&mut bodies);
    Ok(bodies)
}

fn summarize(target: &BodyTarget, order: usize, layer: &Layer) -> TextureLayerSummary {
    let map = match &layer.map {
        HeightMap::Builtin { pattern } => MapSummary::Builtin { pattern: *pattern },
        HeightMap::Image {
            width,
            height,
            pixels,
        } => MapSummary::Image {
            width: *width,
            height: *height,
            pixel_count: pixels.len(),
        },
    };
    TextureLayerSummary {
        target: target.clone(),
        layer_id: layer
            .id
            .clone()
            .expect("texture adapter resolves layer IDs"),
        order,
        enabled: layer.enabled,
        faces: layer.faces.clone(),
        map,
        projection: layer.projection,
        axis: layer.axis,
        height_mm: layer.height_mm,
        size_mm: layer.size_mm,
        offset_mm: layer.offset_mm,
        rotation_deg: layer.rotation_deg,
        direction: layer.direction,
        invert: layer.invert,
        boundary_fade_mm: layer.boundary_fade_mm,
        blend: layer.blend,
        mask_base: layer.mask.base,
        mask_stroke_count: layer.mask.strokes.len(),
    }
}

impl LayerPatch {
    fn apply(&self, layer: &mut Layer) {
        macro_rules! copy_fields {
            ($($field:ident),+) => { $(if let Some(value) = &self.$field { layer.$field = value.clone(); })+ };
        }
        copy_fields!(
            enabled,
            faces,
            map,
            projection,
            axis,
            height_mm,
            size_mm,
            offset_mm,
            rotation_deg,
            direction,
            invert,
            boundary_fade_mm,
            blend,
            mask
        );
    }
}
