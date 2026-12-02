use crate::{Editor, button, fabrication_ui};
use rune::{El, col};

pub(super) fn switch_button(s: &Editor) -> El {
    button(
        "fabrication-workspace",
        if s.showing_fabrication {
            "Return to Part Design"
        } else {
            "Fabrication features"
        },
        s.general.active && !s.general.busy() && !s.file_busy,
    )
    .on_press(|s: &mut Editor| {
        s.showing_fabrication = !s.showing_fabrication;
        s.general.fabrication_frame = None;
        s.general.selection_revision = s.general.selection_revision.wrapping_add(1);
        if s.showing_fabrication {
            s.show_model_task = true;
            s.action(|s| s.fabrication_request(fabrication_ui::FabricationUiRequest::Refresh));
        }
    })
}

pub(super) fn panel(s: &Editor) -> El {
    col()
        .gap(4.)
        .child(switch_button(s))
        .child(fabrication_ui::view(
            &s.fabrication,
            |s: &mut Editor| &mut s.fabrication,
            |s, req| s.action(|s| s.fabrication_request(req)),
            s.general.busy() || s.file_busy,
        ))
}
