//! Recover visible Fusion geometry and separately admit editable design data.

mod archive;
mod cadir;
mod design;
mod legacy_brep;
#[cfg(test)]
mod tests;

use serde::Serialize;
use serde_json::{Value, json};
use solidcraft_engine::{Session, Snapshot, doc, kernel};
use std::io::Cursor;

use crate::{
    ImportError, ImportRequest, insert_step, relabel_receipt, replace_stage_path, sha256_hex,
    staged,
};

const MAX_STEP_BYTES: usize = 128 * 1024 * 1024;
const MAX_BODIES: usize = 128;

struct Prepared {
    step: Vec<u8>,
    sketches: Vec<Sketch>,
    parameters: Vec<Parameter>,
    report: Report,
    body_count: usize,
    cylinder: Option<Cylinder>,
}

struct Sketch {
    name: String,
    curves: Vec<Curve>,
}

enum Curve {
    Line { start: [f64; 2], end: [f64; 2] },
    Circle { center: [f64; 2], radius: f64 },
}

impl Curve {
    fn admitted(&self) -> bool {
        let admissible = |point: &[f64; 2]| {
            point
                .iter()
                .all(|coordinate| coordinate.is_finite() && coordinate.abs() <= 100_000.)
        };
        match self {
            Self::Line { start, end } => {
                admissible(start)
                    && admissible(end)
                    && (start[0] - end[0]).hypot(start[1] - end[1]) >= 0.000001
            }
            Self::Circle { center, radius } => {
                admissible(center) && (0.000001..=100_000.).contains(radius)
            }
        }
    }
}

struct Parameter {
    name: String,
    value: f64,
    unit: &'static str,
}

struct Cylinder {
    name: String,
    center: [f64; 2],
    radius: f64,
    distance: f64,
}

#[derive(Default, Serialize)]
struct Report {
    source_features: usize,
    recovered_bodies: usize,
    editable_sketches: usize,
    numeric_parameters: usize,
    promoted_circular_extrusion: bool,
    unsupported: Vec<Issue>,
}

#[derive(Serialize)]
struct Issue {
    name: String,
    reason: String,
}

impl Report {
    fn issue(&mut self, name: &str, reason: &str) {
        if self.unsupported.len() < 4096 {
            self.unsupported.push(Issue {
                name: label(name, "F3D record"),
                reason: reason.chars().take(4096).collect(),
            });
        }
    }
}

fn label(value: &str, default: &str) -> String {
    let safe: String = value
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    if safe.is_empty() {
        default.to_owned()
    } else {
        safe
    }
}

fn prepare(bytes: &[u8], name: &str) -> Result<Prepared, ImportError> {
    let (normalized, skipped_history) = archive::normalized(bytes)?;
    design::check_placements(&normalized)?;
    let has_manifest = zip::ZipArchive::new(Cursor::new(&normalized))
        .map_err(|_| ImportError::InvalidSource("Invalid normalized F3D ZIP."))?
        .index_for_name("Manifest.dat")
        .is_some();
    let mut prepared = if has_manifest {
        cadir::recover(&normalized, name)?
    } else {
        design::legacy(&normalized)?
    };
    if skipped_history {
        prepared.report.issue(
            "ASM history",
            "Historical B-rep snapshots are not transferred.",
        );
    }
    if prepared.step.is_empty() || prepared.step.len() > MAX_STEP_BYTES {
        return Err(ImportError::ComplexityLimit(
            "Recovered F3D STEP exceeds 128 MiB.",
        ));
    }
    prepared.sketches.retain(|sketch| {
        let valid = sketch.curves.iter().all(Curve::admitted);
        if !valid {
            prepared.report.issue(
                &sketch.name,
                "Sketch exceeds Rune's editable geometry envelope.",
            );
            prepared.cylinder = None;
        }
        valid
    });
    prepared.parameters.retain(|parameter| {
        let valid = parameter.value.is_finite() && parameter.value.abs() <= 1e15;
        if !valid {
            prepared.report.issue(
                &parameter.name,
                "Parameter exceeds Rune's numerical envelope.",
            );
        }
        valid
    });
    Ok(prepared)
}

