use std::collections::BTreeSet;

use rune::{El, FileDialogOptions, TextEdit, Tx, col, text, text_input, tok::type_};
use vibeshape_derived::{
    BodyTarget, ExportFormat,
    print_study::{PrintOptions, Selection, VerifiedPrint},
    structural::{RelativePerformance, SupportMode},
};
use vibeshape_geometry::Triangle;

use super::{Pending, PickRole, Request, StructuralUi, read_material, read_number};
use crate::{Editor, button, editor_view::theme, files::FileAction};

const LABELS: [&str; 6] = [
    "Cell size (mm)",
    "Minimum feature size (mm)",
    "Layer height (mm)",
    "Minimum stiffness (%)",
    "Minimum strength (%)",
    "Search iterations",
];

pub(super) struct Controls {
    pub enabled: bool,
    pub bed: Option<u32>,
    pub preserved: BTreeSet<u32>,
    pub result: Option<(Selection, Box<VerifiedPrint>)>,
    fields: [TextEdit; 6],
    support: SupportMode,
    advanced: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            enabled: false,
            bed: None,
            preserved: BTreeSet::new(),
            result: None,
            fields: ["2", "2", "0.2", "90", "90", "24"].map(TextEdit::new),
            support: SupportMode::Allowed,
            advanced: false,
        }
    }
}

impl Controls {
    pub fn clear_picks(&mut self) {
        self.bed = None;
        self.preserved.clear();
    }
    pub fn use_cell(&mut self, cell: f64) {
        self.fields[0] = TextEdit::new(cell.to_string());
        self.fields[1] = TextEdit::new(cell.max(0.8).to_string());
        self.fields[2] = TextEdit::new(cell.min(0.2).to_string());
    }
    fn options(&self, ui: &StructuralUi) -> Result<PrintOptions, String> {
        let number = |i: usize| read_number(&self.fields[i], LABELS[i]);
        Ok(PrintOptions {
            material: read_material(&ui.fields[..4])?,
            cell_size_mm: number(0)?,
            min_feature_size_mm: number(1)?,
            layer_height_mm: number(2)?,
            max_iterations: self.fields[5]
                .text
                .trim()
                .parse()
                .map_err(|_| "Enter a whole number of search iterations.")?,
            relative_performance: RelativePerformance {
                min_stiffness_fraction: number(3)? / 100.,
                min_strength_fraction: number(4)? / 100.,
            },
            support_mode: self.support,
        })
    }
    pub fn valid_result(&self, ui: &StructuralUi) -> Option<&VerifiedPrint> {
        let (selection, result) = self.result.as_ref()?;
        (self.bed == Some(selection.bed_face)
            && self.options(ui).ok().as_ref() == Some(&selection.options)
            && self
                .preserved
                .iter()
                .copied()
                .eq(selection.preserve_faces.iter().copied()))
        .then_some(result)
    }
}

