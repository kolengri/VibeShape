use rune::{El, Icon, ScrollSpec, TextStyle, col, el, row, text, text_input, tok::type_};

use super::{AnalysisTool, Editor, style::*};
use crate::history_ui;

pub(super) fn model_tree(s: &Editor, width: f32, filename: &str) -> El {
    let p = palette();
    let mut tree = col()
        .key("model-tree")
        .role("group")
        .label("Model tree")
        .w(width)
        .min_h(0.0)
        .fill(p.panel)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .padding(8.0)
        .gap(4.0)
        .child(
            col()
                .px(8.0)
                .py(10.0)
                .gap(4.0)
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(glyph(&MODEL, 18.0))
                        .child(p.title("Model")),
                )
                .child(p.caption(filename).truncate().ml(24.0)),
        )
        .child(el().h(1.0).w_full().fill(p.border));
    if s.general.active {
        let filter = s.general.tree_filter.text.trim().to_lowercase();
        tree = tree.child(
            row()
                .h(28.)
                .gap(5.)
                .px(6.)
                .center_y()
                .radius(4.)
                .fill(p.well)
                .child(glyph(&SEARCH, 15.))
                .child(
                    text_input(&s.general.tree_filter, type_::BODY)
                        .key("model-filter")
                        .label("Filter model tree")
                        .single_line()
                        .placeholder("Filter by name or type", p.muted)
                        .color(p.text)
                        .grow(1.)
                        .on_edit(|s: &mut Editor| &mut s.general.tree_filter),
                ),
        );
        let count = s.general.body_entries.len().to_string();
        if show_feature_tools(s) {
            tree = tree.child(variables_button(s, false));
        }
        tree = tree.child(tree_row(&MODEL, "Bodies", Some(&count), 8.0));
        for entry in &s.general.body_entries {
            if !entry.name.to_lowercase().contains(&filter) && !"body".contains(&filter) {
                continue;
            }
            let name = entry.name.clone();
            let index = s.general.names.iter().position(|n| n == &name);
            let selection_name = name.clone();
            let visible = entry.visible;
            let label = format!("{} {}", if visible { "Hide" } else { "Show" }, name);
            let body = control("tree-body", &name, !s.general.busy())
                .key(format!("tree-body-{name}"))
                .checked(crate::history_ui::deletion::body_pressed(s,&name) || (index.is_some() && index == s.general.display.selected_body()))
                .justify_start()
                .grow(1.)
                .min_w(0.)
                .child(glyph(&BODY, 18.))
                .child(p.text(&name).truncate())
                .on_press_tx(move |s: &mut Editor,tx| crate::history_ui::deletion::click_body(s,&selection_name,tx.mods()));
            let toggle = icon_control(
                "body-visibility",
                &label,
                !s.general.busy(),
                if visible { &VISIBLE } else { &HIDDEN },
            )
            .key(format!("body-visibility-{name}"))
            .on_press(move |s: &mut Editor| {
                s.action(|s| {
                    s.run_general(
                        "browser.visibility",
                        serde_json::json!({"items":[name],"visible":!visible}).to_string(),
                    )
                })
            });
            tree = tree.child(row().pl(20.).center_y().child(body).child(toggle));
        }
        let planes = ["XY", "XZ", "YZ"];
        if filter.is_empty()
            || planes
                .iter()
                .any(|name| format!("{name} plane").to_lowercase().contains(&filter))
        {
            tree = tree.child(tree_row(&PLANE, "Origin planes", None, 8.));
            for (i, name) in planes.iter().enumerate() {
                let title = format!("{name} plane");
                if !title.to_lowercase().contains(&filter) {
                    continue;
                }
                let visible = s.general.reference_planes[i];
                let label = format!("{} {title}", if visible { "Hide" } else { "Show" });
                tree = tree.child(
                    row()
                        .pl(28.)
                        .h(26.)
                        .center_y()
                        .child(p.caption(title).grow(1.))
                        .child(
                            icon_control(
                                "reference-plane",
                                &label,
                                true,
                                if visible { &VISIBLE } else { &HIDDEN },
                            )
                            .key(format!("reference-plane-{name}"))
                            .on_press(move |s: &mut Editor| {
                                s.general.reference_planes[i] = !s.general.reference_planes[i]
                            }),
                        ),
                );
            }
        }
        if show_feature_tools(s) && !s.general.history.snapshot.features.is_empty() {
            tree = tree
                .child(p.caption("Features").pl(8.0))
                .child(history_ui::feature_list(s));
        }
        return tree.scroll(ScrollSpec::default());
    }
    tree = tree.child(variables_button(s, false));
    if s.solid.is_some() {
        tree = tree.child(tree_row(&MODEL, "Parts", Some("1"), 8.0)).child(
            tree_row(&BODY, "Part 1", None, 28.0)
                .key("edit-template-part")
                .role("button")
                .label("Edit Part 1")
                .focusable(true)
                .radius(4.0)
                .hover(p.accent)
                .focus_ring(2.0, 0.0, p.primary)
                .help("Edit part dimensions")
                .on_press(|s: &mut Editor| {
                    AnalysisTool::close(s);
                    s.show_model_task = true;
                }),
        );
    } else {
        tree = tree.child(tree_row(&MODEL, "Parts", Some("0"), 8.0));
    }
    tree.child(tree_row(&SKETCH, "Sketches", Some("1"), 8.0))
        .child(tree_row(&SKETCH, "Rectangle sketch", None, 28.0))
        .scroll(ScrollSpec::default())
}

