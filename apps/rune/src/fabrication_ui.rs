use rune::tok::{Theme, type_};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text, text_input};
use serde_json::{Map, Value, json};
use vibeshape_workbench::fabrication::{
    Axis, Compound, ConnectMounts, ConnectionMode, FabricationRequest, FabricationSnapshot,
    FabricationSpec, Fdm, FdmVariant, WebStopPlane,
};

use crate::editor_view::theme;

pub(crate) enum FabricationUiRequest {
    Refresh,
    Preview(FabricationRequest),
    Apply(FabricationRequest),
    Restore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Mounts,
    Fdm,
    Compound,
}

struct Field {
    key: String,
    value: TextEdit,
}

pub(crate) struct FabricationUi {
    snapshot: Option<FabricationSnapshot>,
    feature: Option<u64>,
    mode: Mode,
    name: TextEdit,
    mounts: Vec<TextEdit>,
    node_radius: TextEdit,
    strut_radius: TextEdit,
    complete: bool,
    capture_mount: bool,
    target: Option<String>,
    compound: Vec<String>,
    fdm_kind: usize,
    origin: [TextEdit; 3],
    axis: Axis,
    fields: Vec<Field>,
    toggles: Map<String, Value>,
    sketch: Option<u64>,
    lines: Vec<String>,
    web_stop: Option<WebStopPlane>,
    stop_point: TextEdit,
    stop_normal: TextEdit,
    pending: Option<FabricationRequest>,
    reviewed: Option<FabricationRequest>,
    error: Option<String>,
}

const FDM_KINDS: [(&str, &str, &str); 12] = [
    (
        "corner_relief",
        "Corner relief",
        r#"{"radius":2.0,"depth":10.0}"#,
    ),
    (
        "seam_groove",
        "Seam trap groove",
        r#"{"length":20.0,"width":2.0,"depth":1.0}"#,
    ),
    (
        "teardrop_hole",
        "Teardrop hole",
        r#"{"diameter":6.0,"depth":10.0,"roof_angle_deg":45.0,"flat_top":false}"#,
    ),
    (
        "hex_seat",
        "Compliant hex seat",
        r#"{"across_flats":6.0,"depth":3.0,"compliance":1.0,"slot_width":0.8}"#,
    ),
    (
        "crush_ribs",
        "Crush ribs",
        r#"{"hole_diameter":10.0,"rib_height":0.3,"rib_width":0.6,"depth":5.0,"count":6}"#,
    ),
    (
        "flexible_sleeve",
        "Flexible sleeve",
        r#"{"outer_diameter":14.0,"inner_diameter":10.0,"length":20.0,"slot_width":1.0,"slot_length":15.0,"count":6}"#,
    ),
    (
        "nut_pocket",
        "Nut pocket",
        r#"{"across_flats":6.0,"depth":3.0,"clearance":0.2}"#,
    ),
    (
        "insert_pocket",
        "Insert pocket / boss",
        r#"{"diameter":6.0,"depth":5.0,"clearance":0.2,"boss":null}"#,
    ),
    (
        "enclosure_joint",
        "Enclosure lip / groove",
        r#"{"width":20.0,"length":20.0,"height":3.0,"wall":2.0,"clearance":0.2,"groove":false}"#,
    ),
    (
        "membrane",
        "Sacrificial membrane / bridges",
        r#"{"width":20.0,"length":20.0,"thickness":0.4,"bridges":null}"#,
    ),
    (
        "calibration_coupon",
        "Calibration coupon",
        r#"{"diameter_start":3.0,"diameter_step":0.1,"hole_count":5,"spacing":8.0,"margin":4.0,"thickness":2.0}"#,
    ),
    (
        "web",
        "Web / Rib",
        r#"{"thickness":1.0,"depth":5.0,"reverse":false,"rib":false,"extend_to_walls":false,"sketch":0,"lines":[]}"#,
    ),
];

