use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};
use solidcore_record::Vec3;
use solidcraft_engine::doc::{Document, Feature, FeatureKind};

use super::{
    Angle, Declaration, Error, LEGACY_PART, Length, Origin, invalid, primitive, sketch::decode,
};

const REFERENCE_MODULE: &str = "org.vibeshape.core.reference-geometry";

pub(crate) fn is_module(module: &str) -> bool {
    matches!(module, LEGACY_PART | REFERENCE_MODULE)
}

#[derive(Default)]
pub(crate) struct References {
    ids: BTreeMap<String, u64>,
    bodies: BTreeMap<String, String>,
}

impl References {
    pub(crate) fn insert(&mut self, legacy: &str, native: u64, body: Option<String>) {
        self.ids.insert(legacy.to_owned(), native);
        if let Some(body) = body {
            self.bodies.insert(legacy.to_owned(), body);
        }
    }

    fn body(&self, reference: &BodyRef) -> Result<String, Error> {
        if reference.schema_version != 0 || reference.output_role != "result" {
            return Err(invalid(
                "The legacy body output needs a supported result role",
            ));
        }
        self.body_id(&reference.feature_id)
    }

    fn body_id(&self, feature: &str) -> Result<String, Error> {
        self.bodies
            .get(feature)
            .cloned()
            .ok_or_else(|| invalid(format!("The legacy body producer {feature} is unavailable")))
    }

    fn sketch(&self, source: &str, design: &Document) -> Result<u64, Error> {
        let id = self
            .ids
            .get(source)
            .copied()
            .ok_or_else(|| invalid("A required legacy sketch is outside the recipe"))?;
        if design
            .feature(id)
            .is_some_and(|feature| matches!(feature.kind, FeatureKind::Sketch { .. }))
        {
            Ok(id)
        } else {
            Err(invalid("The selected source identity is not a sketch"))
        }
    }
}

