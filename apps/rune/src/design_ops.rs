mod appearance;

use crate::{Editor, button, editor_view::theme};
use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use serde_json::json;

#[derive(Default)]
pub(super) struct Controls {
    open: bool,
    tool: Option<Tool>,
    fields: Vec<TextEdit>,
    open_field: Option<usize>,
    preview_inputs: Vec<String>,
    pub generation: u64,
    faces: Vec<(String, u32, [f64; 3])>,
    pub frame: Option<crate::viewport::scene::ModelDisplay>,
}

impl Controls {
    pub fn begin_preview(&mut self) {
        self.clear_preview();
        self.preview_inputs = self.fields.iter().map(|f| f.text.clone()).collect();
    }
    fn current_frame(&self) -> Option<&crate::viewport::scene::ModelDisplay> {
        self.frame
            .as_ref()
            .filter(|_| self.fields.iter().map(|f| &f.text).eq(&self.preview_inputs))
    }

    pub fn source_changed(&mut self) {
        self.clear_preview();
        self.faces.clear();
    }

    pub fn clear_preview(&mut self) {
        self.frame = None;
        self.generation = self.generation.wrapping_add(1);
    }
}

pub(super) fn preview_frame(s: &Editor) -> Option<&crate::viewport::scene::ModelDisplay> {
    let g = &s.general;
    (g.active
        && g.ops.open
        && s.show_model_task
        && !s.showing_texture
        && !s.showing_fabrication
        && !s.showing_drawing
        && !s.showing_recipes
        && !s.showing_extensions
        && !s.inspector.open
        && !g.assembly.active
        && g.sketch.is_none()
        && !s.showing_print
        && !s.showing_structural
        && !s.showing_lightweight
        && !s.picture.open
        && !s.assistant.open)
        .then(|| g.ops.current_frame())
        .flatten()
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub(crate) enum Tool {
    Extrude,
    Revolve,
    Loft,
    Sweep,
    Coil,
    Pyramid,
    Cone,
    Torus,
    Union,
    Subtract,
    Intersect,
    Hole,
    Thread,
    PressPull,
    VariableFillet,
    DirectionalChamfer,
    FaceOffset,
    PathPattern,
    Shell,
    Draft,
    Thicken,
    Move,
    Scale,
    Mirror,
    Linear,
    Circular,
    Split,
    Plane,
    AngledPlane,
    Datum,
    HelicalSweep,
    Color,
    Rename,
}
use Tool::*;
const GROUPS: &[(&str, &[(Tool, &str)])] = &[
    (
        "Create",
        &[
            (Extrude, "Extrude"),
            (Revolve, "Revolve"),
            (Loft, "Loft"),
            (Sweep, "Sweep"),
            (HelicalSweep, "Helical sweep"),
            (Coil, "Coil"),
            (Cone, "Cone"),
            (Torus, "Torus"),
            (Pyramid, "Pyramid"),
        ],
    ),
    (
        "Modify",
        &[
            (Union, "Union"),
            (Subtract, "Subtract"),
            (Intersect, "Intersect"),
            (Hole, "Hole"),
            (Thread, "Thread"),
            (PressPull, "Press / pull"),
            (VariableFillet, "Variable fillet"),
            (DirectionalChamfer, "Directional chamfer"),
            (FaceOffset, "Offset face"),
            (Shell, "Shell"),
            (Draft, "Draft"),
            (Thicken, "Thicken"),
            (Split, "Split body"),
        ],
    ),
    (
        "Transform",
        &[
            (Move, "Move / rotate"),
            (Scale, "Scale"),
            (Mirror, "Mirror"),
            (Linear, "Linear pattern"),
            (Circular, "Circular pattern"),
            (PathPattern, "Pattern along path"),
        ],
    ),
    (
        "Reference and properties",
        &[
            (Plane, "Datum plane"),
            (AngledPlane, "Angled datum plane"),
            (Datum, "Datum point"),
            (Color, "Appearance"),
            (Rename, "Rename body"),
        ],
    ),
];

type Field = (&'static str, &'static str);

impl Tool {
    fn fields(self) -> &'static [Field] {
        match self {
            Extrude => &[
                ("Profile sketch", ""),
                ("Distance (mm)", "20"),
                ("Operation", "new"),
                ("Target body", ""),
                (
                    "Extent: one side, symmetric, two sides, through all, to face",
                    "one side",
                ),
                ("Second distance (mm)", "10"),
                ("Taper (degrees)", "0"),
                ("Start offset (mm)", "0"),
                ("Profile indices, comma-separated", ""),
            ],
            Revolve => &[
                ("Profile sketch", ""),
                ("Axis", "Z"),
                ("Angle (degrees)", "360"),
                ("Operation", "new"),
                ("Target body", ""),
                (
                    "Extent: one side, symmetric, two sides, to face",
                    "one side",
                ),
                ("Second angle (degrees)", "90"),
                ("Profile indices, comma-separated", ""),
            ],
            Loft => &[("First sketch", ""), ("Second sketch", "")],
            Sweep => &[
                ("Profile sketch", ""),
                ("Path sketch", ""),
                ("Path curves in order", ""),
            ],
            Coil => &[
                ("Diameter (mm)", "20"),
                ("Pitch (mm)", "5"),
                ("Turns", "4"),
                ("Section diameter (mm)", "2"),
                ("Section: circular, square or triangle", "circular"),
                ("Axis", "Z"),
                ("Start angle (degrees)", "0"),
                ("Clockwise", "false"),
                ("Operation", "new"),
                ("Target body", ""),
            ],
            HelicalSweep => &[
                ("Profile sketch", ""),
                ("Axis", "Z"),
                ("Pitch (mm)", "5"),
                ("Turns", "4"),
                ("Clockwise", "false"),
                ("Operation", "new"),
                ("Target body", ""),
            ],
            Cone => &[
                ("Base radius (mm)", "15"),
                ("Top radius (mm)", "0"),
                ("Height (mm)", "30"),
            ],
            Torus => &[("Major radius (mm)", "20"), ("Minor radius (mm)", "5")],
            Pyramid => &[
                ("Sides", "4"),
                ("Base radius (mm)", "20"),
                ("Height (mm)", "30"),
            ],
            Union | Subtract | Intersect => &[("Target body", ""), ("Tool body", "")],
            Hole => &[
                ("Diameter (mm)", "5"),
                ("Depth (mm), empty for through all", ""),
                ("Hole type", "simple"),
                ("Drill point angle (degrees)", ""),
                ("Counterbore or countersink diameter (mm)", ""),
                ("Counterbore depth (mm)", ""),
                ("Countersink angle (degrees)", "90"),
            ],
            Thread => &[("Designation", "M8"), ("Length (mm)", "10")],
            PressPull | FaceOffset => &[("Distance (mm)", "2")],
            VariableFillet => &[
                ("Start radius (mm)", "1"),
                ("End radius (mm)", "2"),
                (
                    "Intermediate stations (fraction=radius, comma-separated)",
                    "",
                ),
            ],
            DirectionalChamfer => &[
                ("Distance (mm)", "2"),
                ("Second distance (mm)", ""),
                ("Angle (degrees)", "45"),
                ("Reverse faces", "false"),
            ],
            PathPattern => &[
                ("Target body", ""),
                ("Path sketch", ""),
                ("Path curves in order", ""),
                ("Count", "3"),
                ("Spacing (mm)", "10"),
                ("Orientation: identical or path", "identical"),
            ],
            Shell => &[("Target body", ""), ("Wall thickness (mm)", "2")],
            Draft => &[("Neutral plane", "XY"), ("Angle (degrees)", "5")],
            Thicken => &[
                ("Target body", ""),
                ("Thickness (mm)", "2"),
                ("Side: outward, inward or both", "outward"),
                ("Operation: new, join or cut", "new"),
            ],
            Move => &[
                ("Target body", ""),
                ("X (mm)", "10"),
                ("Y (mm)", "0"),
                ("Z (mm)", "0"),
                ("Rotation about X (degrees)", "0"),
                ("Rotation about Y (degrees)", "0"),
                ("Rotation about Z (degrees)", "0"),
            ],
            Scale => &[
                ("Target body", ""),
                ("X factor", "1.5"),
                ("Y factor", "1.5"),
                ("Z factor", "1.5"),
                ("Center: body, origin or point", "body"),
                ("Center X (mm)", "0"),
                ("Center Y (mm)", "0"),
                ("Center Z (mm)", "0"),
            ],
            Mirror | Split => &[("Target body", ""), ("Plane", "YZ")],
            Linear => &[
                ("Target body", ""),
                ("Count", "3"),
                ("Spacing (mm)", "20"),
                ("Direction (X, Y or Z)", "X"),
            ],
            Circular => &[
                ("Target body", ""),
                ("Count", "6"),
                ("Angle (degrees)", "360"),
                ("Axis", "Z"),
            ],
            Plane => &[("Base plane", "XY"), ("Offset (mm)", "10"), ("Name", "")],
            AngledPlane => &[
                ("Base plane", "XY"),
                ("Axis", "X"),
                ("Angle (degrees)", "45"),
                ("Name", ""),
            ],
            Datum => &[("X (mm)", "0"), ("Y (mm)", "0"), ("Z (mm)", "0")],
            Color => &[("Target body", ""), ("Body color (#RRGGBB)", "#a788b5")],
            Rename => &[("Target body", ""), ("New name", "")],
        }
    }

    fn uses_pick(self) -> bool {
        matches!(
            self,
            Hole | Thread | Draft | PressPull | VariableFillet | DirectionalChamfer | FaceOffset
        )
    }
}

