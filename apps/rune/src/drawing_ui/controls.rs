use rune::tok::{Theme, type_};
use rune::{El, TextEdit, col, row, text};
use serde_json::{Value, json};

use super::{DrawingSheet, DrawingUi, Hooks, action, annotation, control, input};

const DIRECTIONS: [(&str, &str); 7] = [
    ("front", "Front"),
    ("top", "Top"),
    ("right", "Right"),
    ("back", "Back"),
    ("bottom", "Bottom"),
    ("left", "Left"),
    ("iso", "Isometric"),
];
pub(super) const PAPER_SIZES: [(&str, &str); 7] = [
    ("A4", "a4"),
    ("A3", "a3"),
    ("A2", "a2"),
    ("A1", "a1"),
    ("A0", "a0"),
    ("US Letter", "letter"),
    ("US Tabloid", "ansi_b"),
];

pub(super) fn views<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    let list = view_list(ui, sheet, hooks, enabled, t);
    let (direction, label) = DIRECTIONS[ui.direction];
    let mut base = json!({
        "sheet":sheet.sheet.id,"view":direction,
        "visual_style":if ui.hidden_lines { "visible_hidden" } else { "visible" }
    });
    let mut standard = json!({"sheet":sheet.sheet.id,"view":direction});
    if let Some(point) = ui.sheet_point {
        base["position_mm"] = json!(point);
    }
    let scale = ui.scale.text.trim();
    if !scale.is_empty() {
        base["scale"] = json!(scale);
        standard["scale"] = json!(scale);
    }

    let mut panel = col()
        .gap(5.0)
        .child(list)
        .child(
            control(
                t,
                "drawing-direction",
                &format!("Direction · {label}"),
                enabled,
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.direction = (ui.direction + 1) % DIRECTIONS.len();
            }),
        )
        .child(
            control(
                t,
                "drawing-include-hidden",
                "Show hidden edges in new views",
                enabled,
                ui.hidden_lines,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.hidden_lines = !ui.hidden_lines;
            }),
        )
        .child(
            input(t, "drawing-scale", "Scale (e.g. 1:2)", &ui.scale)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).scale),
        )
        .child(
            row()
                .gap(4.0)
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-add-base",
                    "Add base",
                    enabled,
                    "drawing.view.base",
                    base,
                ))
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-add-standard",
                    "Add standard views",
                    enabled,
                    "drawing.view.standard",
                    standard,
                )),
        );
    let Some(selection) = ui.selected_view() else {
        return panel;
    };
    let view = &selection.item.id;
    let mut settings =
        json!({"visual_style":if ui.hidden_lines { "visible_hidden" } else { "visible" }});
    if !scale.is_empty() {
        settings["scale"] = json!(scale);
    }
    panel = panel
        .child(action(
            t,
            hooks,
            ui,
            "drawing-update-view",
            "Apply view settings",
            enabled,
            "drawing.view.edit",
            json!({"view":view,"set":settings}),
        ))
        .child(action(
            t,
            hooks,
            ui,
            "drawing-move-view",
            "Move view to paper point",
            enabled && ui.sheet_point.is_some(),
            "drawing.view.move",
            json!({"view":view,"to_mm":ui.sheet_point}),
        ))
        .child(
            text("Projected views")
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            [
                ("left", "Left"),
                ("right", "Right"),
                ("above", "Above"),
                ("below", "Below"),
            ]
            .into_iter()
            .fold(row().gap(4.0), |bar, (side, label)| {
                let parent = view.clone();
                bar.child(
                    control(t, format!("drawing-project-{side}"), label, enabled, false).on_press(
                        move |s: &mut S| {
                            let request = (hooks.state)(s).request(
                                "drawing.view.projected",
                                json!({"parent":parent,"side":side}),
                            );
                            (hooks.send)(s, request);
                        },
                    ),
                )
            }),
        )
        .child(
            input(
                t,
                "drawing-section-offset",
                "Section offset (model mm)",
                &ui.section_offset,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).section_offset),
        );
    if let (Some([[x0, y0], [x1, y1]]), Some(offset)) =
        (selection.model_bounds, finite(&ui.section_offset))
    {
        let x = (x0 + x1) / 2.0 + offset;
        let y = (y0 + y1) / 2.0 + offset;
        panel = panel.child(row().gap(4.0)
            .child(action(t, hooks, ui, "drawing-section-vertical", "Vertical section",
                enabled && x > x0 && x < x1, "drawing.view.section",
                json!({"parent":view,"line":{"kind":"full","points":[[x,y0-1.0],[x,y1+1.0]],"arrows":"left"}})))
            .child(action(t, hooks, ui, "drawing-section-horizontal", "Horizontal section",
                enabled && y > y0 && y < y1, "drawing.view.section",
                json!({"parent":view,"line":{"kind":"full","points":[[x0-1.0,y],[x1+1.0,y]],"arrows":"left"}}))));
    }
    let centre = ui.sheet_point.or_else(|| {
        selection
            .paper_bounds
            .map(|[[x0, y0], [x1, _]]| [(x0 + x1) / 2.0, y0])
    });
    let radius = finite(&ui.detail_radius).filter(|radius| *radius > 0.0);
    let mut detail =
        json!({"parent":view,"boundary_mm":{"circle":{"centre":centre,"radius":radius}}});
    if !scale.is_empty() {
        detail["scale"] = json!(scale);
    }
    panel
        .child(
            input(
                t,
                "drawing-detail-radius",
                "Detail radius (paper mm)",
                &ui.detail_radius,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).detail_radius),
        )
        .child(action(
            t,
            hooks,
            ui,
            "drawing-add-detail",
            "Add detail",
            enabled && centre.is_some() && radius.is_some(),
            "drawing.view.detail",
            detail,
        ))
}

