use rune::tok::{Theme, type_};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text, text_input};
use vibeshape_workbench::texture::{
    Axis, Blend, BodyTarget, BrushStroke, Direction, HeightMap, Layer, MAX_BRUSH_STROKES,
    MAX_LAYERS, Pattern, Projection, TexturePreview, TextureRequest, TextureSnapshot,
    decode_height_map,
};

use crate::editor_view::theme;

pub(crate) enum TextureUiRequest {
    Refresh,
    Preview(TextureRequest),
    Apply(TextureRequest),
    ShowOriginal,
    Restore,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum PickMode {
    Face,
    Paint,
    Erase,
}

pub(crate) struct TextureUi {
    snapshot: Option<TextureSnapshot>,
    target: Option<BodyTarget>,
    layers: Vec<Layer>,
    selected: usize,
    settings: [TextEdit; SETTINGS.len()],
    brush_radius: TextEdit,
    brush_hardness: TextEdit,
    pick: Option<PickMode>,
    previewing: bool,
    pending_preview: Option<TextureRequest>,
    reviewed_preview: Option<TextureRequest>,
    error: Option<String>,
}

const SETTINGS: [(&str, &str); 7] = [
    ("texture-height", "Height (mm)"),
    ("texture-size-u", "Tile width U (mm)"),
    ("texture-size-v", "Tile height V (mm)"),
    ("texture-offset-u", "Offset U (mm)"),
    ("texture-offset-v", "Offset V (mm)"),
    ("texture-rotation", "Rotation (degrees)"),
    ("texture-fade", "Boundary fade (mm)"),
];

impl Default for TextureUi {
    fn default() -> Self {
        Self {
            snapshot: None,
            target: None,
            layers: Vec::new(),
            selected: 0,
            settings: std::array::from_fn(|_| TextEdit::new("")),
            brush_radius: TextEdit::new("5"),
            brush_hardness: TextEdit::new("0.5"),
            pick: None,
            previewing: false,
            pending_preview: None,
            reviewed_preview: None,
            error: None,
        }
    }
}

impl TextureUi {
    pub(crate) fn accept(&mut self, snapshot: TextureSnapshot) {
        let target = self
            .target
            .clone()
            .filter(|target| snapshot.bodies.iter().any(|body| body.target == *target))
            .or_else(|| snapshot.bodies.first().map(|body| body.target.clone()));
        self.snapshot = Some(snapshot);
        self.select_body(target);
        self.error = None;
    }

    pub(crate) fn accept_preview(&mut self, preview: &TexturePreview) -> bool {
        let requested = self.pending_preview.take().filter(|request| {
            request.target == preview.target && request.source_revision == preview.source_revision
        });
        if requested.is_some() && self.target.as_ref() == Some(&preview.target) {
            self.reviewed_preview = requested;
            self.previewing = true;
            self.error = None;
            self.pick = None;
            return true;
        }
        false
    }

    pub(crate) fn report_error(&mut self, message: impl Into<String>) {
        self.pending_preview = None;
        self.error = Some(message.into());
    }

    pub(crate) fn pick_mode(&self) -> Option<PickMode> {
        self.pick
    }

    pub(crate) fn accept_image(&mut self, bytes: &[u8]) -> Result<(), String> {
        let map = decode_height_map(bytes).map_err(|error| error.to_string())?;
        let layer = self
            .layers
            .get_mut(self.selected)
            .ok_or("Select a relief layer first")?;
        layer.map = map;
        self.error = None;
        Ok(())
    }

