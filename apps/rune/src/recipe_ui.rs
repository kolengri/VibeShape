use rune::tok::{Theme, type_};
use rune::{El, ScrollSpec, TextEdit, auto_grow, col, el, row, text, text_input};
use vibeshape_recipes::{EXAMPLE, MAX_BYTES, RecipeDraft, Recording, Summary};

use crate::editor_view::theme;

pub(crate) enum RecipeUiRequest {
    Run(String),
    Apply(RecipeDraft),
    Export,
    StartRecording,
    StopRecording,
    Cancel,
}

pub(crate) struct RecipeUi {
    source: TextEdit,
    pending_source: Option<String>,
    draft: Option<(String, u64, RecipeDraft)>,
    recording: Option<Recording>,
    status: Option<String>,
    error: Option<String>,
}

impl Default for RecipeUi {
    fn default() -> Self {
        Self {
            source: TextEdit::new(""),
            pending_source: None,
            draft: None,
            recording: None,
            status: None,
            error: None,
        }
    }
}

impl RecipeUi {
    pub(crate) fn set_source(&mut self, source: String) -> Result<(), String> {
        if source.len() > MAX_BYTES {
            return Err("The script exceeds 2 MiB".into());
        }
        self.source = TextEdit::new(source);
        self.cancel();
        self.status = None;
        Ok(())
    }

    pub(crate) fn cancel(&mut self) {
        self.pending_source = None;
        self.draft = None;
        self.error = None;
    }

    pub(crate) fn recording(&self) -> Option<&Recording> {
        self.recording.as_ref()
    }

    pub(crate) fn accept_recording(&mut self, recording: Recording) {
        self.recording = Some(recording);
        self.status = Some("Recording new History items.".into());
        self.error = None;
    }

    pub(crate) fn end_recording(&mut self) {
        self.recording = None;
        self.status = None;
    }

    pub(crate) fn accept_recorded(
        &mut self,
        source: String,
        recorded: usize,
        dependencies: usize,
    ) -> Result<(), String> {
        self.end_recording();
        self.set_source(source)?;
        self.status = Some(format!(
            "Recorded {recorded} new History items and {dependencies} dependencies."
        ));
        Ok(())
    }

    pub(crate) fn accept_export(&mut self, source: String) -> Result<(), String> {
        self.set_source(source)?;
        self.status = Some("Script is ready to download.".into());
        Ok(())
    }

    pub(crate) fn accept_preview(&mut self, draft: RecipeDraft, revision: u64) -> bool {
        let Some(source) = self.pending_source.take() else {
            return false;
        };
        if source != self.source.text {
            return false;
        }
        self.status = Some(summary(&draft.summary));
        self.error = None;
        self.draft = Some((source, revision, draft));
        true
    }

    pub(crate) fn preview_is_current(&self, revision: u64) -> bool {
        self.draft.as_ref().is_some_and(|(source, captured, _)| {
            *captured == revision && source == &self.source.text
        })
    }

    pub(crate) fn accept_apply(&mut self, summary: &Summary) {
        self.cancel();
        self.status = Some(format!("Recipe applied. {}", self::summary(summary)));
    }

    pub(crate) fn report_error(&mut self, error: impl Into<String>) {
        self.cancel();
        self.status = None;
        self.error = Some(error.into());
    }
}