fn view_list<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    sheet.views.iter().fold(col().gap(4.0), |list, view| {
        let id = view.item.id.clone();
        let selected = ui.view.as_ref() == Some(&id);
        list.child(
            control(
                t,
                format!("drawing-view-{id}"),
                &view.item.name,
                enabled,
                selected,
            )
            .on_press(move |s: &mut S| (hooks.state)(s).view = Some(id.clone())),
        )
    })
}

pub(super) fn dimensions<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    let panel = col()
        .gap(5.0)
        .child(view_list(ui, sheet, hooks, enabled, t));
    let panel = sheet.dimensions.iter().fold(panel, |panel, dimension| {
        let dimension = dimension.clone();
        let id = &dimension.item.id;
        panel.child(
            control(
                t,
                format!("drawing-dim-{id}"),
                &dimension.item.name,
                enabled,
                ui.dimension.as_ref() == Some(id),
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.dimension = Some(dimension.item.id.clone());
                ui.view = Some(dimension.view.clone());
                ui.offset = TextEdit::new(dimension.offset_mm.to_string());
                ui.decimals = TextEdit::new(dimension.decimals.to_string());
                ui.dimension_text = TextEdit::new(dimension.override_text.as_deref().unwrap_or(""));
            }),
        )
    });
    let offset = finite(&ui.offset);
    let decimals = ui
        .decimals
        .text
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 6);
    let mut panel = panel
        .child(
            input(
                t,
                "drawing-dim-offset",
                "Dimension offset (paper mm)",
                &ui.offset,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).offset),
        )
        .child(
            input(t, "drawing-dim-decimals", "Decimal places", &ui.decimals)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).decimals),
        );

    if let (Some(dimension), Some(offset), Some(decimals)) =
        (ui.selected_dimension(), offset, decimals)
    {
        let value = ui.dimension_text.text.trim();
        panel = panel
            .child(input(t, "drawing-dim-text", "Label override ({value} inserts the measure)", &ui.dimension_text)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).dimension_text))
            .child(action(t, hooks, ui, "drawing-dim-edit", "Update selected dimension", enabled,
                "drawing.dimension.edit", json!({"dimension":dimension.item.id,"set":{
                    "offset_mm":offset,"decimals":decimals,"override_text":(!value.is_empty()).then_some(value)
                }})));
    }
    let Some(view) = ui.selected_view() else {
        return panel;
    };
    let options_valid = enabled && offset.is_some() && decimals.is_some();
    let add = |key, label, valid, kind: Value| {
        action(
            t,
            hooks,
            ui,
            key,
            label,
            options_valid && valid,
            "drawing.dimension.add",
            json!({"view":view.item.id,"kind":kind,"offset_mm":offset,"decimals":decimals}),
        )
    };
    let count = sheet.body_names.len();
    let body = sheet.body_names.get(ui.body_index);
    if count > 0 {
        let label = body.map_or_else(
            || "All drawn bodies".into(),
            |name| format!("Body · {name}"),
        );
        panel = panel.child(
            control(
                t,
                "drawing-dim-body",
                &label,
                enabled && count > 1,
                count == 1,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.body_index = (ui.body_index + 1) % (count + 1);
            }),
        );
    }
    if let Some(name) = body {
        panel = panel.child(
            row()
                .gap(4.0)
                .child(add(
                    "drawing-dim-width",
                    "Overall width",
                    true,
                    json!({"overall":{"body":name,"direction":"horizontal"}}),
                ))
                .child(add(
                    "drawing-dim-height",
                    "Overall height",
                    true,
                    json!({"overall":{"body":name,"direction":"vertical"}}),
                )),
        );
    }
    panel = panel.child(annotation::automatic(ui, sheet, hooks, enabled, t));
    let a = point(&ui.point_a.text);
    let b = point(&ui.point_b.text);
    panel
        .child(
            input(
                t,
                "drawing-dim-point-a",
                "Corner or circular edge (X, Y, Z)",
                &ui.point_a,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).point_a),
        )
        .child(
            input(
                t,
                "drawing-dim-point-b",
                "Second corner (X, Y, Z)",
                &ui.point_b,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).point_b),
        )
        .child(
            row()
                .gap(4.0)
                .child(add(
                    "drawing-dim-linear",
                    "Linear",
                    a.is_some() && b.is_some(),
                    json!({"linear":{"a":a,"b":b,"direction":"aligned"}}),
                ))
                .child(add(
                    "drawing-dim-diameter",
                    "Diameter",
                    a.is_some(),
                    json!({"radial":{"edge":a,"diameter":true}}),
                ))
                .child(add(
                    "drawing-dim-radius",
                    "Radius",
                    a.is_some(),
                    json!({"radial":{"edge":a,"diameter":false}}),
                )),
        )
}

