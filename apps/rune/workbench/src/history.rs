pub mod repair;

use crate::NativeSession;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct History {
    pub features: Vec<Feature>,
    pub folders: Vec<Folder>,
    pub customizer: crate::customizer::Table,
    pub variables: Vec<Variable>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub rolled_back: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Folder {
    pub id: u64,
    pub name: String,
    pub parent: Option<u64>,
    pub features: Vec<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Feature {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub suppressed: bool,
    pub rolled_back: bool,
    pub inputs: Vec<Input>,
    pub missing: Vec<repair::Source>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Input {
    pub label: String,
    pub parameter: String,
    pub expression: String,
    pub unit: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Variable {
    pub value: Option<f64>,
    pub dimension: Option<crate::customizer::Dimension>,
    pub name: String,
    pub expression: String,
    pub unit: String,
}

impl NativeSession {
    pub fn history(&self) -> History {
        let doc = &self.engine.doc;
        let mut missing = repair::missing(doc);
        let marker = doc.marker.unwrap_or(doc.features.len());
        let features = doc
            .features
            .iter()
            .enumerate()
            .map(|(index, f)| {
                let inputs = f
                    .kind
                    .inputs()
                    .into_iter()
                    .zip(&f.param_names)
                    .filter(|(_, param)| !param.is_empty())
                    .map(|((label, expression, kind), parameter)| Input {
                        label: label.to_owned(),
                        parameter: parameter.clone(),
                        expression,
                        unit: kind.default_unit().to_owned(),
                    })
                    .collect();
                Feature {
                    id: f.id,
                    missing: missing.remove(&f.id).unwrap_or_default(),
                    name: f.name.clone(),
                    kind: f.kind.kind_key().to_string(),
                    suppressed: f.suppressed,
                    rolled_back: index >= marker,
                    inputs,
                }
            })
            .collect();
        let values = doc
            .param_values_with(Some(&self.engine.model.state().driven_params()))
            .0;
        let variables = doc
            .params
            .iter()
            .filter(|p| !p.model)
            .map(|p| Variable {
                value: values.get(&p.name).map(|v| v.v).filter(|v| v.is_finite()),
                dimension: crate::customizer::Dimension::from_kind(p.kind()),
                name: p.name.clone(),
                expression: p.expr.clone(),
                unit: p.unit.clone(),
            })
            .collect();
        History {
            customizer: crate::customizer::read(doc).unwrap_or_default(),
            folders: doc
                .timeline_groups
                .iter()
                .map(|g| Folder {
                    id: g.id,
                    name: g.name.clone(),
                    parent: g.parent,
                    features: g.features.clone(),
                })
                .collect(),
            features,
            variables,
            can_undo: !self.engine.undo.is_empty(),
            can_redo: !self.engine.redo.is_empty(),
            rolled_back: marker < doc.features.len(),
        }
    }
}

impl NativeSession {
    /// Pick in the same evaluated history prefix as the viewport, without moving the saved marker.
    pub fn pick_at_history(
        &self,
        position: Option<usize>,
        rays: &serde_json::Value,
    ) -> Result<serde_json::Value, crate::Error> {
        crate::policy::without_files(|| {
            let mut view = self.engine.scratch();
            if let Some(count) = position {
                if count > view.doc.features.len() {
                    return Err(crate::Error::InvalidParams(
                        "The selected history position is unavailable.".into(),
                    ));
                }
                view.execute("timeline.roll_to", &serde_json::json!({"position":count}))?;
            }
            Ok(view.execute("view.pick", rays)?)
        })
    }
}
