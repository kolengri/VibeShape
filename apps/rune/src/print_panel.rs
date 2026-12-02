use rune::tok::type_;
use rune::{El, TextEdit, col, text, text_input};
use vibeshape_printing::{
    FinSettings, Mesh, PreparationSettings, PreparedPrint, PrinterProfile, ReadinessSettings,
    ReadinessStatus, Rotation, analyze_print_readiness, check_print_volume, prepare_print_meshes,
};

use crate::{
    Editor, button,
    files::{FileAction, file_button},
};
use vibeshape_printing::PrintExportFormat;

const LABELS: [&str; 9] = [
    "Bed width (mm)",
    "Bed depth (mm)",
    "Build height (mm)",
    "Bed margin (mm)",
    "X rotation (°)",
    "Y rotation (°)",
    "Z rotation (°)",
    "Minimum wall (mm)",
    "Overhang angle (°)",
];

pub(super) struct PrintPanel {
    fields: [TextEdit; 9],
    fins: bool,
    pub result: Option<PrintPreview>,
}

pub(super) struct PrintPreview {
    inputs: [f64; 9],
    fins: bool,
    pub placed: PreparedPrint,
    summary: String,
}

impl Default for PrintPanel {
    fn default() -> Self {
        Self {
            fields: ["250", "250", "250", "0", "0", "0", "0", "0.8", "45"].map(TextEdit::new),
            fins: false,
            result: None,
        }
    }
}

impl PrintPanel {
    pub(super) fn apply_build_volume(&mut self, values: [f64; 4]) {
        for (field, value) in self.fields.iter_mut().zip(values) {
            *field = TextEdit::new(value.to_string());
        }
        self.result = None;
    }

    fn inputs(&self) -> Result<[f64; 9], String> {
        let mut values = [0.0; 9];
        for ((target, field), label) in values.iter_mut().zip(&self.fields).zip(LABELS) {
            *target = field
                .text
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("{label} must be a number."))?;
            if !target.is_finite() {
                return Err(format!("{label} must be finite."));
            }
        }
        Ok(values)
    }

    pub fn current(&self) -> Option<&PrintPreview> {
        self.result
            .as_ref()
            .filter(|r| self.fins == r.fins && self.inputs() == Ok(r.inputs))
    }

    fn analyze(&mut self, model: &[Mesh<'_>], printer_name: &str) -> Result<(), String> {
        let inputs = self.inputs()?;
        let [
            width_mm,
            depth_mm,
            height_mm,
            margin_mm,
            x_deg,
            y_deg,
            z_deg,
            minimum_wall_mm,
            overhang_angle_deg,
        ] = inputs;
        let placed = prepare_print_meshes(
            model,
            PreparationSettings {
                rotation: Rotation {
                    x_deg,
                    y_deg,
                    z_deg,
                },
                fins: self.fins.then(FinSettings::default),
            },
        )
        .map_err(|e| e.to_string())?;
        let profile = PrinterProfile {
            name: printer_name.into(),
            width_mm,
            depth_mm,
            height_mm,
            margin_mm,
        };
        let fit = check_print_volume(&placed.meshes().collect::<Vec<_>>(), &profile)
            .map_err(|e| e.to_string())?;
        let analysis = analyze_print_readiness(
            &placed.body_meshes().collect::<Vec<_>>(),
            ReadinessSettings {
                minimum_wall_mm,
                overhang_angle_deg,
            },
        )
        .map_err(|e| e.to_string())?;
        let wall = analysis
            .bodies
            .iter()
            .filter_map(|b| b.minimum_thickness_mm)
            .reduce(f64::min)
            .map(|w| format!("{w:.2} mm"))
            .unwrap_or_else(|| "unknown".into());
        let overhang: f64 = analysis.bodies.iter().map(|b| b.overhang_area_mm2).sum();
        let readiness = match analysis.status {
            ReadinessStatus::NoFindings => "No sampled issues",
            ReadinessStatus::Warnings => "Review warnings",
            ReadinessStatus::Unknown => "Insufficient mesh evidence",
        };
        let summary = format!(
            "{}\n{}\nMinimum sampled wall: {wall}\nOverhang area: {overhang:.2} mm²\nGenerated fins: {}",
            if fit.fit.fits {
                "Fits the build volume"
            } else {
                "Exceeds the build volume"
            },
            readiness,
            placed.report.fin_count
        );
        self.result = Some(PrintPreview {
            inputs,
            fins: self.fins,
            placed,
            summary,
        });
        Ok(())
    }
}

impl Editor {
    fn prepare_print(&mut self) -> Result<(), String> {
        let meshes = if self.general.active {
            self.general
                .names
                .iter()
                .zip(&self.general.spans)
                .map(|(name, range)| Mesh {
                    name,
                    triangles: &self.general.triangles[range.clone()],
                })
                .collect::<Vec<_>>()
        } else {
            let solid = self
                .solid
                .as_ref()
                .ok_or("Build a solid before analyzing it.")?;
            vec![Mesh {
                name: "Body",
                triangles: solid.triangles(),
            }]
        };
        self.print
            .analyze(&meshes, &self.settings.preferences.printer_name)?;
        self.preview_revision = self.preview_revision.wrapping_add(1);
        self.message.clear();
        Ok(())
    }
}

pub(super) fn panel(s: &Editor) -> El {
    let t = crate::editor_view::theme();
    let mut panel = col()
        .w(250.0)
        .padding(12.0)
        .gap(5.0)
        .fill(t.card)
        .child(text("Print preparation").font(type_::TITLE).color(t.text));
    if s.print.current().is_some() {
        panel = panel.child(crate::slicer_ui::open_in_slicer(s));
    }
    for (i, label) in LABELS.into_iter().enumerate() {
        panel = panel
            .child(text(label).font(type_::LABEL).color(t.text_secondary))
            .child(
                text_input(&s.print.fields[i], type_::BODY)
                    .key(format!("print-field-{i}"))
                    .label(label)
                    .single_line()
                    .h(28.0)
                    .w_full()
                    .px(7.0)
                    .radius(4.0)
                    .fill(t.bg)
                    .color(t.text)
                    .on_edit(move |s: &mut Editor| &mut s.print.fields[i]),
            );
    }
    panel = panel
        .child(
            button(
                "fins",
                if s.print.fins {
                    "Disable fins"
                } else {
                    "Add breakaway fins"
                },
                true,
            )
            .on_press(|s: &mut Editor| s.print.fins = !s.print.fins),
        )
        .child(
            button(
                "prepare",
                "Analyze placed model",
                !s.active_triangles().is_empty(),
            )
            .on_press(|s: &mut Editor| s.action(Editor::prepare_print)),
        );
    if let Some(preview) = s.print.current() {
        panel = panel
            .child(
                text(&preview.summary)
                    .key("print-results")
                    .role("status")
                    .font(type_::LABEL)
                    .color(t.text),
            )
            .child(file_button(
                "placed-stl",
                FileAction::Prepared(PrintExportFormat::Stl),
                !s.file_busy,
            ))
            .child(file_button(
                "placed-3mf",
                FileAction::Prepared(PrintExportFormat::ThreeMf),
                !s.file_busy,
            ));
    }
    panel
}
