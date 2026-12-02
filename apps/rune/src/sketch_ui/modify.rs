use super::*;

pub(super) fn controls(s: &Editor) -> El {
    let c = &s.general.drawing;
    let selected = &c.selected;
    let distance = s.units().length_expr(&c.dimension.text);
    let enabled = !s.general.busy();
    let action = |key: &'static str, label: &str, cmd: &'static str, p: Value| {
        button(key, label, enabled)
            .on_press(move |s: &mut Editor| s.action(|s| s.run_general(cmd, p.to_string())))
    };
    let mut group = col().gap(4.);
    match selected.as_slice() {
        [one] => {
            group = group.child(
                row()
                    .gap(4.)
                    .child(action(
                        "sk-horizontal",
                        "Horizontal",
                        "sketch.constraint.horizontal",
                        json!({"line":one}),
                    ))
                    .child(action(
                        "sk-vertical",
                        "Vertical",
                        "sketch.constraint.vertical",
                        json!({"line":one}),
                    )),
            );
        }
        [a, b] => {
            for pair in [
                [
                    (
                        "sk-coincident",
                        "Coincident",
                        "sketch.constraint.coincident",
                    ),
                    (
                        "sk-concentric",
                        "Concentric",
                        "sketch.constraint.concentric",
                    ),
                ],
                [
                    ("sk-equal", "Equal", "sketch.constraint.equal"),
                    ("sk-parallel", "Parallel", "sketch.constraint.parallel"),
                ],
                [
                    ("sk-tangent", "Tangent", "sketch.constraint.tangent"),
                    (
                        "sk-perpendicular",
                        "Perpendicular",
                        "sketch.constraint.perpendicular",
                    ),
                ],
                [
                    ("sk-midpoint", "Midpoint", "sketch.constraint.midpoint"),
                    ("sk-collinear", "Collinear", "sketch.constraint.collinear"),
                ],
            ] {
                let mut r = row().gap(4.);
                for (key, label, id) in pair {
                    r = r.child(action(key, label, id, json!({"a":a,"b":b})));
                }
                group = group.child(r);
            }
            group = group.child(
                row()
                    .gap(4.)
                    .child(action(
                        "sk-fillet",
                        "Sketch fillet",
                        "sketch.fillet",
                        json!({"a":a,"b":b,"radius":distance}),
                    ))
                    .child(action(
                        "sk-chamfer",
                        "Sketch chamfer",
                        "sketch.chamfer.equal_distance",
                        json!({"a":a,"b":b,"distance":distance}),
                    )),
            );
        }
        [a, b, line] => {
            group = group.child(action(
                "sk-symmetry",
                "Symmetric about last line",
                "sketch.constraint.symmetry",
                json!({"a":a,"b":b,"line":line}),
            ));
        }
        _ => {}
    }
    let entities = json!({"entities":selected});
    group = group
        .child(
            row()
                .gap(4.)
                .child(action(
                    "sk-construction",
                    "Toggle construction",
                    "sketch.construction",
                    json!({"curves":selected}),
                ))
                .child(action("sk-remove", "Delete", "sketch.delete", entities)),
        )
        .child(action(
            "sk-offset",
            "Offset selected curves",
            "sketch.offset",
            json!({"curves":selected,"distance":distance}),
        ));
    if let Some((axis, entities)) = selected.split_last()
        && !entities.is_empty()
        && s.general.sketch.as_ref().is_some_and(|sketch| {
            sketch
                .curves
                .iter()
                .any(|curve| curve.id == *axis && curve.kind == "line")
        })
    {
        group = group.child(action(
            "sk-mirror-line",
            "Mirror across last selected line",
            "sketch.mirror",
            json!({"entities":entities,"line":axis}),
        ));
    }
    if c.expanded {
        group = group.child(
            row()
                .gap(4.)
                .child(action(
                    "sk-mirror-x",
                    "Mirror across X",
                    "sketch.mirror",
                    json!({"entities":selected,"line":"x"}),
                ))
                .child(action(
                    "sk-mirror-y",
                    "Mirror across Y",
                    "sketch.mirror",
                    json!({"entities":selected,"line":"y"}),
                )),
        );
    }
    group
}

