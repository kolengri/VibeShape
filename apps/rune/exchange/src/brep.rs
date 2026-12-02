//! External ASCII OCCT shape recovery through Cadmpeg's pinned BREP reader.

use std::io::{self, Cursor, Write};

use cadmpeg_codec_freecad::FcstdCodec;
use cadmpeg_codec_step::{StepCodec, StepWriteOptions};
use cadmpeg_ir::codec::write::{EncodeInput, Encoder, target::TargetRequest};
use cadmpeg_ir::report::Severity;
use cadmpeg_ir::topology::BodyKind;
use cadmpeg_ir::{Codec, DecodeOptions};
use serde_json::{Value, json};
use solidcraft_engine::{Session, kernel};
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::{
    ImportError, ImportFormat, ImportRequest, insert_step, relabel_receipt, replace_stage_path,
    sha256_hex, staged,
};

const MAX_BODIES: usize = 128;
const MAX_STEP: usize = ImportFormat::Step.maximum_bytes();
const INVALID: ImportError =
    ImportError::InvalidSource("BREP import requires an ASCII OCCT Topology V1, V2, or V3 file.");

// The pinned decoder exposes its OCCT geometry reader through the FCStd codec.
// Give it a static in-memory carrier for one shape, with no supplied document data.
const CARRIER: &[u8] = br#"<Document SchemaVersion="4" FileVersion="1">
<Objects Count="1"><Object type="Part::Feature" name="Shape" id="1"/></Objects>
<ObjectData Count="1"><Object name="Shape"><Properties Count="1"><Property name="Shape" type="Part::PropertyPartShape"><Part file="Shape.brp"/></Property></Properties></Object></ObjectData>
</Document>"#;

pub(super) fn insert(
    candidate: &mut Session,
    request: &ImportRequest,
    name: &str,
) -> Result<Value, ImportError> {
    let (mut step, count) = recover(&request.bytes, name)?;
    let scale = request
        .options
        .source_unit
        .and_then(|unit| unit.mm())
        .unwrap_or(1.0);
    if scale != 1.0 {
        step = scaled_step(&step, name, scale, count)?;
    }
    let mut scratch = candidate.scratch();
    let mut reply = staged::with_bytes(name, "step", &step, |path| {
        insert_step(&mut scratch, path, name, true)
            .map(|mut reply| {
                relabel_receipt(&mut reply, path, &request.name);
                reply
            })
            .map_err(|error| replace_stage_path(error, path, &request.name))
    })?;
    verify(&scratch, &reply, count)?;
    candidate.accept_computed(scratch).map_err(engine)?;
    reply["recovered_step_bytes"] = json!(step.len());
    reply["recovered_step_sha256"] = json!(sha256_hex(&step));
    Ok(reply)
}

/// BREP has no unit declaration. Scale placed solids about the file origin before embedding STEP.
fn scaled_step(
    step: &[u8],
    name: &str,
    scale: f64,
    expected: usize,
) -> Result<Vec<u8>, ImportError> {
    let mut source = Session::new(solidcraft_engine::doc::Document::new(name));
    let receipt = staged::with_bytes(name, "step", step, |path| {
        insert_step(&mut source, path, name, true)
    })?;
    verify(&source, &receipt, expected)?;
    let world = source.world_state().map_err(engine)?;
    let transform = [
        [scale, 0., 0., 0.],
        [0., scale, 0., 0.],
        [0., 0., scale, 0.],
        [0., 0., 0., 1.],
    ];
    let scaled = world
        .bodies
        .iter()
        .map(|b| kernel::transform_matrix(&b.body, transform))
        .collect::<Result<Vec<_>, _>>()
        .map_err(engine)?;
    let bodies: Vec<_> = world
        .bodies
        .iter()
        .zip(&scaled)
        .map(|(row, body)| kernel::ExportBody {
            name: row.name.clone(),
            body,
            color: body.color(),
        })
        .collect();
    let step = kernel::step_export_bodies(&bodies, &kernel::StepHeader::default())
        .map_err(engine)?
        .into_bytes();
    if step.len() > MAX_STEP {
        return Err(ImportError::ComplexityLimit(
            "Scaled BREP exceeds the STEP byte limit.",
        ));
    }
    Ok(step)
}

fn engine(error: impl std::fmt::Display) -> ImportError {
    ImportError::Engine(error.to_string())
}

