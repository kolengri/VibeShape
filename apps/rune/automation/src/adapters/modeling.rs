//! Named modeling operations with fixed Workbench commands and in-place feature edits.

use serde::Deserialize;
use serde_json::{Map, Value, json};
use vibeshape_workbench::{NativeSession, automation_adapters::modeling::command_schema};

use crate::adapter::{AutomationError, WorkbenchAdapter, WorkbenchHandler, decode};
use crate::cad::geometry;

#[cfg(test)]
#[path = "modeling_tests.rs"]
mod tests;

macro_rules! create {
    ($name:literal, $description:literal, $command:literal) => {
        adapter(
            $name,
            $description,
            || native_schema($command),
            |session, input| create_feature(session, $command, input),
        )
    };
}

macro_rules! update {
    ($name:literal, $description:literal, [$($kind:literal),+], [$($field:literal),+]) => {
        adapter($name, $description, || update_schema(&[$($field),+]), |session, input| {
            update_feature(session, &[$($kind),+], &[$($field),+], input)
        })
    };
}

macro_rules! update_matching {
    ($name:literal,$description:literal,$kind:literal,[$($field:literal),+],$matches:expr) => {
        adapter($name,$description,|| update_schema(&[$($field),+]),|session,input| {
            let request: Update = decode(input)?;
            session.require_modeling_feature(request.feature_id,&[$kind]).map_err(geometry)?;
            let current = feature_definition(session,request.feature_id)?;
            if !($matches)(&current) {
                return Err(invalid("The selected feature does not match the requested operation"));
            }
            apply_update(session,&[$kind],&[$($field),+],request)
        })
    }
}