    /// The host supplies a hit on the exact source model. Face indices are never persisted.
    pub(crate) fn record_pick(
        &mut self,
        body: &str,
        face: u32,
        point: [f64; 3],
        normal: [f64; 3],
    ) -> Result<(), String> {
        let Some(mode) = self.pick else { return Ok(()) };
        let target = self
            .target
            .as_ref()
            .filter(|target| target.body == body)
            .ok_or("Pick the selected relief body")?;
        let layer = self
            .layers
            .get_mut(self.selected)
            .ok_or("Select a relief layer first")?;
        if mode == PickMode::Face {
            let name = self
                .snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.bodies.iter().find(|body| body.target == *target))
                .and_then(|body| body.face_names.get(face as usize))
                .and_then(Option::as_ref)
                .ok_or("This face has no proven persistent name")?;
            if let Some(position) = layer.faces.iter().position(|selected| selected == name) {
                layer.faces.remove(position);
            } else {
                if layer.faces.len() >= 256 {
                    return Err("Select no more than 256 faces".into());
                }
                layer.faces.push(name.clone());
            }
        } else {
            if layer.mask.strokes.len() >= MAX_BRUSH_STROKES {
                return Err("The brush mask already has 2,048 strokes".into());
            }
            let radius = number(&self.brush_radius)
                .filter(|n| (1e-6..=1_000.0).contains(n))
                .ok_or("Brush radius must be positive and at most 1,000 mm")?;
            let hardness = number(&self.brush_hardness)
                .filter(|n| (0.0..=1.0).contains(n))
                .ok_or("Brush hardness must be between zero and one")?;
            let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
            if !length.is_finite() || length <= 1e-12 {
                return Err("The picked source face has no usable normal".into());
            }
            layer.mask.strokes.push(BrushStroke {
                center: point,
                normal: normal.map(|n| n / length),
                radius_mm: radius,
                hardness,
                erase: mode == PickMode::Erase,
            });
        }
        self.error = None;
        Ok(())
    }

    fn select_body(&mut self, target: Option<BodyTarget>) {
        self.layers = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| {
                let target = target.as_ref()?;
                snapshot.bodies.iter().find(|body| body.target == *target)
            })
            .map_or_else(Vec::new, |body| body.layers.clone());
        self.target = target;
        self.select_layer(0);
        self.previewing = false;
        self.pending_preview = None;
        self.reviewed_preview = None;
    }

    fn select_layer(&mut self, index: usize) {
        self.selected = index;
        self.pick = None;
        if let Some(layer) = self.layers.get(index) {
            let [u, v] = layer.size_mm;
            let [du, dv] = layer.offset_mm;
            self.settings = [
                layer.height_mm,
                u,
                v,
                du,
                dv,
                layer.rotation_deg,
                layer.boundary_fade_mm,
            ]
            .map(|value| TextEdit::new(value.to_string()));
        }
    }

    fn save_fields(&mut self) -> Result<(), String> {
        let Some(layer) = self.layers.get_mut(self.selected) else {
            return Ok(());
        };
        let options = self.settings.each_ref().map(number);
        let [
            Some(height),
            Some(u),
            Some(v),
            Some(du),
            Some(dv),
            Some(angle),
            Some(fade),
        ] = options
        else {
            return Err("Enter finite relief settings".into());
        };
        let mut edited = layer.clone();
        edited.height_mm = height;
        edited.size_mm = [u, v];
        edited.offset_mm = [du, dv];
        edited.rotation_deg = angle;
        edited.boundary_fade_mm = fade;
        edited.validate().map_err(|error| error.to_string())?;
        *layer = edited;
        Ok(())
    }

    fn request(&mut self) -> Result<TextureRequest, String> {
        self.save_fields()?;
        let target = self.target.clone().ok_or("Select an exact solid body")?;
        let source_revision = self
            .snapshot
            .as_ref()
            .ok_or("Refresh the relief workspace")?
            .source_revision;
        Ok(TextureRequest {
            source_revision,
            target,
            layers: self.layers.clone(),
        })
    }

    fn reset_draft(&mut self) {
        self.select_body(self.target.clone());
        self.error = None;
    }
}

struct Hooks<S> {
    state: fn(&mut S) -> &mut TextureUi,
    send: fn(&mut S, TextureUiRequest),
}

impl<S> Copy for Hooks<S> {}
impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