pub(super) fn uses_angle(s: &Editor) -> bool {
    let c = &s.general.drawing;
    if matches!(c.dimension_kind, "angle" | "sweep") {
        return true;
    }
    let Some(sketch) = &s.general.sketch else {
        return false;
    };
    let [a, b] = c.selected.as_slice() else {
        return false;
    };
    let direction = |id: &str| {
        let curve = sketch
            .curves
            .iter()
            .find(|line| line.id == id && line.kind == "line")?;
        let (p, q) = (curve.polyline.first()?, curve.polyline.last()?);
        Some([q[0] - p[0], q[1] - p[1]])
    };
    if let (Some(a), Some(b)) = (direction(a), direction(b)) {
        return (a[0] * b[1] - b[0] * a[1]).abs() >= 1e-9 * a[0].hypot(a[1]) * b[0].hypot(b[1]);
    }
    false
}

pub(super) fn ellipse_axis_controls(
    s: &Editor,
    curve: &str,
    dimensions: &vibeshape_workbench::sketch_inference::AxisDimensions,
) -> El {
    let c = &s.general.drawing;
    let u = s.units();
    let t = theme();
    let mut group = col().gap(4.);
    for (index, label) in ["Primary axis diameter", "Secondary axis diameter"]
        .into_iter()
        .enumerate()
    {
        let diameter = u.length(dimensions.diameters[index], 1);
        let expression = dimensions.expressions[index].as_deref();
        let display = match expression {
            Some(expression) => format!(
                "{label} · {diameter:.6} {} · {expression}",
                u.length.label()
            ),
            None => format!("{label} · {diameter:.6} {}", u.length.label()),
        };
        let id = curve.to_owned();
        group = group
            .child(text(display).font(type_::LABEL).color(t.text_secondary))
            .child(
                button(
                    "sk-ellipse-axis",
                    &format!("Edit {label}"),
                    !s.general.busy(),
                )
                .key(format!("sk-ellipse-axis-{index}"))
                .on_press_tx(move |s: &mut Editor, tx: &mut rune::Tx| {
                    let display = s.units().length(diameter * u.length.mm(), 1);
                    s.general.drawing.arc_axis_value = TextEdit::new(
                        s.general
                            .sketch
                            .as_ref()
                            .and_then(|sketch| sketch.inference.as_ref())
                            .and_then(|geometry| geometry.ellipse_arc_dimensions(&id))
                            .and_then(|axes| axes.expressions[index].clone())
                            .unwrap_or_else(|| format!("{display:.6}")),
                    );
                    s.general.drawing.arc_axis_target = Some((id.clone(), index != 0));
                    tx.focus_when_shown("sk-arc-axis-value", true);
                }),
            );
    }
    if let Some((id, secondary)) = c.arc_axis_target.as_ref().filter(|(id, _)| id == curve) {
        let id = id.clone();
        let secondary = *secondary;
        group = group.child(
            row()
                .gap(4.)
                .child(
                    text_input(&c.arc_axis_value, type_::BODY)
                        .key("sk-arc-axis-value")
                        .label("Elliptical arc axis diameter")
                        .single_line()
                        .h(28.)
                        .grow(1.)
                        .color(t.text)
                        .fill(t.bg)
                        .on_edit(|s: &mut Editor| &mut s.general.drawing.arc_axis_value),
                )
                .child(
                    button(
                        "sk-arc-axis-apply",
                        "Apply axis diameter",
                        !s.general.busy(),
                    )
                    .on_press(move |s: &mut Editor| {
                        let expression = s
                            .units()
                            .length_expr(&s.general.drawing.arc_axis_value.text);
                        let (command, params) =
                            Geometry::edit_ellipse_arc_axis(&id, secondary, &expression);
                        s.action(|s| s.run_general(command, params.to_string()));
                    }),
                ),
        );
    }
    group
}

pub(super) fn dimension_kinds(s: &Editor) -> El {
    let c = &s.general.drawing;
    let group = col().gap(3.);
    let mut group = group.child(
        text("Dimension")
            .font(type_::LABEL)
            .color(theme().text_secondary),
    );
    for pair in [
        [("auto", "Automatic"), ("angle", "Angle")],
        [("horizontal", "X distance"), ("vertical", "Y distance")],
        [("radius", "Radius"), ("diameter", "Diameter")],
        [
            ("major_axis", "Primary axis diameter"),
            ("minor_axis", "Secondary axis diameter"),
        ],
        [("arc_length", "Arc length"), ("sweep", "Arc sweep")],
    ] {
        let mut r = row().gap(4.);
        for (kind, label) in pair {
            r = r.child(
                button("sk-dimension-kind", label, !s.general.busy())
                    .key(format!("sk-dim-{kind}"))
                    .checked(c.dimension_kind == kind)
                    .on_press(move |s: &mut Editor| s.general.drawing.dimension_kind = kind),
            );
        }
        group = group.child(r);
    }
    group.child(
        button("sk-ref-dimension", "Reference dimension", !s.general.busy())
            .checked(c.reference_dimension)
            .on_press(|s: &mut Editor| {
                s.general.drawing.reference_dimension = !s.general.drawing.reference_dimension;
            }),
    )
}