pub(crate) const ADAPTERS: &[WorkbenchAdapter] = &[
    update!(
        "update_box",
        "Edit an existing box's dimensions or location.",
        ["box"],
        ["length", "width", "height", "corner", "centred"]
    ),
    update!(
        "update_cylinder",
        "Edit an existing cylinder without replacing its solid identity.",
        ["cylinder"],
        ["radius", "height", "base", "axis"]
    ),
    update!(
        "update_cone",
        "Edit the existing cone's two radii, height or axis.",
        ["cone"],
        ["radius", "top_radius", "height", "base", "axis"]
    ),
    update!(
        "update_sphere",
        "Edit the existing sphere's radius or center.",
        ["sphere"],
        ["radius", "center"]
    ),
    update!(
        "update_torus",
        "Edit the existing torus' radii or center.",
        ["torus"],
        ["major", "minor", "center"]
    ),
    adapter(
        "create_pyramid",
        "Loft the exact closed base sketch to a saved apex point.",
        || pyramid_schema(false),
        |s, p| pyramid(s, p, false),
    ),
    adapter(
        "update_pyramid",
        "Change a native pyramid's base sketch or apex while retaining its loft feature.",
        || pyramid_schema(true),
        |s, p| pyramid(s, p, true),
    ),
    update!(
        "update_extrude",
        "Edit a stored extrusion's extent or source profiles.",
        ["extrude"],
        ["extent", "operation", "profiles", "targets"]
    ),
    adapter(
        "create_face_extent_extrude",
        "Extrude a saved profile to a referenced face or point.",
        || require_fields("solid.extrude", &["to"]),
        |s, p| create_referenced(s, "solid.extrude", &["to"], p),
    ),
    update_matching!(
        "update_face_extent_extrude",
        "Change an existing referenced extrusion's termination and direction.",
        "extrude",
        ["extent", "profiles", "targets"],
        |current: &Value| !current["extent"]["to"].is_null()
    ),
    update!(
        "update_revolve",
        "Change the existing revolution's axis, angles, extent or profiles.",
        ["revolve"],
        [
            "axis",
            "angle",
            "angle2",
            "symmetric",
            "to",
            "profiles",
            "operation",
            "targets"
        ]
    ),
    adapter(
        "create_body_revolve",
        "Revolve an exact profile to join, cut, or intersect a specified body.",
        || require_fields("solid.revolve", &["targets", "operation"]),
        body_revolve,
    ),
    update_matching!(
        "update_body_revolve",
        "Change an existing body revolution's axis, angles or targets.",
        "revolve",
        [
            "axis",
            "angle",
            "angle2",
            "symmetric",
            "to",
            "profiles",
            "targets"
        ],
        |current: &Value| matches!(
            current["operation"].as_str(),
            Some("join" | "cut" | "intersect")
        )
    ),
    update!(
        "update_datum_plane",
        "Change an existing datum plane's native plane reference.",
        ["construction_plane"],
        ["plane"]
    ),
    update!(
        "update_datum_point",
        "Change an existing datum point's native point definition.",
        ["construction_point"],
        ["def"]
    ),
    update!(
        "update_boolean",
        "Change the existing Boolean's ordered bodies or operation.",
        ["combine"],
        ["target", "tools", "operation", "keep_tools"]
    ),
    update_matching!(
        "update_union",
        "Change the ordered inputs of an existing solid union.",
        "combine",
        ["target", "tools", "keep_tools"],
        |current: &Value| current["operation"] == "join"
    ),
    update_matching!(
        "update_body_subtract",
        "Change the ordered inputs of an existing body cut.",
        "combine",
        ["target", "tools", "keep_tools"],
        |current: &Value| current["operation"] == "cut"
    ),
    update!(
        "update_scale",
        "Change an existing scale's factors, origin, or exact bodies.",
        ["scale"],
        ["factor", "factors", "origin", "about", "bodies"]
    ),
    update!(
        "update_placement",
        "Change a stored placement's transform.",
        ["move"],
        ["translate", "angle", "rotate_axis", "origin", "bodies"]
    ),
    create!(
        "create_face_aligned_placement",
        "Align exact body geometry to a native source and target reference.",
        "solid.align"
    ),
    adapter(
        "create_body_pattern",
        "Copy native bodies in a rectangular, circular, or path pattern.",
        pattern_schema,
        pattern,
    ),
    adapter(
        "create_reference_body_pattern",
        "Copy exact native body references in a rectangular, circular, or path pattern.",
        pattern_schema,
        pattern,
    ),
    update!(
        "update_body_pattern",
        "Edit a stored pattern's definition and source bodies.",
        ["pattern"],
        ["pattern", "bodies", "features", "join"]
    ),
    update!(
        "update_reference_body_pattern",
        "Edit a referenced pattern's definition and exact source bodies.",
        ["pattern"],
        ["pattern", "bodies", "features", "join"]
    ),
    create!(
        "create_face_draft",
        "Draft selected native faces around a neutral plane.",
        "solid.draft"
    ),
    update!(
        "update_face_draft",
        "Change the draft angle, neutral plane, pull or selected faces of an existing feature.",
        ["draft"],
        ["angle", "neutral", "pull", "faces", "body"]
    ),
    create!(
        "create_hole",
        "Drill authored holes at exact face positions or saved sketch points.",
        "solid.hole"
    ),
    update!(
        "update_hole",
        "Edit an existing hole's size, depth, direction or recess.",
        ["hole"],
        [
            "diameter",
            "depth",
            "position",
            "direction",
            "hole",
            "targets"
        ]
    ),
    create!(
        "create_thread",
        "Apply a modeled native thread to an exact cylindrical face.",
        "solid.thread"
    ),
    update!(
        "update_thread",
        "Edit authored thread dimensions while preserving the original feature.",
        ["thread"],
        ["length", "offset", "designation", "hand", "modeled"]
    ),
    create!(
        "create_fillet",
        "Round persistent edge selections on an exact body.",
        "solid.fillet"
    ),
    update!(
        "update_fillet",
        "Change a stored fillet's radius or edge selection.",
        ["fillet"],
        ["radius", "edges", "tangent_chain", "body"]
    ),
    create!(
        "create_chamfer",
        "Bevel persistent edge selections on an exact body.",
        "solid.chamfer"
    ),
    update!(
        "update_chamfer",
        "Change a stored chamfer's distance or edge selection.",
        ["chamfer"],
        [
            "distance",
            "distance2",
            "angle",
            "edges",
            "tangent_chain",
            "body"
        ]
    ),
    create!(
        "create_shell",
        "Hollow an exact solid using native thickness and face selections.",
        "solid.shell"
    ),
    update!(
        "update_shell",
        "Edit a stored shell's thickness or openings.",
        ["shell"],
        ["thickness", "faces", "body"]
    ),
    create!(
        "create_sweep",
        "Sweep a saved sketch profile or exact face along a sketch path or body edges.",
        "solid.sweep"
    ),
    update!(
        "update_sweep",
        "Edit the existing sweep's profile, path, scale, twist or guide rails.",
        ["sweep"],
        [
            "profiles",
            "path_sketch",
            "path",
            "path_body",
            "path_edges",
            "orientation",
            "twist",
            "scale",
            "rails",
            "rail_fit",
            "operation",
            "targets"
        ]
    ),
    create!(
        "create_loft",
        "Loft ordered sketch profiles, apex points, or exact planar body faces.",
        "solid.loft"
    ),
    update!(
        "update_loft",
        "Change ordered sections or rails on an existing loft.",
        ["loft"],
        ["sections", "rails", "rail_fit", "operation", "targets"]
    ),
    create!(
        "create_coil",
        "Create a native helix with an editable section, pitch and revolution count.",
        "solid.coil"
    ),
    update!(
        "update_coil",
        "Change the existing coil's pitch, revolutions or section.",
        ["coil"],
        [
            "pitch",
            "turns",
            "diameter",
            "section_size",
            "base",
            "reversed",
            "axis",
            "profiles"
        ]
    ),
    create!(
        "create_thicken",
        "Thicken exact native surface bodies into solids.",
        "surface.thicken"
    ),
    update!(
        "update_thicken",
        "Change an existing surface wall's thickness or direction.",
        ["thicken"],
        ["thickness", "symmetric", "operation", "targets"]
    ),
    create!(
        "create_split",
        "Split an exact body with a plane, selected surface or saved sketch.",
        "solid.split_body"
    ),
    create!(
        "create_reference_split",
        "Split a body with an exact native face, datum or sketch reference.",
        "solid.split_body"
    ),
    update!(
        "update_split",
        "Change an existing split's native tool or target body.",
        ["split"],
        [
            "body",
            "plane",
            "tool",
            "tool_plane",
            "sketch",
            "line",
            "curves",
            "extend"
        ]
    ),
    update!(
        "update_reference_split",
        "Change a stored referenced split's native tool or target.",
        ["split"],
        [
            "body",
            "plane",
            "tool",
            "tool_plane",
            "sketch",
            "line",
            "curves",
            "extend"
        ]
    ),
    create!(
        "create_mirror",
        "Mirror existing native bodies or features across a construction or fixed plane.",
        "solid.mirror"
    ),
    create!(
        "create_reference_mirror",
        "Mirror exact native sources across a referenced plane.",
        "solid.mirror"
    ),
    update!(
        "update_mirror",
        "Edit the stored mirror's plane or native source bodies.",
        ["mirror"],
        ["plane", "bodies", "features", "combine"]
    ),
    update!(
        "update_reference_mirror",
        "Edit a mirror's persistent native plane and source references.",
        ["mirror"],
        ["plane", "bodies", "features", "combine"]
    ),
    create!(
        "create_press_pull",
        "Push or pull a selected native face, or round selected edges.",
        "solid.press_pull"
    ),
    update!(
        "update_press_pull",
        "Edit the existing push/pull extent, face offset or edge radius.",
        ["extrude", "offset_face", "fillet", "chamfer"],
        ["extent", "distance", "radius"]
    ),
    adapter(
        "update_sketch",
        "Edit existing sketch entities or driving dimensions by their stable IDs.",
        sketch_update_schema,
        update_sketch,
    ),
    adapter(
        "create_sketch_text",
        "Create editable text in a saved sketch with the bundled font.",
        || text_schema(false),
        |s, p| sketch_text(s, p, false),
    ),
    adapter(
        "update_sketch_text",
        "Edit one native text link in its existing sketch.",
        || text_schema(true),
        |s, p| sketch_text(s, p, true),
    ),
    adapter(
        "detach_sketch_text",
        "Detach a native text link and retain its outline curves and sketch identity.",
        || {
            object(
                json!({"sketchId":positive_id(),"link":{"type":"string"}}),
                &["sketchId", "link"],
            )
        },
        detach_text,
    ),
    adapter(
        "treat_sketch_corner",
        "Round or chamfer an existing corner with native curve and constraint handling.",
        corner_schema,
        treat_corner,
    ),
];

