use super::{Pending, Request};
use crate::{Editor, viewport::scene::ModelDisplay};

pub(crate) struct Position {
    pub count: usize,
    pub meshes: ModelDisplay,
    pub bodies: Vec<String>,
}

impl Editor {
    pub(crate) fn timeline_editable(&self) -> bool {
        self.general.active
            && self.general.sketch.is_none()
            && !self.general.assembly.active
            && !self.showing_fabrication
            && !self.showing_texture
            && !self.showing_print
            && !self.showing_drawing
            && !self.showing_recipes
            && !self.showing_extensions
            && !self.showing_structural
            && !self.showing_lightweight
            && !self.picture.open
            && !self.assistant.open
            && !self.inspector.open
            && self.section_frame().is_none()
    }

    pub(crate) fn timeline_position(&self) -> Option<&Position> {
        self.general
            .timeline
            .as_ref()
            .filter(|_| self.timeline_editable())
    }

    pub(crate) fn seek_history(&mut self, count: usize) -> Result<(), String> {
        let total = self.general.history.snapshot.features.len();
        if !self.timeline_editable() || self.general.busy() || count > total {
            return Err("Finish the current operation before moving the History marker.".into());
        }
        self.general.ops.source_changed();
        self.general.selection = Default::default();
        self.general.hit = None;
        self.general.selection_revision = self.general.selection_revision.wrapping_add(1);
        if count == total {
            self.general.timeline = None;
            return Ok(());
        }
        let commands = vec![roll(count)];
        self.send_general(
            Request::EditFeatures {
                commands,
                preview: true,
            },
            Pending::Timeline(count),
        )
    }
}

fn roll(count: usize) -> (String, String) {
    (
        "timeline.roll_to".into(),
        serde_json::json!({"position":count}).to_string(),
    )
}

pub(super) fn insert_at(
    count: usize,
    commands: Vec<(String, String)>,
    preview: bool,
) -> Vec<(String, String)> {
    let mut batch = Vec::with_capacity(commands.len() + 2);
    batch.push(roll(count));
    batch.extend(commands);
    if !preview {
        batch.push(("timeline.roll_to_end".into(), "{}".into()));
    }
    batch
}

pub(super) fn creates_feature(id: &str) -> bool {
    id.starts_with("solid.")
        || id.starts_with("surface.")
        || id.starts_with("construct.")
        || id == "sketch.create"
}
