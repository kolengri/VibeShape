use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

use cadmpeg_codec_f3d::F3dCodec;
use cadmpeg_codec_step::{StepCodec, StepWriteOptions};
use cadmpeg_ir::codec::write::{EncodeInput, Encoder, target::TargetRequest};
use cadmpeg_ir::document::{CadIr, Model};
use cadmpeg_ir::features::{
    BooleanOp, ExtrudeDirection, ExtrudeExtent, ExtrudeStart, Feature, FeatureDefinition,
    FeatureOperation, LinearTermination, ParameterValue, PlanarProfileRef,
};
use cadmpeg_ir::products::OccurrenceParent;
use cadmpeg_ir::report::Severity;
use cadmpeg_ir::sketches::{SketchEntity, SketchGeometryDefinition, SketchId};
use cadmpeg_ir::topology::BodyKind;
use cadmpeg_ir::{Codec, DecodeOptions};

use super::{Curve, Cylinder, MAX_BODIES, MAX_STEP_BYTES, Parameter, Prepared, Report, Sketch};
use crate::ImportError;

pub(super) fn recover(bytes: &[u8], name: &str) -> Result<Prepared, ImportError> {
    let mut options = DecodeOptions::default();
    let limits = &mut options.policy.limits;
    limits.max_input_bytes = 520 * 1024 * 1024;
    limits.max_decompressed_bytes_total = 512 * 1024 * 1024;
    limits.max_decompressed_bytes_per_expand = 256 * 1024 * 1024;
    limits.max_retained_bytes = 576 * 1024 * 1024;
    limits.max_entities = 1_000_000;
    limits.max_recursion_depth = 64;
    let decoded = F3dCodec
        .decode(&mut Cursor::new(bytes), &options)
        .map_err(|error| ImportError::Engine(format!("F3D recovery failed. {error}")))?;
    let (mut ir, decode, _) = decoded.into_parts();
    if ir.model.product_definitions.len() > 1
        || ir.model.occurrences.len() > 1
        || ir.model.occurrences.iter().any(|entry| {
            !matches!(entry.parent, OccurrenceParent::Root {})
                || entry.transform != Default::default()
        })
        || ir.model.bodies.iter().any(|body| {
            body.transform
                .is_some_and(|transform| transform != Default::default())
        })
        || ir.model.features.iter().any(|feature| {
            matches!(
                feature.evaluation.definition(),
                FeatureDefinition::Operation(
                    FeatureOperation::MoveBody { .. } | FeatureOperation::ComponentTransfer { .. }
                )
            )
        })
    {
        return Err(ImportError::InvalidSource(super::design::PLACEMENT));
    }

    let mut report = Report {
        source_features: ir.model.features.len(),
        ..Default::default()
    };
    for loss in &decode.losses {
        if loss.severity >= Severity::Warning {
            report.issue("Source record", &loss.message);
        }
    }
    ir.model.bodies.retain(|body| {
        if body.visible == Some(false) {
            return false;
        }
        if body.kind != BodyKind::Solid || body.regions.is_empty() {
            report.issue(
                body.name.as_deref().unwrap_or(body.id.as_str()),
                "Unsupported F3D body type or missing closed regions.",
            );
            return false;
        }
        true
    });
    let count = ir.model.bodies.len();
    if count == 0 {
        return Err(ImportError::InvalidSource(
            "No supported visible solid bodies were recovered from F3D.",
        ));
    }
    if count > MAX_BODIES {
        return Err(ImportError::ComplexityLimit(
            "F3D source exceeds 128 recovered bodies.",
        ));
    }

    let (sketches, source_sketch) = editable_sketches(&ir.model, &mut report);
    let parameters = numeric_parameters(&ir.model, &mut report);
    let cylinder = (count == 1
        && !decode
            .losses
            .iter()
            .any(|loss| loss.severity >= Severity::Error))
    .then(|| cylinder_candidate(&ir.model, &sketches, source_sketch))
    .flatten();
    for feature in &ir.model.features {
        match feature.evaluation.definition() {
            FeatureDefinition::Operation(FeatureOperation::Sketch { .. }) => {}
            FeatureDefinition::Operation(FeatureOperation::Extrude { .. })
                if cylinder.is_some() => {}
            _ => report.issue(
                feature.name.as_deref().unwrap_or(feature.id.as_str()),
                if feature.suppressed == Some(true) {
                    "Suppressed source history is not transferred."
                } else {
                    "Source history is unsupported. Exact body retained where recovered."
                },
            ),
        }
    }

    let geometry = exact_geometry(ir);
    let codec = StepCodec {
        options: StepWriteOptions {
            product_name: super::label(name, "F3D model"),
            ..Default::default()
        },
    };
    let writer = codec
        .plan(EncodeInput::new(&geometry, None), TargetRequest::Inherit)
        .map_err(|error| {
            ImportError::Engine(format!("Could not encode recovered F3D STEP. {error}"))
        })?;
    if let Some(loss) = writer
        .report()
        .losses
        .iter()
        .find(|loss| loss.severity >= Severity::Error)
    {
        return Err(ImportError::Engine(format!(
            "Could not preserve recovered F3D STEP geometry. {}",
            loss.message
        )));
    }
    let mut step = Vec::new();
    let mut bounded = BoundedBytes(&mut step);
    writer.write_to(&mut bounded).map_err(|error| {
        ImportError::Engine(format!("Could not write recovered F3D STEP. {error}"))
    })?;
    Ok(Prepared {
        step,
        sketches,
        parameters,
        report,
        body_count: count,
        cylinder,
    })
}

