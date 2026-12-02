mod algorithm;
mod fdm;
mod print;
mod study;
mod worker;

use rune::{
    El, FileDialogOptions, FileHandle, TextEdit, Tx, col, row, text, text_input, tok::type_,
};
use vibeshape_geometry::{ExportFormat, Triangle};
use vibeshape_lightweighting::{
    TriangleMesh,
    structural::{
        StructuralLoad, StructuralLoadCase, StructuralMaterial, StructuralObjective,
        StructuralRegion, StructuralResult, StructuralSettings, StructuralTermination,
    },
};

use crate::{Editor, button, files::FileAction};
use worker::{Job, Request, Response};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PickRole {
    Support,
    Load,
    Preserve,
}

impl PickRole {
    const ALL: [Self; 3] = [Self::Support, Self::Load, Self::Preserve];

    fn index(self) -> usize {
        match self {
            Self::Support => 0,
            Self::Load => 1,
            Self::Preserve => 2,
        }
    }

    fn picker_label(self, active: bool) -> &'static str {
        match (self, active) {
            (Self::Support, false) => "Select clamp face",
            (Self::Load, false) => "Select load face",
            (Self::Preserve, false) => "Select preserve face",
            (Self::Support, true) => "Cancel clamp selection",
            (Self::Load, true) => "Cancel load selection",
            (Self::Preserve, true) => "Cancel preserve selection",
        }
    }
}

pub(super) struct Preview {
    pub triangles: Vec<Triangle>,
    result: StructuralResult,
}

enum Pending {
    Print(vibeshape_derived::print_study::Selection),
    Analyze,
    Study,
    Export(FileHandle, ExportFormat),
}

pub(super) struct StructuralUi {
    fields: [TextEdit; 13],
    picks: [Vec<u32>; 3],
    pick: Option<PickRole>,
    retain_target: bool,
    show_materials: bool,
    study: study::StudyUi,
    print: print::Controls,
    fdm: fdm::FdmUi,
    algorithm: algorithm::AlgorithmUi,
    generation: u64,
    preview: Option<Preview>,
    pending: Option<Pending>,
    job: Option<Job>,
}

impl Default for StructuralUi {
    fn default() -> Self {
        Self {
            fields: [
                "2500", "0.35", "45", "1240", "2", "2", "1", "6", "0", "0", "-10", "0.8", "1",
            ]
            .map(TextEdit::new),
            picks: Default::default(),
            pick: None,
            retain_target: false,
            show_materials: false,
            study: Default::default(),
            print: Default::default(),
            fdm: Default::default(),
            algorithm: Default::default(),
            generation: 0,
            preview: None,
            pending: None,
            job: None,
        }
    }
}

