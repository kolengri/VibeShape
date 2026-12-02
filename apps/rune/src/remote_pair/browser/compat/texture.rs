use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{alias, v7};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Query {
    pub revision: u64,
    pub feature_id: String,
}

#[derive(Deserialize)]
struct BodyTarget {
    body: String,
}

#[derive(Deserialize, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
enum Map {
    Builtin {
        pattern: String,
    },
    #[serde(rename(deserialize = "image", serialize = "custom"))]
    Custom {
        width: u64,
        height: u64,
        pixel_count: u64,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    target: BodyTarget,
    layer_id: String,
    enabled: bool,
    faces: Vec<String>,
    map: Map,
    projection: String,
    axis: String,
    height_mm: f64,
    size_mm: [f64; 2],
    offset_mm: [f64; 2],
    rotation_deg: f64,
    direction: String,
    invert: bool,
    boundary_fade_mm: f64,
    blend: String,
    mask_base: bool,
    mask_stroke_count: u64,
}

pub(super) fn read(body: &str, feature: &str, layers: Value) -> Option<Vec<Value>> {
    let layers: Vec<Layer> = serde_json::from_value(layers).ok()?;
    let mut ids = std::collections::BTreeSet::new();
    layers.into_iter().filter(|layer| layer.target.body == body).map(|layer| {
        let id = if v7(&layer.layer_id) {
            layer.layer_id
        } else {
            alias(&layer.layer_id)?
        };
        let faces = layer.faces.len();
        if ids.len() >= 4 || faces > 256 || !ids.insert(id.clone()) {
            return None;
        }
        Some(json!({
            "id":id,"featureId":feature,"enabled":layer.enabled,
            "target":{"kind":if faces == 0 {"body"} else {"faces"},"outputRole":"result","faceReferenceCount":faces},
            "map":layer.map,"mapping":{"kind":layer.projection,"axis":layer.axis},
            "heightMm":layer.height_mm,"sizeUMm":layer.size_mm[0],"sizeVMm":layer.size_mm[1],
            "offsetUMm":layer.offset_mm[0],"offsetVMm":layer.offset_mm[1],
            "rotationDeg":layer.rotation_deg,"direction":layer.direction,"invert":layer.invert,
            "boundaryFadeMm":layer.boundary_fade_mm,"blend":layer.blend,
            "mask":{"base":if layer.mask_base {"all"} else {"empty"},"strokeCount":layer.mask_stroke_count}
        }))
    }).collect()
}
