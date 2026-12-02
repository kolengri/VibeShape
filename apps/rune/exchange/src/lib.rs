#![forbid(unsafe_code)]

//! Bounded imports for a staged SolidCraft session. The host owns transaction acceptance.

mod admission;
mod brep;
mod f3d;
mod options;
pub use options::{ImportOptions, ImportPlane, SourceUnit};
mod staged;
mod three_mf;

use std::{
    fmt::{self, Write},
    io,
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use solidcraft_engine::{Session, doc, io as cad_io};

pub const MAX_MESH_TRIANGLES: usize = 300_000;
pub const MAX_STEP_BODIES: usize = 256;
const MAX_SOURCE_NAME_BYTES: usize = 255;
const MIB: usize = 1024 * 1024;

/// Formats supported by the selected-file workbench import path.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFormat {
    Step,
    StepMesh,
    Stl,
    Obj,
    Dxf,
    Svg,
    F3d,
    ThreeMf,
    Brep,
}

impl ImportFormat {
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Step | Self::StepMesh => &["step", "stp"],
            Self::Stl => &["stl"],
            Self::Obj => &["obj"],
            Self::Dxf => &["dxf"],
            Self::Svg => &["svg"],
            Self::F3d => &["f3d"],
            Self::ThreeMf => &["3mf"],
            Self::Brep => &["brep"],
        }
    }

    pub const fn maximum_bytes(self) -> usize {
        match self {
            Self::Step | Self::StepMesh => 24 * MIB,
            Self::Stl | Self::Obj | Self::ThreeMf => 16 * MIB,
            Self::Brep => 8 * MIB,
            Self::Dxf | Self::Svg => 4 * MIB,
            Self::F3d => 64 * MIB,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Step => "Import exact STEP",
            Self::StepMesh => "Import STEP as mesh",
            Self::Stl => "Import STL",
            Self::Obj => "Import OBJ",
            Self::Dxf => "Import DXF profile",
            Self::Svg => "Import SVG profile",
            Self::F3d => "Import Fusion F3D",
            Self::ThreeMf => "Import 3MF mesh",
            Self::Brep => "Import ASCII BREP",
        }
    }

    pub fn accepts_name(self, name: &str) -> bool {
        Path::new(name)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                self.extensions()
                    .iter()
                    .any(|format| extension.eq_ignore_ascii_case(format))
            })
    }
}

/// One selected file. Bytes are kept as selected and travel by value to the worker or journal.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImportRequest {
    pub format: ImportFormat,
    pub name: String,
    pub bytes: Vec<u8>,
    #[serde(default)]
    pub options: ImportOptions,
}