pub(crate) const SELECTION_TOOLS: &[(Tool, &str)] = &[
    (Tool::Extrude,"Extrude"), (Tool::Plane,"Offset plane"), (Tool::Shell,"Shell"),
    (Tool::Draft,"Draft"), (Tool::Thicken,"Thicken"), (Tool::Scale,"Scale"),
    (Tool::PressPull,"Press Pull"), (Tool::Color,"Material and Color"),
];

pub(crate) fn open_tool(s: &mut Editor, tool: Tool) {
    s.general.history.open_feature(None);
    s.general.ops.open = true;
    s.inspector.open = false;
    s.show_model_task = true;
    select(s, tool);
}

fn select(s: &mut Editor, tool: Tool) {
    let units = s.units();
    let g = &mut s.general;
    let target = g.names.get(g.body_index).map(String::as_str).unwrap_or("");
    let other = g
        .names
        .iter()
        .find(|n| n.as_str() != target)
        .map(String::as_str)
        .unwrap_or("");
    let sketches = g
        .history
        .snapshot
        .features
        .iter()
        .filter(|f| f.kind == "sketch" && !f.suppressed && !f.rolled_back)
        .map(|f| f.name.as_str())
        .collect::<Vec<_>>();
    g.ops.fields = tool
        .fields()
        .iter()
        .map(|(label, default)| {
            if let Ok(value) = default.parse::<f64>() {
                if label.contains("(mm)") {
                    return TextEdit::new(units.length(value, 1).to_string());
                }
                if label.contains("(degrees)") {
                    return TextEdit::new(units.angle.display(value).to_string());
                }
            }
            TextEdit::new(match *label {
                "Body color (#RRGGBB)" => {
                    let color = g.body_entries.iter().find(|e| e.name == target)
                        .and_then(|e| e.look_color);
                    if let Some([r, g, b]) = color {
                        return TextEdit::new(format!("#{r:02x}{g:02x}{b:02x}"));
                    }
                    default
                }
                "Target body" => target,
                "Tool body" => other,
                "Profile sketch" | "First sketch" => sketches.last().copied().unwrap_or(""),
                "Path sketch" | "Second sketch" if sketches.len() > 1 => {
                    sketches[sketches.len() - 2]
                }
                _ => default,
            })
        })
        .collect();
    g.ops.clear_preview();
    g.ops.faces.clear();
    g.ops.open_field = None;
    g.ops.tool = Some(tool);
}

