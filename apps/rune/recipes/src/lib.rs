#![forbid(unsafe_code)]

//! Bounded, data-only interchange shared by the script worker and CAD workbench.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ITEMS: usize = 254;
pub const EXAMPLE: &str = include_str!("../fixtures/sphere-family.ts");
pub const NATIVE_MODULE: &str = "org.vibeshape.rune";
pub const LEGACY_PART: &str = "org.vibeshape.core.part-design";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Recipe {
    pub format: String,
    pub version: u8,
    pub name: String,
    pub display_units: DisplayUnits,
    pub variables: Vec<Value>,
    pub sketches: Vec<Value>,
    pub features: Vec<Declaration>,
    pub history: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayUnits {
    pub length: String,
    pub angle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Declaration {
    pub schema_version: u8,
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: FeatureType,
    pub parameters: Value,
    pub dependencies: Vec<String>,
    pub references: Vec<Value>,
    pub semantic_inputs: Vec<Value>,
    pub suppressed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FeatureType {
    pub module_id: String,
    pub module_version: String,
    pub type_id: String,
    pub schema_version: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Sketch,
    Feature,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub kind: Kind,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecipeDraft {
    pub recipe: Recipe,
    pub session: u32,
    pub source_revision: u64,
    pub source_fingerprint: [u8; 32],
    pub preview_fingerprint: [u8; 32],
    pub summary: Summary,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub sketches: usize,
    pub features: usize,
    pub variables: usize,
    pub variable_renames: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recording {
    pub session: u32,
    pub existing: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Recorded {
    pub recipe: Recipe,
    pub recorded: usize,
    pub dependencies: usize,
}

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl Recipe {
    pub fn from_json(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_BYTES {
            return Err(Error("The recipe exceeds 2 MiB".into()));
        }
        let recipe: Self =
            serde_json::from_slice(bytes).map_err(|error| Error(error.to_string()))?;
        recipe.validate()?;
        Ok(recipe)
    }

    /// Read JSON or the literal TypeScript produced by `to_typescript`, without executing code.
    pub fn from_source_data(source: &str) -> Result<Self, Error> {
        if source.len() > MAX_BYTES {
            return Err(Error("The recipe exceeds 2 MiB".into()));
        }
        let mut source = source.trim();
        while let Some(comment) = source.strip_prefix("//") {
            source = comment
                .split_once('\n')
                .map(|(_, rest)| rest.trim_start())
                .unwrap_or_default();
        }
        if source.starts_with('{') {
            return Self::from_json(source.as_bytes());
        }
        let literal = source
            .strip_prefix("const recipe = ")
            .and_then(|code| code.strip_suffix("export default recipe;"))
            .and_then(|code| code.trim_end().strip_suffix(';'))
            .ok_or_else(|| {
                Error("This source requires the isolated browser script interpreter".into())
            })?;
        Self::from_json(literal.as_bytes())
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.format != "vibeshape.recipe"
            || self.version != 1
            || !label(&self.name)
            || self.history.is_empty()
            || self.variables.len() + self.history.len() > MAX_ITEMS
            || self.sketches.len() + self.features.len() != self.history.len()
            || !matches!(
                self.display_units.length.as_str(),
                "um" | "mm" | "cm" | "m" | "in" | "ft"
            )
            || !matches!(self.display_units.angle.as_str(), "deg" | "rad")
        {
            return Err(Error(
                "The recipe must use v1 with 1 to 254 history items and variables".into(),
            ));
        }
        let mut declarations = BTreeSet::new();
        let mut identities = BTreeSet::new();
        for sketch in &self.sketches {
            let id = sketch
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| valid_id(id))
                .ok_or_else(|| Error("Sketch declaration requires a valid identity".into()))?;
            if !identities.insert(id) {
                return Err(Error("Duplicate declaration identity".into()));
            }
            declarations.insert((Kind::Sketch, id));
        }
        for feature in &self.features {
            if feature.schema_version != 1
                || !(1..=16).contains(&feature.kind.schema_version)
                || !valid_id(&feature.id)
                || !label(&feature.label)
                || !feature.parameters.is_object()
                || feature.references.len() > MAX_ITEMS
                || feature.semantic_inputs.len() > MAX_ITEMS
                || feature.dependencies.len() > MAX_ITEMS
            {
                return Err(Error(format!("Invalid feature declaration {}", feature.id)));
            }
            if !identities.insert(&feature.id) {
                return Err(Error("Duplicate declaration identity".into()));
            }
            declarations.insert((Kind::Feature, feature.id.as_str()));
        }
        let mut available = BTreeSet::new();
        for item in &self.history {
            if !declarations.remove(&(item.kind, item.id.as_str())) {
                return Err(Error(
                    "History does not list each declaration exactly once".into(),
                ));
            }
            if item.kind == Kind::Feature {
                let feature = self
                    .features
                    .iter()
                    .find(|f| f.id == item.id)
                    .expect("declared item");
                let distinct: BTreeSet<_> = feature.dependencies.iter().collect();
                if distinct.len() != feature.dependencies.len()
                    || feature
                        .dependencies
                        .iter()
                        .any(|id| !available.contains(id.as_str()))
                {
                    return Err(Error(format!(
                        "Feature {} has an external or forward dependency",
                        feature.label
                    )));
                }
            }
            available.insert(item.id.as_str());
        }
        let mut buffer = Budget(MAX_BYTES);
        serde_json::to_writer(&mut buffer, self).map_err(|error| Error(error.to_string()))
    }

    pub fn to_typescript(&self) -> Result<String, Error> {
        self.validate()?;
        let data = serde_json::to_string_pretty(self).map_err(|error| Error(error.to_string()))?;
        let source =
            format!("// VibeShape recipe v1\nconst recipe = {data};\n\nexport default recipe;\n");
        if source.len() > MAX_BYTES {
            return Err(Error("The TypeScript recipe exceeds 2 MiB".into()));
        }
        Ok(source)
    }
}

fn label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 240 && !value.chars().any(char::is_control)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 72
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

struct Budget(usize);

impl std::io::Write for Budget {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(data.len())
            .ok_or_else(|| std::io::Error::other("The recipe exceeds 2 MiB"))?;
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
pub mod browser;

#[cfg(all(not(target_arch = "wasm32"), feature = "native-script"))]
pub mod native;