impl Default for FabricationUi {
    fn default() -> Self {
        let mut ui = Self {
            snapshot: None,
            feature: None,
            mode: Mode::Mounts,
            name: TextEdit::new("Connect Mounts"),
            mounts: vec![TextEdit::new("0, 0, 0"), TextEdit::new("40, 0, 0")],
            node_radius: TextEdit::new("5"),
            strut_radius: TextEdit::new("2"),
            complete: false,
            capture_mount: false,
            target: None,
            compound: Vec::new(),
            fdm_kind: 0,
            origin: std::array::from_fn(|_| TextEdit::new("0")),
            axis: Axis::Z,
            fields: Vec::new(),
            toggles: Map::new(),
            sketch: None,
            lines: Vec::new(),
            web_stop: None,
            stop_point: TextEdit::new("0, 0, 5"),
            stop_normal: TextEdit::new("0, 0, 1"),
            pending: None,
            reviewed: None,
            error: None,
        };
        ui.set_default_fdm(0);
        ui
    }
}

impl FabricationUi {
    pub(crate) fn accept(&mut self, snapshot: FabricationSnapshot) {
        let changed = self
            .snapshot
            .as_ref()
            .is_none_or(|old| old.source_revision != snapshot.source_revision);
        self.snapshot = Some(snapshot);
        if changed {
            self.reviewed = None;
            self.pending = None;
        }
        self.error = None;
    }

    pub(crate) fn accept_preview(&mut self, snapshot: &FabricationSnapshot) -> bool {
        self.reviewed = self
            .pending
            .take()
            .filter(|draft| draft.source_revision == snapshot.source_revision);
        self.reviewed.is_some()
    }

    pub(crate) fn report_error(&mut self, error: impl Into<String>) {
        self.pending = None;
        self.error = Some(error.into());
    }

    pub(crate) fn wants_mount_pick(&self) -> bool {
        self.mode == Mode::Mounts && self.capture_mount
    }

    pub(crate) fn record_mount_point(&mut self, point: [f64; 3]) -> Result<(), String> {
        if self.mounts.len() >= 16 {
            return Err("Connect at most 16 mounts".into());
        }
        if point.iter().any(|value| !value.is_finite()) {
            return Err("The mount point is unavailable".into());
        }
        self.mounts.push(TextEdit::new(format!(
            "{}, {}, {}",
            point[0], point[1], point[2]
        )));
        self.capture_mount = false;
        Ok(())
    }

    fn set_default_fdm(&mut self, index: usize) {
        let (key, _, seed) = FDM_KINDS[index];
        let value: Value = serde_json::from_str(seed).expect("valid FDM defaults");
        self.set_fdm(index, key, value.as_object().expect("FDM fields"));
    }

    fn set_fdm(&mut self, index: usize, key: &str, fields: &Map<String, Value>) {
        self.fdm_kind = index;
        self.fields.clear();
        self.toggles.clear();
        for (key, value) in fields {
            if matches!(key.as_str(), "sketch" | "lines" | "boss" | "bridges") {
                continue;
            }
            if value.is_boolean() {
                self.toggles.insert(key.clone(), value.clone());
            } else if value.is_number() {
                self.push_field(key, value.to_string());
            }
        }
        if key == "insert_pocket" {
            self.push_field(
                "boss_diameter",
                fields["boss"][0].as_f64().unwrap_or(0.0).to_string(),
            );
            self.push_field(
                "boss_height",
                fields["boss"][1].as_f64().unwrap_or(0.0).to_string(),
            );
        }
        if key == "membrane" {
            self.toggles
                .insert("bridged".into(), json!(!fields["bridges"].is_null()));
            self.push_field(
                "bridge_count",
                fields["bridges"]["count"].as_u64().unwrap_or(2).to_string(),
            );
            self.push_field(
                "bridge_width",
                fields["bridges"]["width"]
                    .as_f64()
                    .unwrap_or(1.0)
                    .to_string(),
            );
        }
        self.sketch = fields
            .get("sketch")
            .and_then(Value::as_u64)
            .filter(|id| *id != 0);
        self.lines = fields
            .get("lines")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        self.web_stop = fields
            .get("stop_plane")
            .and_then(|value| serde_json::from_value(value.clone()).ok());
        if let Some(WebStopPlane::Explicit { point, normal }) = self.web_stop {
            let xyz = |[x, y, z]: [f64; 3]| TextEdit::new(format!("{x}, {y}, {z}"));
            self.stop_point = xyz(point);
            self.stop_normal = xyz(normal);
        }
    }

