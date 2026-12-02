use rune::tok::{Theme, type_};
use rune::{El, col, row, text};
use serde_json::{Map, Value, json};
use vibeshape_workbench::drawings::TITLE_BLOCK_FIELDS;

use super::{DrawingSheet, DrawingUi, Hooks, action, input};

pub(super) fn automatic<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    let params = match sheet.body_names.get(ui.body_index) {
        Some(name) => json!({"body":name}),
        None => json!({}),
    };
    action(
        t,
        hooks,
        ui,
        "drawing-auto-dimensions",
        "Auto dimension sheet",
        enabled && !sheet.views.is_empty(),
        "drawing.dimension.auto",
        params,
    )
}

pub(super) fn sheet_settings<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    let unit = if sheet.units == "in" {
        "Inches"
    } else if sheet.units == "mm" {
        "Millimeters"
    } else {
        "Follow model"
    };
    let mut panel = col()
        .gap(5.0)
        .child(
            text(format!("Dimension units · {unit}"))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            row()
                .gap(4.0)
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-units-mm",
                    "Millimeters",
                    enabled && sheet.units != "mm",
                    "drawing.set",
                    json!({"units":"mm"}),
                ))
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-units-in",
                    "Inches",
                    enabled && sheet.units != "in",
                    "drawing.set",
                    json!({"units":"in"}),
                )),
        )
        .child(
            text("Title block")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    let Some(block) = &sheet.title_block else {
        return panel.child(action(
            t,
            hooks,
            ui,
            "drawing-title-block-add",
            "Add title block",
            enabled,
            "drawing.sheet.set",
            json!({"sheet":sheet.sheet.id,"title_block":"built-in"}),
        ));
    };
    let mut overrides = Map::new();
    for (index, ((id, label), previous)) in TITLE_BLOCK_FIELDS.into_iter().zip(block).enumerate() {
        let value = &ui.title_cells[index];
        panel = panel.child(
            input(t, id, label, value)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).title_cells[index]),
        );
        let wanted = value.text.trim();
        if previous.as_deref().unwrap_or("") != wanted {
            overrides.insert(id.into(), json!((!wanted.is_empty()).then_some(wanted)));
        }
    }
    let changed = !overrides.is_empty();
    panel.child(action(
        t,
        hooks,
        ui,
        "drawing-title-block-save",
        "Update title block",
        enabled && changed,
        "drawing.sheet.set",
        json!({"sheet":sheet.sheet.id,"title_block_overrides":Value::Object(overrides)}),
    ))
}
