use rune::tok::{Theme, type_};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text, text_input};
use vibeshape_extensions::{Package, Panel, Store};

use crate::editor_view::theme;

pub(crate) enum ExtensionsUiRequest {
    Refresh,
    Install(Package),
    SetEnabled { integrity: String, enabled: bool },
    Remove(String),
    Reset,
    OpenPanel { integrity: String, command: String },
    ClosePanel,
}

#[derive(Default)]
pub(crate) struct ExtensionsUi {
    store: Option<Store>,
    package: Option<Package>,
    active: Option<(Panel, Vec<TextEdit>)>,
    output: Vec<f64>,
    error: Option<String>,
}

impl ExtensionsUi {
    pub(crate) fn review(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.package = None;
        let package = Package::from_bytes(bytes).map_err(|error| error.to_string())?;
        self.package = Some(package);
        self.error = None;
        Ok(())
    }

    pub(crate) fn accept_store(&mut self, store: Store) {
        self.store = Some(store);
        self.package = None;
        self.close_panel();
        self.error = None;
    }

    pub(crate) fn invalidate_store(&mut self) {
        self.store = None;
        self.package = None;
        self.close_panel();
    }

    pub(crate) fn report_error(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }

    pub(crate) fn open_local_panel(&mut self, panel: Panel) {
        let inputs = panel
            .inputs
            .iter()
            .map(|input| TextEdit::new(input.default.to_string()))
            .collect();
        self.active = Some((panel, inputs));
        self.output.clear();
        self.error = None;
    }

    pub(crate) fn close_panel(&mut self) {
        self.active = None;
        self.output.clear();
    }

    fn calculate(&mut self) {
        let Some((panel, fields)) = &self.active else {
            return;
        };
        let inputs: Result<Vec<f64>, _> = fields
            .iter()
            .map(|value| value.text.trim().parse())
            .collect();
        match inputs
            .map_err(|_| "Enter a number in each field".to_owned())
            .and_then(|inputs| panel.calculate(&inputs).map_err(|error| error.to_string()))
        {
            Ok(values) => {
                self.output = values;
                self.error = None;
            }
            Err(error) => {
                self.output.clear();
                self.report_error(error);
            }
        }
    }
}

struct Hooks<S> {
    state: fn(&mut S) -> &mut ExtensionsUi,
    send: fn(&mut S, ExtensionsUiRequest),
}

impl<S> Copy for Hooks<S> {}
impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