pub(super) fn button_open(s: &Editor) -> El {
    button("feature-tools", "Modeling tools", !s.general.busy())
        .expanded(s.general.ops.open)
        .on_press(|s: &mut Editor| s.general.ops.open = !s.general.ops.open)
}

fn choices<'a>(s: &'a Editor, label: &str) -> Vec<&'a str> {
    let list: &[&str] = match label {
        "Target body" | "Tool body" => {
            return s
                .general
                .body_entries
                .iter()
                .map(|b| b.name.as_str())
                .collect();
        }
        "Profile sketch" | "First sketch" | "Second sketch" | "Path sketch" => {
            return s
                .general
                .history
                .snapshot
                .features
                .iter()
                .filter(|f| f.kind == "sketch" && !f.rolled_back && !f.suppressed)
                .map(|f| f.name.as_str())
                .collect();
        }
        "Operation" => &["new", "join", "cut", "intersect"],
        "Operation: new, join or cut" => &["new", "join", "cut"],
        "Extent: one side, symmetric, two sides, through all, to face" => &[
            "one side",
            "symmetric",
            "two sides",
            "through all",
            "to face",
        ],
        "Extent: one side, symmetric, two sides, to face" => {
            &["one side", "symmetric", "two sides", "to face"]
        }
        "Side: outward, inward or both" => &["outward", "inward", "both"],
        "Orientation: identical or path" => &["identical", "path"],
        "Section: circular, square or triangle" => &["circular", "square", "triangle"],
        "Center: body, origin or point" => &["body", "origin", "point"],
        "Clockwise" | "Reverse faces" => &["false", "true"],
        "Direction (X, Y or Z)" => &["X", "Y", "Z"],
        "Hole type" => &["simple", "drilled", "counterbore", "countersink"],
        _ => &[],
    };
    list.to_vec()
}

