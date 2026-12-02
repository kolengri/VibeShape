//! Closed requests for operations that need the editor's live project store.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vibeshape_projects::{
    Catalog, ProjectVersion,
    components::{ComponentOp, ComponentReply, Item, ItemId, Pin},
};

use super::{Project, Version};

#[derive(Clone, Copy, Debug, Default)]
pub struct Capabilities {
    pub organization: bool,
    pub project_switch: bool,
    pub library: bool,
    pub chat: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Catalog,
    CatalogTarget {
        project_id: u64,
    },
    LocalCatalog,
    Create {
        name: String,
    },
    Open {
        target: Version,
    },
    Rename {
        previous_name: String,
        name: String,
    },
    ComponentList,
    ComponentLoad {
        pin: Pin,
    },
    ComponentPublish {
        item: Option<(ItemId, u64)>,
        name: String,
        tags: Vec<String>,
    },
    ComponentRename {
        item: ItemId,
        expected: u64,
        name: String,
        tags: Vec<String>,
    },
    ReadChat,
}

impl Action {
    pub fn requires_review(&self) -> bool {
        !matches!(
            self,
            Self::Catalog
                | Self::CatalogTarget { .. }
                | Self::ComponentList
                | Self::ComponentLoad { .. }
        )
    }

    pub fn allows_payload(&self) -> bool {
        matches!(self, Self::Create { .. } | Self::ComponentPublish { .. })
    }

    pub fn catalog_frame(&self, mut catalog: Catalog, pinned: u64) -> Result<ResultFrame, String> {
        catalog.active = Some(pinned);
        let target = match self {
            Self::Catalog => None,
            Self::CatalogTarget { project_id } => Some(*project_id),
            Self::LocalCatalog => return ResultFrame::catalog(catalog),
            _ => return Err("The action does not admit a catalog result.".into()),
        };
        catalog
            .projects
            .retain(|project| Some(project.id) == catalog.active || Some(project.id) == target);
        ResultFrame::catalog(catalog)
    }

    pub fn from_component(operation: ComponentOp) -> (Self, Vec<u8>) {
        match operation {
            ComponentOp::List => (Self::ComponentList, Vec::new()),
            ComponentOp::Load(pin) => (Self::ComponentLoad { pin }, Vec::new()),
            ComponentOp::Publish {
                item,
                name,
                tags,
                source,
            } => (Self::ComponentPublish { item, name, tags }, source),
            ComponentOp::Rename {
                item,
                expected,
                name,
                tags,
            } => (
                Self::ComponentRename {
                    item,
                    expected,
                    name,
                    tags,
                },
                Vec::new(),
            ),
        }
    }

    pub fn into_component(self, bytes: Vec<u8>) -> Option<ComponentOp> {
        match self {
            Self::ComponentList if bytes.is_empty() => Some(ComponentOp::List),
            Self::ComponentLoad { pin } if bytes.is_empty() => Some(ComponentOp::Load(pin)),
            Self::ComponentPublish { item, name, tags } => Some(ComponentOp::Publish {
                item,
                name,
                tags,
                source: bytes,
            }),
            Self::ComponentRename {
                item,
                expected,
                name,
                tags,
            } if bytes.is_empty() => Some(ComponentOp::Rename {
                item,
                expected,
                name,
                tags,
            }),
            _ => None,
        }
    }

    pub fn digest(&self, version: Version, bytes: &[u8]) -> Result<String, String> {
        self.digest_hash(version, &super::digest(bytes))
    }

    pub fn digest_hash(&self, version: Version, payload_sha256: &str) -> Result<String, String> {
        if !super::valid_secret(payload_sha256)
            || (!self.allows_payload() && payload_sha256 != super::digest(&[]))
        {
            return Err("The scoped action has an invalid payload digest.".into());
        }
        let header =
            serde_json::to_vec(&("vibeshape.scoped-store.v1", version, self, payload_sha256))
                .map_err(|error| error.to_string())?;
        Ok(super::digest(&header))
    }