impl StructuralUi {
    pub fn invalidate(&mut self) {
        self.changed();
        self.pick = None;
        self.picks.iter_mut().for_each(Vec::clear);
        self.print.clear_picks();
    }

    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.job.take();
        self.pending.take();
    }

    fn changed(&mut self) {
        self.cancel();
        self.preview = None;
        self.study.clear_result();
        self.print.result = None;
    }

    pub fn current(&self) -> Option<&Preview> {
        self.preview.as_ref().filter(|_| self.pick.is_none())
    }

    pub fn cancel_pick(&mut self) -> bool {
        self.pick.take().is_some()
    }

    pub fn pick_role(&self) -> Option<PickRole> {
        self.pick
    }

    pub fn selected_triangles(&self, role: PickRole) -> &[u32] {
        &self.picks[role.index()]
    }

    pub fn accept_design_face(&mut self, face: u32, triangles: Vec<u32>) -> Result<(), String> {
        if self.print.enabled {
            match self.pick {
                Some(PickRole::Support) => {
                    self.print.bed = Some(face);
                    self.picks[PickRole::Support.index()].clear();
                }
                Some(PickRole::Preserve) => {
                    self.print.preserved.insert(face);
                }
                _ => return Err("Select a bed or preserved face first.".into()),
            }
        }
        self.accept_face(triangles)
    }

    pub fn viewport_triangles(&self) -> Option<&[Triangle]> {
        if self.print.enabled && self.pick.is_none() {
            return self
                .print
                .valid_result(self)
                .map(|p| p.stage.triangles.as_slice());
        }
        self.current().map(|p| p.triangles.as_slice())
    }

    pub fn accept_face(&mut self, triangles: Vec<u32>) -> Result<(), String> {
        let role = self.pick.ok_or("Choose a face selection role first.")?;
        if triangles.is_empty() {
            return Err("Select a face on the analysis body.".into());
        }
        self.changed();
        let selection = &mut self.picks[role.index()];
        selection.extend(triangles);
        selection.sort_unstable();
        selection.dedup();
        self.pick = None;
        Ok(())
    }

    fn settings(&self) -> Result<StructuralSettings, String> {
        let number = |index: usize| read_number(&self.fields[index], FIELDS[index]);
        let face = |role: PickRole, depth_mm| StructuralRegion::Surface {
            triangle_indices: self.selected_triangles(role).to_vec(),
            depth_mm,
        };
        let iterations = self.fields[7]
            .text
            .trim()
            .parse::<usize>()
            .map_err(|_| "Enter a nonnegative whole number of search iterations.")?;
        if self.selected_triangles(PickRole::Support).is_empty()
            || self.selected_triangles(PickRole::Load).is_empty()
        {
            return Err("Select at least one clamp face and one load face.".into());
        }
        let preserve_regions = if self.selected_triangles(PickRole::Preserve).is_empty() {
            Vec::new()
        } else {
            vec![face(PickRole::Preserve, number(12)?)]
        };
        let objective = if self.retain_target && !self.study.enabled {
            StructuralObjective::MaximizeStiffness {
                retained_mass_fraction: number(11)?,
            }
        } else {
            StructuralObjective::MinimizeMass
        };
        Ok(StructuralSettings {
            material: read_material(&self.fields[..4])?,
            cell_size_mm: number(4)?,
            safety_factor: number(5)?,
            max_displacement_mm: number(6)?,
            max_iterations: iterations,
            supports: vec![face(PickRole::Support, 1e-9)],
            load_cases: vec![StructuralLoadCase {
                name: "Applied load".into(),
                loads: vec![StructuralLoad {
                    region: face(PickRole::Load, 1e-9),
                    force_n: [number(8)?, number(9)?, number(10)?],
                }],
            }],
            preserve_regions,
            obstacle_regions: Vec::new(),
            objective,
            relative_performance: None,
            fdm: self.fdm.settings(self.study.enabled)?,
            algorithm: self.algorithm.settings(objective, self.study.enabled)?,
            voxel_grid_origin_mm: None,
            include_voxel_grid: false,
        })
    }
}

fn read_number(field: &TextEdit, label: &str) -> Result<f64, String> {
    field
        .text
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("Enter a finite number for {label}."))
}

fn read_material(fields: &[TextEdit]) -> Result<StructuralMaterial, String> {
    let number = |index: usize| read_number(&fields[index], FIELDS[index]);
    Ok(StructuralMaterial {
        young_modulus_mpa: number(0)?,
        poisson_ratio: number(1)?,
        yield_strength_mpa: number(2)?,
        density_kg_m3: number(3)?,
    })
}

impl Editor {
    fn structural_analyze(&mut self) -> Result<(), String> {
        if self.structural.job.is_some() || self.general.busy() {
            return Ok(());
        }
        let settings = self.structural.settings()?;
        let (triangles, _) = self
            .structural_source()
            .ok_or("Select a solid body to analyze.")?;
        let mesh = TriangleMesh::from_triangles(triangles).map_err(|error| error.to_string())?;
        let (request, pending) = if self.structural.study.enabled {
            let settings = self.structural.study.settings(settings)?;
            (Request::Study { mesh, settings }, Pending::Study)
        } else {
            (Request::Analyze { mesh, settings }, Pending::Analyze)
        };
        self.structural.changed();
        self.structural.pick = None;
        self.start_structural_job(request, pending)
    }

    fn start_structural_job(&mut self, request: Request, pending: Pending) -> Result<(), String> {
        let app = self.handle.clone().ok_or("The editor is still starting.")?;
        self.structural.generation = self.structural.generation.wrapping_add(1);
        let job = Job::start(app, self.structural.generation, request)?;
        self.structural.job = Some(job);
        self.structural.pending = Some(pending);
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.message.clear();
        Ok(())
    }