pub(super) fn panel(s: &Editor, overlays: &mut Vec<El>) -> Option<El> {
    let o = &s.general.ops;
    if !o.open {
        return None;
    }
    let t = theme();
    let ready = !s.general.busy();
    let mut p = col()
        .padding(10.)
        .gap(6.)
        .child(text("Modeling tools").font(type_::TITLE).color(t.text));
    if let Some(tool) = o.tool {
        let label = GROUPS
            .iter()
            .flat_map(|(_, items)| items.iter())
            .find(|(k, _)| *k == tool)
            .map(|p| p.1)
            .unwrap_or("");
        p = p.child(text(label).font(type_::TITLE).color(t.text));
        let available = ready && (!tool.uses_pick() || s.general.hit.is_some());
        p = p.child(
            row()
                .gap(4.)
                .child(
                    button("model-operation-preview", "Preview", available)
                        .on_press(move |s: &mut Editor| s.action(|s| submit(s, tool, true))),
                )
                .child(
                    button(
                        "model-operation-apply",
                        &format!("Apply {label}"),
                        available,
                    )
                    .on_press(move |s: &mut Editor| s.action(|s| submit(s, tool, false))),
                ),
        );
        if o.current_frame().is_some() {
            p = p.child(
                button("model-preview-dismiss", "Show original", ready)
                    .on_press(|s: &mut Editor| s.general.ops.clear_preview()),
            );
        }
        if tool == Color {
            p = p.child(appearance::presets(s));
        }
        for (i, ((label, _), value)) in tool.fields().iter().zip(&o.fields).enumerate() {
            let options = choices(s, label);
            let title = label
                .split(':')
                .next()
                .unwrap_or(label)
                .replace("(mm)", &format!("({})", s.units().length.label()))
                .replace("(degrees)", &format!("({})", s.units().angle.label()));
            let field = if options.is_empty() {
                text_input(value, type_::BODY)
                    .key(format!("model-input-{i}"))
                    .label(&title)
                    .single_line()
                    .h(28.)
                    .px(6.)
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(move |s: &mut Editor| &mut s.general.ops.fields[i])
            } else {
                rune_kit::Select::new(format!("model-choice-{i}"), &options)
                    .label(&title)
                    .appearance(rune_kit::SelectAppearance::Field)
                    .fill()
                    .current(Some(&value.text))
                    .open(o.open_field == Some(i))
                    .disabled(!ready)
                    .on_toggle(move |s: &mut Editor| {
                        let field = &mut s.general.ops.open_field;
                        *field = if *field == Some(i) { None } else { Some(i) };
                    })
                    .on_close(|s: &mut Editor| s.general.ops.open_field = None)
                    .on_choose(move |s: &mut Editor, value, _| {
                        s.general.ops.fields[i] = TextEdit::new(value);
                        s.general.ops.open_field = None;
                    })
                    .build(&crate::editor_view::widget_kit(), overlays)
            };
            p = p
                .child(text(title).font(type_::LABEL).color(t.text_secondary))
                .child(field);
        }
        if matches!(tool, Thicken | Draft | Shell) {
            let hit = s.general.hit.as_ref();
            let ready = ready && hit.is_some();
            let count = o.faces.len();
            p = p.child(
                button(
                    "model-toggle-face",
                    &format!("Toggle picked face · {count} saved"),
                    ready,
                )
                .on_press(|s: &mut Editor| {
                    if let Some(h) = &s.general.hit {
                        let faces = &mut s.general.ops.faces;
                        if let Some(i) = faces
                            .iter()
                            .position(|(body, face, _)| body == &h.body && *face == h.face)
                        {
                            faces.remove(i);
                        } else {
                            faces.push((h.body.clone(), h.face, h.point));
                        }
                        s.general.ops.clear_preview();
                    }
                }),
            );
        }
        if tool.uses_pick() || matches!(tool, Shell | Thicken) {
            let help = s
                .general
                .hit
                .as_ref()
                .map(|h| format!("{} · Face {}", h.body, h.face))
                .unwrap_or_else(|| {
                    if tool == Shell {
                        "Pick a face for an opening, or leave all faces closed.".into()
                    } else {
                        "Select a face in the viewport.".into()
                    }
                });
            p = p.child(text(help).font(type_::LABEL).color(t.text_secondary).wrap());
        }
        p = p.child(
            button("model-tool-list", "Choose another tool", ready).on_press(|s: &mut Editor| {
                s.general.ops.clear_preview();
                s.general.ops.tool = None;
            }),
        );
    } else {
        for (group, items) in GROUPS {
            p = p.child(text(*group).font(type_::LABEL).color(t.text_secondary));
            for pair in items.chunks(2) {
                let mut r = row().gap(4.);
                for &(tool, label) in pair {
                    r = r.child(
                        button("model-tool", label, ready)
                            .key(format!("model-tool-{label}"))
                            .on_press(move |s: &mut Editor| select(s, tool)),
                    );
                }
                p = p.child(r);
            }
        }
    }
    Some(p.child(
        button("close-model-tools", "Done", ready).on_press(|s: &mut Editor| {
            s.general.ops.clear_preview();
            s.general.ops.open = false;
        }),
    ))
}

