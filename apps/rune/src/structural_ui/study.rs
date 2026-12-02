use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use vibeshape_lightweighting::structural::{
    StructuralSettings, StudyMaterial, StudyResult, StudySettings,
};

use super::{FIELDS, read_material};
use crate::{Editor, button, editor_view::theme};

struct Variant {
    name: TextEdit,
    fields: [TextEdit; 4],
}

pub(super) struct StudyUi {
    pub(super) enabled: bool,
    targets: TextEdit,
    variants: Vec<Variant>,
    pub(super) result: Option<StudyResult>,
    pub(super) selected: Option<usize>,
}

impl Default for StudyUi {
    fn default() -> Self {
        Self {
            enabled: false,
            targets: TextEdit::new("0.8, 0.9, 1"),
            variants: Vec::new(),
            result: None,
            selected: None,
        }
    }
}

impl StudyUi {
    pub(super) fn clear_result(&mut self) {
        self.result = None;
        self.selected = None;
    }

    pub(super) fn settings(&self, analysis: StructuralSettings) -> Result<StudySettings, String> {
        let retained_mass_fractions = self
            .targets
            .text
            .split(',')
            .map(|target| {
                target
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|fraction| (0.1..=1.0).contains(fraction))
                    .ok_or("Enter retained mass fractions from 0.1 to 1, separated by commas.")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut materials = vec![StudyMaterial {
            id: "current".into(),
            name: "Current material".into(),
            material: analysis.material,
        }];
        for (index, variant) in self.variants.iter().enumerate() {
            materials.push(StudyMaterial {
                id: format!("alternative-{}", index + 1),
                name: variant.name.text.trim().to_owned(),
                material: read_material(&variant.fields)?,
            });
        }
        Ok(StudySettings {
            analysis,
            materials,
            retained_mass_fractions,
        })
    }
}

pub(super) fn inputs(ui: &super::StructuralUi) -> El {
    let palette = theme();
    let study = &ui.study;
    let enabled = ui.job.is_none();
    let mut group = col()
        .gap(5.0)
        .child(
            text("Retained mass fractions")
                .font(type_::LABEL)
                .color(palette.text_secondary),
        )
        .child(
            text_input(&study.targets, type_::BODY)
                .key("structural-study-targets")
                .label("Retained mass fractions")
                .single_line()
                .h(30.0)
                .w_full()
                .px(7.0)
                .fill(palette.bg)
                .color(palette.text)
                .on_edit(|state: &mut Editor| {
                    state.structural.changed();
                    &mut state.structural.study.targets
                }),
        )
        .child(
            text("Enter up to three fractions separated by commas.")
                .font(type_::LABEL)
                .color(palette.text_secondary),
        );

    for (index, variant) in study.variants.iter().enumerate() {
        group = group.child(
            row()
                .gap(4.0)
                .child(
                    text_input(&variant.name, type_::BODY)
                        .key(format!("structural-variant-name-{index}"))
                        .label("Alternative material name")
                        .single_line()
                        .h(30.0)
                        .grow(1.0)
                        .px(7.0)
                        .fill(palette.bg)
                        .color(palette.text)
                        .on_edit(move |state: &mut Editor| {
                            state.structural.changed();
                            &mut state.structural.study.variants[index].name
                        }),
                )
                .child(
                    button("structural-remove-material", "Remove", enabled)
                        .key(format!("structural-remove-material-{index}"))
                        .on_press(move |state: &mut Editor| {
                            state.structural.study.variants.remove(index);
                            state.structural.changed();
                        }),
                ),
        );
        for (field, label) in FIELDS[..4].iter().copied().enumerate() {
            group = group
                .child(text(label).font(type_::LABEL).color(palette.text_secondary))
                .child(
                    text_input(&variant.fields[field], type_::BODY)
                        .key(format!("structural-variant-{index}-{field}"))
                        .label(label)
                        .single_line()
                        .h(30.0)
                        .w_full()
                        .px(7.0)
                        .fill(palette.bg)
                        .color(palette.text)
                        .on_edit(move |state: &mut Editor| {
                            state.structural.changed();
                            &mut state.structural.study.variants[index].fields[field]
                        }),
                );
        }
    }
    group.child(
        button(
            "structural-add-material",
            "Add material variant",
            enabled && study.variants.len() < 2,
        )
        .on_press(|state: &mut Editor| {
            let ui = &mut state.structural;
            let number = ui.study.variants.len() + 2;
            ui.study.variants.push(Variant {
                name: TextEdit::new(format!("Material {number}")),
                fields: std::array::from_fn(|i| TextEdit::new(&ui.fields[i].text)),
            });
            ui.changed();
        }),
    )
}

pub(super) fn results(study: &StudyUi) -> Option<El> {
    let result = study.result.as_ref()?;
    let palette = theme();
    let mut group = col().gap(6.0).child(
        text(format!(
            "{} successful · {} failed",
            result.candidates.len(),
            result.failures.len()
        ))
        .role("status")
        .font(type_::LABEL)
        .color(palette.text),
    );
    for (index, candidate) in result.candidates.iter().enumerate() {
        let scenario = &candidate.scenario;
        let optimized = &candidate.result.optimized;
        let compliance = optimized
            .cases
            .iter()
            .map(|case| case.compliance_n_mm)
            .fold(0.0, f64::max);
        let selected = study.selected == Some(index);
        let pareto = if candidate.pareto { " · Pareto" } else { "" };
        let duplicate = if candidate.duplicate_of.is_some() {
            " · same geometry"
        } else {
            ""
        };
        group = group.child(
            col()
                .gap(4.0)
                .child(
                    text(format!(
                        "{} · {:.0}% retained target{pareto}{duplicate}",
                        scenario.material_name,
                        scenario.retained_mass_fraction * 100.0
                    ))
                    .font(type_::LABEL)
                    .color(palette.text),
                )
                .child(
                    text(format!(
                        "{:.3} g · {:.5} N·mm worst case",
                        optimized.mass_kg * 1000.0,
                        compliance
                    ))
                    .font(type_::LABEL)
                    .color(palette.text_secondary),
                )
                .child(
                    button(
                        "structural-study-preview",
                        if selected {
                            "Previewing"
                        } else {
                            "Preview candidate"
                        },
                        !selected,
                    )
                    .key(format!("structural-study-preview-{index}"))
                    .on_press(move |state: &mut Editor| state.select_study_candidate(index)),
                ),
        );
    }
    for failure in &result.failures {
        group = group.child(
            text(format!(
                "{} · {:.0}% retained target\n{}",
                failure.scenario.material_name,
                failure.scenario.retained_mass_fraction * 100.0,
                failure.error.message,
            ))
            .font(type_::LABEL)
            .color(palette.text_secondary),
        );
    }
    Some(group)
}