pub(crate) fn convert_feature(
    declaration: &Declaration,
    design: &Document,
    references: &References,
) -> Result<(Feature, Option<String>), Error> {
    if declaration.kind.module_version != "0.1.0" || !declaration.references.is_empty() {
        return Err(invalid(
            "Topology-bound legacy features require native preservation",
        ));
    }
    let id = design.next_id;
    let version = declaration.kind.schema_version;
    let tag = match declaration.kind.module_id.as_str() {
        LEGACY_PART => declaration
            .kind
            .type_id
            .strip_prefix("org.vibeshape.feature.part-design."),
        REFERENCE_MODULE => declaration
            .kind
            .type_id
            .strip_prefix("org.vibeshape.feature.reference-geometry."),
        _ => None,
    }
    .ok_or_else(|| invalid("The legacy feature type and registry do not match"))?;
    let fields = &declaration.parameters;
    let (definition, body) = match (declaration.kind.module_id.as_str(), tag, version) {
        (LEGACY_PART, "box" | "cylinder" | "sphere" | "cone" | "torus", 1) => {
            let mut item = primitive(declaration, id)?;
            let body = format!("Body{id}");
            item.body_names.push(body.clone());
            return Ok((item, Some(body)));
        }
        (LEGACY_PART, "extrusion", 1..=8) => extrude(declaration, design, references)?,
        (LEGACY_PART, "revolve", 1..=8) => revolve(declaration, design, references)?,
        (LEGACY_PART, "loft", 1..=2) => loft(declaration, design, references)?,
        (LEGACY_PART, "boolean", 1..=2) => boolean(declaration, references)?,
        (LEGACY_PART, "union", 1..=2) => union(declaration, references)?,
        (LEGACY_PART, "scale", 1) => scale(declaration, references)?,
        (LEGACY_PART, "placement", 1) => placement(declaration, references)?,
        (REFERENCE_MODULE, "datum-plane", 1..=2) => (datum_plane(fields)?, None),
        (REFERENCE_MODULE, "datum-point", 1) => (datum_point(fields)?, None),
        _ => {
            return Err(invalid(format!(
                "Unsupported legacy recipe feature {tag} v{version}"
            )));
        }
    };
    if matches!(tag, "datum-plane" | "datum-point") {
        verify_graph(declaration, &[], &[])?;
    }
    let mut definition = definition;
    let fields = definition.as_object_mut().expect("native feature fields");
    fields.insert("id".into(), json!(id));
    fields.insert("name".into(), json!(declaration.label));
    fields.insert("suppressed".into(), json!(declaration.suppressed));
    // A modifying native feature retains the target body's name. Only independent
    // output needs a pin of its own.
    let independent = matches!(
        fields.get("operation").and_then(Value::as_str),
        Some("new_body")
    );
    if independent && let Some(name) = &body {
        fields.insert("body_names".into(), json!([name]));
    }
    let result = serde_json::from_value(definition).map_err(|error| invalid(error.to_string()))?;
    Ok((result, body))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Profile {
    schema_version: u8,
    sketch_id: String,
    outer_boundary_entity_ids: Vec<String>,
    hole_boundary_entity_ids: Vec<Vec<String>>,
}

impl Profile {
    fn boundary(&self, design: &Document, references: &References) -> Result<(u64, Value), Error> {
        let id = references.sketch(&self.sketch_id, design)?;
        let FeatureKind::Sketch { sketch, .. } = &design.feature(id).expect("known sketch").kind
        else {
            unreachable!()
        };
        let available: BTreeSet<_> = sketch
            .curves
            .iter()
            .filter(|curve| !curve.construction)
            .map(|curve| curve.id.as_str())
            .collect();
        let mut used = BTreeSet::new();
        if self.schema_version != 0
            || self.outer_boundary_entity_ids.is_empty()
            || self.hole_boundary_entity_ids.iter().any(Vec::is_empty)
            || std::iter::once(&self.outer_boundary_entity_ids)
                .chain(&self.hole_boundary_entity_ids)
                .flatten()
                .any(|id| !available.contains(id.as_str()) || !used.insert(id))
            || used.len() > 2_000
        {
            return Err(invalid(
                "The legacy profile boundary is incomplete or ambiguous",
            ));
        }
        Ok((
            id,
            json!({"outer": self.outer_boundary_entity_ids, "holes": self.hole_boundary_entity_ids}),
        ))
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ProfileSet {
    schema_version: u8,
    profiles: Vec<Profile>,
}

fn read_profiles(single: Option<Profile>, many: Option<ProfileSet>) -> Result<Vec<Profile>, Error> {
    match (single, many) {
        (Some(profile), None) => Ok(vec![profile]),
        (None, Some(set)) if set.schema_version == 0 && (1..=64).contains(&set.profiles.len()) => {
            Ok(set.profiles)
        }
        _ => Err(invalid(
            "The legacy feature needs one profile or a bounded profile set",
        )),
    }
}

fn one_sketch(
    profiles: &[Profile],
    design: &Document,
    references: &References,
) -> Result<(u64, Value), Error> {
    let source = &profiles[0].sketch_id;
    if profiles.iter().any(|profile| profile.sketch_id != *source)
        || profiles
            .iter()
            .map(|p| {
                p.outer_boundary_entity_ids.len()
                    + p.hole_boundary_entity_ids
                        .iter()
                        .map(Vec::len)
                        .sum::<usize>()
            })
            .sum::<usize>()
            > 2_000
    {
        return Err(invalid("The recipe feature needs profiles from one sketch"));
    }
    let mut boundaries = Vec::new();
    let mut id = 0;
    for profile in profiles {
        let (sketch, boundary) = profile.boundary(design, references)?;
        id = sketch;
        if boundaries.contains(&boundary) {
            return Err(invalid("The recipe repeats a profile"));
        }
        boundaries.push(boundary);
    }
    Ok((id, json!({"type":"whole_boundaries","profiles":boundaries})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct BodyRef {
    schema_version: u8,
    feature_id: String,
    output_role: String,
}

#[derive(Deserialize, Default)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum LinearEnd {
    #[default]
    Distance,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Extrusion {
    profile: Option<Profile>,
    profiles: Option<ProfileSet>,
    distance: Length,
    symmetric: bool,
    #[serde(default)]
    reversed: bool,
    second_distance: Option<Length>,
    operation: String,
    target_body: Option<BodyRef>,
    start_offset: Option<Length>,
    draft_angle: Option<Angle>,
    #[serde(default)]
    end_condition: LinearEnd,
}

fn extrude(
    feature: &Declaration,
    design: &Document,
    refs: &References,
) -> Result<(Value, Option<String>), Error> {
    let options: Extrusion = decode(&feature.parameters)?;
    let profiles = read_profiles(options.profile, options.profiles)?;
    let (sketch, profile_selection) = one_sketch(&profiles, design, refs)?;
    let target = options.target_body.as_ref();
    let (operation, body) = target_body(feature, &options.operation, target, refs, design.next_id)?;
    let sketches = [profiles[0].sketch_id.as_str()];
    let dependencies = body_dependencies(feature, target, operation)?;
    verify_graph(feature, &sketches, &dependencies)?;
    let second = options
        .second_distance
        .as_ref()
        .map(positive_length)
        .transpose()?;
    if options.symmetric && second.is_some()
        || options.distance.value
            + options
                .second_distance
                .as_ref()
                .map_or(0.0, |length| length.value)
            > 1e5
    {
        return Err(invalid("Invalid legacy extrusion extents"));
    }
    let direction = if options.symmetric {
        "symmetric"
    } else if options.reversed {
        "negative"
    } else {
        "positive"
    };
    let mut extent = json!({
        "distance": positive_length(&options.distance)?,
        "direction": direction,
        "convention": "total_distance",
        "distance2": second,
        "start_offset": options.start_offset.as_ref().map(Length::to_expr).transpose()?,
        "taper": options.draft_angle.as_ref().map(Angle::to_expr).transpose()?,
    });
    let _ = options.end_condition;
    // The pinned engine's taper is positive outwards. Legacy Draft grows inward.
    if let Some(angle) = extent["taper"].as_str() {
        extent["taper"] = json!(format!("-({angle})"));
    }
    let targets = if operation == "new_body" {
        Vec::new()
    } else {
        vec![body.clone()]
    };
    Ok((
        json!({"type":"extrude","sketch":sketch,"profiles":profile_selection,
        "extent":extent,"operation":operation,"targets":targets}),
        Some(body),
    ))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AxisInput {
    Name(String),
    Defined(RevolveAxis),
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum RevolveAxis {
    OriginAxis {
        axis: String,
    },
    SketchLine {
        sketch_id: String,
        entity_id: String,
    },
}

#[derive(Deserialize, Default)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum AngularEnd {
    #[default]
    Angle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Revolution {
    profile: Option<Profile>,
    profiles: Option<ProfileSet>,
    axis: AxisInput,
    angle: Angle,
    operation: String,
    target_body: Option<BodyRef>,
    #[serde(default)]
    symmetric: bool,
    #[serde(default)]
    reversed: bool,
    second_angle: Option<Angle>,
    #[serde(default)]
    end_condition: AngularEnd,
}

fn revolve(
    feature: &Declaration,
    design: &Document,
    refs: &References,
) -> Result<(Value, Option<String>), Error> {
    let options: Revolution = decode(&feature.parameters)?;
    let profiles = read_profiles(options.profile, options.profiles)?;
    let (sketch, profile_selection) = one_sketch(&profiles, design, refs)?;
    let source = &profiles[0].sketch_id;
    let axis = match options.axis {
        AxisInput::Name(axis) | AxisInput::Defined(RevolveAxis::OriginAxis { axis })
            if matches!(axis.as_str(), "x" | "y") =>
        {
            json!({"type":"sketch_axis","axis":axis})
        }
        AxisInput::Defined(RevolveAxis::SketchLine {
            sketch_id,
            entity_id,
        }) if &sketch_id == source => {
            let FeatureKind::Sketch { sketch, .. } =
                &design.feature(sketch).expect("known sketch").kind
            else {
                unreachable!()
            };
            if !sketch.curves.iter().any(|curve| {
                curve.id == entity_id
                    && matches!(
                        curve.kind,
                        solidcraft_engine::sketch::CurveKind::Line { .. }
                    )
            }) {
                return Err(invalid("The recipe revolves around an unavailable line"));
            }
            json!({"type":"sketch_line","curve":entity_id})
        }
        _ => return Err(invalid("The revolve axis requires the selected sketch")),
    };
    let target = options.target_body.as_ref();
    let (operation, body) = target_body(feature, &options.operation, target, refs, design.next_id)?;
    verify_graph(
        feature,
        &[source.as_str()],
        &body_dependencies(feature, target, operation)?,
    )?;
    let second = options
        .second_angle
        .as_ref()
        .map(positive_angle)
        .transpose()?;
    if options.symmetric && (options.reversed || second.is_some())
        || options.angle.value
            + options
                .second_angle
                .as_ref()
                .map_or(0.0, |angle| angle.value)
            > std::f64::consts::TAU + 1e-12
    {
        return Err(invalid("Invalid legacy revolve extents"));
    }
    let angle = positive_angle(&options.angle)?;
    let angle = if options.reversed {
        format!("-({angle})")
    } else {
        angle
    };
    let _ = options.end_condition;
    let targets = if operation == "new_body" {
        Vec::new()
    } else {
        vec![body.clone()]
    };
    Ok((
        json!({"type":"revolve","sketch":sketch,"profiles":profile_selection,"axis":axis,
        "angle":angle,"angle2":second,"symmetric":options.symmetric,"convention":"sketch_normal",
        "operation":operation,"targets":targets}),
        Some(body),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Loft {
    sections: Vec<Profile>,
    ruled: bool,
    #[serde(default)]
    hole_correspondence: Vec<Value>,
}

fn loft(
    feature: &Declaration,
    design: &Document,
    refs: &References,
) -> Result<(Value, Option<String>), Error> {
    let options: Loft = decode(&feature.parameters)?;
    if !(2..=24).contains(&options.sections.len())
        || !options.ruled
        || !options.hole_correspondence.is_empty()
        || options
            .sections
            .iter()
            .any(|section| !section.hole_boundary_entity_ids.is_empty())
    {
        return Err(invalid("Legacy Loft needs ruled, hole-free sections"));
    }
    let mut sections = Vec::new();
    let mut ids = Vec::new();
    for section in &options.sections {
        let (id, boundary) = section.boundary(design, refs)?;
        let definition =
            json!({"sketch": id, "profiles": {"type":"whole_boundaries","profiles":[boundary]}});
        if sections.contains(&definition) {
            return Err(invalid("The legacy loft repeats a section"));
        }
        sections.push(definition);
        if !ids.contains(&section.sketch_id.as_str()) {
            ids.push(section.sketch_id.as_str());
        }
    }
    verify_graph(feature, &ids, &[])?;
    Ok((
        json!({"type":"loft","sections":sections,"operation":"new_body"}),
        Some(format!("Body{}", design.next_id)),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Boolean {
    operation: String,
    #[serde(default)]
    keep_tools: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ExactSubtract {
    operation: String,
    target_body: BodyRef,
    tool_body: BodyRef,
    #[serde(default)]
    keep_tools: bool,
}

fn boolean(feature: &Declaration, refs: &References) -> Result<(Value, Option<String>), Error> {
    let (operation, target, tools, keep_tools) = if feature.kind.schema_version == 2 {
        let options: ExactSubtract = decode(&feature.parameters)?;
        verify_graph(
            feature,
            &[],
            &[
                &options.target_body.feature_id,
                &options.tool_body.feature_id,
            ],
        )?;
        (
            options.operation,
            refs.body(&options.target_body)?,
            vec![refs.body(&options.tool_body)?],
            options.keep_tools,
        )
    } else {
        let options: Boolean = decode(&feature.parameters)?;
        let [base, tools @ ..] = feature.dependencies.as_slice() else {
            return Err(invalid("Legacy Subtract requires a target and tool"));
        };
        let tools = tools
            .iter()
            .map(|id| refs.body_id(id))
            .collect::<Result<Vec<_>, _>>()?;
        (
            options.operation,
            refs.body_id(base)?,
            tools,
            options.keep_tools,
        )
    };
    if operation != "subtract"
        || tools.is_empty()
        || !feature.semantic_inputs.is_empty()
        || tools.iter().any(|tool| tool == &target)
    {
        return Err(invalid("Invalid legacy Subtract dependencies"));
    }
    Ok((
        json!({"type":"combine","target":target,"tools":tools,"operation":"cut","keep_tools":keep_tools}),
        Some(target),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Union {
    bodies: Vec<BodyRef>,
}

fn union(feature: &Declaration, refs: &References) -> Result<(Value, Option<String>), Error> {
    let options: Union = decode(&feature.parameters)?;
    if !(2..=8).contains(&options.bodies.len()) {
        return Err(invalid(
            "Legacy Union requires two to eight distinct bodies",
        ));
    }
    let ids: Vec<_> = options
        .bodies
        .iter()
        .map(|body| body.feature_id.as_str())
        .collect();
    verify_graph(feature, &[], &ids)?;
    let names = options
        .bodies
        .iter()
        .map(|body| refs.body(body))
        .collect::<Result<Vec<_>, _>>()?;
    let (target, tools) = names.split_first().expect("two inputs");
    if names.iter().collect::<BTreeSet<_>>().len() != names.len() {
        return Err(invalid("Legacy Union repeats a body"));
    }
    Ok((
        json!({"type":"combine","target":target,"tools":tools,"operation":"join"}),
        Some(target.clone()),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Scale {
    target_body: BodyRef,
    factor: Scalar,
    center: ScaleCenter,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Scalar {
    schema_version: u8,
    dimension: String,
    value: f64,
    unit: String,
    source: super::Source,
}

impl Scalar {
    fn to_expr(&self) -> Result<String, Error> {
        if self.schema_version != 0
            || self.dimension != "scalar"
            || self.unit != "1"
            || self.source.unit != "1"
            || (self.source.value - self.value).abs() > 1e-10
        {
            return Err(invalid("Invalid legacy scalar quantity"));
        }
        self.source
            .expression
            .as_ref()
            .map(|value| super::expression(value))
            .unwrap_or_else(|| Ok(self.value.to_string()))
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum ScaleCenter {
    Origin,
    BoundingBoxCenter,
    Point { point: Origin },
}

fn scale(feature: &Declaration, refs: &References) -> Result<(Value, Option<String>), Error> {
    let options: Scale = decode(&feature.parameters)?;
    verify_graph(feature, &[], &[&options.target_body.feature_id])?;
    if !(0.001..=1000.0).contains(&options.factor.value) {
        return Err(invalid("Invalid legacy scale factor"));
    }
    let target = refs.body(&options.target_body)?;
    let origin = match options.center {
        ScaleCenter::Origin | ScaleCenter::BoundingBoxCenter => Vec3::new(0.0, 0.0, 0.0),
        ScaleCenter::Point { ref point } => literal_point(point)?,
    };
    let about = if matches!(options.center, ScaleCenter::BoundingBoxCenter) {
        Some(json!({"type":"centre"}))
    } else {
        None
    };
    Ok((
        json!({"type":"scale","bodies":[target],"factor":options.factor.to_expr()?,
        "origin":origin,"about":about}),
        Some(target),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Placement {
    target_body: BodyRef,
    translation: Origin,
    rotation: Angles,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Angles {
    x: Angle,
    y: Angle,
    z: Angle,
}

fn placement(feature: &Declaration, refs: &References) -> Result<(Value, Option<String>), Error> {
    let options: Placement = decode(&feature.parameters)?;
    verify_graph(feature, &[], &[&options.target_body.feature_id])?;
    let target = refs.body(&options.target_body)?;
    let mut turns = Vec::new();
    for (axis, quantity) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().zip([
        options.rotation.x,
        options.rotation.y,
        options.rotation.z,
    ]) {
        let angle = quantity.to_expr()?;
        if quantity.value != 0.0 || quantity.source.expression.is_some() {
            turns.push((axis, angle));
        }
    }
    if turns.len() > 1 {
        return Err(invalid(
            "Legacy placements with several rotation axes require conversion",
        ));
    }
    let (axis, angle) = turns
        .pop()
        .map_or((None, None), |(axis, angle)| (Some(axis), Some(angle)));
    Ok((
        json!({"type":"move","bodies":[target],"translate":options.translation.to_expr()?,
        "rotate_axis":axis,"angle":angle}),
        Some(target),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DatumPlane {
    mode: String,
    support: DatumSupport,
    offset: Length,
    rotation: Option<Rotation>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum DatumSupport {
    OriginPlane { plane: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rotation {
    axis: String,
    angle: Angle,
}

fn datum_plane(fields: &Value) -> Result<Value, Error> {
    let options: DatumPlane = decode(fields)?;
    let DatumSupport::OriginPlane { plane } = options.support;
    if options.mode != "offset" || !matches!(plane.as_str(), "xy" | "xz" | "yz") {
        return Err(invalid("Invalid legacy datum plane support"));
    }
    let base = json!({"type":"origin","name":plane.to_ascii_uppercase()});
    let distance = options.offset.to_expr()?;
    let plane = if let Some(rotation) = options.rotation {
        let (axis, normal): ([f64; 3], [f64; 3]) = match (plane.as_str(), rotation.axis.as_str()) {
            ("xy", "x") => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ("xy", "y") => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            ("xz", "x") => ([1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
            ("xz", "y") => ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
            ("yz", "x") => ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            ("yz", "y") => ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            _ => return Err(invalid("Invalid legacy datum rotation axis")),
        };
        let pivot = normal.map(|component| format!("{component} * ({distance})"));
        json!({"type":"at_angle","base":{"type":"offset","base":base,"distance":distance},
            "axis_origin":pivot,"axis_dir": Vec3::new(axis[0],axis[1],axis[2]),
            "angle":rotation.angle.to_expr()?})
    } else {
        json!({"type":"offset","base":base,"distance":distance})
    };
    Ok(json!({"type":"construction_plane","plane":plane}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DatumPoint {
    mode: String,
    position: Origin,
}

fn datum_point(fields: &Value) -> Result<Value, Error> {
    use solidcraft_engine::doc::construct::{GeoRef, PointDef};
    let options: DatumPoint = decode(fields)?;
    if options.mode != "coordinates" {
        return Err(invalid(
            "Topology-bound datum point requires native preservation",
        ));
    }
    let point = literal_point(&options.position)?;
    let def = PointDef::At {
        point: GeoRef::Point { p: point },
    };
    Ok(json!({"type":"construction_point","def":def}))
}

fn literal_point(point: &Origin) -> Result<Vec3, Error> {
    let coordinate = |value: Option<&Length>| -> Result<f64, Error> {
        let value = value.ok_or_else(|| invalid("Expected three legacy point coordinates"))?;
        value.to_expr()?;
        if value.source.expression.is_some() {
            return Err(invalid(
                "This legacy point requires a native expression-capable reference",
            ));
        }
        Ok(value.value)
    };
    Ok(Vec3::new(
        coordinate(point.x.as_ref())?,
        coordinate(point.y.as_ref())?,
        coordinate(point.z.as_ref())?,
    ))
}

fn positive_length(length: &Length) -> Result<String, Error> {
    if length.value <= 0.0 {
        return Err(invalid("Expected a positive legacy length"));
    }
    length.to_expr()
}

fn positive_angle(angle: &Angle) -> Result<String, Error> {
    if angle.value <= 0.0 {
        return Err(invalid("Expected a positive legacy angle"));
    }
    angle.to_expr()
}

fn target_body(
    feature: &Declaration,
    operation: &str,
    target: Option<&BodyRef>,
    refs: &References,
    id: u64,
) -> Result<(&'static str, String), Error> {
    let operation = match operation {
        "new" => "new_body",
        "add" => "join",
        "remove" => "cut",
        "intersect" => "intersect",
        _ => return Err(invalid("Invalid legacy material operation")),
    };
    if operation == "new_body" {
        if target.is_some() {
            return Err(invalid("A new recipe body cannot consume a target"));
        }
        return Ok((operation, format!("Body{id}")));
    }
    let name = match target {
        Some(reference) => refs.body(reference)?,
        None if feature.dependencies.len() == 1 => refs.body_id(&feature.dependencies[0])?,
        None => {
            return Err(invalid(
                "A modifying recipe feature needs one explicit target",
            ));
        }
    };
    Ok((operation, name))
}

fn body_dependencies<'a>(
    feature: &'a Declaration,
    target: Option<&'a BodyRef>,
    operation: &str,
) -> Result<Vec<&'a str>, Error> {
    if operation == "new_body" {
        return Ok(Vec::new());
    }
    if let Some(reference) = target {
        return Ok(vec![reference.feature_id.as_str()]);
    }
    let [dep] = feature.dependencies.as_slice() else {
        return Err(invalid("Expected one legacy target dependency"));
    };
    Ok(vec![dep.as_str()])
}

fn verify_graph(feature: &Declaration, sketches: &[&str], body_ids: &[&str]) -> Result<(), Error> {
    if feature
        .dependencies
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        != body_ids
    {
        return Err(invalid(
            "Legacy feature dependencies do not match its body inputs",
        ));
    }
    let semantic: Vec<_> = sketches
        .iter()
        .map(|id| json!({"kind":"sketch","id":id}))
        .collect();
    // Hand-authored scripts may omit the redundant list. The derived graph remains authoritative.
    if !feature.semantic_inputs.is_empty() && feature.semantic_inputs != semantic {
        return Err(invalid(
            "Legacy semantic inputs do not match the sketch references",
        ));
    }
    Ok(())
}
