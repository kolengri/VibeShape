mod annotation;
mod controls;
mod paper;

use rune::tok::{Theme, type_};
use rune::{El, Pixels, TextEdit, col, el, row, text, text_input};
use serde_json::{Value, json};
use vibeshape_workbench::{DrawingFormat, DrawingSnapshot, drawings::DrawingSheet};

use crate::editor_view::theme;

pub(crate) enum DrawingRequest {
    Refresh {
        sheet: Option<String>,
    },
    Apply {
        command: &'static str,
        params: Value,
        sheet: Option<String>,
    },
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Tab {
    Views,
    Dimensions,
    Sheets,
}

pub(crate) struct DrawingUi {
    snapshot: Option<DrawingSnapshot>,
    pixels: Option<Pixels>,
    error: Option<String>,
    tab: Tab,
    title: TextEdit,
    sheet_name: TextEdit,
    title_cells: [TextEdit; 5],
    paper_size: Option<usize>,
    portrait: bool,
    first_angle: bool,
    direction: usize,
    hidden_lines: bool,
    scale: TextEdit,
    view: Option<String>,
    dimension: Option<String>,
    body_index: usize,
    offset: TextEdit,
    decimals: TextEdit,
    dimension_text: TextEdit,
    point_a: TextEdit,
    point_b: TextEdit,
    detail_radius: TextEdit,
    section_offset: TextEdit,
    sheet_point: Option<[f64; 2]>,
}

impl Default for DrawingUi {
    fn default() -> Self {
        Self {
            snapshot: None,
            pixels: None,
            error: None,
            tab: Tab::Views,
            title: TextEdit::new(""),
            sheet_name: TextEdit::new(""),
            title_cells: std::array::from_fn(|_| TextEdit::new("")),
            paper_size: Some(1),
            portrait: false,
            first_angle: false,
            direction: 0,
            hidden_lines: false,
            scale: TextEdit::new(""),
            view: None,
            dimension: None,
            body_index: 0,
            offset: TextEdit::new("10"),
            decimals: TextEdit::new("2"),
            dimension_text: TextEdit::new(""),
            point_a: TextEdit::new(""),
            point_b: TextEdit::new(""),
            detail_radius: TextEdit::new("10"),
            section_offset: TextEdit::new("0"),
            sheet_point: None,
        }
    }
}

impl DrawingUi {
    /// Install a worker snapshot and decode its current sheet preview.
    pub(crate) fn accept(&mut self, mut snapshot: DrawingSnapshot) {
        self.error = None;
        self.pixels = None;
        if let Some(sheet) = &mut snapshot.active {
            let prior = self.sheet();
            let changed_page = prior.is_none_or(|prior| prior.sheet.id != sheet.sheet.id);
            let changed_settings = prior.is_none_or(|prior| {
                prior.sheet.name != sheet.sheet.name
                    || prior.standard_paper != sheet.standard_paper
                    || prior.portrait != sheet.portrait
            });
            let changed_block = prior.is_none_or(|prior| prior.title_block != sheet.title_block);
            if changed_page {
                self.sheet_point = None;
            }
            if changed_page || changed_settings {
                self.sheet_name = TextEdit::new(&sheet.sheet.name);
                self.paper_size = controls::PAPER_SIZES.iter().position(|(_, id)| {
                    sheet
                        .standard_paper
                        .as_ref()
                        .is_some_and(|paper| paper == id)
                });
                self.portrait = sheet.portrait;
            }
            self.first_angle = sheet.first_angle;
            if changed_page || changed_block {
                self.title_cells = std::array::from_fn(|index| {
                    let value = sheet
                        .title_block
                        .as_ref()
                        .and_then(|block| block[index].as_deref())
                        .unwrap_or("");
                    TextEdit::new(value)
                });
            }
            if self
                .view
                .as_ref()
                .is_none_or(|id| !sheet.views.iter().any(|view| &view.item.id == id))
            {
                self.view = sheet.views.first().map(|view| view.item.id.clone());
            }
            if self
                .dimension
                .as_ref()
                .is_some_and(|id| !sheet.dimensions.iter().any(|dim| &dim.item.id == id))
            {
                self.dimension = None;
            }
            let count = sheet.body_names.len();
            self.body_index = if count > 1 {
                self.body_index.min(count)
            } else {
                0
            };
            match rune::image::png_rgba8(&std::mem::take(&mut sheet.preview_png)) {
                Ok(image) => {
                    let pixels = Pixels::new();
                    pixels.set(image.width(), image.height(), image.into_raw());
                    self.pixels = Some(pixels);
                }
                Err(error) => {
                    self.error = Some(format!("Drawing preview could not be decoded. {error}"))
                }
            }
        } else {
            self.view = None;
            self.dimension = None;
            self.sheet_point = None;
        }
        self.snapshot = Some(snapshot);
    }

    pub(crate) fn report_error(&mut self, message: impl Into<String>) {
        self.error = Some(message.into());
    }

    pub(crate) fn sheet_id(&self) -> Option<&str> {
        Some(&self.sheet()?.sheet.id)
    }

    fn sheet(&self) -> Option<&DrawingSheet> {
        self.snapshot.as_ref()?.active.as_ref()
    }

    fn request(&self, command: &'static str, params: Value) -> DrawingRequest {
        DrawingRequest::Apply {
            command,
            params,
            sheet: self.sheet().map(|sheet| sheet.sheet.id.clone()),
        }
    }

    fn selected_view(&self) -> Option<&vibeshape_workbench::drawings::DrawingView> {
        let id = self.view.as_ref()?;
        self.sheet()?.views.iter().find(|view| &view.item.id == id)
    }

