use crate::{
    Editor, button,
    editor_view::theme,
    files::{FileAction, file_button},
};
use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use serde_json::{Value, json};
use vibeshape_workbench::assembly::Assembly;

pub(super) struct Controls {
    pub active: bool,
    pub snapshot: Assembly,
    first: Option<u64>,
    second: Option<u64>,
    joint: Option<u64>,
    study: Option<u64>,
    motion: TextEdit,
    name: TextEdit,
    joint_type: usize,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            active: false,
            snapshot: Assembly::default(),
            first: None,
            second: None,
            joint: None,
            study: None,
            name: TextEdit::new(""),
            motion: TextEdit::new("10"),
            joint_type: 0,
        }
    }
}

const TYPES: [&str; 6] = [
    "rigid",
    "revolute",
    "slider",
    "cylindrical",
    "pin_slot",
    "ball",
];

impl Controls {
    pub fn update(&mut self, snapshot: Assembly) {
        let exists = |id: u64| {
            snapshot
                .components
                .iter()
                .flat_map(|c| &c.occurrences)
                .any(|o| o.id == id)
        };
        self.first = self.first.filter(|&id| exists(id));
        self.second = self.second.filter(|&id| exists(id));
        self.joint = self
            .joint
            .filter(|&id| snapshot.joints.iter().any(|j| j.id == id));
        self.study = self
            .study
            .filter(|&id| snapshot.studies.iter().any(|item| item.id == id));
        self.snapshot = snapshot;
    }
}

fn action(s: &Editor, key: &'static str, label: &str, id: &'static str, p: Option<Value>) -> El {
    button(key, label, !s.general.busy() && p.is_some()).on_press(move |s: &mut Editor| {
        if let Some(p) = &p {
            s.action(|s| s.run_general(id, p.to_string()));
        }
    })
}

pub(super) fn button_open(s: &Editor) -> El {
    button(
        "assembly-mode",
        if s.general.assembly.active {
            "Part Design"
        } else {
            "Assembly"
        },
        !s.general.busy(),
    )
    .on_press(|s: &mut Editor| {
        s.general.assembly.active = !s.general.assembly.active;
        if s.general.assembly.active {
            s.action(Editor::refresh_assembly);
        }
    })
}