fn submit(s: &mut Editor, tool: Tool, preview: bool) -> Result<(), String> {
    let commands = operation(s, tool)?;
    if preview {
        s.preview_features(commands)
    } else {
        s.edit_features(commands)
    }
}

fn operation(s: &Editor, tool: Tool) -> Result<Vec<(String, String)>, String> {
    let f = &s.general.ops.fields;
    let v = |i: usize| f[i].text.trim();
    let number = |i: usize| {
        v(i).parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or("Enter a finite number.")
    };
    let expr = |i: usize| {
        let label = tool.fields()[i].0;
        if label.contains("(mm)") {
            json!(s.units().length_expr(v(i)))
        } else if label.contains("(degrees)") {
            json!(s.units().angle_expr(v(i)))
        } else {
            number(i).map_or_else(|_| json!(v(i)), |n| json!(n))
        }
    };
    let coord = |i: usize| number(i).map(|v| v * s.units().length.mm());
    let hit = || s.general.hit.as_ref().ok_or("Select a face first.");
    let faces = |body: &str| {
        let saved: Vec<_> = s
            .general
            .ops
            .faces
            .iter()
            .filter(|(b, _, _)| b == body)
            .map(|(_, _, p)| *p)
            .collect();
        if saved.is_empty() {
            s.general
                .hit
                .as_ref()
                .filter(|h| h.body == body)
                .map(|h| vec![h.point])
                .unwrap_or_default()
        } else {
            saved
        }
    };
    let flag = |i| {
        v(i).parse::<bool>()
            .map_err(|_| format!("{} takes true or false.", tool.fields()[i].0))
    };
    let params = match tool {
        Extrude | Revolve => {
            let (cmd, mut p, operation, target) = if tool == Extrude {
                (
                    "solid.extrude",
                    json!({"sketch":v(0),"distance":expr(1)}),
                    v(2),
                    v(3),
                )
            } else {
                (
                    "solid.revolve",
                    json!({"sketch":v(0),"axis":v(1),"angle":expr(2)}),
                    v(3),
                    v(4),
                )
            };
            let profiles = if tool == Extrude {
                match v(4) {
                    "one side" => {}
                    "symmetric" => p["direction"] = json!("symmetric"),
                    "two sides" => p["distance2"] = expr(5),
                    "through all" => {
                        p["through_all"] = json!(true);
                        p.as_object_mut().unwrap().remove("distance");
                    }
                    "to face" => {
                        let h = hit()?;
                        p["to"] = json!({"face":h.point,"body":h.body});
                        p.as_object_mut().unwrap().remove("distance");
                    }
                    _ => {
                        return Err(
                            "Choose one side, symmetric, two sides, through all, or to face."
                                .into(),
                        );
                    }
                }
                p["taper"] = expr(6);
                p["start_offset"] = expr(7);
                v(8)
            } else {
                match v(5) {
                    "one side" => {}
                    "symmetric" => p["direction"] = json!("symmetric"),
                    "two sides" => p["angle2"] = expr(6),
                    "to face" => {
                        p["to"] = json!(hit()?.point);
                        p.as_object_mut().unwrap().remove("angle");
                    }
                    _ => return Err("Choose one side, symmetric, two sides, or to face.".into()),
                }
                v(7)
            };
            if !profiles.is_empty() {
                p["profiles"] = json!(
                    profiles
                        .split(',')
                        .map(|v| v.trim().parse::<usize>())
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| "Use numeric profile indices.")?
                );
            }
            p["operation"] = json!(operation);
            if operation != "new" && !target.is_empty() {
                p["targets"] = json!([target]);
            }
            (cmd, p)
        }
        Loft => (
            "solid.loft",
            json!({"sections":[{"sketch":v(0)},{"sketch":v(1)}]}),
        ),
        Sweep => (
            "solid.sweep",
            json!({"sketch":v(0),"path_sketch":v(1),"path":v(2).split([',',' ']).filter(|s|!s.is_empty()).collect::<Vec<_>>()}),
        ),
        Coil | HelicalSweep => {
            let (mut p, op, target) = if tool == Coil {
                (
                    json!({"diameter":expr(0),"pitch":expr(1),"turns":expr(2),"section_size":expr(3),
                    "section":v(4),"axis":v(5),"start_angle":expr(6),"clockwise":flag(7)?}),
                    v(8),
                    v(9),
                )
            } else {
                (
                    json!({"sketch":v(0),"axis":v(1),"pitch":expr(2),"turns":expr(3),"clockwise":flag(4)?}),
                    v(5),
                    v(6),
                )
            };
            p["operation"] = json!(op);
            if op != "new" && !target.is_empty() {
                p["targets"] = json!([target]);
            }
            ("solid.coil", p)
        }
        Cone => (
            "solid.cone",
            json!({"radius":expr(0),"top_radius":expr(1),"height":expr(2),"operation":"new"}),
        ),
        Torus => (
            "solid.torus",
            json!({"major":expr(0),"minor":expr(1),"operation":"new"}),
        ),
        Pyramid => {
            let count = v(0)
                .parse::<u16>()
                .ok()
                .filter(|v| (3..=200).contains(v))
                .ok_or("Choose 3 to 200 sides.")?;
            let radius = coord(1)?;
            if radius <= 0. {
                return Err("Use a positive base radius.".into());
            }
            let features = &s.general.history.snapshot.features;
            let (base, tip) = (1usize..)
                .map(|n| (format!("Pyramid base {n}"), format!("Pyramid apex {n}")))
                .find(|(b, t)| {
                    features
                        .iter()
                        .all(|f| !f.name.eq_ignore_ascii_case(b) && !f.name.eq_ignore_ascii_case(t))
                })
                .unwrap();
            let plane = format!("{tip} plane");
            let cmds = [
                ("sketch.create", json!({"plane":"XY","name":base})),
                (
                    "sketch.polygon.inscribed",
                    json!({"center":[0,0],"radius":radius,"sides":count}),
                ),
                ("sketch.finish", json!({})),
                (
                    "construct.plane.offset",
                    json!({"base":"XY","offset":expr(2),"name":plane}),
                ),
                ("sketch.create", json!({"name":tip,"plane":plane})),
                ("sketch.point", json!({"point":[0,0],"id":"apex"})),
                ("sketch.finish", json!({})),
                (
                    "solid.loft",
                    json!({"sections":[{"sketch":base},{"sketch":tip,"point":"apex"}],"operation":"new"}),
                ),
            ];
            return Ok(cmds
                .into_iter()
                .map(|(id, p)| (id.to_owned(), p.to_string()))
                .collect());
        }
        Union | Subtract | Intersect => (
            "solid.combine",
            json!({"target":v(0),"tools":[v(1)],"operation":if tool==Union{"join"}else if tool==Subtract{"cut"}else{"intersect"}}),
        ),
        Hole => {
            let h = hit()?;
            let mut p =
                json!({"position":h.point,"diameter":expr(0),"targets":[h.body],"type":v(2)});
            if !v(3).is_empty() {
                p["tip_angle"] = expr(3);
            }
            match v(2) {
                "simple" | "drilled" => {}
                "counterbore" => {
                    p["cb_diameter"] = expr(4);
                    p["cb_depth"] = expr(5);
                }
                "countersink" => {
                    p["cs_diameter"] = expr(4);
                    p["cs_angle"] = expr(6);
                }
                _ => return Err("Use simple, drilled, counterbore, or countersink.".into()),
            }
            if !v(1).is_empty() {
                p["depth"] = expr(1);
            }
            ("solid.hole", p)
        }
        Thread => {
            let h = hit()?;
            (
                "solid.thread",
                json!({"face":h.point,"body":h.body,"designation":v(0),"length":expr(1),"modeled":true}),
            )
        }
        PressPull => {
            let h = hit()?;
            (
                "solid.press_pull",
                json!({"body":h.body,"face":h.point,"distance":expr(0)}),
            )
        }
        FaceOffset => {
            let h = hit()?;
            (
                "solid.offset_face",
                json!({"body":h.body,"faces":[h.point],"distance":expr(0)}),
            )
        }
        VariableFillet | DirectionalChamfer => {
            let h = hit()?;
            let edge = h.edge.as_ref().ok_or("Select an edge on the body.")?;
            let mut p = json!({"body":h.body,"edges":[{"body":h.body,"index":edge.index}],"tangent_chain":false});
            if tool == VariableFillet {
                p["type"] = json!("variable");
                p["radius"] = expr(0);
                p["radius2"] = expr(1);
                p["start"] = json!(h.point);
                if !v(2).is_empty() {
                    let mut mid = Vec::new();
                    for entry in v(2).split(',') {
                        let (at, radius) = entry
                            .split_once('=')
                            .ok_or("Use fraction=radius for every fillet station.")?;
                        let at = at
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite() && *n > 0.0 && *n < 1.0)
                            .ok_or("A fillet station must lie strictly between 0 and 1.")?;
                        mid.push(json!([at, s.units().length_expr(radius)]));
                    }
                    p["mid"] = json!(mid);
                }
                ("solid.fillet", p)
            } else {
                p["distance"] = expr(0);
                if !v(1).is_empty() {
                    p["distance2"] = expr(1);
                } else {
                    p["angle"] = expr(2);
                }
                p["flip"] = json!(
                    v(3).parse::<bool>()
                        .map_err(|_| "Set Reverse faces to true or false.")?
                );
                ("solid.chamfer", p)
            }
        }
        PathPattern => {
            let path: Vec<_> = v(2).split([',', ' ']).filter(|v| !v.is_empty()).collect();
            (
                "solid.pattern.path",
                json!({"bodies":[v(0)],"path_sketch":v(1),"path":path,"count":expr(3),"spacing":expr(4),"orientation":v(5)}),
            )
        }
        Shell => (
            "solid.shell",
            json!({"body":v(0),"faces":faces(v(0)),"thickness":expr(1)}),
        ),
        Draft => {
            let h = hit()?;
            (
                "solid.draft",
                json!({"body":h.body,"faces":faces(&h.body),"neutral":v(0),"angle":expr(1)}),
            )
        }
        Thicken => {
            let points = faces(v(0));
            let (signed, symmetric) = match v(2) {
                "outward" => (expr(1), false),
                "inward" => (json!(format!("-({})", s.units().length_expr(v(1)))), false),
                "both" => (expr(1), true),
                _ => return Err("Choose outward, inward, or both.".into()),
            };
            let mut commands = Vec::new();
            let sheet = if points.is_empty() {
                v(0).to_owned()
            } else {
                let name = (1..)
                    .map(|i| format!("Thicken surface {i}"))
                    .find(|n| s.general.body_entries.iter().all(|e| &e.name != n))
                    .unwrap();
                commands.push((
                    "surface.offset".into(),
                    json!({"faces":points,"body":v(0),"distance":0,"body_name":name}).to_string(),
                ));
                name
            };
            let mut p =
                json!({"bodies":[sheet],"symmetric":symmetric,"thickness":signed,"operation":v(3)});
            if v(3) != "new" {
                p["targets"] = json!([v(0)]);
            }
            commands.push(("surface.thicken".into(), p.to_string()));
            return Ok(commands);
        }
        Move => {
            let mut commands = Vec::new();
            for (i, axis) in [[1, 0, 0], [0, 1, 0], [0, 0, 1]].into_iter().enumerate() {
                if i < 2 && v(i + 4).parse::<f64>() == Ok(0.) {
                    continue;
                }
                let mut p = json!({"bodies":[v(0)],"angle":expr(i+4),"axis":axis,"origin":[0,0,0]});
                if i == 2 {
                    p["translate"] = json!([expr(1), expr(2), expr(3)]);
                }
                commands.push(("solid.move".into(), p.to_string()));
            }
            return Ok(commands);
        }
        Scale => {
            let mut p = json!({"bodies":[v(0)],"factors":[expr(1),expr(2),expr(3)]});
            match v(4) {
                "body" => p["about"] = json!("centre"),
                "origin" => p["origin"] = json!([0, 0, 0]),
                "point" => p["origin"] = json!([coord(5)?, coord(6)?, coord(7)?]),
                _ => return Err("Choose body, origin, or point for the scale center.".into()),
            }
            ("solid.scale", p)
        }
        Mirror => ("solid.mirror", json!({"bodies":[v(0)],"plane":v(1)})),
        Linear => {
            let dir = match v(3).to_ascii_uppercase().as_str() {
                "X" => [1, 0, 0],
                "Y" => [0, 1, 0],
                "Z" => [0, 0, 1],
                _ => return Err("Choose X, Y, or Z.".into()),
            };
            (
                "solid.pattern.rectangular",
                json!({"bodies":[v(0)],"dir1":dir,"count1":expr(1),"spacing1":expr(2)}),
            )
        }
        Circular => (
            "solid.pattern.circular",
            json!({"bodies":[v(0)],"count":expr(1),"angle":expr(2),"axis":v(3)}),
        ),
        Split => ("solid.split_body", json!({"body":v(0),"plane":v(1)})),
        Plane => {
            let mut p = json!({"base":v(0),"offset":expr(1)});
            if !v(2).is_empty() {
                p["name"] = json!(v(2));
            }
            ("construct.plane.offset", p)
        }
        AngledPlane => {
            let mut p = json!({"base":v(0),"axis":v(1),"angle":expr(2)});
            if !v(3).is_empty() {
                p["name"] = json!(v(3));
            }
            ("construct.plane.at_angle", p)
        }
        Datum => (
            "construct.point.vertex",
            json!({"point":{"point":[coord(0)?,coord(1)?,coord(2)?]}}),
        ),
        Color => ("appearance.assign", appearance::custom_color(s, v(0), v(1))),
        Rename => ("body.rename", json!({"body":v(0),"name":v(1)})),
    };
    Ok(vec![(params.0.to_owned(), params.1.to_string())])
}
