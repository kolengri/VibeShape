use crate::{Editor, button};
use rune::tok::type_;
use rune::{El, col, row, text, text_input};
use vibeshape_workbench::NativeSession;

pub(super) fn switch_button(s: &Editor) -> El {
    button(
        "design-mode",
        if s.general.active {
            "Rectangle template"
        } else {
            "Design workbench"
        },
        !s.general.busy() && !s.file_busy,
    )
    .on_press(|s: &mut Editor| {
        s.close_picture();
        s.general.active = !s.general.active;
        s.section = Default::default();
        s.show_model_task = s.general.active;
        s.showing_print = false;
        s.showing_structural = false;
        s.structural.invalidate();
        s.detach_project_from_library();
        s.showing_lightweight = false;
        s.lightweight.invalidate();
        s.print.result = None;
        s.export_menu = false;
        s.message.clear();
    })
}

fn select(s: &mut Editor, id: &str, params: &str) {
    s.general.command = rune::TextEdit::new(id);
    s.general.parameters = rune::TextEdit::new(params);
}

pub(super) fn panel(s: &Editor, overlays: &mut Vec<El>) -> El {
    if s.showing_recipes {
        return crate::recipe_host::panel(s);
    }
    if s.showing_extensions {
        return crate::extensions_host::panel(s);
    }
    if s.inspector.open {
        return crate::inspect_ui::panel(s);
    }
    if s.showing_fabrication {
        return crate::fabrication_host::panel(s);
    }
    if s.showing_texture {
        return crate::texture_host::panel(s);
    }
    if s.general.assembly.active {
        return crate::assembly_ui::panel(s);
    }
    if s.general.sketch.is_some() {
        return crate::sketch_ui::panel(s);
    }
    if let Some(panel) = crate::history_ui::panel(s) {
        return panel;
    }
    if let Some(panel) = crate::design_ops::panel(s, overlays) {
        return panel;
    }
    let t = crate::editor_view::theme();
    let mut panel = col()
        .w(310.0)
        .padding(12.0)
        .gap(8.0)
        .fill(t.card)
        .child(text("Part Design").font(type_::TITLE).color(t.text));
    panel = panel
        .child(crate::design_ops::button_open(s))
        .child(crate::recipe_host::switch_button(s))
        .child(crate::extensions_host::switch_button(s))
        .child(crate::inspect_ui::switch_button(s))
        .child(crate::assembly_ui::button_open(s))
        .child(crate::texture_host::switch_button(s))
        .child(crate::fabrication_host::switch_button(s));
    let available = !s.general.busy();
    let mut planes = row().gap(4.);
    for (key, plane) in [
        ("sk-new-xy", "XY"),
        ("sk-new-xz", "XZ"),
        ("sk-new-yz", "YZ"),
    ] {
        planes = planes.child(
            button(key, plane, available).on_press(move |s: &mut Editor| {
                s.action(|s| {
                    s.run_general(
                        "sketch.create",
                        serde_json::json!({"plane":plane}).to_string(),
                    )
                });
            }),
        );
    }
    panel = panel
        .child(
            text("Create sketch on plane")
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(planes);
    if let Some(hit) = &s.general.hit {
        let params = serde_json::json!({"plane":{"face":hit.point,"body":hit.body}}).to_string();
        panel = panel.child(
            button(
                "sketch-on-face",
                "Create sketch on selected face",
                available,
            )
            .on_press(move |s: &mut Editor| {
                s.action(|s| s.run_general("sketch.create", params.clone()));
            }),
        );
    }
    if let Some(id) = s.general.last_sketch {
        panel=panel.child(text(format!("Extrusion distance ({})",s.units().length.label())).font(type_::LABEL).color(t.text_secondary))
            .child(text_input(&s.general.drawing.distance,type_::BODY).key("sk-extrude-distance")
                .label("Extrusion distance").single_line().h(28.).px(6.).fill(t.bg).color(t.text)
                .on_edit(|s:&mut Editor| &mut s.general.drawing.distance))
            .child(row().gap(4.)
                .child(button("sk-extrude","Extrude sketch",available).on_press(move|s:&mut Editor|{
                    let p=serde_json::json!({"sketch":id,"distance":s.units().length_expr(&s.general.drawing.distance.text),"operation":"new"});
                    s.action(|s|s.run_general("solid.extrude",p.to_string()));
                }))
                .child(button("sk-edit","Edit sketch",available).on_press(move|s:&mut Editor|{
                    s.action(|s|s.run_general("sketch.edit",serde_json::json!({"sketch":id}).to_string()));
                })));
    }
    panel = panel.child(primitives(s));
    panel = panel.child(
        button("import-menu", "Import geometry", available)
            .expanded(s.general.import_menu)
            .on_press(|s: &mut Editor| s.general.import_menu = !s.general.import_menu),
    );
    if s.general.import_menu {
        panel = panel.child(crate::exchange_ui::import_actions(s));
    }
    if let Some(hit) = &s.general.hit {
        panel = panel
            .child(
                text(format!("{} · Face {}", hit.body, hit.face))
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(
                text_input(&s.general.tool_size, type_::BODY)
                    .key("feature-size")
                    .label("Feature size in millimeters")
                    .single_line()
                    .h(28.)
                    .px(6.)
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(|s: &mut Editor| &mut s.general.tool_size),
            );
        let mut bar = row().gap(4.);
        for (key, label, id) in [
            ("face-offset", "Press/pull", "solid.press_pull"),
            ("edge-fillet", "Fillet", "solid.fillet"),
            ("edge-chamfer", "Chamfer", "solid.chamfer"),
        ] {
            let enabled = available && (id == "solid.press_pull" || hit.edge.is_some());
            bar = bar.child(
                button(key, label, enabled)
                    .on_press(move |s: &mut Editor| s.action(|s| apply_selection(s, id))),
            );
        }
        panel = panel.child(bar);
    }
    panel = panel.child(
        button("advanced-commands", "Command palette", true)
            .expanded(s.general.show_palette)
            .on_press(|s: &mut Editor| s.general.show_palette = !s.general.show_palette),
    );
    if !s.general.show_palette {
        return panel;
    }
    panel = panel
        .child(text("Command").font(type_::LABEL).color(t.text_secondary))
        .child(
            text_input(&s.general.command, type_::BODY)
                .key("cad-command")
                .label("CAD command")
                .single_line()
                .h(30.0)
                .w_full()
                .px(7.0)
                .fill(t.bg)
                .color(t.text)
                .on_edit(|s: &mut Editor| &mut s.general.command),
        );
    let filter = s.general.command.text.trim();
    let commands = NativeSession::commands();
    if let Some(descriptor) = commands.iter().find(|c| c.id == filter) {
        panel = panel.child(
            text(descriptor.params)
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    } else {
        for c in commands.iter().filter(|c| c.id.contains(filter)).take(8) {
            let id = c.id;
            panel = panel.child(
                button(id, c.label, true).on_press(move |s: &mut Editor| select(s, id, "{}")),
            );
        }
    }
    panel = panel
        .child(
            text("Parameters (JSON)")
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(
            text_input(&s.general.parameters, type_::BODY)
                .key("cad-parameters")
                .label("Command parameters")
                .h(76.0)
                .w_full()
                .padding(7.0)
                .fill(t.bg)
                .color(t.text)
                .on_edit(|s: &mut Editor| &mut s.general.parameters)
                .on_submit(|s: &mut Editor, _| s.general.parameters.insert("\n")),
        )
        .child(
            button(
                "execute-cad",
                if s.general.busy() {
                    "Working…"
                } else {
                    "Apply command"
                },
                !s.general.busy(),
            )
            .on_press(|s: &mut Editor| {
                let id = s.general.command.text.trim().to_owned();
                let params = s.general.parameters.text.clone();
                s.action(|s| s.run_general(&id, params));
            }),
        );
    if !s.general.names.is_empty() {
        panel = panel.child(text("Bodies").font(type_::LABEL).color(t.text_secondary));
        for name in &s.general.names {
            panel = panel.child(text(name).font(type_::BODY).color(t.text));
        }
    }
    if !s.general.response.is_empty() {
        // The input remains editable while a bounded textual inspection reply is displayed.
        panel = panel.child(
            text(s.general.response.chars().take(1800).collect::<String>())
                .key("command-result")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    panel
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Primitive {
    Box,
    Cylinder,
    Sphere,
}

fn primitives(s: &Editor) -> El {
    let t = crate::editor_view::theme();
    let mut bar = row().gap(4.);
    for (key, label, kind) in [
        ("add-box", "Box", Primitive::Box),
        ("add-cylinder", "Cylinder", Primitive::Cylinder),
        ("add-sphere", "Sphere", Primitive::Sphere),
    ] {
        bar = bar.child(
            button(key, label, !s.general.busy())
                .checked(s.general.primitive == Some(kind))
                .on_press(move |s: &mut Editor| s.general.primitive = Some(kind)),
        );
    }
    let mut panel = col().gap(4.).child(bar);
    if let Some(kind) = s.general.primitive {
        let fields: &[(usize, &str)] = match kind {
            Primitive::Box => &[(0, "Length (mm)"), (1, "Width (mm)"), (2, "Height (mm)")],
            Primitive::Cylinder => &[(3, "Radius (mm)"), (2, "Height (mm)")],
            Primitive::Sphere => &[(3, "Radius (mm)")],
        };
        for &(i, label) in fields {
            let label = label.replace("(mm)", &format!("({})", s.units().length.label()));
            panel = panel
                .child(
                    text(label.clone())
                        .font(type_::LABEL)
                        .color(t.text_secondary),
                )
                .child(
                    text_input(&s.general.sizes[i], type_::BODY)
                        .key(format!("primitive-field-{i}"))
                        .label(label)
                        .single_line()
                        .h(26.)
                        .px(6.)
                        .fill(t.bg)
                        .color(t.text)
                        .on_edit(move |s: &mut Editor| &mut s.general.sizes[i]),
                );
        }
        panel = panel.child(
            button("create-body", "Create body", !s.general.busy()).on_press(
                move |s: &mut Editor| {
                    use serde_json::json;
                    let [l, w, h, r] = s
                        .general
                        .sizes
                        .each_ref()
                        .map(|f| s.units().length_expr(&f.text));
                    let (id, params) = match kind {
                        Primitive::Box => (
                            "solid.box",
                            json!({"length":l,"width":w,"height":h,"operation":"new"}),
                        ),
                        Primitive::Cylinder => (
                            "solid.cylinder",
                            json!({"radius":r,"height":h,"operation":"new"}),
                        ),
                        Primitive::Sphere => {
                            ("solid.sphere", json!({"radius":r,"operation":"new"}))
                        }
                    };
                    s.action(|s| s.run_general(id, params.to_string()));
                },
            ),
        );
    }
    panel
}

pub(super) fn apply_selection(s: &mut Editor, id: &str) -> Result<(), String> {
    let hit = s.general.hit.as_ref().ok_or("Select a face or an edge.")?;
    let size = s.units().length_expr(&s.general.tool_size.text);
    let params = if id == "solid.press_pull" {
        serde_json::json!({"body":hit.body,"face":hit.point,"distance":size})
    } else {
        let edge = hit.edge.as_ref().ok_or("Select an edge on the body.")?;
        let mut p =
            serde_json::json!({"body":hit.body,"edges":[{"body":hit.body,"index":edge.index}]});
        p[if id == "solid.fillet" {
            "radius"
        } else {
            "distance"
        }] = size.into();
        p
    };
    s.run_general(id, params.to_string())
}