    fn finish_structural(&mut self, generation: u64, response: Result<Response, String>) {
        if generation != self.structural.generation {
            return;
        }
        self.structural.job.take();
        let pending = self.structural.pending.take();
        match (pending, response) {
            (Some(Pending::Print(selection)), Ok(Response::Print(result))) => {
                self.structural.print.result = Some((selection, result));
                self.preview_revision = self.preview_revision.wrapping_add(1);
            }
            (Some(Pending::Analyze), Ok(Response::Analysis(result))) => {
                self.show_structural_result(*result);
            }
            (Some(Pending::Study), Ok(Response::Study(result))) => {
                let preferred = result
                    .candidates
                    .iter()
                    .position(|candidate| candidate.pareto && candidate.result.improved())
                    .or_else(|| (!result.candidates.is_empty()).then_some(0));
                self.structural.study.result = Some(*result);
                if let Some(index) = preferred {
                    self.select_study_candidate(index);
                }
            }
            (Some(Pending::Export(handle, format)), Ok(Response::Export(bytes))) => {
                self.action(|state| {
                    FileAction::Export(format).write_worker_bytes(state, handle, bytes)
                });
            }
            (_, Err(error)) => self.message = error,
            _ => self.message = "Structural worker returned an unexpected response.".into(),
        }
    }

    fn show_structural_result(&mut self, result: StructuralResult) {
        let triangles = result
            .mesh
            .triangles
            .iter()
            .map(|triangle| triangle.map(|index| result.mesh.vertices[index as usize]))
            .collect();
        self.structural.preview = Some(Preview { triangles, result });
        self.preview_revision = self.preview_revision.wrapping_add(1);
    }

    fn select_study_candidate(&mut self, index: usize) {
        let study = &mut self.structural.study;
        if let Some(candidate) = study
            .result
            .as_ref()
            .and_then(|result| result.candidates.get(index))
        {
            let result = candidate.result.clone();
            study.selected = Some(index);
            self.show_structural_result(result);
        }
    }
}

const FIELDS: [&str; 13] = [
    "Young’s modulus (MPa)",
    "Poisson ratio",
    "Yield stress (MPa)",
    "Density (kg/m³)",
    "Analysis cell size (mm)",
    "Minimum safety factor",
    "Maximum displacement (mm)",
    "Search iterations",
    "Force X (N)",
    "Force Y (N)",
    "Force Z (N)",
    "Retained mass fraction",
    "Preservation depth (mm)",
];

fn material_control(s: &Editor, printed_only: bool) -> El {
    let ui = &s.structural;
    let presets = vibeshape_derived::materials::presets();
    let current = read_material(&ui.fields[..4]).ok();
    let name = presets
        .iter()
        .find(|p| Some(p.material) == current && (!printed_only || p.category == "printed-plastic"))
        .map_or("Custom", |p| p.reference_name.as_str());
    let mut group = col()
        .gap(4.)
        .child(
            text("Material preset")
                .font(type_::LABEL)
                .color(crate::editor_view::theme().text_secondary),
        )
        .child(
            button("analysis-material", name, ui.job.is_none())
                .expanded(ui.show_materials)
                .on_press(|s: &mut Editor| {
                    s.structural.show_materials = !s.structural.show_materials
                }),
        );
    if ui.show_materials {
        for preset in presets
            .iter()
            .filter(|p| !printed_only || p.category == "printed-plastic")
        {
            let m = preset.material;
            group = group.child(
                button("analysis-material-option", &preset.reference_name, true)
                .key(format!("analysis-material-{}",preset.id))
                .on_press(move |s: &mut Editor| {
                    let ui = &mut s.structural;
                    for (field, val) in ui.fields.iter_mut().zip([
                        m.young_modulus_mpa,
                        m.poisson_ratio,
                        m.yield_strength_mpa,
                        m.density_kg_m3,
                    ]) {
                        *field = TextEdit::new(val.to_string());
                    }
                    ui.show_materials = false;
                    ui.changed();
                }),
            );
        }
    }
    group
}