pub(super) fn insert(
    candidate: &mut Session,
    request: &ImportRequest,
    name: &str,
) -> Result<Value, ImportError> {
    let prepared = prepare(&request.bytes, name)?;
    let mut scratch = candidate.scratch();
    let reply = insert_prepared(&mut scratch, request, name, prepared)?;
    let part = scratch
        .undo
        .last()
        .ok_or(ImportError::InvalidSource(
            "F3D import did not produce an editable revision.",
        ))?
        .part;
    if scratch.undo.iter().any(|entry| entry.part != part) {
        return Err(ImportError::InvalidSource(
            "F3D import spans multiple edit histories.",
        ));
    }
    let mut before = Snapshot::of(candidate, "Import Fusion F3D");
    before.part = part;
    scratch.undo = vec![before];
    candidate
        .accept_computed(scratch)
        .map_err(|error| ImportError::Engine(error.to_string()))?;
    Ok(reply)
}

fn insert_prepared(
    candidate: &mut Session,
    request: &ImportRequest,
    name: &str,
    prepared: Prepared,
) -> Result<Value, ImportError> {
    let Prepared {
        step,
        sketches,
        parameters,
        mut report,
        body_count,
        cylinder,
    } = prepared;
    let source_digest = sha256_hex(&request.bytes);
    let recovered_digest = sha256_hex(&step);
    let mut sketch_ids = Vec::new();
    let mut parameter_names = Vec::new();
    for (ordinal, parameter) in parameters.iter().enumerate() {
        let slug: String = parameter
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .take(24)
            .collect();
        let base = format!("f3d_{}_{ordinal}_{slug}", &source_digest[..12]);
        let mut name = base.clone();
        let mut suffix = 2;
        while candidate
            .doc
            .params
            .iter()
            .any(|existing| existing.name.eq_ignore_ascii_case(&name))
        {
            name = format!("{base}_{suffix}");
            suffix += 1;
        }
        let mut fields = json!({"name": name, "value": parameter.value});
        if !parameter.unit.is_empty() {
            fields["unit"] = json!(parameter.unit);
        }
        command(candidate, "parameters.add", fields)?;
        parameter_names.push(name);
    }
    if !parameters.is_empty() {
        report.issue("Parameter expressions", "Imported numeric values are independent. Fusion expressions and feature links are not transferred.");
    }
    for sketch in &sketches {
        sketch_ids.push(insert_sketch(candidate, sketch)?);
    }
    let mut reply = staged::with_bytes(name, "step", &step, |path| {
        let result = if let (Some(cylinder), [sketch]) = (&cylinder, sketch_ids.as_slice()) {
            let mut proof = Session::new(doc::Document::new("F3D evidence"));
            let imported = insert_step(&mut proof, path, name, true)?;
            let measurements = measurements(&proof, &imported, body_count)?;
            if measurements.len() == 1 && cylinder.matches(&measurements[0]) {
                report.promoted_circular_extrusion = true;
                command(
                    candidate,
                    "solid.extrude",
                    json!({
                        "sketch": sketch, "distance": cylinder.distance,
                        "operation": "new", "name": label(&cylinder.name, "F3D extrusion")
                    }),
                )
            } else {
                report.issue(
                    &cylinder.name,
                    "Circular extrusion did not match the recovered exact body's measurements.",
                );
                let reply = insert_step(candidate, path, name, true)?;
                measurements_for_check(candidate, &reply, body_count)?;
                Ok(reply)
            }
        } else {
            let reply = insert_step(candidate, path, name, true)?;
            measurements_for_check(candidate, &reply, body_count)?;
            Ok(reply)
        };
        result
            .map(|mut reply| {
                relabel_receipt(&mut reply, path, &request.name);
                reply
            })
            .map_err(|error| replace_stage_path(error, path, &request.name))
    })?;
    report.recovered_bodies = body_count;
    report.numeric_parameters = parameter_names.len();
    report.editable_sketches = sketch_ids.len();
    reply["recovered_step_sha256"] = json!(recovered_digest);
    reply["recovered_step_bytes"] = json!(step.len());
    reply["f3d_report"] = json!(report);
    reply["f3d_sketches"] = json!(sketch_ids);
    reply["f3d_parameters"] = json!(parameter_names);
    Ok(reply)
}

