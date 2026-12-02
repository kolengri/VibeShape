use crate::{
    Editor, button,
    drawing_ui::{self, DrawingRequest},
    files::{FileAction, file_button},
};
use rune::{El, col};
use vibeshape_workbench::DrawingFormat;

pub(super) fn switch_button(s: &Editor) -> El {
    button(
        "drawings-mode",
        if s.showing_drawing {
            "Return to model"
        } else {
            "Drawings"
        },
        (s.general.active || (!s.has_draft() && s.solid.is_some()))
            && !s.general.busy()
            && !s.file_busy,
    )
    .on_press(|s: &mut Editor| {
        if !s.general.active {
            s.action(|s| s.continue_template(true));
        } else if s.showing_drawing {
            if s.drawing.sheet_id().is_some() {
                s.action(|s| {
                    s.dispatch_drawing(DrawingRequest::Apply {
                        command: "drawing.close",
                        params: serde_json::json!({}),
                        sheet: None,
                    })
                });
            } else {
                s.showing_drawing = false;
            }
        } else {
            s.showing_structural = false;
            s.showing_lightweight = false;
            s.showing_print = false;
            s.showing_drawing = true;
            s.action(|s| s.dispatch_drawing(DrawingRequest::Refresh { sheet: None }));
        }
    })
}

pub(super) fn workspace(s: &Editor) -> El {
    col()
        .key("drawing-workspace")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(switch_button(s))
        .child(drawing_ui::view(
            &s.drawing,
            |s: &mut Editor| &mut s.drawing,
            |s, request| s.action(|s| s.dispatch_drawing(request)),
            s.general.busy() || s.file_busy,
            export,
        ))
}

fn export(format: DrawingFormat, enabled: bool) -> El {
    let key = match format {
        DrawingFormat::Pdf => "drawing-export-pdf",
        DrawingFormat::Dxf => "drawing-export-dxf",
        DrawingFormat::Svg => "drawing-export-svg",
    };
    file_button(key, FileAction::Drawing(format), enabled)
}
