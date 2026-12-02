//! Project catalog plans for a host-pinned grant. The editor owns consent and activation.

use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_projects::{
    Catalog, Operation, ProjectData, ProjectId, ProjectSummary, ProjectVersion,
};
use vibeshape_workbench::NativeSession;

use crate::{
    adapter::{AutomationError, decode},
    cad,
    catalog::ToolSpec,
};

type Result<T> = std::result::Result<T, AutomationError>;
const MAX_PROJECTS: usize = 100;

pub const NAMES: &[&str] = &[
    "list_projects",
    "create_project",
    "open_project",
    "rename_project",
];

pub fn tool_catalog() -> impl Iterator<Item = ToolSpec> {
    NAMES.iter().copied().map(specification)
}

fn specification(name: &'static str) -> ToolSpec {
    let id = json!({"type":"integer","minimum":1,"maximum":9_007_199_254_740_991u64});
    let revision = json!({"type":"integer","minimum":1});
    let label = json!({"type":"string","minLength":1,"maxLength":120});
    let (description, properties, required): (&str, Value, &[&str]) = match name {
        "list_projects" => (
            "Read the paired project summary. A separate host approval can admit local catalog summaries for this request.",
            json!({"cursor":id,"limit":{"type":"integer","minimum":1,"maximum":MAX_PROJECTS},"includeLocal":{"type":"boolean","default":false}}),
            &[],
        ),
        "create_project" => (
            "Request editor approval to create and open a named blank Part Design project.",
            json!({"expectedProjectId":id,"expectedRevision":revision,"name":label}),
            &["expectedProjectId", "expectedRevision", "name"],
        ),
        "open_project" => (
            "Request editor approval to open a local saved project and end the current project grant.",
            json!({"expectedProjectId":id,"expectedRevision":revision,"projectId":id}),
            &["expectedProjectId", "expectedRevision", "projectId"],
        ),
        "rename_project" => (
            "Request editor approval to rename the paired project at its exact saved revision.",
            json!({"expectedProjectId":id,"expectedRevision":revision,"name":label}),
            &["expectedProjectId", "expectedRevision", "name"],
        ),
        _ => unreachable!("unknown project tool"),
    };
    ToolSpec {
        name,
        description,
        input_schema: json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
        read_only: name == "list_projects",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogRead {
    PairedProject,
    /// Granted separately by the host for one metadata read. It never grants project content access.
    ApprovedLocalSummaries,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct List {
    cursor: Option<ProjectId>,
    #[serde(default = "default_limit")]
    limit: usize,
    #[serde(default)]
    include_local: bool,
}

fn default_limit() -> usize {
    50
}

pub fn list_projects(
    catalog: &Catalog,
    active: ProjectVersion,
    access: CatalogRead,
    input: Value,
) -> Result<Value> {
    source(catalog, active)?;
    let options: List = decode(input)?;
    if options.include_local && access != CatalogRead::ApprovedLocalSummaries {
        return Err(AutomationError::new(
            "permission-denied",
            "Local catalog summaries require separate host approval.",
        ));
    }
    if !(1..=MAX_PROJECTS).contains(&options.limit)
        || options.cursor.is_some_and(|id| !valid_id(id))
    {
        return Err(invalid("Choose a valid cursor and a limit of 1–100."));
    }
    let mut projects: Vec<_> = catalog
        .projects
        .iter()
        .filter(|project| {
            (access == CatalogRead::ApprovedLocalSummaries || project.id == active.id)
                && options.cursor.is_none_or(|cursor| project.id > cursor)
        })
        .collect();
    projects.sort_unstable_by_key(|project| project.id);
    let more = projects.len() > options.limit;
    projects.truncate(options.limit);
    let cursor = more
        .then(|| projects.last().map(|project| project.id))
        .flatten();
    let items: Vec<_> = projects.into_iter().map(view).collect();
    cad::bounded_query(json!({"activeProjectId":active.id,"projects":items,"nextCursor":cursor}))
}

#[cfg(feature = "stdio")]
pub(crate) fn wants_local_catalog(input: &Value) -> Result<bool> {
    let options: List = decode(input.clone())?;
    Ok(options.include_local)
}

#[cfg(feature = "stdio")]
pub(crate) fn requested_target(input: &Value, active: ProjectVersion) -> Result<ProjectId> {
    let args: Open = decode(input.clone())?;
    check_expected(active, args.expected_project_id, args.expected_revision)?;
    if !valid_id(args.project_id) {
        return Err(invalid("Choose a valid project ID."));
    }
    Ok(args.project_id)
}

fn view(project: &ProjectSummary) -> Value {
    json!({"projectId":project.id,"name":project.name,"kind":project.kind,
        "revision":project.revision,"updatedAtUnixSeconds":project.modified_at})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NamedChange {
    expected_project_id: ProjectId,
    expected_revision: u64,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Open {
    expected_project_id: ProjectId,
    expected_revision: u64,
    project_id: ProjectId,
}

enum Change {
    Create(String),
    Open(ProjectVersion),
    Rename { name: String, previous_name: String },
}

/// Proposal rendered in the editor's independent review. This holds no grant for a target project.
pub struct ProposedChange {
    pub summary: Value,
    active: ProjectVersion,
    change: Change,
}

pub fn propose(
    name: &str,
    input: Value,
    catalog: &Catalog,
    active: ProjectVersion,
) -> Result<ProposedChange> {
    let current = source(catalog, active)?;
    let (detail, change) = match name {
        "create_project" | "rename_project" => {
            let args: NamedChange = decode(input)?;
            check_expected(active, args.expected_project_id, args.expected_revision)?;
            check_name(&args.name)?;
            if name == "create_project" {
                (
                    json!({"operation":name,"projectName":args.name}),
                    Change::Create(args.name),
                )
            } else {
                (
                    json!({"operation":name,"currentName":current.name,"projectName":args.name}),
                    Change::Rename {
                        name: args.name,
                        previous_name: current.name.clone(),
                    },
                )
            }
        }
        "open_project" => {
            let args: Open = decode(input)?;
            check_expected(active, args.expected_project_id, args.expected_revision)?;
            if !valid_id(args.project_id) {
                return Err(invalid("Choose a valid project ID."));
            }
            let target = catalog.project(args.project_id).ok_or_else(|| {
                AutomationError::new(
                    "unknown-project",
                    "The requested local project is unavailable.",
                )
            })?;
            (
                json!({"operation":name,"target":view(target)}),
                Change::Open(target.version()),
            )
        }
        _ => {
            return Err(AutomationError::new(
                "unknown-tool",
                "That project organization tool is unavailable.",
            ));
        }
    };
    let mut summary = detail;
    summary["activeProject"] = view(current);
    Ok(ProposedChange {
        summary,
        active,
        change,
    })
}

impl ProposedChange {
    pub fn into_scoped_action(self) -> Result<(crate::wire::scope::Action, Vec<u8>)> {
        use crate::wire::scope::Action;
        Ok(match self.change {
            Change::Open(target) => (
                Action::Open {
                    target: target.into(),
                },
                Vec::new(),
            ),
            Change::Rename {
                name,
                previous_name,
            } => (
                Action::Rename {
                    name,
                    previous_name,
                },
                Vec::new(),
            ),
            Change::Create(name) => (
                Action::Create { name },
                NativeSession::new()
                    .save_archive_bytes()
                    .map_err(cad::geometry)?,
            ),
        })
    }
    pub fn target_load(&self) -> Option<Operation> {
        match self.change {
            Change::Open(target) => Some(Operation::Load(target.id)),
            _ => None,
        }
    }

    pub fn switches_project(&self) -> bool {
        match self.change {
            Change::Create(_) => true,
            Change::Open(target) => target.id != self.active.id,
            _ => false,
        }
    }

    /// Call after the editor has approved this proposal and validated any open target in its normal loader.
    pub fn into_approved_operation(
        self,
        loaded_target: Option<ProjectVersion>,
    ) -> Result<Operation> {
        match (self.change, loaded_target) {
            (Change::Open(expected), Some(target))
                if target.id == expected.id && target.head_revision == expected.head_revision =>
            {
                Ok(Operation::CompareHeadAndActivate {
                    version: self.active,
                    target,
                })
            }
            (Change::Create(name), None) => {
                let bytes = NativeSession::new()
                    .save_archive_bytes()
                    .map_err(cad::geometry)?;
                Ok(Operation::CompareHeadAndCreate {
                    version: self.active,
                    name,
                    data: ProjectData::general(bytes),
                })
            }
            (
                Change::Rename {
                    name,
                    previous_name,
                },
                None,
            ) => Ok(Operation::CompareHeadAndRename {
                version: self.active,
                expected_name: previous_name,
                name,
            }),
            _ => Err(AutomationError::new(
                "stale-project",
                "The exact project approved for this operation is no longer available.",
            )),
        }
    }
}

fn source(catalog: &Catalog, active: ProjectVersion) -> Result<&ProjectSummary> {
    let project = catalog.project(active.id).filter(|project| {
        project.revision == active.head_revision && active.loaded_revision == active.head_revision
    });
    project.ok_or_else(|| {
        AutomationError::new(
            "stale-project",
            "The paired project's exact saved head is no longer available.",
        )
    })
}

fn check_expected(active: ProjectVersion, id: ProjectId, revision: u64) -> Result<()> {
    if active.id != id || active.head_revision != revision {
        Err(AutomationError::new(
            "stale-project",
            "Use the active project and revision from discovery.",
        ))
    } else {
        Ok(())
    }
}

fn valid_id(id: ProjectId) -> bool {
    (1..=9_007_199_254_740_991).contains(&id)
}
fn invalid(message: &str) -> AutomationError {
    AutomationError::new("invalid-arguments", message)
}
fn check_name(name: &str) -> Result<()> {
    if name.trim() != name
        || name.is_empty()
        || name.chars().count() > 120
        || name.chars().any(char::is_control)
    {
        Err(invalid(
            "Use a project name of 1–120 characters without surrounding whitespace or control characters.",
        ))
    } else {
        Ok(())
    }
}
