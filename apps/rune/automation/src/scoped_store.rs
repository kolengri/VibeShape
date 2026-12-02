//! Store-backed host effects after independent consent and attachment validation.

use serde_json::json;
use vibeshape_projects::{
    Operation, ProjectData, ProjectKind, ProjectStore, ProjectVersion, Reply,
};

use crate::wire::{
    Project,
    scope::{Action, ResultFrame},
};

pub fn execute(
    store: &ProjectStore,
    version: ProjectVersion,
    action: Action,
    bytes: Vec<u8>,
) -> Result<ResultFrame, String> {
    if !bytes.is_empty() && !action.allows_payload() {
        return Err("This scoped action does not admit a payload.".into());
    }
    match action {
        action @ (Action::Catalog | Action::CatalogTarget { .. } | Action::LocalCatalog) => {
            match store
                .execute(Operation::CompareHeadAndList(version))
                .map_err(display)?
            {
                Reply::Catalog(catalog) => action.catalog_frame(catalog, version.id),
                _ => Err(unexpected()),
            }
        }
        Action::Create { name } => {
            check_project(ProjectKind::General, &bytes)?;
            project_result(
                store
                    .execute(Operation::CompareHeadAndCreate {
                        version,
                        name,
                        data: ProjectData::general(bytes),
                    })
                    .map_err(display)?,
                "created",
                None,
            )
        }
        Action::Open { target } => {
            let target: ProjectVersion = target.into();
            let project = match store.execute(Operation::Load(target.id)).map_err(display)? {
                Reply::Loaded {
                    project: Some(project),
                    ..
                } if project.version.head_revision == target.head_revision => project,
                _ => return Err("The requested saved project changed before validation.".into()),
            };
            check_project(project.summary.kind, &project.bytes)?;
            project_result(
                store
                    .execute(Operation::CompareHeadAndActivate {
                        version,
                        target: project.version,
                    })
                    .map_err(display)?,
                "opened",
                Some(target.id),
            )
        }
        Action::Rename {
            previous_name,
            name,
        } => project_result(
            store
                .execute(Operation::CompareHeadAndRename {
                    version,
                    expected_name: previous_name,
                    name,
                })
                .map_err(display)?,
            "renamed",
            Some(version.id),
        ),
        Action::ReadChat => Err("A live editor must approve and serve saved project chat.".into()),
        component => {
            let operation = component.into_component(bytes).ok_or_else(unexpected)?;
            match store
                .execute(Operation::CompareHeadAndComponents { version, operation })
                .map_err(display)?
            {
                Reply::Components(reply) => ResultFrame::component(reply),
                _ => Err(unexpected()),
            }
        }
    }
}

fn check_project(kind: ProjectKind, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() || bytes.len() > crate::wire::MAX_PAYLOAD_BYTES {
        return Err("The design exceeds the scoped operation limits.".into());
    }
    match kind {
        ProjectKind::Template => {
            vibeshape_document::Document::from_bytes(bytes).map_err(display)?;
        }
        ProjectKind::General => {
            let (workbench, _) = crate::cad::workbench(bytes).map_err(|error| error.message)?;
            workbench.measurements().map_err(display)?;
        }
    }
    Ok(())
}

fn project_result(
    result: Reply,
    status: &str,
    project_id: Option<u64>,
) -> Result<ResultFrame, String> {
    let Reply::Catalog(catalog) = result else {
        return Err(unexpected());
    };
    let project = project_id
        .or(catalog.active)
        .and_then(|id| catalog.project(id))
        .ok_or_else(unexpected)?;
    Ok(ResultFrame::data(
        json!({"status":status,"project":Project::from_summary(project.clone(),project.version())}),
    ))
}

fn unexpected() -> String {
    "The shared store returned an unexpected response.".into()
}
fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}