pub(super) fn references_and_constraints(s: &Editor) -> El {
    let mut g = col().gap(4.);
    let Some(sketch) = &s.general.sketch else {
        return g;
    };
    let ready = !s.general.busy();
    for link in &sketch.links {
        let id = link.id.clone();
        let label = if link.lost {
            format!("Missing reference {id}")
        } else {
            format!("Projection {id}")
        };
        let remove = json!({"link":id});
        if sketch
            .inference
            .as_ref()
            .is_some_and(|geometry| geometry.has_earlier_sketch_references())
        {
            let link = id.clone();
            g = g.child(
                button("sk-relink-plane", "Reattach to earlier sketch", ready)
                    .key(format!("sk-relink-plane-{link}"))
                    .on_press(move |s: &mut Editor| {
                        let drawing = &mut s.general.drawing;
                        drawing.reset();
                        drawing.repair_link = Some(link.clone());
                        drawing.reference_view = false;
                    }),
            );
        }
        g = g
            .child(text(label).font(type_::LABEL).color(theme().text_secondary))
            .child(
                row()
                    .gap(4.)
                    .child(
                        button(
                            "sk-relink",
                            "Reattach",
                            ready && !s.general.names.is_empty(),
                        )
                        .key(format!("sk-relink-{id}"))
                        .on_press(move |s: &mut Editor| {
                            s.general.drawing.repair_link = Some(id.clone());
                            s.general.hit = None;
                            s.general.drawing.reference_view = true;
                        }),
                    )
                    .child(
                        button("sk-remove-link", "Remove projection", ready)
                            .key(format!("sk-unlink-{}", link.id))
                            .on_press(move |s: &mut Editor| {
                                s.action(|s| {
                                    s.run_general("sketch.remove_link", remove.to_string())
                                })
                            }),
                    ),
            );
    }
    if sketch.constraints.is_empty() {
        return g;
    }
    let c = &s.general.drawing;
    g = g.child(
        button(
            "sk-constraints",
            &format!("Constraints ({})", sketch.constraints.len()),
            true,
        )
        .checked(c.show_constraints)
        .on_press(|s: &mut Editor| {
            s.general.drawing.show_constraints = !s.general.drawing.show_constraints;
        }),
    );
    if !c.show_constraints {
        return g;
    }
    for constraint in &sketch.constraints {
        let id = constraint.id.clone();
        let mut r = row().gap(4.).child(
            text(&constraint.name)
                .font(type_::LABEL)
                .color(theme().text),
        );
        if let Some(param) = constraint.param.clone() {
            let expression = constraint.expression.clone().unwrap_or_default();
            let kind = constraint.name.to_ascii_lowercase();
            let angle = kind.contains("angle") || kind.contains("sweep");
            r = r.child(
                button(
                    "sk-edit-dimension",
                    &format!("{param} = {expression}"),
                    ready,
                )
                .key(format!("sk-edit-{id}"))
                .on_press(move |s: &mut Editor| {
                    let c = &mut s.general.drawing;
                    c.constraint_edit = Some((param.clone(), angle));
                    c.constraint_value = TextEdit::new(expression.clone());
                }),
            );
        }
        g = g.child(
            r.child(
                button("sk-delete-constraint", "Remove", ready)
                    .key(format!("sk-remove-{id}"))
                    .on_press(move |s: &mut Editor| {
                        s.action(|s| {
                            s.run_general("sketch.delete", json!({"entities":[id]}).to_string())
                        });
                    }),
            ),
        );
    }
    if let Some((name, angle)) = &c.constraint_edit {
        let value = if *angle {
            s.units().angle_expr(&c.constraint_value.text)
        } else {
            s.units().length_expr(&c.constraint_value.text)
        };
        let params = json!({"name":name,"expression":value});
        g = g
            .child(
                text_input(&c.constraint_value, type_::BODY)
                    .key("sk-constraint-value")
                    .label("Constraint expression")
                    .single_line()
                    .h(28.)
                    .color(theme().text)
                    .fill(theme().bg)
                    .on_edit(|s: &mut Editor| &mut s.general.drawing.constraint_value),
            )
            .child(
                button("sk-constraint-apply", "Update dimension", ready).on_press(
                    move |s: &mut Editor| {
                        s.action(|s| s.run_general("parameters.change", params.to_string()));
                    },
                ),
            );
    }
    g
}