    fn push_field(&mut self, key: &str, value: String) {
        self.fields.push(Field {
            key: key.into(),
            value: TextEdit::new(value),
        });
    }

    fn load_feature(&mut self, feature: u64) {
        let Some(row) = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.features.iter().find(|row| row.id == feature))
            .cloned()
        else {
            return;
        };
        self.feature = Some(feature);
        self.name = TextEdit::new(row.name);
        self.pending = None;
        self.reviewed = None;
        match row.spec {
            FabricationSpec::ConnectMounts(spec) => {
                self.mode = Mode::Mounts;
                self.mounts = spec
                    .points
                    .into_iter()
                    .map(|[x, y, z]| TextEdit::new(format!("{x}, {y}, {z}")))
                    .collect();
                self.node_radius = TextEdit::new(spec.node_radius.to_string());
                self.strut_radius = TextEdit::new(spec.strut_radius.to_string());
                self.complete = spec.mode == ConnectionMode::Complete;
            }
            FabricationSpec::Compound(spec) => {
                self.mode = Mode::Compound;
                self.compound = spec.bodies;
            }
            FabricationSpec::Fdm(spec) => {
                self.mode = Mode::Fdm;
                self.target = spec.target;
                self.axis = spec.axis;
                self.origin = spec.origin.map(|n| TextEdit::new(n.to_string()));
                let value = serde_json::to_value(spec.variant).expect("typed FDM variant");
                let Some((key, fields)) = value.as_object().and_then(|v| v.iter().next()) else {
                    return;
                };
                if let Some(index) = FDM_KINDS.iter().position(|(id, _, _)| id == key) {
                    self.set_fdm(index, key, fields.as_object().expect("typed FDM fields"));
                }
            }
        }
    }

    fn start(&mut self, mode: Mode) {
        let snapshot = self.snapshot.take();
        *self = Self {
            snapshot,
            mode,
            ..Self::default()
        };
        match mode {
            Mode::Mounts => {}
            Mode::Fdm => {
                self.name = TextEdit::new(FDM_KINDS[self.fdm_kind].1);
                self.target = self
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.bodies.first())
                    .cloned();
            }
            Mode::Compound => self.name = TextEdit::new("Compound"),
        }
    }

    fn request(&self) -> Result<FabricationRequest, String> {
        let revision = self
            .snapshot
            .as_ref()
            .ok_or("Refresh the fabrication workspace")?
            .source_revision;
        let spec = match self.mode {
            Mode::Mounts => FabricationSpec::ConnectMounts(ConnectMounts {
                points: self
                    .mounts
                    .iter()
                    .map(|point| xyz(&point.text))
                    .collect::<Result<_, _>>()?,
                node_radius: number(&self.node_radius.text)?,
                strut_radius: number(&self.strut_radius.text)?,
                mode: if self.complete {
                    ConnectionMode::Complete
                } else {
                    ConnectionMode::Tree
                },
            }),
            Mode::Compound => FabricationSpec::Compound(Compound {
                bodies: self.compound.clone(),
            }),
            Mode::Fdm => {
                let (key, _, _) = FDM_KINDS[self.fdm_kind];
                let variant = self.fdm_variant(key)?;
                let [x, y, z] = self.origin.each_ref().map(|value| number(&value.text));
                let target = if key == "calibration_coupon" {
                    None
                } else {
                    self.target.clone()
                };
                FabricationSpec::Fdm(Fdm {
                    target,
                    origin: [x?, y?, z?],
                    axis: self.axis,
                    variant,
                })
            }
        };
        Ok(FabricationRequest {
            source_revision: revision,
            feature: self.feature,
            name: self.name.text.trim().to_owned(),
            spec,
            suppressed: None,
        })
    }

    fn fdm_variant(&self, key: &str) -> Result<FdmVariant, String> {
        let mut values = self.toggles.clone();
        let range_fields = ["count", "hole_count", "bridge_count"];
        for field in &self.fields {
            if field.key.starts_with("bridge_") && values["bridged"] != Value::Bool(true) {
                continue;
            }
            let value = if range_fields.contains(&field.key.as_str()) {
                json!(
                    field
                        .value
                        .text
                        .trim()
                        .parse::<u8>()
                        .map_err(|_| "Enter a whole number for each count")?
                )
            } else {
                json!(number(&field.value.text)?)
            };
            values.insert(field.key.clone(), value);
        }
        match key {
            "insert_pocket" => {
                let d = values
                    .remove("boss_diameter")
                    .and_then(|x| x.as_f64())
                    .unwrap_or_default();
                let h = values
                    .remove("boss_height")
                    .and_then(|x| x.as_f64())
                    .unwrap_or_default();
                if (d == 0.0) != (h == 0.0) {
                    return Err("Supply both boss dimensions or leave both zero".into());
                }
                values.insert("boss".into(), json!((d != 0.0).then_some([d, h])));
            }
            "membrane" => {
                let bridges = (values.remove("bridged")==Some(Value::Bool(true))).then(|| {
                    json!({"count":values.remove("bridge_count"),"width":values.remove("bridge_width")})
                });
                values.insert("bridges".into(), json!(bridges));
            }
            "web" => {
                values.insert(
                    "sketch".into(),
                    json!(self.sketch.ok_or("Select a saved sketch")?),
                );
                values.insert("lines".into(), json!(self.lines));
                let stop = match &self.web_stop {
                    Some(WebStopPlane::Explicit { .. }) => Some(WebStopPlane::Explicit {
                        point: xyz(&self.stop_point.text)?,
                        normal: xyz(&self.stop_normal.text)?,
                    }),
                    stop => stop.clone(),
                };
                values.insert("stop_plane".into(), json!(stop));
            }
            _ => {}
        }
        let external = Value::Object(Map::from_iter([(key.to_owned(), Value::Object(values))]));
        serde_json::from_value(external).map_err(|error| error.to_string())
    }
}