    fn selected_dimension(&self) -> Option<&vibeshape_workbench::drawings::DrawingDimension> {
        let id = self.dimension.as_ref()?;
        self.sheet()?
            .dimensions
            .iter()
            .find(|dimension| &dimension.item.id == id)
    }
}

struct Hooks<S> {
    state: fn(&mut S) -> &mut DrawingUi,
    send: fn(&mut S, DrawingRequest),
}

impl<S> Copy for Hooks<S> {}
impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Rune drawing workspace. The host dispatches actions and calls `accept` with snapshots.
pub(crate) fn view<S: 'static>(
    state: &DrawingUi,
    access: fn(&mut S) -> &mut DrawingUi,
    dispatch: fn(&mut S, DrawingRequest),
    busy: bool,
    export: fn(DrawingFormat, bool) -> El,
) -> El {
    let hooks = Hooks {
        state: access,
        send: dispatch,
    };
    let t = theme();
    let mut toolbar = row()
        .gap(6.0)
        .padding(9.0)
        .w_full()
        .fill(t.card)
        .child(text("Drawings").font(type_::BODY).color(t.text).grow(1.0))
        .child(
            control(&t, "drawing-refresh", "Refresh", !busy, false).on_press(move |s: &mut S| {
                let ui = (hooks.state)(s);
                let sheet = ui.sheet().map(|sheet| sheet.sheet.id.clone());
                (hooks.send)(s, DrawingRequest::Refresh { sheet });
            }),
        );
    if state.sheet().is_some() {
        for format in [DrawingFormat::Svg, DrawingFormat::Dxf, DrawingFormat::Pdf] {
            toolbar = toolbar.child(export(format, !busy));
        }
    }
    let mut sidebar = col()
        .w(282.0)
        .h_full()
        .gap(9.0)
        .padding(10.0)
        .fill(t.card)
        .scroll(rune::ScrollSpec::default());
    if let Some(snapshot) = &state.snapshot {
        for drawing in &snapshot.drawings {
            let id = drawing.id.clone();
            let selected = state.sheet().is_some_and(|sheet| sheet.drawing.id == id);
            sidebar = sidebar.child(
                control(
                    &t,
                    format!("drawing-open-{id}"),
                    &drawing.name,
                    !busy && !selected,
                    selected,
                )
                .on_press(move |s: &mut S| {
                    (hooks.send)(
                        s,
                        DrawingRequest::Apply {
                            command: "drawing.open",
                            params: json!({"drawing": id}),
                            sheet: None,
                        },
                    )
                }),
            );
        }
    }
    sidebar = sidebar
        .child(
            input(&t, "drawing-title", "Drawing name", &state.title)
                .on_edit(move |s: &mut S| &mut (hooks.state)(s).title),
        )
        .child(
            control(&t, "drawing-create", "Create drawing", !busy, false).on_press(
                move |s: &mut S| {
                    let ui = (hooks.state)(s);
                    let mut params = json!({
                        "template":"iso-a3-part","standard_views":true,
                        "projection":if ui.first_angle { "first" } else { "third" }
                    });
                    if !ui.title.text.trim().is_empty() {
                        params["name"] = json!(ui.title.text.trim());
                    }
                    (hooks.send)(
                        s,
                        DrawingRequest::Apply {
                            command: "drawing.create",
                            params,
                            sheet: None,
                        },
                    );
                },
            ),
        );
    if let Some(active) = state.sheet() {
        let tabs = [
            (Tab::Views, "Views"),
            (Tab::Dimensions, "Dimensions"),
            (Tab::Sheets, "Sheets"),
        ];
        sidebar = sidebar
            .child(
                row()
                    .gap(4.0)
                    .child(action(
                        &t,
                        hooks,
                        state,
                        "drawing-undo",
                        "Undo",
                        !busy,
                        "edit.undo",
                        json!({}),
                    ))
                    .child(action(
                        &t,
                        hooks,
                        state,
                        "drawing-redo",
                        "Redo",
                        !busy,
                        "edit.redo",
                        json!({}),
                    )),
            )
            .child(tabs.into_iter().fold(row().gap(4.0), |bar, (tab, label)| {
                bar.child(
                    control(
                        &t,
                        format!("drawing-tab-{label}"),
                        label,
                        !busy,
                        state.tab == tab,
                    )
                    .on_press(move |s: &mut S| (hooks.state)(s).tab = tab),
                )
            }))
            .child(match state.tab {
                Tab::Views => controls::views(state, active, hooks, !busy, &t),
                Tab::Dimensions => controls::dimensions(state, active, hooks, !busy, &t),
                Tab::Sheets => controls::sheets(state, active, hooks, !busy, &t),
            });
    }
    if let Some(message) = &state.error {
        sidebar = sidebar.child(text(message).wrap().font(type_::LABEL).color(t.text));
    }
    col()
        .key("drawing-panel")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.bg)
        .child(toolbar)
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .child(sidebar)
                .child(paper::preview(state, &t, hooks, busy)),
        )
}

fn control(t: &Theme, key: impl Into<String>, label: &str, enabled: bool, selected: bool) -> El {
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

fn action<S: 'static>(
    t: &Theme,
    hooks: Hooks<S>,
    state: &DrawingUi,
    key: &'static str,
    label: &str,
    enabled: bool,
    command: &'static str,
    params: Value,
) -> El {
    let sheet = state.sheet().map(|sheet| sheet.sheet.id.clone());
    control(t, key, label, enabled, false).on_press(move |s: &mut S| {
        (hooks.send)(
            s,
            DrawingRequest::Apply {
                command,
                params: params.clone(),
                sheet: sheet.clone(),
            },
        );
    })
}