const fn adapter(
    name: &'static str,
    description: &'static str,
    parameters: fn() -> Value,
    edit: fn(&mut NativeSession, Value) -> Result<Value, AutomationError>,
) -> WorkbenchAdapter {
    WorkbenchAdapter {
        name,
        description,
        parameters,
        handler: WorkbenchHandler::DraftEdit(edit),
    }
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}

fn positive_id() -> Value {
    json!({"type":"integer","minimum":1})
}

fn invalid(message: impl Into<String>) -> AutomationError {
    AutomationError::new("invalid-arguments", message)
}

fn native_schema(command: &str) -> Value {
    command_schema(command).unwrap_or_else(|| manually_typed_creation(command))
}

fn manually_typed_creation(command: &str) -> Value {
    let ref_name = json!({"oneOf":[positive_id(),{"type":"string"}]});
    let pick = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    let expr = json!({"type":["number","string"]});
    let name = json!({"type":"string","maxLength":128});
    let bodies = json!({"type":"array","items":{"type":"string"},"minItems":1,"maxItems":256});
    match command {
        "solid.hole" => {
            let mut schema = object(
                json!({"position":pick,"sketch":ref_name,"points":{"type":"array","items":{"type":"string"}},
                "direction":pick,"flip":{"type":"boolean"},"diameter":expr,"depth":expr,"to":pick,
                "type":{"enum":["simple","drilled","counterbore","countersink"]},"targets":bodies,"name":name,
                "tip_angle":expr,"cb_diameter":expr,"cb_depth":expr,"cs_diameter":expr,"cs_angle":expr}),
                &[],
            );
            schema["anyOf"] =
                json!([{"required":["position","diameter"]},{"required":["sketch","diameter"]}]);
            schema
        }
        "solid.loft" => object(
            json!({"sections":{"type":"array","minItems":2,"maxItems":50,"items":{"type":"object"}},
            "rails":{"type":"array","maxItems":16,"items":{"type":"object"}},"rail_fit":{"enum":["scale","stretch"]},
            "operation":{"enum":["new","join","cut","intersect"]},"targets":bodies,"name":name,"body_name":name}),
            &["sections"],
        ),
        _ => panic!("missing native contract for {command}"),
    }
}

