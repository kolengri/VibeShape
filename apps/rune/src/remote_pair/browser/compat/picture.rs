use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::remote_pair::browser) struct Input {
    pub revision: u64,
    #[serde(default)]
    settings: Settings,
    camera: Option<Camera>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    scene: String,
    quality: String,
    width: u32,
    height: u32,
    camera: String,
    finishes: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            scene: "studio".into(),
            quality: "draft".into(),
            width: 1080,
            height: 1080,
            camera: "auto".into(),
            finishes: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Camera {
    position: [f64; 3],
    target: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    up: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    view_height_mm: Option<f64>,
}

#[derive(Clone)]
pub(in crate::remote_pair::browser) struct Receipt {
    pub revision: u64,
    settings: Settings,
    camera: Option<Camera>,
    source_digest: String,
}

impl Input {
    pub fn operation(
        self,
        project: u64,
        source_digest: String,
        by_feature: &BTreeMap<String, String>,
        auto_height: Option<f64>,
    ) -> Option<(Value, Receipt)> {
        let quality = match self.settings.quality.as_str() {
            "draft" => "Draft",
            "standard" => "Standard",
            "high" => "High",
            _ => return None,
        };
        let framing = match self.settings.camera.as_str() {
            "auto" if self.camera.is_none() => "Auto",
            "current" if self.camera.is_some() => "Current",
            _ => return None,
        };
        let mut finishes = BTreeMap::new();
        for (key, value) in &self.settings.finishes {
            let feature = match key.split_once('\0') {
                Some((feature, "result")) => feature,
                Some(_) => return None,
                None => key,
            };
            let body = by_feature.get(feature)?;
            let finish = match value.as_str() {
                "matte" => "Matte",
                "glossy" => "Glossy",
                "translucent" => "Translucent",
                "resin" => "Resin",
                "metal" => "Metal",
                "wood" => "Wood",
                _ => return None,
            };
            if finishes.insert(body, finish).is_some() {
                return None;
            }
        }
        let mut parameters = json!({"settings":{
            "scene":self.settings.scene,"quality":quality,"width":self.settings.width,
            "height":self.settings.height,"framing":framing,"finishes":finishes
        }});
        if let Some(camera) = &self.camera {
            parameters["camera"] = json!({
                "position_mm":camera.position,"target_mm":camera.target,
                "up":camera.up.unwrap_or([0.0,0.0,1.0]),
                "view_height_mm":camera.view_height_mm.or(auto_height)?,
            });
        }
        Some((
            json!({"projectId":project,"revision":self.revision,"parameters":parameters}),
            Receipt {
                revision: self.revision,
                settings: self.settings,
                camera: self.camera,
                source_digest,
            },
        ))
    }
}

impl Receipt {
    pub fn result(self, file: Value) -> Value {
        let mut result =
            json!({"file":file,"settings":self.settings,"sourceDigest":self.source_digest});
        if let Some(camera) = self.camera {
            result["camera"] = json!(camera);
        }
        result
    }
}
