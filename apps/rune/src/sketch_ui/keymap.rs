use rune::Tx;
use serde_json::json;

use crate::{Editor, shortcuts::SketchAction};

use super::shapes::Tool;

pub(crate) fn apply(s: &mut Editor, action: SketchAction, tx: &mut Tx) -> bool {
    use SketchAction::*;

    if matches!(action, Normal | Orbit | External) {
        if action != Normal && s.general.names.is_empty() {
            return false;
        }
        if action == External && s.general.drawing.reference_view && s.general.hit.is_some() {
            s.action(Editor::project_selected);
        } else {
            s.general.drawing.repair_link = None;
            s.general.drawing.reference_view = action != Normal;
        }
        return true;
    }

    let drawing = &mut s.general.drawing;
    if drawing.reference_view {
        return false;
    }
    let tool = match action {
        Tools => {
            drawing.expanded = !drawing.expanded;
            return true;
        }
        Select => Tool::Select,
        Point => Tool::Point,
        Line => Tool::Line,
        Rectangle => Tool::Rectangle,
        CenterRectangle => Tool::CenterRectangle,
        Circle => Tool::Circle,
        Arc => Tool::Arc,
        TangentArc => Tool::TangentArc,
        Trim => Tool::Trim,
        Dimension if !drawing.selected.is_empty() => {
            tx.focus_when_shown("sk-dimension", true);
            return true;
        }
        Construction | Delete | Offset if !drawing.selected.is_empty() => {
            let curves = &drawing.selected;
            let (command, params) = match action {
                Construction => ("sketch.construction", json!({"curves": curves})),
                Delete => ("sketch.delete", json!({"entities": curves})),
                _ => (
                    "sketch.offset",
                    json!({"curves": curves, "distance": s.units().length_expr(&s.general.drawing.dimension.text)}),
                ),
            };
            s.action(|s| s.run_general(command, params.to_string()));
            return true;
        }
        _ => return false,
    };
    drawing.tool = tool;
    drawing.reset();
    if matches!(tool, Tool::CenterRectangle | Tool::TangentArc | Tool::Trim) {
        drawing.expanded = true;
    }
    tx.focus_when_shown("sketch-canvas", false);
    true
}