pub(super) fn suggested_cell(tris: &[Triangle]) -> f64 {
    if tris.is_empty() {
        return 1.;
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let origin = tris[0][0];
    let mut six_volume = 0.;
    let mut twice_area = 0.;
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    for &[a, b, c] in tris {
        let normal = cross(sub(b, a), sub(c, a));
        let p = sub(a, origin);
        six_volume += p.iter().zip(normal).map(|(x, n)| x * n).sum::<f64>();
        twice_area += normal.iter().map(|n| n * n).sum::<f64>().sqrt();
        for p in [a, b, c] {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
    }
    let size = sub(max, min);
    let envelope = (size.into_iter().fold(0., f64::max) / 16.)
        .min(size.into_iter().fold(f64::INFINITY, f64::min) / 4.);
    let wall = six_volume.abs() / (6. * twice_area);
    let cell = if wall > 0. && wall.is_finite() {
        envelope.min(2f64.powf(wall.log2().ceil()))
    } else {
        envelope
    };
    2f64.powf(cell.log2().floor()).max(0.01)
}

impl Editor {
    fn run_print_study(&mut self) -> Result<(), String> {
        let ui = &self.structural;
        let i = self.general.body_index;
        let selection = Selection {
            body: BodyTarget {
                body: self.general.names.get(i).ok_or("Select a body.")?.clone(),
                feature: *self
                    .general
                    .body_features
                    .get(i)
                    .ok_or("Select an exact solid.")?,
            },
            bed_face: ui.print.bed.ok_or("Select a planar exterior print face.")?,
            preserve_faces: ui.print.preserved.iter().copied().collect(),
            options: ui.print.options(ui)?,
        };
        let request = Request::Print {
            archive: self
                .general
                .recovery
                .clone()
                .ok_or("The editable source is unavailable. Reopen the project.")?,
            fingerprint: self
                .general
                .fingerprint
                .ok_or("The saved geometry is unavailable.")?,
            source_revision: self.general.source_revision,
            selection: selection.clone(),
        };
        self.structural.changed();
        self.structural.pick = None;
        self.start_structural_job(request, Pending::Print(selection))
    }
}

pub(super) fn panel(s: &Editor) -> El {
    let ui = &s.structural;
    let controls = &ui.print;
    let t = theme();
    let idle = ui.job.is_none() && !s.general.busy();
    let mut panel = col()
        .role("region")
        .label("Optimize for 3D printing")
        .w_full()
        .gap(6.)
        .padding(10.)
        .fill(t.card)
        .child(
            text("Optimize for printing")
                .font(type_::TITLE)
                .color(t.text),
        )
        .child(
            button("print-study-back", "Back to structural analysis", true).on_press(
                |s: &mut Editor| {
                    s.structural.invalidate();
                    s.structural.print.enabled = false;
                },
            ),
        );
    if !s.general.active {
        return panel.child(
            button("print-study-editable", "Open template in Part Design", idle)
                .on_press(|s: &mut Editor| s.action(|s| s.continue_template(false))),
        );
    }
    if ui.job.is_some() {
        return panel
            .child(
                text("Solving four load cases and checking the exact solid…")
                    .role("status")
                    .font(type_::BODY)
                    .color(t.text),
            )
            .child(
                button("print-study-cancel", "Cancel", true)
                    .on_press(|s: &mut Editor| s.structural.cancel()),
            );
    }
    panel = panel.child(super::material_control(s, true));
    for (role, key, label) in [
        (
            PickRole::Support,
            "print-study-bed",
            "Select print bed face",
        ),
        (
            PickRole::Preserve,
            "print-study-preserve",
            "Add preserved face",
        ),
    ] {
        panel = panel.child(
            button(
                key,
                if ui.pick == Some(role) {
                    "Cancel face selection"
                } else {
                    label
                },
                idle,
            )
            .on_press(move |s: &mut Editor| {
                s.structural.pick = if s.structural.pick == Some(role) {
                    None
                } else {
                    Some(role)
                };
                s.preview_revision = s.preview_revision.wrapping_add(1);
            }),
        );
    }
    if let Some(bed) = controls.bed {
        panel = panel.child(
            text(format!(
                "Bed face {} · {} preserved",
                bed + 1,
                controls.preserved.len()
            ))
            .font(type_::LABEL)
            .color(t.text_secondary),
        );
    }
    if !controls.preserved.is_empty() {
        panel = panel.child(
            button("print-study-clear", "Clear preserved faces", idle).on_press(
                |s: &mut Editor| {
                    s.structural.print.preserved.clear();
                    s.structural.picks[PickRole::Preserve.index()].clear();
                    s.structural.changed();
                },
            ),
        );
    }
    panel = panel.child(
        button(
            "print-study-run",
            "Optimize and verify",
            idle && controls.bed.is_some() && ui.pick.is_none(),
        )
        .on_press(|s: &mut Editor| s.action(Editor::run_print_study)),
    );
    if let Some(result) = controls.valid_result(ui) {
        let stage = &result.stage;
        panel = panel
            .child(
                text(format!(
                    "Exact volume {:.2} → {:.2} mm³",
                    stage.source_volume_mm3, stage.volume_mm3
                ))
                .role("status")
                .font(type_::BODY)
                .color(t.text),
            )
            .child(
                text(format!(
                    "{} load cases verified · {} preserved faces",
                    result.verification.metrics.cases.len(),
                    stage.preserved_face_count
                ))
                .font(type_::LABEL)
                .color(t.text_secondary),
            )
            .child(
                button("print-study-apply", "Add optimized part", idle).on_press(
                    |s: &mut Editor| {
                        s.action(|s| {
                            let result = s
                                .structural
                                .print
                                .valid_result(&s.structural)
                                .ok_or("Run the current settings first.")?;
                            s.apply_verified_print(result.stage.clone())
                        })
                    },
                ),
            )
            .child(
                button(
                    "print-study-step",
                    "Save verified STEP",
                    idle && !s.file_busy,
                )
                .on_press_tx(|s: &mut Editor, tx: &mut Tx| {
                    let generation = s.structural.generation;
                    s.file_busy = true;
                    tx.pick_save_file(
                        FileDialogOptions {
                            title: "Save verified STEP".into(),
                            file_name: Some("Print-optimized.step".into()),
                            ..Default::default()
                        }
                        .filter("STEP", &["step", "stp"]),
                        move |s: &mut Editor, answer, _: &mut Tx| {
                            s.file_busy = false;
                            match answer {
                                Ok(Some(handle)) if generation == s.structural.generation => s
                                    .action(|s| {
                                        let bytes = s
                                            .structural
                                            .print
                                            .valid_result(&s.structural)
                                            .ok_or("Print settings changed.")?
                                            .stage
                                            .step_bytes()
                                            .to_vec();
                                        FileAction::Export(ExportFormat::Step)
                                            .write_worker_bytes(s, handle, bytes)
                                    }),
                                Err(e) => s.message = e.to_string(),
                                _ => {}
                            }
                        },
                    );
                }),
            );
    }
    panel = panel.child(
        button(
            "print-study-settings",
            "Advanced optimization settings",
            idle,
        )
        .expanded(controls.advanced)
        .on_press(|s: &mut Editor| s.structural.print.advanced = !s.structural.print.advanced),
    );
    if !controls.advanced {
        return panel;
    }
    for (i, label) in LABELS
        .into_iter()
        .chain(super::FIELDS[..4].iter().copied())
        .enumerate()
    {
        let field = if i < 6 {
            &controls.fields[i]
        } else {
            &ui.fields[i - 6]
        };
        panel = panel
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
            .child(
                text_input(field, type_::BODY)
                    .key(format!("print-study-field-{i}"))
                    .label(label)
                    .single_line()
                    .h(28.)
                    .px(6.)
                    .w_full()
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(move |s: &mut Editor| {
                        if i < 6 {
                            &mut s.structural.print.fields[i]
                        } else {
                            &mut s.structural.fields[i - 6]
                        }
                    }),
            );
    }
    panel.child(
        button(
            "print-study-support",
            if controls.support == SupportMode::Allowed {
                "Supports allowed"
            } else {
                "Supports forbidden"
            },
            idle,
        )
        .on_press(|s: &mut Editor| {
            s.structural.print.support = if s.structural.print.support == SupportMode::Allowed {
                SupportMode::Forbidden
            } else {
                SupportMode::Allowed
            };
            s.structural.changed();
        }),
    )
}