pub(crate) fn view<S: 'static>(
    ui: &TextureUi,
    access: fn(&mut S) -> &mut TextureUi,
    dispatch: fn(&mut S, TextureUiRequest),
    busy: bool,
    image_picker: fn(bool) -> El,
) -> El {
    let t = theme();
    let hooks = Hooks {
        state: access,
        send: dispatch,
    };
    let ready = !busy;
    let mut panel = col()
        .key("texture-panel")
        .w(290.0)
        .h_full()
        .gap(6.0)
        .padding(10.0)
        .fill(t.card)
        .scroll(ScrollSpec::default())
        .child(text("Surface relief").font(type_::BODY).color(t.text))
        .child(
            button(&t, "texture-refresh", "Refresh bodies", ready, false)
                .on_press(move |s: &mut S| (hooks.send)(s, TextureUiRequest::Refresh)),
        );
    let Some(snapshot) = &ui.snapshot else {
        return finish(panel, ui, &t);
    };
    for body in &snapshot.bodies {
        let target = body.target.clone();
        let selected = ui.target.as_ref() == Some(&target);
        panel = panel.child(
            button(
                &t,
                format!("texture-body-{}", target.body),
                &target.body,
                ready && !selected,
                selected,
            )
            .on_press(move |s: &mut S| {
                (hooks.state)(s).select_body(Some(target.clone()));
                (hooks.send)(s, TextureUiRequest::Restore);
            }),
        );
    }
    for target in &snapshot.unresolved {
        let request = TextureRequest {
            source_revision: snapshot.source_revision,
            target: target.clone(),
            layers: Vec::new(),
        };
        panel = panel.child(
            button(
                &t,
                format!("texture-clear-{}", target.body),
                &format!("Remove unresolved relief · {}", target.body),
                ready,
                false,
            )
            .on_press(move |s: &mut S| (hooks.send)(s, TextureUiRequest::Apply(request.clone()))),
        );
    }
    if ui.target.is_none() {
        return finish(
            panel.child(
                text("Show an exact solid body to add relief")
                    .font(type_::LABEL)
                    .color(t.text_secondary),
            ),
            ui,
            &t,
        );
    }
    let mut list = row().gap(3.0);
    for index in 0..ui.layers.len() {
        list = list.child(
            button(
                &t,
                format!("texture-layer-{index}"),
                &format!("Layer {}", index + 1),
                ready,
                index == ui.selected,
            )
            .on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                match ui.save_fields() {
                    Ok(()) => ui.select_layer(index),
                    Err(error) => ui.report_error(error),
                }
            }),
        );
    }
    panel = panel.child(list).child(
        row()
            .gap(4.0)
            .child(
                button(
                    &t,
                    "texture-add-layer",
                    "Add layer",
                    ready && ui.layers.len() < MAX_LAYERS,
                    false,
                )
                .on_press(move |s: &mut S| {
                    let ui = (hooks.state)(s);
                    match ui.save_fields() {
                        Ok(()) => {
                            let mut layer = Layer::default();
                            if let Some(body) = ui.snapshot.as_ref().and_then(|snapshot| {
                                snapshot
                                    .bodies
                                    .iter()
                                    .find(|b| Some(&b.target) == ui.target.as_ref())
                            }) {
                                layer.size_mm = [body.suggested_tile_mm; 2];
                            }
                            ui.layers.push(layer);
                            ui.select_layer(ui.layers.len() - 1);
                        }
                        Err(error) => ui.report_error(error),
                    }
                }),
            )
            .child(
                button(
                    &t,
                    "texture-delete-layer",
                    "Remove layer",
                    ready && !ui.layers.is_empty(),
                    false,
                )
                .on_press(move |s: &mut S| {
                    let ui = (hooks.state)(s);
                    if ui.selected < ui.layers.len() {
                        ui.layers.remove(ui.selected);
                        ui.select_layer(ui.selected.min(ui.layers.len().saturating_sub(1)));
                    }
                }),
            ),
    );
    panel = panel
        .child(
            row()
                .gap(4.0)
                .child(submit(&t, hooks, ready, false))
                .child(submit(&t, hooks, ready, true))
                .child(
                    button(&t, "texture-cancel", "Cancel draft", ready, false).on_press(
                        move |s: &mut S| {
                            (hooks.state)(s).reset_draft();
                            (hooks.send)(s, TextureUiRequest::Restore);
                        },
                    ),
                ),
        )
        .child(
            row()
                .gap(4.0)
                .child(
                    button(&t, "texture-original", "Show original", ready, false).on_press(
                        move |s: &mut S| {
                            (hooks.state)(s).previewing = false;
                            (hooks.send)(s, TextureUiRequest::ShowOriginal);
                        },
                    ),
                )
                .child(
                    button(
                        &t,
                        "texture-committed",
                        "Show committed relief",
                        ready,
                        false,
                    )
                    .on_press(move |s: &mut S| {
                        (hooks.state)(s).previewing = false;
                        (hooks.send)(s, TextureUiRequest::Restore);
                    }),
                ),
        );
    if ui.previewing {
        panel = panel.child(
            text("Draft preview")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    if let Some(layer) = ui.layers.get(ui.selected) {
        panel = panel.child(layer_panel(ui, layer, hooks, ready, &t, image_picker));
    }
    finish(panel, ui, &t)
}

fn layer_panel<S: 'static>(
    ui: &TextureUi,
    layer: &Layer,
    hooks: Hooks<S>,
    ready: bool,
    t: &Theme,
    image_picker: fn(bool) -> El,
) -> El {
    let patterns = [
        (Pattern::Noise, "Noise"),
        (Pattern::Ridges, "Ridges"),
        (Pattern::Dots, "Dots"),
        (Pattern::Knurling, "Knurling"),
        (Pattern::Hexagons, "Hexagons"),
        (Pattern::Wood, "Wood"),
    ];
    let current = match layer.map {
        HeightMap::Builtin { pattern } => patterns.iter().position(|(id, _)| *id == pattern),
        HeightMap::Image { .. } => None,
    };
    let label = current.map_or("Image", |index| patterns[index].1);
    let next = current.map_or(0, |index| (index + 1) % patterns.len());
    let mut panel = col()
        .gap(5.0)
        .child(
            row()
                .gap(4.0)
                .child(edit(
                    t,
                    hooks,
                    "texture-enabled",
                    "Layer enabled",
                    ready,
                    layer.enabled,
                    |layer| layer.enabled = !layer.enabled,
                ))
                .child(edit(
                    t,
                    hooks,
                    "texture-invert",
                    "Invert",
                    ready,
                    layer.invert,
                    |layer| layer.invert = !layer.invert,
                )),
        )
        .child(
            row()
                .gap(4.0)
                .child(edit(
                    t,
                    hooks,
                    "texture-map",
                    &format!("Map · {label}"),
                    ready,
                    false,
                    move |layer| {
                        layer.map = HeightMap::Builtin {
                            pattern: patterns[next].0,
                        }
                    },
                ))
                .child(image_picker(ready)),
        );
    let projection = match layer.projection {
        Projection::Triplanar => ("Triplanar", Projection::Planar),
        Projection::Planar => ("Planar", Projection::Cylindrical),
        Projection::Cylindrical => ("Cylindrical", Projection::Spherical),
        Projection::Spherical => ("Spherical", Projection::Triplanar),
    };
    let axis = match layer.axis {
        Axis::X => ("X", Axis::Y),
        Axis::Y => ("Y", Axis::Z),
        Axis::Z => ("Z", Axis::X),
    };
    let direction = match layer.direction {
        Direction::Outward => ("Outward", Direction::Inward),
        Direction::Inward => ("Inward", Direction::Centered),
        Direction::Centered => ("Centered", Direction::Outward),
    };
    panel = panel
        .child(
            row()
                .gap(4.0)
                .child(edit(
                    t,
                    hooks,
                    "texture-projection",
                    projection.0,
                    ready,
                    false,
                    move |layer| layer.projection = projection.1,
                ))
                .child(edit(
                    t,
                    hooks,
                    "texture-axis",
                    &format!("Axis · {}", axis.0),
                    ready,
                    false,
                    move |layer| layer.axis = axis.1,
                )),
        )
        .child(
            row()
                .gap(4.0)
                .child(edit(
                    t,
                    hooks,
                    "texture-direction",
                    direction.0,
                    ready,
                    false,
                    move |layer| layer.direction = direction.1,
                ))
                .child(edit(
                    t,
                    hooks,
                    "texture-blend",
                    if layer.blend == Blend::Add {
                        "Add"
                    } else {
                        "Replace"
                    },
                    ready,
                    false,
                    |layer| {
                        layer.blend = if layer.blend == Blend::Add {
                            Blend::Replace
                        } else {
                            Blend::Add
                        }
                    },
                )),
        );
    for (index, (key, label)) in SETTINGS.into_iter().enumerate() {
        panel = panel.child(
            input(t, key, label, &ui.settings[index])
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).settings[index]),
        );
    }

    panel = panel
        .child(
            row()
                .gap(4.0)
                .child(pick_button(
                    t,
                    hooks,
                    ui,
                    "texture-face-pick",
                    "Pick faces",
                    PickMode::Face,
                    ready,
                ))
                .child(edit(
                    t,
                    hooks,
                    "texture-all-faces",
                    if layer.faces.is_empty() {
                        "Whole body".into()
                    } else {
                        format!("{} faces · Clear", layer.faces.len())
                    }
                    .as_str(),
                    ready && !layer.faces.is_empty(),
                    layer.faces.is_empty(),
                    |layer| layer.faces.clear(),
                )),
        )
        .child(
            row()
                .gap(4.0)
                .child(pick_button(
                    t,
                    hooks,
                    ui,
                    "texture-paint",
                    "Paint",
                    PickMode::Paint,
                    ready,
                ))
                .child(pick_button(
                    t,
                    hooks,
                    ui,
                    "texture-erase",
                    "Erase",
                    PickMode::Erase,
                    ready,
                ))
                .child(edit(
                    t,
                    hooks,
                    "texture-mask-base",
                    if layer.mask.base {
                        "Start full"
                    } else {
                        "Start empty"
                    },
                    ready,
                    false,
                    |layer| layer.mask.base = !layer.mask.base,
                )),
        )
        .child(
            input(
                t,
                "texture-brush-radius",
                "Brush radius (mm)",
                &ui.brush_radius,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).brush_radius),
        )
        .child(
            input(
                t,
                "texture-brush-hardness",
                "Brush hardness (0–1)",
                &ui.brush_hardness,
            )
            .on_edit(move |s: &mut S| &mut (hooks.state)(s).brush_hardness),
        )
        .child(edit(
            t,
            hooks,
            "texture-brush-clear",
            "Clear strokes",
            ready && !layer.mask.strokes.is_empty(),
            false,
            |layer| layer.mask.strokes.clear(),
        ));
    if ui.layers.len() > 1 {
        let shift = |delta: isize| {
            move |s: &mut S| {
                let ui = (hooks.state)(s);
                if let Err(error) = ui.save_fields() {
                    ui.report_error(error);
                    return;
                }
                if let Some(target) = ui
                    .selected
                    .checked_add_signed(delta)
                    .filter(|target| *target < ui.layers.len())
                {
                    ui.layers.swap(ui.selected, target);
                    ui.select_layer(target);
                }
            }
        };
        panel = panel.child(
            row()
                .gap(4.0)
                .child(
                    button(
                        t,
                        "texture-layer-up",
                        "Move layer up",
                        ready && ui.selected > 0,
                        false,
                    )
                    .on_press(shift(-1)),
                )
                .child(
                    button(
                        t,
                        "texture-layer-down",
                        "Move layer down",
                        ready && ui.selected + 1 < ui.layers.len(),
                        false,
                    )
                    .on_press(shift(1)),
                ),
        );
    }
    panel
}

