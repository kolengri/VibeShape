use std::collections::{BTreeMap, BTreeSet};

use super::*;
use vibeshape_workbench::{
    customizer::{Dimension, Slider, Table},
    history::Variable,
};

#[derive(Default)]
pub(super) struct Controls {
    pub open: bool,
    pub values: BTreeMap<String, f64>,
    range: [TextEdit; 4],
    configuration: TextEdit,
}
impl Controls {
    pub fn select(&mut self, var: Option<&Variable>, table: &Table) {
        let slider = var.and_then(|v| table.get(&v.name));
        let current = var.and_then(|v| v.value).unwrap_or(1.0);
        let width = current.abs().max(1.0);
        self.range = [
            slider.map(|s| s.group.clone()).unwrap_or_default(),
            slider.map(|s| s.min).unwrap_or(current - width).to_string(),
            slider.map(|s| s.max).unwrap_or(current + width).to_string(),
            slider.map(|s| s.step).unwrap_or(width / 100.0).to_string(),
        ]
        .map(TextEdit::new);
    }
}
fn store(s: &mut Editor, table: &Table) -> Result<(), String> {
    let (cmd, p) = vibeshape_workbench::customizer::command(table);
    s.run_general(cmd, p.to_string())
}
fn configure(s: &mut Editor, remove: bool) -> Result<(), String> {
    let h = &s.general.history;
    let var = h
        .snapshot
        .variables
        .iter()
        .find(|v| Some(&v.name) == h.variable.as_ref())
        .ok_or("Choose a variable.")?;
    let dimension = var
        .dimension
        .ok_or("Choose a length, angle or scalar variable.")?;
    let mut table = h.snapshot.customizer.clone();
    if remove {
        table.remove(&var.name);
    } else {
        let [group, min, max, step] = &h.customizer.range;
        let number = |v: &TextEdit| {
            v.text
                .trim()
                .parse::<f64>()
                .map_err(|_| "Enter numeric slider limits and a step.")
        };
        let slider = Slider {
            dimension,
            group: group.text.trim().to_owned(),
            min: number(min)?,
            max: number(max)?,
            step: number(step)?,
            configurations: table
                .remove(&var.name)
                .map(|s| s.configurations)
                .unwrap_or_default(),
        };
        slider.validate().map_err(|e| e.to_string())?;
        table.insert(var.name.clone(), slider);
    }
    store(s, &table)
}

fn apply(s: &mut Editor, configuration: Option<&str>) -> Result<(), String> {
    let h = &s.general.history;
    let mut edits = Vec::new();
    for (name, slider) in &h.snapshot.customizer {
        let value = if let Some(config) = configuration {
            *slider
                .configurations
                .get(config)
                .ok_or_else(|| format!("{config} has no saved value for {name}."))?
        } else if let Some(value) = h.customizer.values.get(name) {
            *value
        } else {
            continue;
        };
        if !slider.contains(value) {
            return Err(format!("{name} is outside the configured range."));
        }
        edits.push((
            "parameters.change".into(),
            json!({"name":name,"expression":slider.dimension.literal(value)}).to_string(),
        ));
    }
    s.edit_features(edits)
}
fn save_config(s: &mut Editor, remove: bool) -> Result<(), String> {
    let h = &s.general.history;
    let config = h.customizer.configuration.text.trim();
    if config.is_empty() || config.chars().count() > 80 {
        return Err("Use a configuration name of 1–80 characters.".into());
    }
    let mut table = h.snapshot.customizer.clone();
    for (name, slider) in &mut table {
        if remove {
            slider.configurations.remove(config);
        } else {
            let value = h
                .snapshot
                .variables
                .iter()
                .find(|v| v.name == *name)
                .and_then(|v| v.value)
                .ok_or_else(|| format!("{name} has no evaluated value."))?;
            if !slider.contains(value) {
                return Err(format!("{name} is outside the configured range."));
            }
            slider.configurations.insert(config.into(), value);
            slider.validate().map_err(|e| e.to_string())?;
        }
    }
    store(s, &table)
}