fn recover(bytes: &[u8], name: &str) -> Result<(Vec<u8>, usize), ImportError> {
    if bytes
        .iter()
        .any(|byte| !byte.is_ascii() || (byte.is_ascii_control() && !byte.is_ascii_whitespace()))
    {
        return Err(INVALID);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let mut banner = lines.next().ok_or(INVALID)?;
    if banner == "DBRep_DrawableShape" {
        banner = lines.next().ok_or(INVALID)?;
    }
    if ![
        "CASCADE Topology V1,",
        "CASCADE Topology V2,",
        "CASCADE Topology V3,",
    ]
    .iter()
    .any(|prefix| banner.starts_with(prefix))
    {
        return Err(INVALID);
    }
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    archive
        .start_file("Document.xml", SimpleFileOptions::default())
        .map_err(engine)?;
    archive.write_all(CARRIER).map_err(engine)?;
    archive
        .start_file("Shape.brp", SimpleFileOptions::default())
        .map_err(engine)?;
    archive.write_all(bytes).map_err(engine)?;
    let mut archive = archive.finish().map_err(engine)?;
    archive.set_position(0);

    let mut options = DecodeOptions::default();
    let limits = &mut options.policy.limits;
    limits.max_input_bytes = 16 * 1024 * 1024;
    limits.max_decompressed_bytes_total = 16 * 1024 * 1024;
    limits.max_decompressed_bytes_per_expand = 8 * 1024 * 1024;
    limits.max_retained_bytes = 48 * 1024 * 1024;
    limits.max_entities = 250_000;
    limits.max_recursion_depth = 32;
    let decoded = FcstdCodec.decode(&mut archive, &options).map_err(engine)?;
    let (geometry, report, _) = decoded.into_parts();
    let count = geometry.model.bodies.len();
    if count > MAX_BODIES {
        return Err(ImportError::ComplexityLimit(
            "BREP import exceeds 128 recovered bodies.",
        ));
    }
    if count == 0
        || geometry
            .model
            .bodies
            .iter()
            .any(|body| body.kind != BodyKind::Solid || body.regions.is_empty())
    {
        return Err(ImportError::InvalidSource(
            "BREP requires closed exact solids without sheet or mesh outputs.",
        ));
    }
    if let Some(loss) = report
        .losses
        .iter()
        .find(|loss| loss.severity >= Severity::Warning)
    {
        return Err(ImportError::Engine(format!(
            "BREP geometry could not be transferred. {}",
            loss.message
        )));
    }
    let codec = StepCodec {
        options: StepWriteOptions {
            product_name: name.into(),
            ..Default::default()
        },
    };
    let writer = codec
        .plan(EncodeInput::new(&geometry, None), TargetRequest::Inherit)
        .map_err(engine)?;
    if let Some(loss) = writer
        .report()
        .losses
        .iter()
        .find(|loss| loss.severity >= Severity::Error)
    {
        return Err(ImportError::Engine(format!(
            "BREP geometry could not be encoded as exact STEP. {}",
            loss.message
        )));
    }
    let mut step = StepBytes(Vec::new());
    writer.write_to(&mut step).map_err(engine)?;
    Ok((step.0, count))
}

struct StepBytes(Vec<u8>);

impl Write for StepBytes {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > MAX_STEP - self.0.len() {
            return Err(io::Error::other("Recovered BREP STEP exceeds 24 MiB."));
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn verify(candidate: &Session, reply: &Value, expected: usize) -> Result<(), ImportError> {
    let feature = reply["feature"].as_u64().ok_or(INVALID)?;
    let world = candidate.world_state().map_err(engine)?;
    let bodies = world.bodies.iter().filter(|body| body.feature == feature);
    if bodies.clone().count() != expected {
        return Err(ImportError::InvalidSource(
            "Recovered BREP STEP changed the exact body count.",
        ));
    }
    for body in bodies {
        let body = &body.body;
        if body.is_mesh()
            || !body
                .volume_at(1e-6)
                .is_some_and(|volume| volume.is_finite() && volume > 0.0)
        {
            return Err(ImportError::InvalidSource(
                "Recovered BREP STEP did not produce a positive-volume solid.",
            ));
        }
        let validity = kernel::validity(body);
        if !validity.record.is_ok() || !matches!(validity.smlib, Some(kernel::SmlibCheck::Valid)) {
            return Err(ImportError::InvalidSource(
                "Recovered BREP STEP did not pass exact solid validation.",
            ));
        }
        let record = body.record();
        let mut uses = vec![0_u8; record.shells.len()];
        for &shell in record.regions.iter().flat_map(|region| &region.shells) {
            let count = uses.get_mut(shell as usize).ok_or(INVALID)?;
            *count = count.saturating_add(1);
        }
        if record.material_regions().is_empty()
            || uses.is_empty()
            || uses.iter().any(|&count| count != 2)
        {
            return Err(ImportError::InvalidSource(
                "Recovered BREP STEP contains an open or non-manifold shell.",
            ));
        }
    }
    Ok(())
}
