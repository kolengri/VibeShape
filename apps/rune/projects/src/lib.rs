#![forbid(unsafe_code)]

//! Local project storage for Rune. Each published project head has one retained predecessor.
//!
//! The catalog verifies file shape and integrity. General CAD must still rebuild a candidate in
//! its worker before the editor activates it. Saving a project to the library and exporting a
//! user-owned backup use independent destinations.

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod components;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod state;
pub use state::unix_time;

#[cfg(target_arch = "wasm32")]
pub use browser::ProjectStore;
#[cfg(not(target_arch = "wasm32"))]
pub use native::ProjectStore;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub type ProjectId = u64;
pub type Revision = u64;
pub const MAX_PROJECTS: usize = 256;
// A 256 MiB native design plus the bounded replay journal and both checksummed headers.
pub const MAX_GENERAL_BYTES: usize = vibeshape_document::MAX_GENERAL_ARCHIVE_BYTES;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectKind {
    Template,
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: ProjectId,
    pub name: String,
    pub kind: ProjectKind,
    /// Revision of the published head, including when a load recovers an older revision.
    pub revision: Revision,
    pub modified_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectVersion {
    pub id: ProjectId,
    pub head_revision: Revision,
    /// The revision actually opened by the caller.
    pub loaded_revision: Revision,
}

impl ProjectSummary {
    pub fn version(&self) -> ProjectVersion {
        ProjectVersion {
            id: self.id,
            head_revision: self.revision,
            loaded_revision: self.revision,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Catalog {
    pub active: Option<ProjectId>,
    pub projects: Vec<ProjectSummary>,
}

impl Catalog {
    pub fn project(&self, id: ProjectId) -> Option<&ProjectSummary> {
        self.projects.iter().find(|project| project.id == id)
    }
}

#[derive(Debug)]
pub struct ProjectData {
    pub kind: ProjectKind,
    pub bytes: Vec<u8>,
}

impl ProjectData {
    pub fn template(document: &vibeshape_document::Document) -> Result<Self, Error> {
        let bytes = document
            .to_bytes()
            .map_err(|error| Error::InvalidData(error.to_string()))?;
        Ok(Self {
            kind: ProjectKind::Template,
            bytes,
        })
    }

    pub fn general(bytes: Vec<u8>) -> Self {
        Self {
            kind: ProjectKind::General,
            bytes,
        }
    }
}

#[derive(Debug)]
pub struct LoadedProject {
    pub summary: ProjectSummary,
    pub version: ProjectVersion,
    pub bytes: Vec<u8>,
}

impl LoadedProject {
    pub fn recovered(&self) -> bool {
        self.version.loaded_revision != self.version.head_revision
    }
}

/// One operation against the local library. A load is read-only until its version is activated.
#[derive(Debug)]
pub enum Operation {
    Components(components::ComponentOp),
    CompareHeadAndComponents {
        version: ProjectVersion,
        operation: components::ComponentOp,
    },
    List,
    CompareHeadAndList(ProjectVersion),
    LoadActive,
    Load(ProjectId),
    /// Read the exact current revision. Reject a newer head or corrupt bytes without fallback.
    LoadHead(ProjectVersion),
    Create {
        name: String,
        data: ProjectData,
    },
    Save {
        version: ProjectVersion,
        data: ProjectData,
    },
    /// Publish an edit only while the project still matches the exact loaded head.
    CompareHeadAndSave {
        version: ProjectVersion,
        data: ProjectData,
    },
    /// Create a saved project after rechecking the initiating project's exact active head.
    CompareHeadAndCreate {
        version: ProjectVersion,
        name: String,
        data: ProjectData,
    },
    /// Switch the catalog's active pointer after the editor has validated the target's bytes.
    CompareHeadAndActivate {
        version: ProjectVersion,
        target: ProjectVersion,
    },
    CompareHeadAndRename {
        version: ProjectVersion,
        expected_name: String,
        name: String,
    },
    Activate(ProjectVersion),
    Rename {
        id: ProjectId,
        name: String,
    },
    Duplicate {
        version: ProjectVersion,
        name: String,
    },
    Delete(ProjectVersion),
}

#[derive(Debug)]
pub enum Reply {
    Components(components::ComponentReply),
    Catalog(Catalog),
    Loaded {
        catalog: Catalog,
        project: Option<LoadedProject>,
    },
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    #[error("project storage is unavailable: {0}")]
    Storage(String),
    #[error("the project catalog is invalid: {0}")]
    InvalidCatalog(String),
    #[error("project name must contain 1–120 characters and no control characters")]
    InvalidName,
    #[error("the project library has reached its {MAX_PROJECTS}-project limit")]
    ProjectLimit,
    #[error("the project no longer exists")]
    MissingProject,
    #[error("the project changed in another editor session; reopen it before saving")]
    StaleRevision,
    #[error("Open another project before deleting the active project.")]
    ActiveProject,
    #[error("the saved project kind cannot change")]
    KindMismatch,
    #[error("project data exceeds its {0}-byte size limit")]
    DataLimit(usize),
    #[error("invalid project data: {0}")]
    InvalidData(String),
    #[error("project {0} has no readable saved checkpoint")]
    Unrecoverable(ProjectId),
}