struct Hooks<S> {
    state: fn(&mut S) -> &mut FabricationUi,
    send: fn(&mut S, FabricationUiRequest),
}
impl<S> Copy for Hooks<S> {}
impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

pub(crate) fn view<S: 'static>(
    ui: &FabricationUi,
    access: fn(&mut S) -> &mut FabricationUi,
    dispatch: fn(&mut S, FabricationUiRequest),
    busy: bool,
) -> El {
    let hooks = Hooks {
        state: access,
        send: dispatch,
    };
    let t = theme();
    let ready = !busy;
    let mut panel = col()
        .key("fabrication-panel")
        .w(310.0)
        .h_full()
        .gap(6.0)
        .padding(10.0)
        .fill(t.card)
        .scroll(ScrollSpec::default())
        .child(text("Fabrication").font(type_::BODY).color(t.text))
        .child(
            button(&t, "fabrication-refresh", "Refresh model", ready, false)
                .on_press(move |s: &mut S| (hooks.send)(s, FabricationUiRequest::Refresh)),
        );
    let kinds = [
        (Mode::Mounts, "Connect Mounts"),
        (Mode::Fdm, "FDM tools"),
        (Mode::Compound, "Compound"),
    ];
    panel = panel.child(
        kinds
            .into_iter()
            .fold(row().gap(3.0), |bar, (mode, label)| {
                bar.child(
                    button(
                        &t,
                        format!("fabrication-mode-{label}"),
                        label,
                        ready,
                        ui.mode == mode && ui.feature.is_none(),
                    )
                    .on_press(move |s: &mut S| {
                        (hooks.state)(s).start(mode);
                        (hooks.send)(s, FabricationUiRequest::Restore);
                    }),
                )
            }),
    );
    if let Some(error) = &ui.error {
        panel = panel.child(text(error).wrap().font(type_::LABEL).color(t.text));
    }
    if let Some(snapshot) = &ui.snapshot {
        panel = panel
            .child(
                row()
                    .gap(4.0)
                    .child(submit(hooks, &t, ready, false))
                    .child(submit(hooks, &t, ready, true))
                    .child(
                        button(&t, "fabrication-cancel", "Cancel draft", ready, false).on_press(
                            move |s: &mut S| {
                                let ui = (hooks.state)(s);
                                if let Some(id) = ui.feature {
                                    ui.load_feature(id);
                                } else {
                                    ui.start(ui.mode);
                                }
                                (hooks.send)(s, FabricationUiRequest::Restore);
                            },
                        ),
                    ),
            )
            .child(
                input(&t, "fabrication-name", "Feature name", &ui.name)
                    .on_edit(move |s: &mut S| &mut (hooks.state)(s).name),
            );
        for feature in &snapshot.features {
            let id = feature.id;
            panel = panel.child(
                button(
                    &t,
                    format!("fabrication-edit-{id}"),
                    &feature.name,
                    ready,
                    ui.feature == Some(id),
                )
                .on_press(move |s: &mut S| {
                    (hooks.state)(s).load_feature(id);
                    (hooks.send)(s, FabricationUiRequest::Restore);
                }),
            );
        }
        panel = panel.child(match ui.mode {
            Mode::Mounts => mount_controls(ui, hooks, &t, ready),
            Mode::Fdm => fdm_controls(ui, snapshot, hooks, &t, ready),
            Mode::Compound => compound_controls(ui, snapshot, hooks, &t, ready),
        });
    }
    panel
}