pub(super) fn sheets<S: 'static>(
    ui: &DrawingUi,
    sheet: &DrawingSheet,
    hooks: Hooks<S>,
    enabled: bool,
    t: &Theme,
) -> El {
    let name = ui.sheet_name.text.trim();
    let standard = ui.paper_size.map(|size| PAPER_SIZES[size]);
    let paper = standard.map_or("Current size", |(label, _)| label);
    let orientation = if ui.portrait { "portrait" } else { "landscape" };
    let mut params = json!({"orientation":orientation});
    if let Some((_, id)) = standard {
        params["size"] = json!({"standard":id});
    }
    if !name.is_empty() {
        params["name"] = json!(name);
    }
    let mut add = params.clone();
    if name == sheet.sheet.name {
        add.as_object_mut()
            .expect("sheet settings object")
            .remove("name");
    }
    add["after"] = json!(sheet.sheet.id);
    params["sheet"] = json!(sheet.sheet.id);
    let first_angle = ui.first_angle;
    let projection = if first_angle { "third" } else { "first" };
    col()
        .gap(5.0)
        .child(
            input(t, "drawing-sheet-name", "Sheet name", &ui.sheet_name)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).sheet_name),
        )
        .child(
            control(
                t,
                "drawing-sheet-paper",
                &format!("Paper · {paper}"),
                enabled,
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.paper_size = Some(ui.paper_size.map_or(0, |idx| (idx + 1) % PAPER_SIZES.len()));
            }),
        )
        .child(
            control(
                t,
                "drawing-sheet-orientation",
                if ui.portrait { "Portrait" } else { "Landscape" },
                enabled,
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.portrait = !ui.portrait;
            }),
        )
        .child(
            row()
                .gap(4.0)
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-sheet-settings",
                    "Update sheet",
                    enabled,
                    "drawing.sheet.set",
                    params,
                ))
                .child(action(
                    t,
                    hooks,
                    ui,
                    "drawing-sheet-create",
                    "Add sheet",
                    enabled,
                    "drawing.sheet.add",
                    add,
                )),
        )
        .child(action(
            t,
            hooks,
            ui,
            "drawing-projection",
            if first_angle {
                "Projection · First angle"
            } else {
                "Projection · Third angle"
            },
            enabled,
            "drawing.set",
            json!({"projection":projection}),
        ))
        .child(action(
            t,
            hooks,
            ui,
            "drawing-update",
            "Update all views",
            enabled,
            "drawing.update",
            json!({}),
        ))
        .child(annotation::sheet_settings(ui, sheet, hooks, enabled, t))
}

fn finite(edit: &TextEdit) -> Option<f64> {
    edit.text
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

fn point(text: &str) -> Option<[f64; 3]> {
    let mut coords = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty());
    let mut next = || coords.next()?.parse::<f64>().ok().filter(|n| n.is_finite());
    let point = [next()?, next()?, next()?];
    coords.next().is_none().then_some(point)
}
