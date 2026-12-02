use rune::{El, TextEdit, col, row, text, text_input, tok::type_};
use vibeshape_lightweighting::{
    QuickCell,
    structural::{
        AdaptiveLatticeSettings, AlgorithmEvidence, GradingField, SimpSettings,
        StructuralAlgorithm, StructuralObjective,
    },
};

use super::{StructuralUi, read_number};
use crate::{Editor, button, editor_view::theme};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Greedy,
    Simp,
    Adaptive,
}

pub(super) struct AlgorithmUi {
    mode: Mode,
    fields: [TextEdit; 8],
    lattice: usize,
    grading: GradingField,
}

impl Default for AlgorithmUi {
    fn default() -> Self {
        Self {
            mode: Mode::Greedy,
            fields: ["0.8", "3", "3", "24", "4", "6", "0", "1"].map(TextEdit::new),
            lattice: 0,
            grading: GradingField::StrainEnergy,
        }
    }
}

const LABELS: [&str; 8] = [
    "SIMP retained fraction",
    "Sensitivity filter radius (mm)",
    "SIMP penalty",
    "Lattice period (mm)",
    "Minimum wall (mm)",
    "Maximum wall (mm)",
    "Exterior skin (mm)",
    "Grading gamma",
];

const LATTICES: [(QuickCell, &str); 3] = [
    (QuickCell::Gyroid, "Gyroid"),
    (QuickCell::SchwarzP, "Schwarz P"),
    (QuickCell::SchwarzD, "Schwarz D"),
];

impl AlgorithmUi {
    pub(super) fn settings(
        &self,
        objective: StructuralObjective,
        study: bool,
    ) -> Result<Option<StructuralAlgorithm>, String> {
        let number = |i: usize| read_number(&self.fields[i], LABELS[i]);
        Ok(match self.mode {
            Mode::Greedy => None,
            Mode::Simp => {
                let fraction = match objective {
                    StructuralObjective::MaximizeStiffness {
                        retained_mass_fraction,
                    } => retained_mass_fraction,
                    StructuralObjective::MinimizeMass if study => 0.8,
                    StructuralObjective::MinimizeMass => number(0)?,
                };
                Some(StructuralAlgorithm::Simp(SimpSettings {
                    volume_fraction: fraction,
                    filter_radius_mm: number(1)?,
                    penalty: number(2)?,
                }))
            }
            Mode::Adaptive => Some(StructuralAlgorithm::AdaptiveLattice(
                AdaptiveLatticeSettings {
                    lattice: LATTICES[self.lattice].0,
                    cell_period_mm: number(3)?,
                    min_wall_thickness_mm: number(4)?,
                    max_wall_thickness_mm: number(5)?,
                    skin_thickness_mm: number(6)?,
                    field: self.grading,
                    gamma: number(7)?,
                },
            )),
        })
    }
}

pub(super) fn controls(ui: &StructuralUi) -> El {
    let palette = theme();
    let method = &ui.algorithm;
    let idle = ui.job.is_none();
    let mut group = col().gap(5.0).child(
        text("Search method")
            .font(type_::LABEL)
            .color(palette.text_secondary),
    );
    let mut methods = row().gap(4.0);
    for (mode, key, label) in [
        (Mode::Greedy, "structural-method-greedy", "Greedy"),
        (Mode::Simp, "structural-method-simp", "SIMP"),
        (
            Mode::Adaptive,
            "structural-method-adaptive",
            "Adaptive lattice",
        ),
    ] {
        methods = methods.child(button(key, label, idle && mode != method.mode).on_press(
            move |state: &mut Editor| {
                state.structural.algorithm.mode = mode;
                state.structural.changed();
            },
        ));
    }
    group = group.child(methods);
    let inputs = match method.mode {
        Mode::Greedy => 0..0,
        Mode::Simp if ui.retain_target || ui.study.enabled => 1..3,
        Mode::Simp => 0..3,
        Mode::Adaptive => {
            group = group.child(
                row()
                    .gap(4.0)
                    .child(
                        button("structural-adaptive-cell", LATTICES[method.lattice].1, idle)
                            .on_press(|state: &mut Editor| {
                                let method = &mut state.structural.algorithm;
                                method.lattice = (method.lattice + 1) % LATTICES.len();
                                state.structural.changed();
                            }),
                    )
                    .child(
                        button(
                            "structural-adaptive-field",
                            match method.grading {
                                GradingField::StrainEnergy => "Strain energy",
                                GradingField::VonMises => "Von Mises",
                            },
                            idle,
                        )
                        .on_press(|state: &mut Editor| {
                            let method = &mut state.structural.algorithm;
                            method.grading = match method.grading {
                                GradingField::StrainEnergy => GradingField::VonMises,
                                GradingField::VonMises => GradingField::StrainEnergy,
                            };
                            state.structural.changed();
                        }),
                    ),
            );
            3..8
        }
    };
    for i in inputs {
        let label = LABELS[i];
        group = group
            .child(text(label).font(type_::LABEL).color(palette.text_secondary))
            .child(
                text_input(&method.fields[i], type_::BODY)
                    .key(format!("structural-algorithm-field-{i}"))
                    .label(label)
                    .single_line()
                    .h(30.0)
                    .w_full()
                    .px(7.0)
                    .fill(palette.bg)
                    .color(palette.text)
                    .on_edit(move |state: &mut Editor| {
                        state.structural.changed();
                        &mut state.structural.algorithm.fields[i]
                    }),
            );
    }
    group
}

pub(super) fn results(evidence: &AlgorithmEvidence) -> El {
    let palette = theme();
    let summary = match evidence {
        AlgorithmEvidence::Simp(evidence) => format!(
            "SIMP density iterations {} · max change {:.4}\n{}\nFull-solid cells {} · target {}",
            evidence.density_iterations,
            evidence.max_density_change,
            if evidence.converged {
                "Density converged"
            } else {
                "Density convergence not reached"
            },
            evidence.achieved_cell_count,
            evidence.target_cell_count,
        ),
        AlgorithmEvidence::AdaptiveLattice(evidence) => format!(
            "Adaptive lattice threshold passes {}\nRequested wall {:.3}–{:.3} mm · verified feature bound {:.3} mm",
            evidence.threshold_passes,
            evidence.requested_wall_min_mm,
            evidence.requested_wall_max_mm,
            evidence.minimum_feature_size_bound_mm,
        ),
    };
    text(summary).font(type_::LABEL).color(palette.text)
}