#[derive(Debug)]
pub enum ImportError {
    InvalidName,
    WrongExtension { format: ImportFormat },
    EmptySource,
    SourceTooLarge { actual: usize, maximum: usize },
    InvalidSource(&'static str),
    ComplexityLimit(&'static str),
    Stage(io::Error),
    Engine(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidName => formatter.write_str("The source file needs a valid display name."),
            Self::WrongExtension { format } => write!(
                formatter,
                "Choose a {} file.",
                format.extensions().join(" or ")
            ),
            Self::EmptySource => formatter.write_str("The selected source file is empty."),
            Self::SourceTooLarge { actual, maximum } => write!(
                formatter,
                "The selected source is {actual} bytes (limit {maximum})."
            ),
            Self::InvalidSource(message) | Self::ComplexityLimit(message) => {
                formatter.write_str(message)
            }
            Self::Stage(error) => write!(formatter, "Could not stage the selected file. {error}"),
            Self::Engine(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ImportError {}

impl ImportRequest {
    pub fn new(format: ImportFormat, name: String, bytes: Vec<u8>) -> Result<Self, ImportError> {
        let request = Self {
            format,
            name,
            bytes,
            options: ImportOptions::default(),
        };
        request.validate_envelope()?;
        Ok(request)
    }

    /// Validate metadata and byte count before transport. Execute also checks content.
    pub fn validate_envelope(&self) -> Result<(), ImportError> {
        self.options.validate(self.format)?;
        if self.name.trim().is_empty()
            || self.name.len() > MAX_SOURCE_NAME_BYTES
            || self
                .name
                .chars()
                .any(|character| character.is_control() || matches!(character, '/' | '\\'))
        {
            return Err(ImportError::InvalidName);
        }
        if !self.format.accepts_name(&self.name) {
            return Err(ImportError::WrongExtension {
                format: self.format,
            });
        }
        if self.bytes.is_empty() {
            return Err(ImportError::EmptySource);
        }
        let maximum = self.format.maximum_bytes();
        if self.bytes.len() > maximum {
            return Err(ImportError::SourceTooLarge {
                actual: self.bytes.len(),
                maximum,
            });
        }
        Ok(())
    }

    /// Evaluate into a scratch candidate owned by the caller.
    ///
    /// The caller checks model diagnostics and captures the candidate before accepting it.
    /// Errors may discard the scratch candidate. They must never be applied to a live session.
    pub fn execute(&self, candidate: &mut Session) -> Result<Value, ImportError> {
        self.validate_envelope()?;
        admission::check(self.format, &self.bytes)?;
        let name = Path::new(&self.name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.trim().is_empty())
            .ok_or(ImportError::InvalidName)?;
        let mut reply = match self.format {
            ImportFormat::F3d => f3d::insert(candidate, self, name)?,
            ImportFormat::Brep => brep::insert(candidate, self, name)?,
            format => {
                let extension = self.format.extensions()[0];
                staged::with_bytes(name, extension, &self.bytes, |path| {
                    match format {
                        ImportFormat::Step => insert_step(candidate, path, name, true),
                        ImportFormat::StepMesh => insert_step_mesh(candidate, path, name),
                        ImportFormat::Stl | ImportFormat::Obj | ImportFormat::ThreeMf => {
                            let mut args = json!({"path":path,"name":name});
                            if let Some(unit) = self.options.source_unit {
                                args["units"] = json!(unit.symbol());
                            }
                            candidate
                                .execute("file.insert_mesh", &args)
                                .map_err(|e| ImportError::Engine(e.to_string()))
                        }
                        ImportFormat::Dxf | ImportFormat::Svg => {
                            let mut args = json!({"path":path,"name":name});
                            if let Some(plane) = self.options.plane {
                                candidate.active_sketch = None;
                                args["plane"] = json!(plane.label());
                            }
                            if let Some(unit) = self.options.source_unit {
                                args["source_unit"] = json!(unit.symbol());
                            }
                            let command = if format == ImportFormat::Dxf {
                                "sketch.insert_dxf"
                            } else {
                                "sketch.insert_svg"
                            };
                            candidate
                                .execute(command, &args)
                                .map_err(|e| ImportError::Engine(e.to_string()))
                        }
                        ImportFormat::F3d | ImportFormat::Brep => {
                            unreachable!("Exact recovery has its own staging path")
                        }
                    }
                    .map(|mut reply| {
                        relabel_receipt(&mut reply, path, &self.name);
                        reply
                    })
                    .map_err(|error| replace_stage_path(error, path, &self.name))
                })?
            }
        };
        if let Some(fields) = reply.as_object_mut() {
            if let Some(unit) = self
                .options
                .source_unit
                .or_else(|| self.format.unitless().then_some(SourceUnit::Millimeter))
            {
                fields.insert("source_unit".into(), json!(unit));
                if let Some(scale) = unit.mm() {
                    fields.insert("millimeters_per_unit".into(), json!(scale));
                }
            }
            if let Some(plane) = self.options.plane {
                fields.insert("plane".into(), json!(plane));
            }
            fields.insert("source_name".into(), json!(self.name));
            fields.insert("source_format".into(), json!(self.format));
            fields.insert("source_bytes".into(), json!(self.bytes.len()));
            fields.insert("source_sha256".into(), json!(sha256_hex(&self.bytes)));
        }
        Ok(reply)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(digest, "{byte:02x}").expect("writing to a String");
    }
    digest
}

fn execute_path(
    candidate: &mut Session,
    command: &str,
    path: &str,
    name: &str,
) -> Result<Value, ImportError> {
    candidate
        .execute(command, &json!({ "path": path, "name": name }))
        .map_err(|error| ImportError::Engine(error.to_string()))
}

fn insert_step(
    candidate: &mut Session,
    path: &str,
    name: &str,
    require_exact: bool,
) -> Result<Value, ImportError> {
    // The pinned engine's saved-model cache belongs to doc.open. Insert parses
    // the staged source directly, with links disabled for journal replay.
    let reply = candidate
        .execute(
            "file.insert_step",
            &json!({ "path": path, "name": name, "link": false }),
        )
        .map_err(|error| ImportError::Engine(error.to_string()))?;
    let reported_count = reply["bodies"]
        .as_array()
        .map_or(0, Vec::len)
        .max(reply["created_bodies"].as_array().map_or(0, Vec::len));
    let feature = reply["feature"].as_u64().ok_or(ImportError::InvalidSource(
        "The STEP importer did not create an import feature.",
    ))?;
    let world = candidate
        .world_state()
        .map_err(|error| ImportError::Engine(error.to_string()))?;
    let imported = world.bodies.iter().filter(|body| body.feature == feature);
    if require_exact && imported.clone().any(|body| body.body.is_mesh()) {
        return Err(ImportError::InvalidSource(
            "The STEP file contains tessellated bodies. Choose STEP as mesh.",
        ));
    }
    let placed_count = imported.count();
    let count = reported_count.max(placed_count);
    if count == 0 {
        return Err(ImportError::InvalidSource(
            "The STEP file contains no importable bodies.",
        ));
    }
    if count > MAX_STEP_BODIES {
        return Err(ImportError::ComplexityLimit(
            "The STEP file exceeds the 256 body limit.",
        ));
    }
    Ok(reply)
}

fn insert_step_mesh(candidate: &mut Session, path: &str, name: &str) -> Result<Value, ImportError> {
    let mut source = Session::new(doc::Document::new(name));
    let mut exact = insert_step(&mut source, path, name, false)?;
    relabel_receipt(&mut exact, path, name);
    let world = source
        .world_state()
        .map_err(|error| ImportError::Engine(error.to_string()))?;
    let mut meshes = Vec::with_capacity(world.bodies.len());
    let mut triangle_count = 0usize;
    let mut warnings = exact["warnings"].as_array().cloned().unwrap_or_default();
    for body in &world.bodies {
        let (mesh, notes) = cad_io::export_mesh_noted(&body.body, cad_io::MeshQuality::Standard)
            .map_err(|error| ImportError::Engine(error.to_string()))?;
        triangle_count += mesh.triangles.len();
        if triangle_count > MAX_MESH_TRIANGLES {
            return Err(ImportError::ComplexityLimit(
                "The tessellated STEP exceeds the 300,000 triangle limit.",
            ));
        }
        if mesh.triangles.is_empty() {
            return Err(ImportError::InvalidSource(
                "A STEP body could not be tessellated.",
            ));
        }
        warnings.extend(notes.into_iter().map(Value::String));
        meshes.push((body.name.clone(), mesh));
    }
    if meshes.is_empty() {
        return Err(ImportError::InvalidSource(
            "The STEP file contains no importable meshes.",
        ));
    }
    let obj = cad_io::obj(&meshes);
    if obj.len() > ImportFormat::Obj.maximum_bytes() {
        return Err(ImportError::ComplexityLimit(
            "The derived STEP mesh exceeds the mesh byte limit.",
        ));
    }
    let mut reply = staged::with_bytes(name, "obj", obj.as_bytes(), |mesh_path| {
        execute_path(candidate, "file.insert_mesh", mesh_path, name)
            .map(|mut reply| {
                relabel_receipt(&mut reply, mesh_path, name);
                reply
            })
            .map_err(|error| replace_stage_path(error, mesh_path, name))
    })?;
    if let Some(mesh_warnings) = reply["warnings"].as_array_mut() {
        warnings.append(mesh_warnings);
    }
    reply["warnings"] = json!(warnings);
    reply["geometry"] = json!("mesh");
    Ok(reply)
}

fn replace_stage_path(error: ImportError, path: &str, label: &str) -> ImportError {
    match error {
        ImportError::Engine(message) => ImportError::Engine(message.replace(path, label)),
        error => error,
    }
}

fn relabel_receipt(reply: &mut Value, path: &str, label: &str) {
    if let Some(fields) = reply.as_object_mut() {
        fields.remove("path");
        if let Some(warnings) = fields.get_mut("warnings").and_then(Value::as_array_mut) {
            for warning in warnings {
                if let Some(message) = warning.as_str().filter(|message| message.contains(path)) {
                    *warning = Value::String(message.replace(path, label));
                }
            }
        }
    }
}