fn mount_controls<S: 'static>(ui: &FabricationUi, hooks: Hooks<S>, t: &Theme, ready: bool) -> El {
    let mut panel = col()
        .gap(5.0)
        .child(
            input(
                t,
                "fabrication-node-radius",
                "Node radius (mm)",
                &ui.node_radius,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).node_radius),
        )
        .child(
            input(
                t,
                "fabrication-strut-radius",
                "Strut radius (mm)",
                &ui.strut_radius,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).strut_radius),
        )
        .child(
            button(
                t,
                "fabrication-connect-mode",
                if ui.complete {
                    "Complete connections"
                } else {
                    "Minimum spanning tree"
                },
                ready,
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                ui.complete = !ui.complete;
            }),
        );
    for (index, point) in ui.mounts.iter().enumerate() {
        panel = panel.child(
            row()
                .gap(4.0)
                .child(
                    input(
                        t,
                        format!("fabrication-point-{index}"),
                        &format!("Mount {} (X, Y, Z mm)", index + 1),
                        point,
                    )
                    .on_edit(move |s: &mut S| &mut (hooks.state)(s).mounts[index]),
                )
                .child(
                    button(
                        t,
                        format!("fabrication-point-remove-{index}"),
                        "Remove",
                        ready && ui.mounts.len() > 2,
                        false,
                    )
                    .on_press(move |s: &mut S| {
                        (hooks.state)(s).mounts.remove(index);
                    }),
                ),
        );
    }
    panel.child(
        row()
            .gap(4.0)
            .child(
                button(
                    t,
                    "fabrication-point-add",
                    "Add point",
                    ready && ui.mounts.len() < 16,
                    false,
                )
                .on_press(move |s: &mut S| (hooks.state)(s).mounts.push(TextEdit::new("0, 0, 0"))),
            )
            .child(
                button(
                    t,
                    "fabrication-point-pick",
                    "Pick mount point",
                    ready && ui.mounts.len() < 16,
                    ui.capture_mount,
                )
                .on_press(move |s: &mut S| {
                    let ui = (hooks.state)(s);
                    ui.capture_mount = !ui.capture_mount;
                    (hooks.send)(s, FabricationUiRequest::Restore);
                }),
            ),
    )
}