pub(super) fn panel(s: &Editor) -> El {
    let palette = crate::editor_view::theme();
    let ui = &s.structural;
    if ui.print.enabled {
        return print::panel(s);
    }
    let available = s.structural_source().is_some() && !s.general.busy();
    let mut panel = col()
        .w(250.0)
        .padding(12.0)
        .gap(7.0)
        .fill(palette.card)
        .child(
            text(if ui.study.enabled {
                "Generative study"
            } else {
                "Structural analysis"
            })
            .font(type_::TITLE)
            .color(palette.text),
        );
    if let Some((_, name)) = s.structural_source() {
        panel = panel.child(text(name).font(type_::LABEL).color(palette.text_secondary));
    } else {
        return panel.child(
            text("Select a solid body to analyze.")
                .font(type_::BODY)
                .color(palette.text_secondary),
        );
    }
    panel = panel.child(
        button(
            "structural-study-toggle",
            if ui.study.enabled {
                "Back to structural analysis"
            } else {
                "Open generative study"
            },
            ui.job.is_none(),
        )
        .on_press(|state: &mut Editor| {
            state.structural.study.enabled = !state.structural.study.enabled;
            state.structural.changed();
        }),
    );
    panel = panel.child(material_control(s, false));
    if !ui.study.enabled {
        panel = panel.child(
            button(
                "structural-print-mode",
                "Optimize for printing",
                ui.job.is_none(),
            )
            .on_press(|s: &mut Editor| {
                s.structural.invalidate();
                s.structural.print.enabled = true;
                let cell = print::suggested_cell(
                    s.structural_source()
                        .map(|(tris, _)| tris)
                        .unwrap_or_default(),
                );
                s.structural.print.use_cell(cell);
            }),
        );
    }
    for role in PickRole::ALL {
        let active = ui.pick == Some(role);
        let count = ui.selected_triangles(role).len();
        let key = match role {
            PickRole::Support => "structural-clamp",
            PickRole::Load => "structural-load",
            PickRole::Preserve => "structural-preserve",
        };
        let title = role.picker_label(active);
        let mut line =
            row()
                .gap(4.0)
                .child(button(key, title, available && ui.job.is_none()).on_press(
                    move |s: &mut Editor| {
                        s.structural.pick = (!active).then_some(role);
                        s.preview_revision = s.preview_revision.wrapping_add(1);
                    },
                ));
        if count > 0 {
            let clear_key = match role {
                PickRole::Support => "structural-clear-clamp",
                PickRole::Load => "structural-clear-load",
                PickRole::Preserve => "structural-clear-preserve",
            };
            line = line.child(button(clear_key, "Clear", ui.job.is_none()).on_press(
                move |s: &mut Editor| {
                    s.structural.picks[role.index()].clear();
                    s.structural.changed();
                },
            ));
        }
        panel = panel.child(line);
        if count > 0 {
            panel = panel.child(
                text(format!("{count} source triangles"))
                    .font(type_::LABEL)
                    .color(palette.text_secondary),
            );
        }
    }
    if ui.pick.is_some() {
        panel = panel.child(
            text("Click an exterior face of the selected body.")
                .role("status")
                .font(type_::BODY)
                .color(palette.text),
        );
    }
    if let Some(pending) = &ui.pending {
        let status = match pending {
            Pending::Print(_) => "Verifying the optimized solid…",
            Pending::Analyze => "Analyzing geometry and load cases…",
            Pending::Study => "Solving material and retained-mass variants…",
            Pending::Export(..) => "Preparing mesh export…",
        };
        return panel
            .child(
                text(status)
                    .role("status")
                    .font(type_::BODY)
                    .color(palette.text),
            )
            .child(
                button("structural-cancel", "Cancel", true).on_press(|s: &mut Editor| {
                    s.structural.cancel();
                    s.message = "Structural job cancelled.".into();
                }),
            );
    }
    let supports = !ui.selected_triangles(PickRole::Support).is_empty();
    let loads = !ui.selected_triangles(PickRole::Load).is_empty();
    panel = panel.child(
        button(
            "structural-analyze",
            if ui.study.enabled {
                "Run study"
            } else {
                "Analyze"
            },
            available && supports && loads && ui.pick.is_none(),
        )
        .on_press(|s: &mut Editor| s.action(Editor::structural_analyze)),
    );
    if !supports || !loads {
        panel = panel.child(
            text("Choose clamp and load faces to analyze.")
                .font(type_::LABEL)
                .color(palette.text_secondary),
        );
    }
    if let Some(preview) = ui.current() {
        panel = panel
            .child(export_button(
                "structural-3mf",
                "Export 3MF",
                ExportFormat::ThreeMf,
                !s.file_busy,
            ))
            .child(export_button(
                "structural-stl",
                "Export STL",
                ExportFormat::Stl,
                !s.file_busy,
            ));
        let result = &preview.result;
        let optimized = &result.optimized;
        let termination = match result.termination {
            StructuralTermination::TargetMassReached => "Target mass reached",
            StructuralTermination::NoRemovableCells => "No removable cells",
            StructuralTermination::ConstraintsOrTopology => {
                "Constrained by topology or analysis limits"
            }
            StructuralTermination::IterationLimit => "Search iteration limit reached",
        };
        let removed = 100.0 * (1.0 - optimized.volume_mm3 / result.baseline.volume_mm3);
        panel = panel.child(
            text(format!(
                "{termination}\nAnalyzed volume {:.3} → {:.3} mm³ ({removed:.2}% removed)\nMass {:.3} → {:.3} g",
                result.baseline.volume_mm3, optimized.volume_mm3,
                result.baseline.mass_kg * 1000.0, optimized.mass_kg * 1000.0,
            ))
            .role("status")
            .font(type_::LABEL)
            .color(palette.text),
        );
        if let Some(evidence) = &result.fdm {
            panel = panel.child(fdm::results(evidence));
        }
        if let Some(evidence) = &result.algorithm {
            panel = panel.child(algorithm::results(evidence));
        }
        for (baseline, case) in result.baseline.cases.iter().zip(&optimized.cases) {
            panel = panel.child(text(format!("{}\nStress {:.3} → {:.3} MPa\nDisplacement {:.4} → {:.4} mm\nSafety factor {:.2} · {:.5} N·mm compliance",
                case.name, baseline.max_von_mises_mpa, case.max_von_mises_mpa,
                baseline.max_displacement_mm, case.max_displacement_mm, case.safety_factor, case.compliance_n_mm))
                .font(type_::LABEL).color(palette.text));
        }
        for warning in &result.warnings {
            panel = panel.child(
                text(warning)
                    .font(type_::LABEL)
                    .color(palette.text_secondary),
            );
        }
    }
    if let Some(results) = study::results(&ui.study) {
        panel = panel.child(results);
    }
    let objective = if ui.retain_target {
        "Stiffness at target mass"
    } else {
        "Minimize mass"
    };
    if !ui.study.enabled {
        panel = panel.child(
            button("structural-objective", objective, ui.job.is_none()).on_press(
                |s: &mut Editor| {
                    s.structural.retain_target = !s.structural.retain_target;
                    s.structural.changed();
                },
            ),
        );
    }
    for (index, label) in FIELDS.into_iter().enumerate() {
        if index == 11 && (!ui.retain_target || ui.study.enabled)
            || index == 12 && ui.selected_triangles(PickRole::Preserve).is_empty()
        {
            continue;
        }
        panel = panel
            .child(text(label).font(type_::LABEL).color(palette.text_secondary))
            .child(
                text_input(&ui.fields[index], type_::BODY)
                    .key(format!("structural-field-{index}"))
                    .label(label)
                    .single_line()
                    .h(30.0)
                    .w_full()
                    .px(7.0)
                    .fill(palette.bg)
                    .color(palette.text)
                    .on_edit(move |s: &mut Editor| {
                        s.structural.changed();
                        &mut s.structural.fields[index]
                    }),
            );
    }
    panel = panel
        .child(algorithm::controls(ui))
        .child(fdm::controls(ui));
    if ui.study.enabled {
        panel = panel.child(study::inputs(ui));
    }
    panel
}

