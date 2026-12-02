use super::{Editor, button, style::*};
use rune::{El, col, row};
use serde_json::json;

pub(super) fn panel(s: &Editor) -> El {
    let p = palette();
    let state = &s.general.selection;
    let hit = s.general.hit.as_ref();
    let enabled = !s.general.busy();
    let targeted = enabled && hit.is_some();
    let mut list = col()
        .padding(10.)
        .gap(5.)
        .role("group")
        .label("Selection actions")
        .child(
            row()
                .center_y()
                .child(p.title("Selection actions").grow(1.))
                .child(
                    icon_control(
                        "selection-close",
                        "Close selection actions",
                        true,
                        &CLOSE_PANEL,
                    )
                    .on_press(|s: &mut Editor| {
                        s.close_selection_list();
                        s.general.selection.open = false;
                    }),
                ),
        );
    if let Some(hit) = hit {
        list = list.child(p.text(&format!("{} · Face {}", hit.body, hit.face + 1)));
    }
    if state.faces.len() > 1 {
        list = list.child(
            button("select-other", "Select Other", enabled)
                .expanded(state.other)
                .on_press(|s: &mut Editor| {
                    if s.general.selection.other {
                        s.close_selection_list()
                    } else {
                        s.general.selection.other = true;
                    }
                }),
        );
        if state.other {
            for (index, hit) in state.faces.iter().enumerate() {
                list = list.child(
                    button(
                        "select-face",
                        &format!("{} · Face {}", hit.body, hit.face + 1),
                        enabled,
                    )
                    .key(format!("select-face-{index}"))
                    .on_hover_change(move |s: &mut Editor, active, _| {
                        s.preview_selection_face(index, false, active)
                    })
                    .on_focus_change(move |s: &mut Editor, active, _| {
                        s.preview_selection_face(index, true, active)
                    })
                    .on_press(move |s: &mut Editor| {
                        s.show_selection_face(index);
                        s.close_selection_list();
                    }),
                );
            }
        }
    }
    list = list
        .child(button("selected-properties", "Properties", targeted).on_press(properties))
        .child(button("selected-measure", "Measure", targeted).on_press(properties))
        .child(
            button(
                "selected-sketch",
                "Create sketch on selected face",
                targeted,
            )
            .on_press(|s: &mut Editor| {
                if let Some(hit) = &s.general.hit {
                    let args = json!({"plane":{"face": hit.point, "body":hit.body}});
                    s.general.selection.open = false;
                    s.action(|s| s.run_general("sketch.create", args.to_string()));
                }
            }),
        );
    for (tool, label) in crate::design_ops::SELECTION_TOOLS {
        let tool = *tool;
        list = list.child(
            button("selection-tool", label, targeted)
                .key(format!("selection-{label}"))
                .on_press(move |s: &mut Editor| {
                    s.general.selection.open = false;
                    crate::design_ops::open_tool(s, tool);
                }),
        );
    }
    list.child(
        button("selection-export", "Save As Mesh", targeted).on_press(|s: &mut Editor| {
            s.export_part = s.general.hit.as_ref().map(|hit| hit.body.clone());
            s.general.selection.open = false;
            s.export_menu = true;
        }),
    )
    .child(
        button("selection-hide", "Hide part", targeted).on_press(|s: &mut Editor| {
            if let Some(hit) = &s.general.hit {
                let params = json!({"items":[hit.body],"visible":false});
                s.action(|s| s.run_general("browser.visibility", params.to_string()));
            }
        }),
    )
    .child(
        button("selection-delete", "Delete", targeted)
            .on_press(crate::history_ui::deletion::from_part),
    )
    .child(
        button("selection-tree", "Show in Browser", targeted).on_press_tx(|s: &mut Editor, tx| {
            if let Some(hit) = &s.general.hit {
                s.settings.preferences.layout.tree_visible = true;
                s.compact_tree = true;
                s.general.tree_filter = Default::default();
                s.general.selection.open = false;
                tx.focus(format!("tree-body-{}", hit.body), true);
            }
        }),
    )
    .child(
        button("selection-history", "Show in History", targeted).on_press_tx(
            |s: &mut Editor, tx| {
                let id = s.general.body_features.get(s.general.body_index).copied();
                s.general.selection.open = false;
                s.compact_tree = false;
                s.general.history.open_feature(id);
                if let Some(id) = id {
                    tx.focus(format!("history-step-{id}"), true);
                }
            },
        ),
    )
    .child(
        button("selection-clear", "Clear selection", enabled).on_press(|s: &mut Editor| {
            s.general.selection = Default::default();
            s.clear_model_hit();
        }),
    )
}

pub(super) fn properties(s: &mut Editor) {
    s.general.selection.open = false;
    s.show_model_task = true;
    if !s.inspector.open {
        crate::inspect_ui::toggle(s);
    }
}
