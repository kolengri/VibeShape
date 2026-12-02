use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use vibeshape_lightweighting::structural::{BuildDirection, FdmEvidence, FdmSettings, SupportMode};

use super::{StructuralUi, read_number};
use crate::{Editor, button, editor_view::theme};

pub(super) struct FdmUi {
    enabled: [bool; 2],
    direction: usize,
    support: SupportMode,
    fields: [TextEdit; 3],
}

impl Default for FdmUi {
    fn default() -> Self {
        Self {
            enabled: [false, true],
            direction: 4,
            support: SupportMode::Allowed,
            fields: ["1.2", "0.2", "45"].map(TextEdit::new),
        }
    }
}

const DIRECTIONS: [(BuildDirection, &str); 6] = [
    (BuildDirection::PositiveX, "Build +X"),
    (BuildDirection::NegativeX, "Build −X"),
    (BuildDirection::PositiveY, "Build +Y"),
    (BuildDirection::NegativeY, "Build −Y"),
    (BuildDirection::PositiveZ, "Build +Z"),
    (BuildDirection::NegativeZ, "Build −Z"),
];

const LABELS: [&str; 3] = [
    "Minimum feature size (mm)",
    "Layer height (mm)",
    "Maximum overhang from vertical (°)",
];

impl FdmUi {
    pub(super) fn settings(&self, study: bool) -> Result<Option<FdmSettings>, String> {
        if !self.enabled[usize::from(study)] {
            return Ok(None);
        }
        let number = |i: usize| read_number(&self.fields[i], LABELS[i]);
        Ok(Some(FdmSettings {
            build_direction: DIRECTIONS[self.direction].0,
            support_mode: self.support,
            min_feature_size_mm: number(0)?,
            layer_height_mm: number(1)?,
            max_overhang_angle_deg: number(2)?,
        }))
    }
}

pub(super) fn controls(ui: &StructuralUi) -> El {
    let palette = theme();
    let mode = usize::from(ui.study.enabled);
    let enabled = ui.fdm.enabled[mode];
    let idle = ui.job.is_none();
    let mut group = col().gap(5.0).child(
        button(
            "structural-fdm-policy",
            if enabled {
                "FDM policy on"
            } else {
                "FDM policy off"
            },
            idle,
        )
        .on_press(move |state: &mut Editor| {
            state.structural.fdm.enabled[mode] = !enabled;
            state.structural.changed();
        }),
    );
    if !enabled {
        return group;
    }
    group = group.child(
        row()
            .gap(4.0)
            .child(
                button("structural-fdm-axis", DIRECTIONS[ui.fdm.direction].1, idle).on_press(
                    |state: &mut Editor| {
                        let fdm = &mut state.structural.fdm;
                        fdm.direction = (fdm.direction + 1) % DIRECTIONS.len();
                        state.structural.changed();
                    },
                ),
            )
            .child(
                button(
                    "structural-fdm-support",
                    match ui.fdm.support {
                        SupportMode::Allowed => "Supports allowed",
                        SupportMode::Forbidden => "Without supports",
                    },
                    idle,
                )
                .on_press(|state: &mut Editor| {
                    let fdm = &mut state.structural.fdm;
                    fdm.support = match fdm.support {
                        SupportMode::Allowed => SupportMode::Forbidden,
                        SupportMode::Forbidden => SupportMode::Allowed,
                    };
                    state.structural.changed();
                }),
            ),
    );
    for (i, label) in LABELS.into_iter().enumerate() {
        group = group
            .child(text(label).font(type_::LABEL).color(palette.text_secondary))
            .child(
                text_input(&ui.fdm.fields[i], type_::BODY)
                    .key(format!("structural-fdm-field-{i}"))
                    .label(label)
                    .single_line()
                    .h(30.0)
                    .w_full()
                    .px(7.0)
                    .fill(palette.bg)
                    .color(palette.text)
                    .on_edit(move |state: &mut Editor| {
                        state.structural.changed();
                        &mut state.structural.fdm.fields[i]
                    }),
            );
    }
    group
}

pub(super) fn results(evidence: &FdmEvidence) -> El {
    let palette = theme();
    text(format!(
        "FDM minimum feature bound {:.3} mm\nEstimated support area {:.3} → {:.3} mm²",
        evidence.optimized.min_feature_size_bound_mm,
        evidence.baseline.unsupported_area_mm2,
        evidence.optimized.unsupported_area_mm2,
    ))
    .font(type_::LABEL)
    .color(palette.text)
}
