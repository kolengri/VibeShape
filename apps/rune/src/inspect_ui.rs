use crate::{Editor, editor_view::theme};
use rune::{El, col, row, text, tok::type_};
use vibeshape_workbench::inspection::{BodySummary, Element, Kind, Reference, compare};

fn button(key: impl Into<String>, label: impl AsRef<str>, ready: bool) -> El {
    crate::button("measurement-control", label.as_ref(), ready).key(key.into())
}

#[derive(Default)]
pub(crate) struct Inspector {
    pub open: bool,
    pub name: String,
    pub summary: Option<BodySummary>,
    pub first: Option<Element>,
    pub second: Option<Element>,
    pub compare: bool,
    points: [usize; 2],
    list: Option<Kind>,
    offset: usize,
}

impl Inspector {
    pub fn select_body(&mut self, name: String) {
        self.name = name;
        self.offset = 0;
    }

    pub fn accept(&mut self, e: Element) {
        let slot = usize::from(self.compare && self.first.is_some());
        if slot == 1 {
            self.second = Some(e);
        } else {
            self.first = Some(e);
            self.second = None;
        }
        self.points[slot] = 0;
    }
}

pub(super) fn switch_button(s: &Editor) -> El {
    button(
        "measure-workspace",
        if s.inspector.open {
            "Return to Part Design"
        } else {
            "Measure"
        },
        s.general.active && !s.general.names.is_empty() && !s.general.busy(),
    )
    .help_keys(["Shift", "M"])
    .on_press(toggle)
}

pub(super) fn toggle(s: &mut Editor) {
    let open = !s.inspector.open;
    s.inspector = Inspector { open, ..Default::default() };
    if open && let Some(body) = s.general.names.get(s.general.body_index).cloned() {
        s.action(|s| s.inspect_body(body));
    }
}

fn label(value: impl Into<String>) -> El {
    text(value.into()).font(type_::BODY).color(theme().text)
}

fn element(
    e: &Element,
    slot: usize,
    active: usize,
    units: vibeshape_document::units::DisplayUnits,
) -> El {
    let mut panel = col().gap(3.).child(label(format!(
        "{} · {:?} {}",
        e.reference.body,
        e.reference.kind,
        e.reference.index + 1
    )));
    for (name, value, unit) in [
        ("Area", e.area_mm2, "mm²"),
        ("Length", e.length_mm, "mm"),
        ("Diameter", e.diameter_mm, "mm"),
    ] {
        if let Some(value) = value {
            panel = panel.child(label(format!(
                "{name} {:.3} {}{}",
                units.length(value, if unit == "mm²" { 2 } else { 1 }),
                units.length.label(),
                if unit == "mm²" { "²" } else { "" }
            )));
        }
    }
    for (i, p) in e.points.iter().enumerate() {
        let [x, y, z] = p.xyz.map(|v| units.length(v, 1));
        panel = panel.child(
            button(
                format!("measure-point-{slot}-{i}"),
                format!(
                    "{}  ({x:.3}, {y:.3}, {z:.3}) {}",
                    p.label,
                    units.length.label()
                ),
                active != i,
            )
            .on_press(move |s: &mut Editor| s.inspector.points[slot] = i),
        );
    }
    panel
}

pub(super) fn panel(s: &Editor) -> El {
    let ui = &s.inspector;
    let units = s.units();
    let len = units.length.label();
    let ready = !s.general.busy();
    let mut panel = col()
        .padding(10.)
        .gap(6.)
        .child(switch_button(s))
        .child(label("Measure"))
        .child(button("body-appearance", "Material and Color", ready && !ui.name.is_empty())
            .on_press(|s: &mut Editor| {
                if let Some(i) = s.general.names.iter().position(|name| name == &s.inspector.name) {
                    s.general.body_index = i;
                    crate::design_ops::open_tool(s, crate::design_ops::Tool::Color);
                }
            }));
    for (i, body) in s.general.names.iter().enumerate() {
        let body = body.clone();
        panel = panel.child(
            button(
                format!("measure-body-{i}"),
                body.clone(),
                ready && body != ui.name,
            )
            .on_press(move |s: &mut Editor| {
                s.action(|s| s.inspect_body(body.clone()));
            }),
        );
    }
    if let Some(b) = &ui.summary {
        let d: [f64; 3] = std::array::from_fn(|i| units.length(b.max[i] - b.min[i], 1));
        panel = panel
            .child(label(format!(
                "Bounds {:.3} × {:.3} × {:.3} {len}",
                d[0], d[1], d[2]
            )))
            .child(label(format!(
                "Surface area {:.3} {len}²",
                units.length(b.area_mm2, 2)
            )));
        if let Some(v) = b.volume_mm3 {
            panel = panel.child(label(format!(
                "Body volume {:.3} {len}³",
                units.length(v, 3)
            )));
        }
    }
    if let Some(first) = &ui.first {
        panel = panel.child(element(first, 0, ui.points[0], s.units()));
        panel = panel.child(
            button(
                "measure-compare",
                if ui.compare {
                    "Finish comparison"
                } else {
                    "Compare with another element"
                },
                ready,
            )
            .on_press(|s: &mut Editor| {
                s.inspector.compare = !s.inspector.compare;
                s.inspector.second = None;
            }),
        );
        if let Some(second) = &ui.second {
            panel = panel.child(element(second, 1, ui.points[1], s.units()));
            if let Some(c) = compare(first, ui.points[0], second, ui.points[1]) {
                panel = panel.child(label(format!(
                    "Point distance {:.3} {len}",
                    units.length(c.distance_mm, 1)
                )));
                if let Some(angle) = c.angle_deg {
                    panel = panel.child(label(format!(
                        "Angle {:.3} {}",
                        units.angle.display(angle),
                        units.angle.label()
                    )));
                }
                if let Some(d) = c.plane_separation_mm {
                    panel = panel.child(label(format!(
                        "Plane separation {:.3} {len}",
                        units.length(d, 1)
                    )));
                }
            }
        }
    }
    let Some(summary) = &ui.summary else {
        return panel;
    };
    let mut tabs = row().gap(3.);
    for (kind, title) in [(Kind::Face, "Faces"), (Kind::Edge, "Edges")] {
        tabs = tabs.child(button(format!("measure-{kind:?}"), title, ready).on_press(
            move |s: &mut Editor| {
                s.inspector.list = Some(kind);
                s.inspector.offset = 0;
            },
        ));
    }
    panel = panel.child(tabs);
    if let Some(kind) = ui.list {
        let count = if kind == Kind::Face {
            summary.faces
        } else {
            summary.edges
        };
        let offset = ui.offset;
        for i in offset..count.min(offset + 12) {
            let r = Reference {
                body: ui.name.clone(),
                kind,
                index: i,
            };
            panel = panel.child(
                button(
                    format!("measure-element-{i}"),
                    format!("{kind:?} {}", i + 1),
                    ready,
                )
                .on_press(move |s: &mut Editor| {
                    s.action(|s| s.inspect_element(r.clone()));
                }),
            );
        }
        panel =
            panel.child(
                row()
                    .gap(3.)
                    .child(button("measure-prev", "Previous", offset > 0).on_press(
                        |s: &mut Editor| s.inspector.offset = s.inspector.offset.saturating_sub(12),
                    ))
                    .child(
                        button("measure-next", "Next", offset + 12 < count)
                            .on_press(|s: &mut Editor| s.inspector.offset += 12),
                    ),
            );
    }
    panel
}