fn summary(summary: &Summary) -> String {
    let count = format!(
        "{} sketches · {} features · {} variables",
        summary.sketches, summary.features, summary.variables
    );
    if summary.variable_renames.is_empty() {
        return count;
    }
    let names = summary
        .variable_renames
        .iter()
        .map(|(from, to)| format!("{from} → {to}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{count}. Renamed variables: {names}.")
}

struct Hooks<S> {
    state: fn(&mut S) -> &mut RecipeUi,
    send: fn(&mut S, RecipeUiRequest),
}

impl<S> Copy for Hooks<S> {}
impl<S> Clone for Hooks<S> {
    fn clone(&self) -> Self {
        *self
    }
}

pub(crate) fn view<S: 'static>(
    ui: &RecipeUi,
    access: fn(&mut S) -> &mut RecipeUi,
    dispatch: fn(&mut S, RecipeUiRequest),
    busy: bool,
    preview_running: bool,
    writable: bool,
    revision: u64,
    open: fn(bool) -> El,
    download: fn(String, bool) -> El,
) -> El {
    let hooks = Hooks {
        state: access,
        send: dispatch,
    };
    let t = theme();
    let ready = !busy;
    let prepared = ui
        .draft
        .as_ref()
        .filter(|(source, captured, _)| source == &ui.source.text && *captured == revision);
    let mut panel = col()
        .key("recipes-panel")
        .w_full()
        .h_full()
        .gap(8.0)
        .padding(10.0)
        .fill(t.card)
        .scroll(ScrollSpec::default())
        .child(text("Scripts and macros").font(type_::BODY).color(t.text))
        .child(
            row()
                .gap(5.0)
                .child(
                    action(
                        &t,
                        "recipe-run",
                        "Run and preview",
                        ready && writable && !ui.source.text.trim().is_empty(),
                    )
                    .on_press(move |s: &mut S| {
                        let ui = (hooks.state)(s);
                        ui.cancel();
                        ui.pending_source = Some(ui.source.text.clone());
                        let source = ui.source.text.clone();
                        (hooks.send)(s, RecipeUiRequest::Run(source));
                    }),
                )
                .child(
                    action(
                        &t,
                        "recipe-apply",
                        "Apply recipe",
                        ready && writable && prepared.is_some(),
                    )
                    .on_press(move |s: &mut S| {
                        let ui = (hooks.state)(s);
                        if let Some((source, captured, draft)) = &ui.draft
                            && source == &ui.source.text
                            && *captured == revision
                        {
                            let draft = draft.clone();
                            (hooks.send)(s, RecipeUiRequest::Apply(draft));
                        }
                    }),
                )
                .child(
                    action(
                        &t,
                        "recipe-cancel",
                        "Cancel preview",
                        preview_running || (ready && prepared.is_some()),
                    )
                    .on_press(move |s: &mut S| {
                        (hooks.state)(s).cancel();
                        (hooks.send)(s, RecipeUiRequest::Cancel);
                    }),
                ),
        )
        .child(
            row()
                .gap(5.0)
                .child(open(ready))
                .child(download(
                    ui.source.text.clone(),
                    ready && !ui.source.text.is_empty(),
                ))
                .child(
                    action(&t, "recipe-example", "Load loop example", ready).on_press(
                        move |s: &mut S| {
                            let _ = (hooks.state)(s).set_source(EXAMPLE.into());
                            (hooks.send)(s, RecipeUiRequest::Cancel);
                        },
                    ),
                ),
        )
        .child(
            row()
                .gap(5.0)
                .child(
                    action(&t, "recipe-export", "Capture design as script", ready)
                        .on_press(move |s: &mut S| (hooks.send)(s, RecipeUiRequest::Export)),
                )
                .child(
                    action(
                        &t,
                        "recipe-record",
                        if ui.recording.is_some() {
                            "Stop recording"
                        } else {
                            "Start recording"
                        },
                        ready && writable,
                    )
                    .on_press(move |s: &mut S| {
                        let request = if (hooks.state)(s).recording.is_some() {
                            RecipeUiRequest::StopRecording
                        } else {
                            RecipeUiRequest::StartRecording
                        };
                        (hooks.send)(s, request);
                    }),
                ),
        );
    if let Some(message) = ui.error.as_ref().or(ui.status.as_ref()) {
        panel = panel.child(text(message).wrap().font(type_::LABEL).color(t.text));
    }
    let editor = text_input(&ui.source, type_::BODY)
        .key("recipe-source")
        .label("TypeScript recipe source")
        .w_full()
        .wrap()
        .padding(8.0)
        .fill(t.bg)
        .color(t.text)
        .max_len(MAX_BYTES)
        .on_edit(move |s: &mut S| &mut (hooks.state)(s).source);
    panel.child(auto_grow(editor, 14, 28))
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
