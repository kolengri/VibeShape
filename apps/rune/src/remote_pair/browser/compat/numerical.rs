use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{alias, failure};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Source {
    pub part_id: String,
    pub feature_id: String,
    pub output_role: String,
    pub content_hash: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Quick {
    pub base_revision: u64,
    pub source: Source,
    settings: Settings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Settings {
    mode: Mode,
    removal_percent: f64,
    cell_size_mm: f64,
    skin_thickness_mm: f64,
    cell_type: Option<Cell>,
    lattice_cell_size_mm: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Mode {
    PreserveExterior,
    OpenOrganic,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Cell {
    #[default]
    Gyroid,
    SchwarzP,
    SchwarzD,
}

impl Quick {
    pub fn native_settings(&self) -> Value {
        let mode = match self.settings.mode {
            Mode::PreserveExterior => "PreserveExterior",
            Mode::OpenOrganic => "OpenOrganic",
        };
        let cell = match self.settings.cell_type.unwrap_or_default() {
            Cell::Gyroid => "Gyroid",
            Cell::SchwarzP => "SchwarzP",
            Cell::SchwarzD => "SchwarzD",
        };
        json!({"mode":mode,"removal_percent":self.settings.removal_percent,
            "cell_size_mm":self.settings.cell_size_mm,"skin_thickness_mm":self.settings.skin_thickness_mm,
            "cell_type":cell,"lattice_cell_size_mm":self.settings.lattice_cell_size_mm})
    }

    fn summary(&self, native: &Value) -> Option<Value> {
        let expected = self.native_settings();
        let cell = self.settings.cell_type.unwrap_or_default();
        let period = self.settings.lattice_cell_size_mm.unwrap_or_else(|| {
            let steps = if matches!(cell, Cell::SchwarzD) {
                12.0
            } else {
                6.0
            };
            steps * self.settings.cell_size_mm
        });
        if native["mode"] != expected["mode"]
            || native["cell_type"] != expected["cell_type"]
            || native["requested_removal_percent"].as_f64()? != self.settings.removal_percent
            || native["cell_size_mm"].as_f64()? != self.settings.cell_size_mm
            || native["skin_thickness_mm"].as_f64()? != self.settings.skin_thickness_mm
            || (native["lattice_cell_size_mm"].as_f64()? - period).abs() > 1e-8
        {
            return None;
        }
        let source = native["source_volume_mm3"].as_f64()?;
        let result = native["result_volume_mm3"].as_f64()?;
        if !(0.0 < result && result < source) {
            return None;
        }
        Some(json!({
            "schemaVersion":1,"mode":self.settings.mode,"cellType":cell,"latticeCellSizeMm":period,
            "requestedRemovalPercent":self.settings.removal_percent,"removedPercent":100.0*(1.0-result/source),
            "sourceVolumeMm3":source,"resultVolumeMm3":result,
            "cellSizeMm":self.settings.cell_size_mm,"skinThicknessMm":self.settings.skin_thickness_mm,
            "warnings":native["warnings"],
        }))
    }
}

pub(super) struct Job {
    pub native_id: String,
    pub public_id: String,
    quick: Quick,
}

impl Job {
    pub fn start(project: u64, quick: Quick, value: &Value) -> Option<Self> {
        if value["projectId"] != project
            || value["revision"] != quick.base_revision
            || value["status"] != "running"
        {
            return None;
        }
        let native_id = value["jobId"].as_str()?.to_owned();
        let public_id = alias(&native_id)?;
        Some(Self {
            native_id,
            public_id,
            quick,
        })
    }

    pub fn view(&self, document_id: &str, status: &str) -> Value {
        json!({"jobId":self.public_id,"documentId":document_id,"tool":"analyze_quick_lightweighting",
            "baseRevision":self.quick.base_revision,"status":status})
    }

    pub fn update(
        &self,
        document_id: &str,
        project: u64,
        request: &str,
        value: &Value,
    ) -> Option<Value> {
        if value["jobId"] != self.native_id
            || request != self.public_id
            || value["projectId"] != project
            || value["revision"] != self.quick.base_revision
        {
            return None;
        }
        let (status, result) = match value["status"].as_str()? {
            "running" => ("running", Value::Null),
            "cancelled" => (
                "completed",
                failure("cancelled", "The numerical job was cancelled."),
            ),
            "failed" => (
                "completed",
                failure(
                    value["error"]["code"].as_str()?,
                    value["error"]["message"].as_str()?,
                ),
            ),
            "completed" if value["result"]["kind"] == "quick" => {
                let summary = self.quick.summary(&value["result"]["report"])?;
                (
                    "completed",
                    json!({"ok":true,"value":{
                        "documentId":document_id,"baseRevision":self.quick.base_revision,
                        "source":self.quick.source,"summary":summary,
                    }}),
                )
            }
            _ => return None,
        };
        let mut reply = self.view(document_id, status);
        reply["result"] = result;
        Some(reply)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct JobRef {
    pub job_id: String,
}
