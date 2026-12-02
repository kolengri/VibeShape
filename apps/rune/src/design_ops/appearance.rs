use crate::{Editor, button};
use rune::{El, TextEdit, col, row};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
struct Finish {
    color: String,
    roughness: f64,
    metalness: f64,
    opacity: f64,
}

fn finishes() -> &'static BTreeMap<String, Finish> {
    static DATA: OnceLock<BTreeMap<String, Finish>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!(
            "../../../../packages/domain/src/part-appearance-presets.json"
        ))
        .expect("the built-in appearance catalog must be valid")
    })
}

fn appearance(body: &str, id: &str, finish: &Finish, color: &str) -> Value {
    let mut params = json!({"bodies":[body],"name":id,"color":color,"opacity":finish.opacity});
    if finish.opacity == 1.0 {
        params["pbr"] =
            json!({"roughness":finish.roughness,"metallic":finish.metalness,"dielectric_ior":1.5});
    }
    params
}

pub(super) fn custom_color(s: &Editor, body: &str, color: &str) -> Value {
    let preset = s
        .general
        .body_entries
        .iter()
        .find(|e| e.name == body)
        .and_then(|b| b.look_name.as_deref())
        .and_then(|id| finishes().get(id).map(|p| (id, p)));
    match preset {
        Some((id, finish)) => appearance(body, id, finish, color),
        None => {
            json!({"bodies":[body],"color":color,"pbr":{"metallic":0.0,"roughness":0.6,"dielectric_ior":1.5}})
        }
    }
}

pub(super) fn presets(s: &Editor) -> El {
    let target = s
        .general
        .ops
        .fields
        .first()
        .map(|f| f.text.as_str())
        .unwrap_or("");
    let entry = s.general.body_entries.iter().find(|e| e.name == target);
    let enabled = entry.is_some() && !s.general.busy();
    let mut panel = col().role("group").label("Visual material presets").gap(3.);
    let mut line = row().gap(3.);
    for (i, (id, preset)) in finishes().iter().enumerate() {
        let body = target.to_owned();
        let label = id
            .split('-')
            .map(|word| match word {
                "abs" => String::from("ABS"),
                word => {
                    let mut c = word.chars();
                    c.next()
                        .map(|v| v.to_ascii_uppercase().to_string() + c.as_str())
                        .unwrap_or_default()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        line = line.child(
            button("appearance-preset", &label, enabled)
                .key(format!("appearance-{id}"))
                .grow(1.)
                .checked(entry.and_then(|e| e.look_name.as_ref()) == Some(id))
                .on_press(move |s: &mut Editor| {
                    let params = appearance(&body, id, preset, &preset.color);
                    s.general.ops.fields[1] = TextEdit::new(&preset.color);
                    s.action(|s| {
                        s.edit_features(vec![("appearance.assign".into(), params.to_string())])
                    });
                }),
        );
        if i % 2 == 1 {
            panel = panel.child(line);
            line = row().gap(3.);
        }
    }
    let body = target.to_owned();
    panel.child(
        button(
            "clear-appearance",
            "Reset appearance",
            enabled && entry.and_then(|e| e.look_name.as_ref()).is_some(),
        )
        .on_press(move |s: &mut Editor| {
            s.general.ops.fields[1] = TextEdit::new("#a788b5");
            s.action(|s| {
                s.edit_features(vec![(
                    "appearance.assign".into(),
                    json!({"bodies":[body],"color":null}).to_string(),
                )])
            });
        }),
    )
}