pub(super) fn show_feature_tools(s: &Editor) -> bool {
    !s.general.active
        || (AnalysisTool::active(s).is_none()
            && s.general.sketch.is_none()
            && !s.general.assembly.active
            && !s.showing_texture)
}

pub(super) fn variables_button(s: &Editor, compact: bool) -> El {
    let p = palette();
    let enabled = !s.general.active || !s.general.busy();
    let button = if compact {
        icon_control("variables", "Variables", enabled, &VARIABLES)
    } else {
        control("variables", "Variables", enabled)
            .justify_start()
            .px(8.0)
            .child(glyph(&VARIABLES, 20.0))
            .child(p.text("Variables"))
    };
    let open = !s.general.active && s.show_variables;
    let button = button.fill(if open {
        p.accent
    } else if compact {
        p.toolbar
    } else {
        p.panel
    });
    if s.general.active {
        return button.on_press(history_ui::open_variables);
    }
    button.expanded(open).on_press(|s: &mut Editor| {
        s.show_variables =
            AnalysisTool::active(s).is_some() || !s.show_model_task || !s.show_variables;
        AnalysisTool::close(s);
        s.show_model_task = true;
    })
}

fn tree_row(asset: &'static Icon, label: &str, count: Option<&str>, indent: f32) -> El {
    let p = palette();
    let mut item = row()
        .h(28.0)
        .center_y()
        .gap(6.0)
        .pl(indent)
        .pr(8.0)
        .child(glyph(asset, 18.0))
        .child(p.text(label).truncate().grow(1.0));
    if let Some(count) = count {
        item = item.child(p.caption(count));
    }
    item
}