pub(super) fn panel(s: &Editor) -> El {
    let h = &s.general.history;
    let c = &h.customizer;
    let table = &h.snapshot.customizer;
    let ready = !s.general.busy();
    let mut p = col().gap(4.);
    let mut sliders: Vec<_> = table.iter().collect();
    sliders.sort_by(|(a, x), (b, y)| (&x.group, a).cmp(&(&y.group, b)));
    let mut previous = "";
    let kit = crate::editor_view::widget_kit();
    for (name, slider) in sliders {
        if slider.group != previous && !slider.group.is_empty() {
            p = p.child(caption(&slider.group));
        }
        previous = &slider.group;
        let Some(value) = c.values.get(name).copied().or_else(|| {
            h.snapshot
                .variables
                .iter()
                .find(|v| v.name == *name)
                .and_then(|v| v.value)
        }) else {
            continue;
        };
        let (min, max, step) = (slider.min, slider.max, slider.step);
        let name = name.clone();
        let position = ((value - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let label = format!("{name} · {}", slider.dimension.literal(value));
        p = p.child(
            rune_kit::Slider::new(format!("slider-{name}"), position)
                .label(label)
                .step((step / (max - min)).min(1.0) as f32)
                .disabled(!ready)
                .on_change(move |s: &mut Editor, t, _| {
                    let v =
                        ((f64::from(t) * (max - min) / step).round() * step + min).clamp(min, max);
                    s.general.history.customizer.values.insert(name.clone(), v);
                })
                .build(&kit),
        );
    }
    if !table.is_empty() {
        p = p.child(
            button(
                "slider-apply",
                "Apply values",
                ready && !c.values.is_empty(),
            )
            .on_press(|s: &mut Editor| s.action(|s| apply(s, None))),
        );
        let names: BTreeSet<_> = table
            .values()
            .flat_map(|slider| slider.configurations.keys())
            .collect();
        for config in names {
            let config = config.clone();
            p = p.child(
                button("saved-configuration", &config, ready)
                    .key(format!("configuration-{config}"))
                    .on_press(move |s: &mut Editor| {
                        s.general.history.customizer.configuration = TextEdit::new(config.clone());
                    }),
            );
        }
        let config = c.configuration.text.trim().to_owned();
        let exists = table
            .values()
            .any(|slider| slider.configurations.contains_key(&config));
        p = p
            .child(
                input(&c.configuration, "Configuration name", "configuration-name")
                    .on_edit(|s: &mut Editor| &mut s.general.history.customizer.configuration),
            )
            .child(
                row()
                    .gap(3.)
                    .child(
                        button(
                            "config-save",
                            "Save current values",
                            ready && !config.is_empty() && c.values.is_empty(),
                        )
                        .on_press(|s: &mut Editor| s.action(|s| save_config(s, false))),
                    )
                    .child(
                        button("config-apply", "Apply configuration", ready && exists)
                            .on_press(move |s: &mut Editor| s.action(|s| apply(s, Some(&config)))),
                    ),
            )
            .child(
                button("config-remove", "Remove configuration", ready && exists)
                    .on_press(|s: &mut Editor| s.action(|s| save_config(s, true))),
            );
    }
    p = p.child(caption("Slider settings"));
    for var in h
        .snapshot
        .variables
        .iter()
        .filter(|v| v.dimension.is_some())
    {
        let name = var.name.clone();
        p = p.child(
            button("slider-select", &name, ready)
                .checked(h.variable.as_ref() == Some(&name))
                .key(format!("customizer-{name}"))
                .on_press(move |s: &mut Editor| s.general.history.select_variable(Some(&name))),
        );
    }
    if let Some(var) = h
        .snapshot
        .variables
        .iter()
        .find(|v| Some(&v.name) == h.variable.as_ref())
    {
        let unit = var.dimension.map(Dimension::unit).unwrap_or("");
        for (i, key) in ["Group", "Minimum", "Maximum", "Step"]
            .into_iter()
            .enumerate()
        {
            let label = if i > 0 && !unit.is_empty() {
                format!("{key} ({unit})")
            } else {
                key.into()
            };
            p = p.child(caption(&label)).child(
                input(&c.range[i], &label, format!("customizer-setting-{i}"))
                    .on_edit(move |s: &mut Editor| &mut s.general.history.customizer.range[i]),
            );
        }
        p = p
            .child(
                button("slider-save", "Save slider", ready)
                    .on_press(|s: &mut Editor| s.action(|s| configure(s, false))),
            )
            .child(
                button(
                    "slider-remove",
                    "Remove slider",
                    ready && table.contains_key(&var.name),
                )
                .on_press(|s: &mut Editor| s.action(|s| configure(s, true))),
            );
    }
    p.child(
        button("customizer-done", "Done", ready)
            .on_press(|s: &mut Editor| s.general.history.variables_open = false),
    )
}