fn exact_geometry(mut source: CadIr) -> CadIr {
    let admitted: BTreeSet<_> = source
        .model
        .bodies
        .iter()
        .map(|body| body.id.clone())
        .collect();
    source
        .model
        .regions
        .retain(|region| admitted.contains(&region.body));
    let mut geometry = CadIr::empty();
    geometry.tolerances = source.tolerances;
    geometry.model.bodies = source.model.bodies;
    geometry.model.regions = source.model.regions;
    geometry.model.shells = source.model.shells;
    geometry.model.faces = source.model.faces;
    geometry.model.loops = source.model.loops;
    geometry.model.coedges = source.model.coedges;
    geometry.model.edges = source.model.edges;
    geometry.model.vertices = source.model.vertices;
    geometry.model.points = source.model.points;
    geometry.model.surfaces = source.model.surfaces;
    geometry.model.curves = source.model.curves;
    geometry.model.pcurves = source.model.pcurves;
    geometry.model.procedural_surfaces = source.model.procedural_surfaces;
    geometry.model.procedural_curves = source.model.procedural_curves;
    geometry
}

struct BoundedBytes<'a>(&'a mut Vec<u8>);

impl std::io::Write for BoundedBytes<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.len() > MAX_STEP_BYTES - self.0.len() {
            return Err(std::io::Error::other("Recovered F3D STEP exceeds 128 MiB."));
        }
        self.0.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn editable_sketches<'a>(
    model: &'a Model,
    report: &mut Report,
) -> (Vec<Sketch>, Option<&'a SketchId>) {
    let mut entities = BTreeMap::<_, Vec<_>>::new();
    for entity in &model.sketch_entities {
        entities.entry(&entity.sketch).or_default().push(entity);
    }
    let constraints: BTreeSet<_> = model
        .sketch_constraints
        .iter()
        .map(|constraint| &constraint.sketch)
        .collect();
    let mut sketches = Vec::new();
    let mut last_id = None;
    for sketch in &model.sketches {
        let suppressed = model.features.iter().any(|feature| feature.suppressed == Some(true)
            && matches!(feature.evaluation.definition(),
                FeatureDefinition::Operation(FeatureOperation::Sketch { sketch: id }) if id.id() == Some(&sketch.id)));
        if suppressed {
            report.issue(
                sketch.name.as_deref().unwrap_or(sketch.id.as_str()),
                "Suppressed F3D sketch.",
            );
            continue;
        }
        let name = sketch.name.as_deref().unwrap_or(sketch.id.as_str());
        let Some((origin, normal, axis)) = sketch.placement.resolved() else {
            report.issue(name, "Unresolved F3D sketch placement.");
            continue;
        };
        let near = |vector: [f64; 3], expected: [f64; 3]| {
            vector
                .into_iter()
                .zip(expected)
                .all(|(value, expected)| (value - expected).abs() < 1e-8)
        };
        if !near([origin.x, origin.y, origin.z], [0.; 3])
            || !near(normal.get().into(), [0., 0., 1.])
            || !near(axis.get().into(), [1., 0., 0.])
        {
            report.issue(name, "Only untransformed origin XY sketches are editable.");
            continue;
        }
        let members = entities.remove(&sketch.id).unwrap_or_default();
        let curves = members
            .into_iter()
            .filter_map(sketch_curve)
            .collect::<Option<Vec<_>>>();
        match curves {
            Some(curves) if !curves.is_empty() && curves.len() <= 1662 && sketches.len() < 128 => {
                if constraints.contains(&sketch.id) {
                    report.issue(name, "Sketch geometry is editable. Fusion constraints and dimensions are not transferred.");
                }
                last_id = Some(&sketch.id);
                sketches.push(Sketch {
                    name: name.into(),
                    curves,
                });
            }
            _ => report.issue(
                name,
                "Sketch contains unsupported curves or exceeds the editable sketch limit.",
            ),
        }
    }
    (sketches, last_id)
}