fn submit<S: 'static>(t: &Theme, hooks: Hooks<S>, enabled: bool, apply: bool) -> El {
    let (key, label) = if apply {
        ("texture-apply", "Apply")
    } else {
        ("texture-preview", "Preview")
    };
    button(t, key, label, enabled, false).on_press(move |s: &mut S| {
        let ui = (hooks.state)(s);
        match ui.request() {
            Ok(request) if apply && ui.reviewed_preview.as_ref() != Some(&request) => {
                ui.report_error("Preview the current relief draft before applying it");
            }
            Ok(request) if apply => (hooks.send)(s, TextureUiRequest::Apply(request)),
            Ok(request) => {
                ui.pending_preview = Some(request.clone());
                (hooks.send)(s, TextureUiRequest::Preview(request));
            }
            Err(error) => ui.report_error(error),
        }
    })
}

fn edit<S: 'static>(
    t: &Theme,
    hooks: Hooks<S>,
    key: &'static str,
    label: &str,
    enabled: bool,
    selected: bool,
    change: impl Fn(&mut Layer) + 'static,
) -> El {
    button(t, key, label, enabled, selected).on_press(move |s: &mut S| {
        let ui = (hooks.state)(s);
        if let Some(layer) = ui.layers.get_mut(ui.selected) {
            change(layer);
        }
    })
}

fn pick_button<S: 'static>(
    t: &Theme,
    hooks: Hooks<S>,
    ui: &TextureUi,
    key: &'static str,
    label: &str,
    pick: PickMode,
    enabled: bool,
) -> El {
    button(t, key, label, enabled, ui.pick == Some(pick)).on_press(move |s: &mut S| {
        let ui = (hooks.state)(s);
        ui.pick = (ui.pick != Some(pick)).then_some(pick);
        if ui.pick.is_some() {
            ui.previewing = false;
            (hooks.send)(s, TextureUiRequest::ShowOriginal);
        }
    })
}

fn finish(panel: El, ui: &TextureUi, t: &Theme) -> El {
    if let Some(error) = &ui.error {
        panel.child(text(error).wrap().font(type_::LABEL).color(t.text))
    } else {
        panel
    }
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

fn input(t: &Theme, key: &'static str, label: &'static str, value: &TextEdit) -> El {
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

fn number(edit: &TextEdit) -> Option<f64> {
    edit.text
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}