    pub fn review_text(&self, project_name: impl FnOnce(u64) -> Option<String>) -> Option<String> {
        Some(match self {
            Self::LocalCatalog => {
                "Show names and saved revisions from the local project catalog for one request."
                    .into()
            }
            Self::Create { name } => format!("Create and open project {name}."),
            Self::Open { target } => {
                let name = project_name(target.project_id)
                    .unwrap_or_else(|| format!("project {}", target.project_id));
                format!(
                    "Open {name} at saved revision {} and end this attachment.",
                    target.head_revision
                )
            }
            Self::Rename {
                previous_name,
                name,
            } => format!("Rename {previous_name} to {name}."),
            Self::ComponentPublish { item, name, .. } => match item {
                Some((id, _)) => format!(
                    "Publish a new immutable version of {name} ({id}) to the local component library."
                ),
                None => format!("Publish {name} as a new item in the local component library."),
            },
            Self::ComponentRename { item, name, .. } => {
                format!("Update the name and tags of library item {item} to {name}.")
            }
            Self::ReadChat => "Read one bounded page of this project's saved conversation.".into(),
            _ => return None,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogView {
    pub active: Option<u64>,
    pub projects: Vec<Project>,
}

impl CatalogView {
    pub fn from_catalog(catalog: Catalog) -> Self {
        Self {
            active: catalog.active,
            projects: catalog
                .projects
                .into_iter()
                .map(|project| {
                    let version = project.version();
                    Project::from_summary(project, version)
                })
                .collect(),
        }
    }

    pub fn into_catalog(self) -> Catalog {
        Catalog {
            active: self.active,
            projects: self
                .projects
                .into_iter()
                .map(|project| project.summary())
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemView {
    pub id: ItemId,
    pub name: String,
    pub tags: Vec<String>,
    pub metadata_revision: u64,
    pub latest: u32,
}

impl From<Item> for ItemView {
    fn from(item: Item) -> Self {
        Self {
            id: item.id,
            name: item.name,
            tags: item.tags,
            metadata_revision: item.metadata_revision,
            latest: item.latest,
        }
    }
}

impl From<ItemView> for Item {
    fn from(item: ItemView) -> Self {
        Self {
            id: item.id,
            name: item.name,
            tags: item.tags,
            metadata_revision: item.metadata_revision,
            latest: item.latest,
        }
    }
}

#[derive(Debug)]
pub struct ResultFrame {
    pub data: Value,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatLine {
    pub role: ChatRole,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedChat {
    pub id: u64,
    pub messages: Vec<ChatLine>,
}

impl ResultFrame {
    pub fn data(data: Value) -> Self {
        Self {
            data,
            bytes: Vec::new(),
        }
    }

    pub fn catalog(catalog: Catalog) -> Result<Self, String> {
        Ok(Self {
            data: serde_json::json!({"kind":"catalog"}),
            bytes: serde_json::to_vec(&CatalogView::from_catalog(catalog)).map_err(display)?,
        })
    }

    pub fn into_catalog(self) -> Result<Catalog, String> {
        if self.data["kind"] != "catalog" {
            return Err("The host returned an invalid catalog response.".into());
        }
        serde_json::from_slice::<CatalogView>(&self.bytes)
            .map(CatalogView::into_catalog)
            .map_err(display)
    }

    pub fn component(reply: ComponentReply) -> Result<Self, String> {
        let (data, items) = match reply {
            ComponentReply::Source { pin, source } => {
                return Ok(Self {
                    data: serde_json::json!({"kind":"source","pin":pin}),
                    bytes: source,
                });
            }
            ComponentReply::Items(items) => (serde_json::json!({"kind":"items"}), items),
            ComponentReply::Published { pin, items } => {
                (serde_json::json!({"kind":"published","pin":pin}), items)
            }
        };
        let rows: Vec<_> = items.into_iter().map(ItemView::from).collect();
        Ok(Self {
            data,
            bytes: serde_json::to_vec(&rows).map_err(display)?,
        })
    }

    pub fn into_component(mut self) -> Result<ComponentReply, String> {
        Ok(match self.data["kind"].as_str() {
            Some("source") => ComponentReply::Source {
                pin: serde_json::from_value(self.data["pin"].take()).map_err(display)?,
                source: self.bytes,
            },
            Some("items" | "published") => {
                let source: Vec<ItemView> = serde_json::from_slice(&self.bytes).map_err(display)?;
                let items = source.into_iter().map(Item::from).collect();
                if self.data["kind"] == "published" {
                    ComponentReply::Published {
                        pin: serde_json::from_value(self.data["pin"].take()).map_err(display)?,
                        items,
                    }
                } else {
                    ComponentReply::Items(items)
                }
            }
            _ => return Err("The host returned an invalid component response.".into()),
        })
    }
}

pub fn bound_project(
    version: ProjectVersion,
    active: Option<ProjectVersion>,
) -> Result<(), String> {
    if active == Some(version) && version.loaded_revision == version.head_revision {
        Ok(())
    } else {
        Err("The paired project's exact saved head is no longer active.".into())
    }
}

fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
