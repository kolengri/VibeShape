use super::{Editor, Pending, Request};
use crate::viewport::scene::SurfaceHit;

#[derive(Default)]
pub(crate) struct Selection {
    pub(crate) faces: Vec<SurfaceHit>,
    pub(crate) open: bool,
    pub(crate) other: bool,
    hovered: Option<usize>,
    focused: Option<usize>,
}

impl Editor {
    pub(crate) fn pick_selection_actions(&mut self, at: [f32; 2], size: [f32; 2]) {
        if self.general.busy() || !self.timeline_editable() || self.timeline_position().is_some() {
            return;
        }
        let ray = self.model_display().ray(at, size, self.view);
        self.action(|s| s.send_general(Request::SelectionStack(ray), Pending::Pick));
    }

    pub(crate) fn show_selection_face(&mut self, index: usize) {
        let Some(hit) = self.general.selection.faces.get(index).cloned() else {
            return;
        };
        let Some(body) = self.general.names.iter().position(|name| name == &hit.body) else {
            return;
        };
        if body != self.general.body_index {
            self.structural.invalidate();
            self.lightweight.invalidate();
        }
        self.general.body_index = body;
        self.general.display.select(Some(body), Some(hit.face));
        self.general.hit = Some(hit);
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
    }

    pub(crate) fn preview_selection_face(&mut self, index: usize, focused: bool, active: bool) {
        let selection = &mut self.general.selection;
        if !selection.open || !selection.other {
            return;
        }
        let slot = if focused {
            &mut selection.focused
        } else {
            &mut selection.hovered
        };
        if active {
            *slot = Some(index);
        } else if *slot == Some(index) {
            *slot = None;
        }
        let hit = selection
            .hovered
            .or(selection.focused)
            .and_then(|i| selection.faces.get(i))
            .or(self.general.hit.as_ref());
        if let Some(hit) = hit
            && let Some(body) = self.general.names.iter().position(|name| name == &hit.body)
        {
            self.general.display.select(Some(body), Some(hit.face));
        }
    }

    pub(crate) fn close_selection_list(&mut self) {
        let selection = &mut self.general.selection;
        selection.other = false;
        selection.focused = None;
        selection.hovered = None;
        if let Some(hit) = &self.general.hit {
            self.general
                .display
                .select(Some(self.general.body_index), Some(hit.face));
        }
    }

    pub(super) fn accept_selection_stack(&mut self, faces: Vec<SurfaceHit>) {
        self.general.selection = Selection {
            open: true,
            faces,
            ..Default::default()
        };
        if self.general.selection.faces.is_empty() {
            self.clear_model_hit();
        } else {
            self.show_selection_face(0);
        }
        self.show_model_task = true;
    }
}