fn compound_controls<S: 'static>(
    ui: &FabricationUi,
    snapshot: &FabricationSnapshot,
    hooks: Hooks<S>,
    t: &Theme,
    ready: bool,
) -> El {
    let mut panel = col().gap(5.0);
    for name in &snapshot.bodies {
        let selected = ui.compound.iter().position(|body| body == name);
        let label = selected.map_or_else(|| name.clone(), |order| format!("{}. {name}", order + 1));
        let body = name.clone();
        panel = panel.child(
            button(
                t,
                format!("fabrication-compound-{name}"),
                &label,
                ready && (selected.is_some() || ui.compound.len() < 8),
                selected.is_some(),
            )
            .on_press(move |s: &mut S| {
                let list = &mut (hooks.state)(s).compound;
                if let Some(index) = list.iter().position(|name| name == &body) {
                    list.remove(index);
                } else {
                    list.push(body.clone());
                }
            }),
        );
    }
    panel
}

fn fdm_controls<S: 'static>(
    ui: &FabricationUi,
    snapshot: &FabricationSnapshot,
    hooks: Hooks<S>,
    t: &Theme,
    ready: bool,
) -> El {
    let (key, label, _) = FDM_KINDS[ui.fdm_kind];
    let mut panel = col().gap(5.0).child(
        button(
            t,
            "fabrication-fdm-kind",
            label,
            ready && ui.feature.is_none(),
            false,
        )
        .on_press(move |s: &mut S| {
            let ui = (hooks.state)(s);
            let next = (ui.fdm_kind + 1) % FDM_KINDS.len();
            ui.set_default_fdm(next);
            ui.name = TextEdit::new(FDM_KINDS[next].1);
        }),
    );
    if key != "calibration_coupon" {
        let bodies = snapshot.bodies.clone();
        let option = if key == "flexible_sleeve" {
            "New body"
        } else {
            "Select body"
        };
        panel = panel.child(
            button(
                t,
                "fabrication-fdm-target",
                ui.target.as_deref().unwrap_or(option),
                ready
                    && !bodies.is_empty()
                    && (bodies.len() > 1 || ui.target.is_none() || key == "flexible_sleeve"),
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                let next = ui
                    .target
                    .as_ref()
                    .and_then(|name| bodies.iter().position(|body| body == name))
                    .map_or(0, |i| i + 1);
                ui.target = if next == bodies.len() && key == "flexible_sleeve" {
                    None
                } else {
                    Some(bodies[next % bodies.len()].clone())
                };
            }),
        );
    }
    if key == "web" {
        let chosen = snapshot
            .sketches
            .iter()
            .find(|sketch| Some(sketch.id) == ui.sketch);
        let sketches = snapshot
            .sketches
            .iter()
            .map(|sketch| sketch.id)
            .collect::<Vec<_>>();
        panel = panel.child(
            button(
                t,
                "fabrication-fdm-sketch",
                chosen.map_or("Select saved sketch", |sketch| &sketch.name),
                ready && !sketches.is_empty(),
                false,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                let next = sketches
                    .iter()
                    .position(|id| Some(*id) == ui.sketch)
                    .map_or(0, |i| (i + 1) % sketches.len());
                ui.sketch = Some(sketches[next]);
                ui.lines.clear();
            }),
        );
        if let Some(sketch) = chosen {
            for id in &sketch.lines {
                let line = id.clone();
                panel = panel.child(
                    button(
                        t,
                        format!("fabrication-line-{line}"),
                        id,
                        ready,
                        ui.lines.contains(id),
                    )
                    .on_press(move |s: &mut S| {
                        let lines = &mut (hooks.state)(s).lines;
                        if let Some(index) = lines.iter().position(|id| id == &line) {
                            lines.remove(index);
                        } else if lines.len() < 64 {
                            lines.push(line.clone());
                        }
                    }),
                );
            }
        }
        if ui.toggles.get("rib") != Some(&Value::Bool(true)) {
            panel = panel.child(web_stop_controls(ui, snapshot, hooks, t, ready));
        }
    } else {
        for (index, key) in ["X", "Y", "Z"].into_iter().enumerate() {
            panel = panel.child(
                input(
                    t,
                    format!("fabrication-origin-{key}"),
                    &format!("Origin {key} (mm)"),
                    &ui.origin[index],
                )
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).origin[index]),
            );
        }
        let (axis, next) = match ui.axis {
            Axis::X => ("X", Axis::Y),
            Axis::Y => ("Y", Axis::Z),
            Axis::Z => ("Z", Axis::X),
        };
        panel = panel.child(
            button(
                t,
                "fabrication-axis",
                &format!("Extrusion axis · {axis}"),
                ready,
                false,
            )
            .on_press(move |s: &mut S| (hooks.state)(s).axis = next),
        );
    }
    for (index, field) in ui.fields.iter().enumerate() {
        if field.key.starts_with("bridge_") && ui.toggles["bridged"] != Value::Bool(true) {
            continue;
        }
        panel = panel.child(
            input(
                t,
                format!("fabrication-fdm-{}", field.key),
                &field_label(&field.key),
                &field.value,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).fields[index].value),
        );
    }
    for (key, value) in &ui.toggles {
        if key == "extend_to_walls" && ui.toggles.get("rib") == Some(&Value::Bool(true)) {
            continue;
        }
        let key = key.clone();
        let on = value == &Value::Bool(true);
        let label = match key.as_str() {
            "flat_top" => "Flat roof",
            "groove" => "Cut groove",
            "bridged" => "Separate bridges",
            "rib" => "Triangular rib",
            "reverse" => "Reverse direction",
            "extend_to_walls" => "Extend to cavity walls",
            _ => &key,
        };
        panel = panel.child(
            button(t, format!("fabrication-toggle-{key}"), label, ready, on).on_press(
                move |s: &mut S| {
                    let ui = (hooks.state)(s);
                    ui.toggles.insert(key.clone(), json!(!on));
                    if key == "rib" && !on {
                        ui.web_stop = None;
                        ui.toggles
                            .insert("extend_to_walls".into(), Value::Bool(false));
                    }
                },
            ),
        );
    }
    panel
}