pub(crate) fn view<S: 'static>(
    ui: &ExtensionsUi,
    access: fn(&mut S) -> &mut ExtensionsUi,
    dispatch: fn(&mut S, ExtensionsUiRequest),
    busy: bool,
    can_mutate: bool,
    select_package: fn(bool) -> El,
    download_example: fn(bool) -> El,
) -> El {
    let hooks = Hooks {
        state: access,
        send: dispatch,
    };
    let t = theme();
    let ready = !busy;
    let editable = ready && can_mutate;
    let mut panel = col()
        .key("extensions-panel")
        .w_full()
        .h_full()
        .gap(8.0)
        .padding(10.0)
        .fill(t.card)
        .scroll(ScrollSpec::default())
        .child(text("Plugins").font(type_::BODY).color(t.text))
        .child(
            row()
                .gap(5.0)
                .child(select_package(editable))
                .child(download_example(ready))
                .child(
                    action(&t, "plugins-refresh", "Refresh", ready)
                        .on_press(move |s: &mut S| (hooks.send)(s, ExtensionsUiRequest::Refresh)),
                ),
        )
        .child(
            row()
                .gap(5.0)
                .child(
                    action(&t, "plugins-close-panel", "Close panel", ready).on_press(
                        move |s: &mut S| {
                            (hooks.state)(s).close_panel();
                            (hooks.send)(s, ExtensionsUiRequest::ClosePanel);
                        },
                    ),
                )
                .child(
                    action(&t, "plugins-clear", "Clear installed plugins", editable)
                        .on_press(move |s: &mut S| (hooks.send)(s, ExtensionsUiRequest::Reset)),
                ),
        );
    if let Some(error) = &ui.error {
        panel = panel.child(text(error).wrap().font(type_::LABEL).color(t.text));
    }
    if let Some(package) = &ui.package {
        let candidate = package.clone();
        let manifest = package.manifest();
        panel = panel
            .child(
                text(format!("{} · {}", manifest.name, manifest.version))
                    .font(type_::BODY)
                    .color(t.text),
            )
            .child(
                text(&manifest.description)
                    .wrap()
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(
                text(format!("{} · {}", manifest.id, manifest.license))
                    .wrap()
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(
                text("Permissions: open a command and show its calculator panel.")
                    .wrap()
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(
                row()
                    .gap(5.0)
                    .child(
                        action(&t, "plugins-install", "Install and enable", editable).on_press(
                            move |s: &mut S| {
                                (hooks.send)(s, ExtensionsUiRequest::Install(candidate.clone()))
                            },
                        ),
                    )
                    .child(
                        action(&t, "plugins-cancel-install", "Cancel", ready)
                            .on_press(move |s: &mut S| (hooks.state)(s).package = None),
                    ),
            );
    }
    if let Some(store) = &ui.store {
        for entry in store.entries() {
            let manifest = entry.package.manifest();
            let integrity = entry.package.integrity();
            let toggle = integrity.to_owned();
            let remove = integrity.to_owned();
            let enabled = entry.enabled;
            let mut item = col()
                .key(format!("plugin-{integrity}"))
                .gap(5.0)
                .child(
                    text(format!("{} · {}", manifest.name, manifest.version))
                        .font(type_::BODY)
                        .color(t.text),
                )
                .child(
                    row()
                        .gap(5.0)
                        .child(
                            action(
                                &t,
                                "plugin-toggle",
                                if enabled { "Disable" } else { "Enable" },
                                editable,
                            )
                            .on_press(move |s: &mut S| {
                                (hooks.send)(
                                    s,
                                    ExtensionsUiRequest::SetEnabled {
                                        integrity: toggle.clone(),
                                        enabled: !enabled,
                                    },
                                )
                            }),
                        )
                        .child(action(&t, "plugin-remove", "Remove", editable).on_press(
                            move |s: &mut S| {
                                (hooks.send)(s, ExtensionsUiRequest::Remove(remove.clone()))
                            },
                        )),
                );
            for command in &manifest.commands {
                let identity = integrity.to_owned();
                let id = command.id.clone();
                item = item.child(
                    action(
                        &t,
                        &format!("plugin-command-{id}"),
                        &command.label,
                        ready && enabled,
                    )
                    .on_press(move |s: &mut S| {
                        (hooks.send)(
                            s,
                            ExtensionsUiRequest::OpenPanel {
                                integrity: identity.clone(),
                                command: id.clone(),
                            },
                        )
                    }),
                );
            }
            panel = panel.child(item);
        }
    }
    if let Some((spec, values)) = &ui.active {
        let mut calculator = col()
            .key("plugin-local-panel")
            .gap(5.0)
            .child(text(&spec.title).font(type_::BODY).color(t.text))
            .child(
                text(&spec.description)
                    .wrap()
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(
                action(&t, "plugin-calculate", "Calculate", ready)
                    .on_press(move |s: &mut S| (hooks.state)(s).calculate()),
            );
        for (index, (input, value)) in spec.inputs.iter().zip(values).enumerate() {
            let label = format!("{} ({})", input.label, input.unit);
            calculator = calculator
                .child(text(&label).font(type_::LABEL).color(t.text))
                .child(
                    text_input(value, type_::BODY)
                        .key(&input.id)
                        .label(label)
                        .fill(t.bg)
                        .color(t.text)
                        .padding(5.0)
                        .single_line()
                        .max_len(48)
                        .on_edit(move |s: &mut S| {
                            &mut (hooks.state)(s).active.as_mut().expect("active panel").1[index]
                        }),
                );
        }
        for (output, value) in spec.outputs.iter().zip(&ui.output) {
            calculator = calculator.child(
                text(format!("{} = {} {}", output.label, value, output.unit))
                    .wrap()
                    .font(type_::LABEL)
                    .color(t.text),
            );
        }
        panel = panel.child(calculator);
    }
    panel
}

fn action(t: &Theme, key: &str, label: &str, enabled: bool) -> El {
    el().key(key)
        .label(label)
        .role("button")
        .disabled(!enabled)
        .focusable(enabled)
        .px(8.0)
        .h(28.0)
        .fill(t.bg)
        .hover_fill(t.hover)
        .press_fill(t.press)
        .child(text(label).font(type_::LABEL).color(if enabled {
            t.text
        } else {
            t.text_secondary
        }))
}