pub(super) fn panel(s: &Editor) -> El {
    let c = &s.general.assembly;
    let t = theme();
    let enabled = !s.general.busy();
    let mut panel = col()
        .gap(6.)
        .padding(10.)
        .w_full()
        .child(text("Assembly").font(type_::TITLE).color(t.text))
        .child(button_open(s))
        .child(
            text_input(&c.name, type_::BODY)
                .key("assembly-name")
                .label("Component or study name")
                .single_line()
                .h(28.)
                .px(6.)
                .fill(t.bg)
                .color(t.text)
                .on_edit(|s: &mut Editor| &mut s.general.assembly.name),
        )
        .child(action(
            s,
            "create-component",
            "Create empty component",
            "component.create",
            (!c.name.text.trim().is_empty()).then(|| json!({"name":c.name.text.trim()})),
        ));
    if let Some(body) = s.general.names.get(s.general.body_index) {
        panel = panel.child(action(
            s,
            "component-from-body",
            &format!("Make component from {body}"),
            "component.from_bodies",
            Some(json!({"bodies":[body]})),
        ));
    }
    for comp in &c.snapshot.components {
        if comp.id == 0 {
            continue;
        }
        panel = panel.child(text(&comp.name).font(type_::BODY).color(t.text));
        for occ in &comp.occurrences {
            let id = occ.id;
            let name = if occ.grounded {
                format!("{} · Grounded", occ.name)
            } else {
                occ.name.clone()
            };
            panel = panel.child(
                row()
                    .gap(4.)
                    .child(
                        text(name)
                            .font(type_::LABEL)
                            .color(t.text_secondary)
                            .grow(1.),
                    )
                    .child(
                        button("occ-a", "A", enabled)
                            .key(format!("occ-a-{id}"))
                            .label(format!("Select {} as first occurrence", occ.name))
                            .checked(c.first == Some(id))
                            .on_press(move |s: &mut Editor| s.general.assembly.first = Some(id)),
                    )
                    .child(
                        button("occ-b", "B", enabled)
                            .key(format!("occ-b-{id}"))
                            .label(format!("Select {} as second occurrence", occ.name))
                            .checked(c.second == Some(id))
                            .on_press(move |s: &mut Editor| s.general.assembly.second = Some(id)),
                    ),
            );
        }
    }
    if let Some(id) = c.first {
        panel = panel.child(
            row()
                .gap(4.)
                .child(action(
                    s,
                    "occ-ground",
                    "Toggle ground",
                    "occurrence.ground",
                    Some(json!({"occurrence":id})),
                ))
                .child(action(
                    s,
                    "occ-copy",
                    "Duplicate",
                    "occurrence.copy",
                    Some(json!({"occurrence":id})),
                )),
        );
    }
    if let (Some(a), Some(b)) = (c.first, c.second)
        && a != b
    {
        panel = panel.child(
            row()
                .gap(4.)
                .child(
                    button("joint-type", TYPES[c.joint_type], enabled)
                        .label("Joint type")
                        .on_press(|s: &mut Editor| {
                            let c = &mut s.general.assembly;
                            c.joint_type = (c.joint_type + 1) % TYPES.len();
                        }),
                )
                .child(action(
                    s,
                    "create-joint",
                    "Create as-built joint",
                    "joint.as_built",
                    Some(json!({"type":TYPES[c.joint_type],"a":a,"b":b})),
                )),
        );
    }
    for j in &c.snapshot.joints {
        let id = j.id;
        panel = panel.child(
            button("select-joint", &j.name, enabled)
                .key(format!("joint-{id}"))
                .checked(c.joint == Some(id))
                .on_press(move |s: &mut Editor| s.general.assembly.joint = Some(id)),
        );
    }
    if c.joint.is_some() || !c.snapshot.studies.is_empty() {
        panel = panel.child(
            text_input(&c.motion, type_::BODY)
                .key("drive-value")
                .label("Drive value or study step")
                .single_line()
                .h(28.)
                .px(6.)
                .fill(t.bg)
                .color(t.text)
                .on_edit(|s: &mut Editor| &mut s.general.assembly.motion),
        );
    }
    if let Some(id) = c.joint {
        let value = c
            .motion
            .text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite());
        panel=panel.child(action(s,"drive-joint","Drive joint","joint.drive",value.map(|v|json!({"joint":id,"value":v}))))
            .child(action(s,"new-motion-study","Create motion study","motion.study",
                value.filter(|_|!c.name.text.trim().is_empty()).map(|v|json!({"name":c.name.text.trim(),"steps":100,"keys":[{"joint":id,"points":[[0,0],[100,v]]}]}))));
    }
    for study in &c.snapshot.studies {
        let id = study.id;
        panel = panel.child(
            button("select-study", &study.name, enabled)
                .key(format!("study-{id}"))
                .checked(c.study == Some(id))
                .on_press(move |s: &mut Editor| s.general.assembly.study = Some(id)),
        );
    }
    if let Some(id) = c.study {
        panel = panel.child(action(
            s,
            "play-step",
            "Go to study step",
            "motion.play",
            c.motion
                .text
                .trim()
                .parse::<u32>()
                .ok()
                .map(|step| json!({"study":id,"step":step})),
        ));
    }
    panel = panel.child(action(
        s,
        "check-interference",
        "Check interference",
        "inspect.interference",
        Some(json!({})),
    ));
    if !c.snapshot.rows.is_empty() {
        panel = panel.child(text("Bill of materials").font(type_::TITLE).color(t.text));
        for row in &c.snapshot.rows {
            panel = panel.child(
                text(format!("{} × {}", row.count, row.definition))
                    .font(type_::BODY)
                    .color(t.text),
            );
        }
        panel = panel.child(file_button(
            "export-bom",
            FileAction::Bom,
            enabled && !s.file_busy,
        ));
    }
    if !s.general.response.is_empty() {
        panel = panel.child(
            text(s.general.response.chars().take(1200).collect::<String>())
                .role("status")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    panel
}

pub(super) fn write_csv(data: &Assembly, w: &mut dyn std::io::Write) -> std::io::Result<()> {
    fn esc(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    writeln!(w, "Part number,Component,Quantity,Material\r")?;
    for row in &data.rows {
        writeln!(
            w,
            "{},{},{},{}\r",
            esc(&row.part_number),
            esc(&row.definition),
            row.count,
            esc(&row.material)
        )?;
    }
    Ok(())
}
