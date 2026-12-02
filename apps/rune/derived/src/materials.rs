//! Shared published reference values and provenance for editor and operator tools.
use crate::structural::StructuralMaterial;
use serde::Deserialize;
use std::sync::LazyLock;

pub const CATALOG_JSON: &str =
    include_str!("../../../../packages/domain/src/lightweighting-materials.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub reference_name: String,
    pub category: String,
    pub material: StructuralMaterial,
}

#[derive(Deserialize)]
struct Catalog {
    presets: Vec<Preset>,
}

pub fn presets() -> &'static [Preset] {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
        serde_json::from_str(CATALOG_JSON).expect("Invalid embedded material catalog")
    });
    &CATALOG.presets
}
