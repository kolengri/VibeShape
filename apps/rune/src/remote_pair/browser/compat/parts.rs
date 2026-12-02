use serde::Deserialize;
use serde_json::{Value, json};

use super::identity;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Query {
    pub revision: u64,
    pub cursor: Option<u64>,
    #[serde(default = "page_size")]
    pub limit: u64,
}

const fn page_size() -> u64 {
    50
}

#[derive(Deserialize)]
struct Row {
    body: String,
    feature: u64,
    source: Option<String>,
    visible: bool,
}

pub(super) struct Part {
    pub id: String,
    pub feature_id: String,
    pub name: String,
    pub producer: u64,
    pub visible: bool,
    fork: bool,
}

pub(super) fn page(project: u64, data: &mut Value) -> Option<(Vec<Part>, u64, Value)> {
    let rows: Vec<Row> = serde_json::from_value(data["items"].take()).ok()?;
    let total = data["total"].as_u64()?;
    if total > 4096 || rows.len() > 100 {
        return None;
    }
    let mut parts = Vec::with_capacity(rows.len());
    for row in rows {
        if row.feature == 0 || row.body.trim().is_empty() {
            return None;
        }
        parts.push(Part {
            id: identity("part", project, &row.body),
            feature_id: identity("body", project, &row.body),
            fork: row
                .source
                .as_deref()
                .is_some_and(|source| source != row.body),
            name: row.body,
            producer: row.feature,
            visible: row.visible,
        });
    }
    Some((parts, total, data["nextOffset"].take()))
}

impl Part {
    pub fn view(&self) -> Value {
        json!({
            "id":self.id,"name":self.name.trim().chars().take(120).collect::<String>(),
            "visible":self.visible,"origin":if self.fork {"fork"} else {"independent"},
            "body":{"schemaVersion":0,"featureId":self.feature_id,"outputRole":"result"},
            "consumedBy":null
        })
    }
}