fn create_feature(
    session: &mut NativeSession,
    command: &str,
    input: Value,
) -> Result<Value, AutomationError> {
    validate_create(command, &input)?;
    session.apply(command, &input).map_err(geometry)
}

fn require_fields(command: &str, required: &[&str]) -> Value {
    let mut schema = native_schema(command);
    let mut fields = schema["required"].as_array().cloned().unwrap_or_default();
    fields.extend(required.iter().map(|name| json!(name)).filter(|name| {
        !schema["required"]
            .as_array()
            .is_some_and(|existing| existing.contains(name))
    }));
    schema["required"] = json!(fields);
    schema
}

fn create_referenced(
    session: &mut NativeSession,
    command: &str,
    required: &[&str],
    input: Value,
) -> Result<Value, AutomationError> {
    if required
        .iter()
        .any(|key| input.get(key).is_none_or(Value::is_null))
    {
        return Err(invalid(
            "Provide the exact modeling references required by this tool",
        ));
    }
    create_feature(session, command, input)
}

fn body_revolve(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    if !matches!(
        input["operation"].as_str(),
        Some("join" | "cut" | "intersect")
    ) || !input["targets"]
        .as_array()
        .is_some_and(|targets| targets.len() == 1)
    {
        return Err(invalid(
            "Select one exact target body and a join, cut, or intersection",
        ));
    }
    create_referenced(session, "solid.revolve", &["operation", "targets"], input)
}

