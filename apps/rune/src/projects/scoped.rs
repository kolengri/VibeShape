use rune::TextEdit;
use vibeshape_projects::{Catalog, ProjectId};

use super::Editor;

impl Editor {
    pub(crate) fn scoped_project_name(&self, id: ProjectId) -> Option<String> {
        self.projects
            .catalog
            .project(id)
            .map(|project| project.name.clone())
    }

    pub(crate) fn install_scoped_project_catalog(
        &mut self,
        catalog: Catalog,
        switch: Option<ProjectId>,
    ) -> Result<(), String> {
        self.projects.catalog = catalog;
        if let Some(id) = switch {
            // The approved catalog transaction has already settled. Install the same project
            // through the normal loader. Its revision check still protects any later changes.
            self.load_library_project(id)
        } else {
            if let Some(name) = self.projects.current_name() {
                self.projects.name = TextEdit::new(name);
            }
            Ok(())
        }
    }
}
