mod customizer;
pub(crate) mod deletion;
mod folders;

use crate::{Editor, button, editor_view::theme};
use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use serde_json::{Value, json};
use vibeshape_workbench::history::History;

#[derive(Default)]
pub(super) struct HistoryUi {
    pub snapshot: History,
    feature: Option<u64>,
    deletion: deletion::Controls,
    variables_open: bool,
    folders: folders::Controls,
    customizer: customizer::Controls,
    name: TextEdit,
    values: Vec<TextEdit>,
    variable: Option<String>,
    variable_name: TextEdit,
    expression: TextEdit,
}

impl HistoryUi {
    pub fn accept(&mut self, snapshot: History, changed: bool) {
        self.snapshot = snapshot;
        if changed {
            self.deletion = Default::default();
            self.customizer.values.clear();
            self.select(self.feature);
            if let Some(name) = self.variable.clone() {
                self.select_variable(Some(&name));
            }
        }
    }

    pub(crate) fn open_feature(&mut self, id: Option<u64>) {
        self.variables_open = false;
        self.folders.open = false;
        self.select(id);
    }

    pub(crate) fn select(&mut self, id: Option<u64>) {
        let f = self.snapshot.features.iter().find(|f| Some(f.id) == id);
        self.feature = f.map(|f| f.id);
        self.name = TextEdit::new(f.map(|f| f.name.as_str()).unwrap_or(""));
        self.values = f
            .into_iter()
            .flat_map(|f| f.inputs.iter())
            .map(|p| TextEdit::new(&p.expression))
            .collect();
    }

    fn select_variable(&mut self, name: Option<&str>) {
        let p = self
            .snapshot
            .variables
            .iter()
            .find(|p| Some(p.name.as_str()) == name);
        self.customizer.select(p, &self.snapshot.customizer);
        self.variable = p.map(|p| p.name.clone());
        self.variable_name = TextEdit::new(p.map(|p| p.name.as_str()).unwrap_or(""));
        self.expression = TextEdit::new(p.map(|p| p.expression.as_str()).unwrap_or(""));
    }
}

pub(super) fn open_variables(s: &mut Editor) {
    s.general.history.select(None);
    s.general.history.folders.open = false;
    s.general.history.variables_open = true;
    s.show_model_task = true;
}

pub(super) fn feature_list(s: &Editor) -> El {
    folders::tree(s)
}

fn feature_button(s: &Editor, feature: &vibeshape_workbench::history::Feature) -> El {
    let id = feature.id;
    let label = if !feature.missing.is_empty() {
        format!("{} · missing input", feature.name)
    } else if feature.suppressed {
        format!("{} · suppressed", feature.name)
    } else if feature.rolled_back {
        format!("{} · rolled back", feature.name)
    } else {
        feature.name.clone()
    };
    button("history-feature", &label, !s.general.busy())
        .key(format!("history-feature-{id}"))
        .checked(s.general.history.selected(id))
        .on_press_tx(move |s: &mut Editor, tx| {
            s.general.history.click_feature(id, tx.mods());
            if !(tx.mods().shift || tx.mods().cmd || tx.mods().ctrl) { s.compact_tree=false; }
            s.show_model_task = true;
        })
}

fn input(value: &TextEdit, label: &str, key: impl AsRef<str>) -> El {
    let t = theme();
    text_input(value, type_::BODY)
        .key(key.as_ref().to_owned())
        .label(label)
        .single_line()
        .h(30.)
        .w_full()
        .px(7.)
        .fill(t.bg)
        .color(t.text)
}

fn caption(label: &str) -> El {
    text(label).font(type_::LABEL).color(theme().text_secondary)
}

fn command(key: &'static str, label: &str, enabled: bool, id: &'static str, data: Value) -> El {
    button(key, label, enabled).on_press(move |s: &mut Editor| {
        s.action(|s| s.run_general(id, data.to_string()));
    })
}