fn web_stop_controls<S: 'static>(
    ui: &FabricationUi,
    snapshot: &FabricationSnapshot,
    hooks: Hooks<S>,
    t: &Theme,
    ready: bool,
) -> El {
    let mut choices = vec![
        (None, "Authored depth".to_owned()),
        (
            Some(WebStopPlane::Origin(Axis::Z)),
            "Origin XY plane".to_owned(),
        ),
        (
            Some(WebStopPlane::Origin(Axis::Y)),
            "Origin XZ plane".to_owned(),
        ),
        (
            Some(WebStopPlane::Origin(Axis::X)),
            "Origin YZ plane".to_owned(),
        ),
    ];
    choices.extend(
        snapshot
            .planes
            .iter()
            .map(|datum| (Some(WebStopPlane::Datum(datum.id)), datum.name.clone())),
    );
    let explicit = Some(WebStopPlane::Explicit {
        point: [0.0, 0.0, 5.0],
        normal: [0.0, 0.0, 1.0],
    });
    choices.push((explicit, "Explicit plane".to_owned()));
    let is_explicit = matches!(ui.web_stop, Some(WebStopPlane::Explicit { .. }));
    let index = if is_explicit {
        choices.len() - 1
    } else {
        choices
            .iter()
            .position(|(stop, _)| stop == &ui.web_stop)
            .unwrap_or_default()
    };
    let label = format!("Stop at · {}", choices[index].1);
    let next = choices[(index + 1) % choices.len()].0.clone();
    let mut panel = col().gap(4.0).child(
        button(t, "fabrication-web-stop", &label, ready, false)
            .on_press(move |s: &mut S| (hooks.state)(s).web_stop = next.clone()),
    );
    if is_explicit {
        panel = panel
            .child(
                input(
                    t,
                    "fabrication-stop-point",
                    "Point on stop plane (X, Y, Z mm)",
                    &ui.stop_point,
                )
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).stop_point),
            )
            .child(
                input(
                    t,
                    "fabrication-stop-normal",
                    "Stop plane normal (X, Y, Z)",
                    &ui.stop_normal,
                )
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).stop_normal),
            );
    }
    panel
}

