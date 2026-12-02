//! Draft edits for mount connectors, FDM features, and ordered non-fused compounds.

use serde::Deserialize;

use crate::fabrication::{FabricationFeature, FabricationRequest, FabricationSpec};
use crate::{Error, NativeSession};

use super::invalid;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FabricationEdit {
    /// Native timeline result ID for updates. Creation allocates an ID on the candidate.
    pub feature: Option<u64>,
    pub name: String,
    pub spec: FabricationSpec,
    pub suppressed: Option<bool>,
}

impl FabricationEdit {
    /// Apply to the isolated draft candidate using the same exact geometry as the editor.
    pub fn apply(&self, candidate: &mut NativeSession) -> Result<FabricationFeature, Error> {
        if self.feature == Some(0) {
            return Err(invalid("Fabrication feature IDs must be positive"));
        }
        let request = FabricationRequest {
            source_revision: candidate.source_revision(),
            feature: self.feature,
            name: self.name.clone(),
            spec: self.spec.clone(),
            suppressed: self.suppressed,
        };
        let result = candidate.apply_fabrication(&request)?;
        // Workbench installs an edit in place and appends every creation to the ledger.
        let feature = match self.feature {
            Some(id) => result
                .reply
                .features
                .into_iter()
                .find(|entry| entry.id == id),
            None => result.reply.features.into_iter().last(),
        };
        Ok(feature.expect("successful fabrication always records its feature"))
    }
}