fn validate_create(command: &str, input: &Value) -> Result<(), AutomationError> {
    let input = input
        .as_object()
        .ok_or_else(|| invalid("Expected native modeling parameters"))?;
    let schema = native_schema(command);
    if input
        .keys()
        .any(|key| schema["properties"].get(key).is_none())
    {
        return Err(invalid("Unknown or interactive modeling parameter"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Update {
    feature_id: u64,
    set: Map<String, Value>,
}

fn update_schema(fields: &[&str]) -> Value {
    let properties: Map<_, _> = fields
        .iter()
        .map(|field| (field.to_string(), field_schema(field)))
        .collect();
    let mut set = object(Value::Object(properties), &[]);
    set["minProperties"] = json!(1);
    object(
        json!({"featureId":positive_id(),"set":set}),
        &["featureId", "set"],
    )
}

fn field_schema(field: &str) -> Value {
    match field {
        "length" | "width" | "height" | "radius" | "radius1" | "radius2" | "major" | "minor"
        | "top_radius" | "factor" | "angle" | "angle2" | "distance" | "distance2" | "thickness"
        | "pitch" | "turns" | "diameter" | "depth" | "scale" | "offset" | "section_size"
        | "tip_angle" | "cb_diameter" | "cb_depth" | "cs_diameter" | "cs_angle" | "twist" => {
            json!({"type":["string","number","null"]})
        }
        "symmetric" | "combine" | "join" | "keep_tools" | "reversed" | "extend" | "tool_plane"
        | "tangent_chain" | "modeled" => json!({"type":"boolean"}),
        "body" | "target" | "operation" | "designation" | "hand" | "line" | "rail_fit" => {
            json!({"type":"string"})
        }
        "bodies" | "tools" | "targets" | "curves" => {
            json!({"type":"array","maxItems":256,"items":{"type":"string"}})
        }
        "extent" | "pattern" | "def" => json!({"type":"object"}),
        _ => json!({"description":"Native value from the target feature's timeline definition."}),
    }
}

fn update_feature(
    session: &mut NativeSession,
    kinds: &[&str],
    fields: &[&str],
    input: Value,
) -> Result<Value, AutomationError> {
    apply_update(session, kinds, fields, decode(input)?)
}

fn feature_definition(session: &mut NativeSession, id: u64) -> Result<Value, AutomationError> {
    Ok(session
        .apply("timeline.inspect", &json!({"feature":id}))
        .map_err(geometry)?["definition"]
        .clone())
}

fn apply_update(
    session: &mut NativeSession,
    kinds: &[&str],
    fields: &[&str],
    update: Update,
) -> Result<Value, AutomationError> {
    if update.set.is_empty() || update.set.keys().any(|key| !fields.contains(&key.as_str())) {
        return Err(invalid(
            "Set one or more editable fields of the requested feature",
        ));
    }
    let update_reply = session
        .edit_modeling_feature(update.feature_id, kinds, &Value::Object(update.set))
        .map_err(geometry)?;
    Ok(json!({"feature":update.feature_id,"edit":update_reply}))
}

const PATTERNS: [(&str, &str); 3] = [
    ("rectangular", "solid.pattern.rectangular"),
    ("circular", "solid.pattern.circular"),
    ("path", "solid.pattern.path"),
];

fn pattern_schema() -> Value {
    let variants: Vec<_> = PATTERNS
        .iter()
        .map(|(name, command)| {
            object(
                json!({"kind":{"const":name},"pattern":native_schema(command)}),
                &["kind", "pattern"],
            )
        })
        .collect();
    json!({"oneOf":variants,"type":"object"})
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PatternRequest {
    kind: String,
    pattern: Value,
}

fn pattern(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    let request: PatternRequest = decode(input)?;
    let (_, command) = PATTERNS
        .iter()
        .find(|(kind, _)| *kind == request.kind)
        .ok_or_else(|| invalid("Choose a rectangular, circular or path pattern"))?;
    if request.pattern["bodies"]
        .as_array()
        .is_none_or(Vec::is_empty)
        || ["features", "occurrences", "components"]
            .iter()
            .any(|field| request.pattern.get(field).is_some())
    {
        return Err(invalid("Choose explicit native bodies for this pattern"));
    }
    create_feature(session, command, request.pattern)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Pyramid {
    feature_id: Option<u64>,
    base_sketch_id: u64,
    apex_sketch_id: u64,
    apex_point: String,
    label: Option<String>,
}

fn pyramid_schema(edit: bool) -> Value {
    let mut properties = json!({"baseSketchId":positive_id(),"apexSketchId":positive_id(),"apexPoint":{"type":"string","maxLength":256}});
    let mut required = vec!["baseSketchId", "apexSketchId", "apexPoint"];
    if edit {
        properties["featureId"] = positive_id();
        required.push("featureId");
    } else {
        properties["label"] = json!({"type":"string","maxLength":128});
    }
    object(properties, &required)
}

fn pyramid(
    session: &mut NativeSession,
    input: Value,
    edit: bool,
) -> Result<Value, AutomationError> {
    let request: Pyramid = decode(input)?;
    if request.feature_id.is_some() != edit
        || (edit && request.label.is_some())
        || request.base_sketch_id == request.apex_sketch_id
        || request.apex_point.is_empty()
        || request.apex_point.len() > 256
        || request.apex_point.chars().any(char::is_control)
    {
        return Err(invalid(
            "Choose a closed base sketch and an exact point in a separate apex sketch",
        ));
    }
    session
        .require_modeling_feature(request.base_sketch_id, &["sketch"])
        .map_err(geometry)?;
    session
        .require_modeling_feature(request.apex_sketch_id, &["sketch"])
        .map_err(geometry)?;
    if let Some(id) = request.feature_id {
        session
            .require_modeling_feature(id, &["loft"])
            .map_err(geometry)?;
        let current = session
            .apply("timeline.inspect", &json!({"feature":id}))
            .map_err(geometry)?;
        if current["definition"]["sections"]
            .as_array()
            .is_none_or(|sections| {
                sections.len() != 2
                    || sections[0].get("point").is_some()
                    || !sections[1]["point"].is_string()
            })
        {
            return Err(invalid(
                "Choose an existing two-section loft ending at an apex",
            ));
        }
        return update_feature(
            session,
            &["loft"],
            &["sections"],
            json!({"featureId":id,"set":{"sections":[
                {"sketch":request.base_sketch_id,"profiles":{"type":"all"}}, {"sketch":request.apex_sketch_id,"profiles":{"type":"all"},"point":request.apex_point}
            ]}}),
        );
    }
    let mut params = json!({"sections":[{"sketch":request.base_sketch_id},{"sketch":request.apex_sketch_id,"point":request.apex_point}],"operation":"new"});
    if let Some(name) = request.label {
        params["name"] = json!(name);
    }
    create_feature(session, "solid.loft", params)
}

const SKETCH_UPDATES: &[&str] = &[
    "sketch.dimension",
    "sketch.move_point",
    "sketch.construction",
    "sketch.constraint.horizontal",
    "sketch.constraint.vertical",
    "sketch.constraint.coincident",
    "sketch.constraint.parallel",
    "sketch.constraint.perpendicular",
    "sketch.constraint.equal",
    "sketch.constraint.tangent",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SketchUpdate {
    sketch_id: u64,
    #[serde(default)]
    changes: Vec<SketchChange>,
    #[serde(default)]
    dimensions: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchChange {
    command: String,
    parameters: Value,
}

fn sketch_update_schema() -> Value {
    let branches: Vec<_> = SKETCH_UPDATES
        .iter()
        .map(|command| {
            object(
                json!({"command":{"const":command},
        "parameters":native_schema(command)}),
                &["command", "parameters"],
            )
        })
        .collect();
    object(
        json!({"sketchId":positive_id(),"changes":{"type":"array","minItems":1,"maxItems":32,"items":{"oneOf":branches}},
            "dimensions":{"type":"object","minProperties":1,"maxProperties":32,"additionalProperties":{"type":["number","string"]},
            "description":"Existing driving dimension IDs from the target sketch and their new expressions."}}),
        &["sketchId"],
    )
}

fn update_sketch(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    let request: SketchUpdate = decode(input)?;
    if !(1..=32).contains(
        &request
            .changes
            .len()
            .saturating_add(request.dimensions.len()),
    ) {
        return Err(invalid(
            "Provide one to 32 changes to existing sketch geometry",
        ));
    }
    let mut commands = Vec::with_capacity(request.changes.len());
    for change in &request.changes {
        let command = SKETCH_UPDATES
            .iter()
            .copied()
            .find(|command| *command == change.command)
            .ok_or_else(|| invalid("This command is unavailable for editing an existing sketch"))?;
        validate_create(command, &change.parameters)?;
        commands.push((command, change.parameters.clone()));
    }
    if !request.dimensions.is_empty() {
        let mut changes = Map::new();
        for (dimension, expression) in request.dimensions {
            if !expression.is_number()
                && !expression.as_str().is_some_and(|text| {
                    !text.is_empty()
                        && text.len() <= 256
                        && !text.chars().any(|c| c.is_control() || c == '=')
                })
            {
                return Err(invalid(
                    "Enter a bounded number or expression for each driving dimension",
                ));
            }
            let parameter = session
                .sketch_dimension_parameter(request.sketch_id, &dimension)
                .map_err(geometry)?;
            if changes.insert(parameter, expression).is_some() {
                return Err(invalid(
                    "Dimensions linked to the same parameter must be edited together",
                ));
            }
        }
        commands.push(("parameters.change", json!({"changes":changes})));
    }
    edit_sketch(session, request.sketch_id, commands)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SketchText {
    sketch_id: u64,
    text: Value,
}

fn text_schema(edit: bool) -> Value {
    let command = if edit {
        "sketch.edit_text"
    } else {
        "sketch.text"
    };
    object(
        json!({"sketchId":positive_id(), "text":native_schema(command)}),
        &["sketchId", "text"],
    )
}

fn sketch_text(
    session: &mut NativeSession,
    input: Value,
    edit: bool,
) -> Result<Value, AutomationError> {
    let request: SketchText = decode(input)?;
    let command = if edit {
        "sketch.edit_text"
    } else {
        "sketch.text"
    };
    validate_create(command, &request.text)?;
    edit_sketch(session, request.sketch_id, vec![(command, request.text)])
}

fn edit_sketch(
    session: &mut NativeSession,
    sketch: u64,
    edits: Vec<(&str, Value)>,
) -> Result<Value, AutomationError> {
    session
        .require_modeling_feature(sketch, &["sketch"])
        .map_err(geometry)?;
    let mut commands = vec![("sketch.edit", json!({"sketch":sketch}))];
    commands.extend(edits);
    commands.push(("sketch.finish", json!({})));
    let mut changed = session.apply_batch(&commands).map_err(geometry)?;
    changed.pop();
    changed.remove(0);
    Ok(json!({"sketch":sketch,"changes":changed}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DetachText {
    sketch_id: u64,
    link: String,
}

fn detach_text(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    let request: DetachText = decode(input)?;
    session
        .require_sketch_text_link(request.sketch_id, &request.link)
        .map_err(geometry)?;
    edit_sketch(
        session,
        request.sketch_id,
        vec![("sketch.break_link", json!({"link":request.link}))],
    )
}

const CORNERS: [(&str, &str); 2] = [
    ("fillet", "sketch.fillet"),
    ("chamfer", "sketch.chamfer.equal_distance"),
];

fn corner_schema() -> Value {
    let variants: Vec<_> = CORNERS.iter().map(|(name, command)| {
        object(json!({"sketchId":positive_id(),"kind":{"const":name},"corner":native_schema(command)}), &["sketchId","kind","corner"])
    }).collect();
    json!({"type":"object","oneOf":variants})
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Corner {
    sketch_id: u64,
    kind: String,
    corner: Value,
}

fn treat_corner(session: &mut NativeSession, input: Value) -> Result<Value, AutomationError> {
    let request: Corner = decode(input)?;
    let (_, command) = CORNERS
        .iter()
        .find(|(kind, _)| *kind == request.kind)
        .ok_or_else(|| invalid("Choose a fillet or equal-distance chamfer"))?;
    validate_create(command, &request.corner)?;
    edit_sketch(session, request.sketch_id, vec![(command, request.corner)])
}