fn sketch_curve(entity: &SketchEntity) -> Option<Option<Curve>> {
    match entity.geometry.definition() {
        SketchGeometryDefinition::Point { .. } => None,
        SketchGeometryDefinition::Line { start, end } if !entity.construction => {
            Some(Some(Curve::Line {
                start: [start.u, start.v],
                end: [end.u, end.v],
            }))
        }
        SketchGeometryDefinition::Circle { center, radius } if !entity.construction => {
            Some(Some(Curve::Circle {
                center: [center.u, center.v],
                radius: radius.get(),
            }))
        }
        _ => Some(None),
    }
}

fn numeric_parameters(model: &Model, report: &mut Report) -> Vec<Parameter> {
    let mut parameters = Vec::new();
    for parameter in model
        .parameters
        .iter()
        .filter(|parameter| parameter.owner.is_none())
    {
        let scalar = match parameter.value {
            Some(ParameterValue::Length(value)) => Some((value.get(), "mm")),
            Some(ParameterValue::Angle(value)) => Some((value.get(), "rad")),
            Some(ParameterValue::Real(value)) => Some((value.get(), "")),
            Some(ParameterValue::Integer(value)) => Some((value as f64, "")),
            _ => None,
        };
        match scalar {
            Some((value, unit)) if parameters.len() < 100 => {
                parameters.push(Parameter {
                    name: parameter.name.clone(),
                    value,
                    unit,
                });
            }
            _ => report.issue(
                &parameter.name,
                "Unsupported F3D parameter value or parameter count.",
            ),
        }
    }
    parameters
}

fn cylinder_candidate(
    model: &Model,
    sketches: &[Sketch],
    source: Option<&SketchId>,
) -> Option<Cylinder> {
    let [sketch] = sketches else {
        return None;
    };
    let [Curve::Circle { center, radius }] = sketch.curves.as_slice() else {
        return None;
    };
    let source = source?;
    let mut features: Vec<&Feature> = model
        .features
        .iter()
        .filter(|feature| feature.suppressed != Some(true))
        .collect();
    features.sort_unstable_by_key(|feature| feature.ordinal);
    let [sketch, extrude] = features.as_slice() else {
        return None;
    };
    if !matches!(sketch.evaluation.definition(), FeatureDefinition::Operation(FeatureOperation::Sketch { sketch }) if sketch.id() == Some(source))
    {
        return None;
    }
    let FeatureDefinition::Operation(FeatureOperation::Extrude {
        profile,
        direction: ExtrudeDirection::ProfileNormal {},
        start: ExtrudeStart::ProfilePlane {},
        extent: ExtrudeExtent::OneSided { side },
        op: BooleanOp::NewBody,
        solid: Some(true),
        ..
    }) = extrude.evaluation.definition()
    else {
        return None;
    };
    match profile.planar()? {
        PlanarProfileRef::Sketch(sketch) if sketch == source => {}
        PlanarProfileRef::SketchProfiles { sketch, profiles }
            if sketch == source && profiles.len() == 1 => {}
        _ => return None,
    }
    let LinearTermination::Blind { length } = side.termination else {
        return None;
    };
    let distance = length.get();
    if !(0.001..=100_000.).contains(&distance)
        || side.draft.is_some_and(|draft| draft.get().abs() >= 1e-8)
    {
        return None;
    }
    Some(Cylinder {
        name: extrude.name.clone().unwrap_or_default(),
        center: *center,
        radius: *radius,
        distance,
    })
}