pub(super) fn panel(s: &Editor, sheet: bool) -> El {
    let p = palette();
    let draft = s.has_draft();
    let can_continue = !draft && !s.file_busy && !s.general.busy() && s.solid.is_some();
    let mut body = col().w_full().padding(12.0).gap(12.0);
    let sketch = col()
        .gap(6.0)
        .child(section_title(&SKETCH, "Rectangle sketch"))
        .child(
            row()
                .gap(8.0)
                .child(dimension(s, 0, "width", "Width"))
                .child(dimension(s, 1, "depth", "Depth")),
        );
    let extrusion = col()
        .gap(6.0)
        .child(section_title(&EXTRUDE, "Extrusion"))
        .child(dimension(s, 2, "height", "Height"));
    body = if sheet {
        body.child(
            row()
                .gap(16.0)
                .child(sketch.grow(2.0).min_w(0.0))
                .child(extrusion.grow(1.0).min_w(0.0)),
        )
    } else {
        body.child(sketch).child(extrusion)
    };
    body = body.child(
        super::button(
            "continue-part-design",
            "Continue in Part Design",
            can_continue,
        )
        .on_press(|s: &mut Editor| s.action(|s| s.continue_template(false))),
    );
    if s.show_variables {
        body = body.child(
            col()
                .gap(6.0)
                .child(section_title(&VARIABLES, "Variables"))
                .child(p.caption("Name = expression, one per line"))
                .child(
                    text_input(&s.variables, type_::BODY.mono())
                        .key("variable-table")
                        .label("Variable definitions")
                        .placeholder("wall = 2 mm", p.muted)
                        .w_full()
                        .h(82.0)
                        .padding(7.0)
                        .radius(4.0)
                        .fill(p.well)
                        .border(1.0, p.border)
                        .focus_ring(2.0, 0.0, p.primary)
                        .color(p.text)
                        .on_edit(|s: &mut Editor| &mut s.variables)
                        .on_submit(|s: &mut Editor, _| s.variables.insert("\n")),
                ),
        );
    }

    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(
            row()
                .h(38.0)
                .px(12.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .child(p.title("Edit part").grow(1.0))
                .child(p.caption(if draft {
                    "Unapplied changes"
                } else {
                    "Dimensions"
                })),
        )
        .child(
            col()
                .key("parameter-scroll")
                .grow(1.0)
                .min_h(0.0)
                .child(body)
                .scroll(ScrollSpec::default()),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .h(46.0)
                .px(12.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
                .child(p.caption("Enter to apply").grow(1.0).truncate())
                .child(
                    control("apply", "Apply dimensions", draft)
                        .px(8.0)
                        .fill(if draft { p.primary } else { p.well })
                        .child(glyph(&ACCEPT, 18.0).opacity(if draft { 1.0 } else { 0.56 }))
                        .child(text("Apply dimensions").font(type_::LABEL).color(if draft {
                            p.primary_text
                        } else {
                            p.muted
                        }))
                        .on_press(|s: &mut Editor| s.action(Editor::apply)),
                ),
        )
}

fn section_title(asset: &'static Icon, label: &str) -> El {
    row()
        .center_y()
        .gap(6.0)
        .child(glyph(asset, 18.0))
        .child(palette().text(label))
}

fn dimension(s: &Editor, i: usize, key: &'static str, label: &'static str) -> El {
    let p = palette();
    let accessible_label = format!("{label} ({})", s.units().length.label());
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(p.caption(accessible_label.clone()))
        .child(
            text_input(&s.fields[i], TextStyle::new(13.0, 400.0).mono())
                .key(key)
                .label(accessible_label)
                .w_full()
                .h(30.0)
                .px(8.0)
                .py(6.0)
                .radius(4.0)
                .fill(p.well)
                .border(1.0, p.border)
                .focus_ring(2.0, 0.0, p.primary)
                .color(p.text)
                .single_line()
                .on_submit(|s: &mut Editor, _| s.action(Editor::apply))
                .on_edit(move |s: &mut Editor| &mut s.fields[i]),
        )
}

pub(super) fn history(s: &Editor, draft: bool, narrow: bool) -> El {
    let p = palette();
    let (undo, redo) = if s.general.active {
        let enabled = !s.general.busy() && !s.file_busy;
        let history = &s.general.history.snapshot;
        (enabled && history.can_undo, enabled && history.can_redo)
    } else {
        (
            !draft && s.document.can_undo(),
            !draft && s.document.can_redo(),
        )
    };
    let display = col()
        .key("history")
        .role("group")
        .label("History")
        .fill(p.panel)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            row()
                .h(32.0)
                .gap(2.0)
                .center_y()
                .px(8.0)
                .child(p.text("History").mr(6.0))
                .child(
                    icon_control("undo", "Undo", undo, &UNDO)
                        .on_press(|s: &mut Editor| navigate(s, false)),
                )
                .child(
                    icon_control("redo", "Redo", redo, &REDO)
                        .on_press(|s: &mut Editor| navigate(s, true)),
                )
                .child(el().grow(1.0))
                .child(p.caption(if s.timeline_position().is_some() { "History preview" } else { "Committed model" })),
        );
    if s.general.active && s.timeline_editable() && !s.general.history.snapshot.features.is_empty() {
        return display.child(super::timeline::track(s));
    }
    if s.general.active {
        return if narrow && show_feature_tools(s) && !s.general.history.snapshot.features.is_empty()
        {
            display.child(
                col()
                    .max_h(80.0)
                    .padding(4.0)
                    .child(history_ui::feature_list(s))
                    .scroll(ScrollSpec::default()),
            )
        } else {
            display
        };
    }
    if narrow {
        return display;
    }
    let mut track = row()
        .h(38.0)
        .gap(4.0)
        .center_y()
        .px(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(history_item(&SKETCH, "Rectangle sketch"));
    if s.solid.is_some() {
        track = track.child(history_item(&EXTRUDE, "Extrusion"));
    }
    display.child(track.child(el().w(2.0).h(24.0).radius(1.0).fill(p.primary)))
}

fn navigate(s: &mut Editor, redo: bool) {
    s.action(|s| {
        if s.general.active {
            s.run_general(if redo { "edit.redo" } else { "edit.undo" }, "{}".into())
        } else {
            s.navigate(redo)
        }
    });
}

fn history_item(asset: &'static Icon, label: &'static str) -> El {
    row()
        .w(28.0)
        .h(28.0)
        .center()
        .label(label)
        .help(label)
        .child(glyph(asset, 20.0))
}