fn export_button(
    key: &'static str,
    label: &'static str,
    format: ExportFormat,
    enabled: bool,
) -> El {
    let extension = if format == ExportFormat::Stl {
        "stl"
    } else {
        "3mf"
    };
    button(key, label, enabled).on_press_tx(move |state: &mut Editor, tx: &mut Tx| {
        if state.file_busy || state.structural.job.is_some() {
            return;
        }
        state.file_busy = true;
        let generation = state.structural.generation;
        let options = FileDialogOptions {
            title: label.into(),
            file_name: Some(format!("Structural preview.{extension}")),
            ..Default::default()
        }
        .filter(extension, &[extension]);
        tx.pick_save_file(options, move |state: &mut Editor, answer, _: &mut Tx| {
            state.file_busy = false;
            if state.structural.generation != generation {
                return;
            }
            match answer {
                Ok(Some(handle)) => state.action(|state| {
                    let preview = state
                        .structural
                        .current()
                        .ok_or("Analyze a body before exporting.")?;
                    let request = Request::Export {
                        mesh: preview.result.mesh.clone(),
                        cell_size_mm: preview.result.cell_size_mm,
                        stl: format == ExportFormat::Stl,
                    };
                    state.start_structural_job(request, Pending::Export(handle, format))
                }),
                Ok(None) => {}
                Err(error) => state.message = error.to_string(),
            }
        });
    })
}