pub(super) fn panel(s: &Editor) -> Option<El> {
    if let Some(view) = deletion::confirmation(s) {
        return Some(view);
    }
    let h = &s.general.history;
    if h.folders.open {
        return Some(folders::panel(s));
    }
    if h.variables_open {
        return Some(variable_panel(s));
    }
    let id = h.feature?;
    let features = &h.snapshot.features;
    let index = features.iter().position(|f| f.id == id)?;
    let f = &features[index];
    let enabled = !s.general.busy();
    let mut p = col()
        .padding(12.)
        .gap(6.)
        .child(
            text("Feature properties")
                .font(type_::TITLE)
                .color(theme().text),
        )
        .child(caption("Name"))
        .child(
            input(&h.name, "Feature name", "history-name")
                .on_edit(|s: &mut Editor| &mut s.general.history.name),
        );
    if !f.missing.is_empty() {
        p = p.child(deletion::replacements(s, f));
    }
    for (i, (field, value)) in f.inputs.iter().zip(&h.values).enumerate() {
        let label = if field.unit.is_empty() {
            field.label.clone()
        } else {
            format!(
                "{} ({})",
                field.label,
                match field.unit.as_str() {
                    "mm" => s.units().length.label(),
                    "deg" => s.units().angle.label(),
                    u => u,
                }
            )
        };
        p = p.child(caption(&label)).child(
            input(value, &label, format!("feature-{}-{}", id, field.parameter))
                .on_edit(move |s: &mut Editor| &mut s.general.history.values[i]),
        );
    }
    let changes = || {
        let mut edits = Vec::new();
        if h.name.text.trim() != f.name {
            edits.push((
                "timeline.rename".to_owned(),
                json!({"feature":id,"name":h.name.text.trim()}).to_string(),
            ));
        }
        for (field, value) in f.inputs.iter().zip(&h.values) {
            if field.expression != value.text.trim() {
                edits.push((
                    "parameters.change".to_owned(),
                    json!({"name":field.parameter,"expression":match field.unit.as_str(){"mm"=>s.units().length_expr(&value.text),"deg"=>s.units().angle_expr(&value.text),_=>value.text.trim().to_owned()}}).to_string(),
                ));
            }
        }
        edits
    };
    let edits = changes();
    p = p.child(
        button(
            "history-apply",
            "Apply feature changes",
            enabled && !edits.is_empty(),
        )
        .on_press(move |s: &mut Editor| {
            s.action(|s| s.edit_features(edits.clone()));
        }),
    );
    if f.kind == "sketch" && !f.suppressed && !f.rolled_back {
        p = p.child(command(
            "history-edit-sketch",
            "Edit sketch",
            enabled,
            "sketch.edit",
            json!({"sketch":id}),
        ));
    }
    p = p
        .child(
            row()
                .gap(4.)
                .child(command(
                    "history-up",
                    "Move earlier",
                    enabled && index > 0,
                    "timeline.reorder",
                    json!({"feature":id,"position":index.saturating_sub(1)}),
                ))
                .child(command(
                    "history-down",
                    "Move later",
                    enabled && index + 1 < features.len(),
                    "timeline.reorder",
                    json!({"feature":id,"position":index+1}),
                )),
        )
        .child(command(
            "history-suppress",
            if f.suppressed {
                "Unsuppress feature"
            } else {
                "Suppress feature"
            },
            enabled,
            "timeline.suppress",
            json!({"feature":id,"suppressed":!f.suppressed}),
        ))
        .child(command(
            "history-roll",
            "Roll back before feature",
            enabled,
            "timeline.roll_to",
            json!({"position":index}),
        ));
    if h.snapshot.rolled_back {
        p = p.child(command(
            "history-end",
            "Roll to end",
            enabled,
            "timeline.roll_to_end",
            json!({}),
        ));
    }
    Some(
        p.child(
            button("history-delete", "Delete feature", enabled)
                .on_press(move |s: &mut Editor| deletion::ask(s, id)),
        )
        .child(
            button("history-close", "Done", enabled)
                .on_press(|s: &mut Editor| s.general.history.select(None)),
        ),
    )
}

fn variable_panel(s: &Editor) -> El {
    let h = &s.general.history;
    let enabled = !s.general.busy();
    let mut list = col()
        .padding(12.)
        .gap(6.)
        .child(text("Variables").color(theme().text).font(type_::TITLE))
        .child(
            button(
                "customizer-open",
                if h.customizer.open {
                    "Variable table"
                } else {
                    "Customizer"
                },
                enabled,
            )
            .on_press(|s: &mut Editor| {
                let ui = &mut s.general.history.customizer;
                ui.open = !ui.open;
            }),
        );
    if h.customizer.open {
        return list.child(customizer::panel(s));
    }
    for v in &h.snapshot.variables {
        let name = v.name.clone();
        let label = format!("{} = {}", name, v.expression);
        list = list.child(
            button("variable-select", &label, enabled)
                .key(format!("variable-{name}"))
                .on_press(move |s: &mut Editor| {
                    s.general.history.select_variable(Some(&name));
                }),
        );
    }
    list = list
        .child(
            button("new-variable", "New variable", enabled)
                .on_press(|s: &mut Editor| s.general.history.select_variable(None)),
        )
        .child(caption("Variable name"))
        .child(
            input(&h.variable_name, "Variable name", "variable-name")
                .on_edit(|s: &mut Editor| &mut s.general.history.variable_name),
        )
        .child(caption("Expression"))
        .child(
            input(&h.expression, "Variable expression", "variable-expression")
                .on_edit(|s: &mut Editor| &mut s.general.history.expression),
        );
    let name = h.variable_name.text.trim();
    let expr = h.expression.text.trim();
    let mut edits = Vec::new();
    if let Some(old) = &h.variable {
        if old != name {
            edits.push((
                "parameters.rename".to_owned(),
                json!({"name":old,"new_name":name}).to_string(),
            ));
        }
        if h.snapshot
            .variables
            .iter()
            .find(|v| v.name == *old)
            .is_some_and(|v| v.expression != expr)
        {
            edits.push((
                "parameters.change".to_owned(),
                json!({"name":name,"expression":expr}).to_string(),
            ));
        }
        list = list.child(command(
            "variable-remove",
            "Delete variable",
            enabled,
            "parameters.delete",
            json!({"name":old}),
        ));
    } else {
        edits.push((
            "parameters.add".to_owned(),
            json!({"name":name,"expression":expr}).to_string(),
        ));
    }
    let new_name = name.to_owned();
    list.child(
        button(
            "variable-save",
            "Save variable",
            enabled && !name.is_empty() && !expr.is_empty() && !edits.is_empty(),
        )
        .on_press(move |s: &mut Editor| {
            s.action(|s| {
                s.edit_features(edits.clone())?;
                s.general.history.variable = Some(new_name.clone());
                Ok(())
            })
        }),
    )
    .child(
        button("variables-done", "Done", enabled)
            .on_press(|s: &mut Editor| s.general.history.variables_open = false),
    )
}
