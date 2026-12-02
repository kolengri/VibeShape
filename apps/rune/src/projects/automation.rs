//! Binds the automation attachment to a saved project and the ordinary CAD open path.

use std::path::PathBuf;

use vibeshape_projects::{ProjectKind, ProjectSummary, ProjectVersion};

use super::BoundProject;
use crate::Editor;

impl Editor {
    pub(crate) fn automation_active_project(&self) -> Option<ProjectVersion> {
        let library = &self.projects;
        // The binding belongs to this editor tab. The catalog's last selection is shared.
        let bound = library.bound?;
        if !library.ready
            || library.choosing
            || library.busy()
            || library.queue.is_some()
            || library.confirmation.is_some()
            || library.opening_tab.is_some()
            || library.closing_tab.is_some()
            || library.pending_route.is_some()
            || self.file_busy
            || self.general.busy()
            || bound.version.loaded_revision != bound.version.head_revision
        {
            return None;
        }
        let saved = match bound.kind {
            ProjectKind::Template => {
                !self.general.active
                    && !self.has_draft()
                    && library.template_is_saved(&self.document)
            }
            ProjectKind::General => {
                self.general.active
                    && self.general.sketch.is_none()
                    && !self.general.history.snapshot.rolled_back
                    && !self.showing_drawing
                    && library.general_is_saved(self.general.revision)
            }
        };
        saved.then_some(bound.version)
    }

    pub(crate) fn automation_open_published(
        &mut self,
        bytes: Vec<u8>,
        project: ProjectSummary,
    ) -> Result<(), String> {
        if !self.automation_host.install_pending()
            || project.kind != ProjectKind::General
            || !self.automation_active_project().is_some_and(|version| {
                version.id == project.id
                    && version.head_revision.checked_add(1) == Some(project.revision)
            })
        {
            self.projects.ready = false;
            return Err("The editor no longer has the saved source of the approved change.".into());
        }
        let path = self
            .general
            .path
            .clone()
            .unwrap_or_else(|| PathBuf::from("Project.vshape-rune"));
        if let Err(message) = self.open_general(path, bytes) {
            self.projects.ready = false;
            return Err(message);
        }
        let slot = self
            .projects
            .catalog
            .projects
            .iter_mut()
            .find(|row| row.id == project.id);
        let bound = BoundProject {
            version: project.version(),
            kind: project.kind,
        };
        if let Some(slot) = slot {
            *slot = project;
        }
        self.projects.general_open = Some(bound);
        Ok(())
    }

    /// Run before ordinary library open completion. A successful install is already saved and active.
    pub(super) fn finish_automation_project_open(&mut self, result: &Result<(), String>) -> bool {
        if !self.automation_host.install_pending() {
            return false;
        }
        let Some(bound) = self.projects.general_open.take() else {
            return false;
        };
        match result {
            Ok(()) => {
                self.general.path = None;
                self.projects.saved_general = Some(self.general.revision);
                self.projects.saved_template = None;
                self.projects.status.clear();
                self.projects.bind(bound);
            }
            Err(_) => {
                self.projects.ready = false;
                self.projects.saved_general = None;
            }
        }
        self.finish_automation_open(result.clone());
        true
    }
}