fn command(candidate: &mut Session, operation: &str, params: Value) -> Result<Value, ImportError> {
    candidate
        .execute(operation, &params)
        .map_err(|error| ImportError::Engine(error.to_string()))
}

fn insert_sketch(candidate: &mut Session, sketch: &Sketch) -> Result<u64, ImportError> {
    let reply = command(
        candidate,
        "sketch.create",
        json!({"plane": "XY", "name": label(&sketch.name, "F3D sketch")}),
    )?;
    let id = reply["sketch"].as_u64().ok_or(ImportError::InvalidSource(
        "F3D sketch could not be created.",
    ))?;
    for curve in &sketch.curves {
        match curve {
            Curve::Line { start, end } => {
                command(candidate, "sketch.line", json!({"points": [start, end]}))?
            }
            Curve::Circle { center, radius } => command(
                candidate,
                "sketch.circle.center",
                json!({"center": center, "radius": radius}),
            )?,
        };
    }
    command(candidate, "sketch.finish", json!({}))?;
    Ok(id)
}

fn measurements_for_check(
    candidate: &Session,
    reply: &Value,
    expected: usize,
) -> Result<(), ImportError> {
    measurements(candidate, reply, expected).map(|_| ())
}

fn measurements(
    candidate: &Session,
    reply: &Value,
    expected: usize,
) -> Result<Vec<kernel::BodyMeasure>, ImportError> {
    let feature = reply["feature"].as_u64().ok_or(ImportError::InvalidSource(
        "F3D recovery did not produce an exact feature.",
    ))?;
    let world = candidate
        .world_state()
        .map_err(|error| ImportError::Engine(error.to_string()))?;
    let bodies: Vec<_> = world
        .bodies
        .iter()
        .filter(|body| body.feature == feature)
        .collect();
    if bodies.len() != expected {
        return Err(ImportError::InvalidSource(
            "F3D STEP import changed the recovered body count.",
        ));
    }
    bodies
        .iter()
        .map(|body| {
            if body.body.is_mesh() {
                return Err(ImportError::InvalidSource(
                    "F3D recovery returned a tessellated body.",
                ));
            }
            let record = kernel::brep_record(&body.body)
                .map_err(|error| ImportError::Engine(error.to_string()))?;
            let mut uses = vec![0u8; record.shells.len()];
            for &shell in record.regions.iter().flat_map(|region| &region.shells) {
                let count = uses
                    .get_mut(shell as usize)
                    .ok_or(ImportError::InvalidSource(
                        "F3D recovery returned an invalid shell reference.",
                    ))?;
                *count = count.saturating_add(1);
            }
            if !record.regions.iter().skip(1).any(|region| !region.void)
                || uses.is_empty()
                || uses.iter().any(|&count| count != 2)
            {
                return Err(ImportError::InvalidSource(
                    "F3D recovery returned an open or non-manifold shell.",
                ));
            }
            let measure = kernel::measure(&body.body)
                .map_err(|error| ImportError::Engine(error.to_string()))?;
            if !measure.volume.is_finite() || measure.volume <= 0. {
                return Err(ImportError::InvalidSource(
                    "F3D recovery did not produce a closed positive-volume solid.",
                ));
            }
            Ok(measure)
        })
        .collect()
}

impl Cylinder {
    fn matches(&self, measure: &kernel::BodyMeasure) -> bool {
        let [x, y] = self.center;
        let r = self.radius;
        let h = self.distance;
        let volume = std::f64::consts::PI * r * r * h;
        let area = std::f64::consts::TAU * r * (r + h);
        let triple = |actual: [f64; 3], expected: [f64; 3]| {
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() <= 0.001)
        };
        (measure.volume - volume).abs() <= volume * 1e-5
            && (measure.area - area).abs() <= area * 1e-5
            && triple(measure.centroid.into(), [x, y, h / 2.])
            && triple(measure.bbox.min.into(), [x - r, y - r, 0.])
            && triple(measure.bbox.max.into(), [x + r, y + r, h])
            && measure.shells == 1
            && measure.merged.faces == 3
            && (2..=3).contains(&measure.merged.edges)
            && measure.merged.vertices <= 4
    }
}
