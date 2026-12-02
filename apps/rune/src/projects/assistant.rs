use std::path::PathBuf;

use vibeshape_assistant::Scope;
use vibeshape_projects::{
    LoadedProject, Operation, ProjectData, ProjectKind, ProjectVersion, Reply,
};

use super::BoundProject;
use crate::Editor;

impl Editor {
    pub(crate) fn assistant_project_version(&self, scope: Scope) -> Result<ProjectVersion, String> {
        self.automation_active_project()
            .filter(|version| version.id == scope.project)
            .ok_or_else(|| "The admitted project is unavailable or has unsaved changes.".into())
    }

    pub(crate) fn assistant_load_version(
        &mut self,
        version: ProjectVersion,
        finished: impl FnOnce(&mut Editor, Result<LoadedProject, String>) + Send + 'static,
    ) -> Result<(), String> {
        self.project_operation(Operation::LoadHead(version), move |editor, reply| {
            let result = match reply {
                Ok(Reply::Loaded {
                    project: Some(project),
                    ..
                }) if project.version == version
                    && editor.automation_active_project() == Some(version) =>
                {
                    Ok(project)
                }
                Ok(_) => Err("The admitted project changed while it was being read.".into()),
                Err(error) => Err(error.to_string()),
            };
            finished(editor, result);
        })
    }

    pub(crate) fn assistant_publish_archive(
        &mut self,
        version: ProjectVersion,
        archive: Vec<u8>,
        finished: impl FnOnce(&mut Editor, Result<ProjectVersion, String>) + Send + 'static,
    ) -> Result<(), String> {
        if self.automation_active_project() != Some(version) || !self.general.active {
            return Err("The admitted project changed before publication.".into());
        }
        let operation = Operation::CompareHeadAndSave {
            version,
            data: ProjectData::general(archive.clone()),
        };
        self.project_operation(operation, move |editor, result| {
            let catalog = match result {
                Ok(Reply::Catalog(catalog)) => catalog,
                Ok(_) => return finished(editor, Err("Unexpected project publication response.".into())),
                Err(error) => return finished(editor, Err(error.to_string())),
            };
            let Some(project) = catalog.project(version.id).cloned().filter(|project| {
                project.kind == ProjectKind::General
                    && version.head_revision.checked_add(1) == Some(project.revision)
            }) else {
                return finished(editor, Err("The saved project needs to be reopened.".into()));
            };
            if editor.automation_active_project() != Some(version) {
                return finished(editor, Err("The assistant change was saved. Reopen the admitted project to refresh the editor.".into()));
            }
            let path = editor.general.path.clone().unwrap_or_else(|| PathBuf::from("Project.vshape-rune"));
            let bound = BoundProject { version: project.version(), kind: project.kind };
            editor.projects.general_open = Some(bound);
            editor.assistant_host.await_install(catalog, Box::new(finished));
            if let Err(error) = editor.open_general(path, archive) {
                editor.projects.general_open = None;
                editor.projects.ready = false;
                if let Some((_, finished)) = editor.assistant_host.take_install() {
                    finished(editor, Err(format!("The change was saved. Reopen the project to refresh the editor. {error}")));
                }
            }
        })
    }

    pub(crate) fn finish_assistant_project_open(&mut self, result: &Result<(), String>) -> bool {
        let Some((catalog, finished)) = self.assistant_host.take_install() else {
            return false;
        };
        let bound = self.projects.general_open.take();
        match (result, bound) {
            (Ok(()), Some(bound)) => {
                self.general.path = None;
                self.projects.saved_general = Some(self.general.revision);
                self.projects.saved_template = None;
                self.projects.catalog = catalog;
                self.projects.bind(bound);
                finished(self, Ok(bound.version));
            }
            (Err(error), _) => {
                self.projects.ready = false;
                finished(
                    self,
                    Err(format!(
                        "The assistant change was saved. Reopen the project. {error}"
                    )),
                );
            }
            (Ok(()), None) => {
                self.projects.ready = false;
                finished(
                    self,
                    Err("The assistant change was saved. Reopen the project.".into()),
                );
            }
        }
        true
    }
}