fn submit<S: 'static>(hooks: Hooks<S>, t: &Theme, ready: bool, apply: bool) -> El {
    let (key, label) = if apply {
        ("fabrication-apply", "Apply")
    } else {
        ("fabrication-preview", "Preview")
    };
    button(t, key, label, ready, false).on_press(move |s: &mut S| {
        let ui = (hooks.state)(s);
        match ui.request() {
            Ok(request) if apply && ui.reviewed.as_ref() != Some(&request) => {
                ui.report_error("Preview the current fabrication draft before applying it")
            }
            Ok(request) if apply => (hooks.send)(s, FabricationUiRequest::Apply(request)),
            Ok(request) => {
                ui.pending = Some(request.clone());
                (hooks.send)(s, FabricationUiRequest::Preview(request));
            }
            Err(error) => ui.report_error(error),
        }
    })
}

fn field_label(key: &str) -> String {
    if key == "roof_angle_deg" {
        return "Roof flank angle (degrees)".into();
    }
    let label = key.replace('_', " ");
    let mut letters = label.chars();
    let first = letters
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or_default();
    if key.ends_with("count") {
        format!("{first}{}", letters.as_str())
    } else {
        format!("{first}{} (mm)", letters.as_str())
    }
}

fn number(value: &str) -> Result<f64, String> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| "Enter finite dimensions in millimeters".into())
}

fn xyz(value: &str) -> Result<[f64; 3], String> {
    let mut components = value
        .split(|ch: char| ch == ',' || ch.is_whitespace())
        .filter(|part| !part.is_empty());
    let mut next = || {
        components
            .next()
            .ok_or("Enter X, Y, and Z".into())
            .and_then(number)
    };
    let point = [next()?, next()?, next()?];
    if components.next().is_some() {
        return Err("Enter exactly three point coordinates".into());
    }
    Ok(point)
}

fn button(t: &Theme, key: impl Into<String>, label: &str, enabled: bool, selected: bool) -> El {
    el().key(key)
        .label(label)
        .role("button")
        .disabled(!enabled)
        .focusable(enabled)
        .px(8.0)
        .h(28.0)
        .fill(if selected { t.hover } else { t.bg })
        .hover_fill(t.hover)
        .press_fill(t.press)
        .child(
            text(label)
                .font(type_::LABEL)
                .color(if enabled || selected {
                    t.text
                } else {
                    t.text_secondary
                }),
        )
}

fn input(t: &Theme, key: impl Into<String>, label: &str, value: &TextEdit) -> El {
    text_input(value, type_::BODY)
        .key(key)
        .label(label)
        .single_line()
        .h(28.0)
        .w_full()
        .px(7.0)
        .fill(t.bg)
        .color(t.text)
        .placeholder(label, t.text_secondary)
}
