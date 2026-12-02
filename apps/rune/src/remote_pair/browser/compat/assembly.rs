use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{identity, v7};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    pub revision: u64,
    #[serde(default)]
    pub materials: Vec<Material>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Material {
    definition_id: String,
    material_id: String,
}

#[derive(Deserialize)]
struct Definition {
    id: u64,
    name: String,
    occurrences: Vec<Occurrence>,
}

#[derive(Deserialize)]
struct Occurrence {
    id: u64,
}

pub(super) fn checked_materials(
    supplied: Vec<Material>,
) -> Option<BTreeMap<String, (String, f64)>> {
    if supplied.len() > 256 {
        return None;
    }
    let mut materials = BTreeMap::new();
    for input in supplied {
        let preset = vibeshape_derived::materials::presets()
            .iter()
            .find(|preset| preset.id == input.material_id)?;
        let entry = (input.material_id, preset.material.density_kg_m3);
        if !v7(&input.definition_id) || materials.insert(input.definition_id, entry).is_some() {
            return None;
        }
    }
    Some(materials)
}

pub(super) fn bom(
    project: u64,
    data: Value,
    materials: BTreeMap<String, (String, f64)>,
) -> Option<Vec<Value>> {
    let definitions: Vec<Definition> = serde_json::from_value(data).ok()?;
    let mut definition_ids = BTreeSet::new();
    let mut occurrence_ids = BTreeSet::new();
    let mut rows = Vec::new();
    if definitions.len() > 256 {
        return None;
    }
    for definition in definitions {
        let name: String = definition.name.trim().chars().take(120).collect();
        let quantity = definition.occurrences.len();
        if definition.id == 0
            || name.is_empty()
            || !definition_ids.insert(definition.id)
            || quantity > 256
            || definition.occurrences.into_iter().any(|entry| {
                entry.id == 0 || !occurrence_ids.insert(entry.id) || occurrence_ids.len() > 256
            })
        {
            return None;
        }
        if quantity == 0 {
            continue;
        }
        let id = identity("assembly-definition", project, &definition.id.to_string());
        let material = materials.get(&id);
        rows.push(json!({
            "item":rows.len()+1,"definitionId":id,"name":name,"quantity":quantity,
            "appearancePresetIds":[],"materialId":material.map(|(id, _)| id),
            "densityKgM3":material.map(|(_, density)| density),
            "unitVolumeMm3":null,"unitMassG":null,"totalMassG":null
        }));
    }
    Some(rows)
}

pub(super) fn empty(data: &Value) -> bool {
    ["definitions", "joints", "motionStudies"]
        .into_iter()
        .all(|field| data[field].as_array().is_some_and(Vec::is_empty))
}
