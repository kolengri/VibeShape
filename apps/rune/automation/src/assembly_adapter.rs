//! Named operations over the same assembly commands used by the Rune editor.

use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_workbench::NativeSession;

use crate::{
    adapter::{AutomationError, WorkbenchAdapter, WorkbenchHandler, decode},
    cad,
};

type Result<T> = std::result::Result<T, AutomationError>;
const MAX_ASSEMBLY_ITEMS: usize = 256;
const MAX_JOINTS: usize = 1024;
const MAX_SAMPLES: usize = 32;
const MAX_DISTANCE: f64 = 100_000.0;

pub(crate) const DRAFT_ALIASES: &[(&str, &str)] = &[
    ("create_assembly_draft", "create_draft"),
    ("preview_assembly_draft", "preview_draft"),
    ("commit_assembly_draft", "commit_draft"),
    ("discard_assembly_draft", "discard_draft"),
];

pub(crate) fn canonical_draft_tool(name: &str) -> &str {
    DRAFT_ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, canonical)| *canonical)
}

macro_rules! tools {
    ($($kind:ident $name:ident($schema:ident): $description:literal),+ $(,)?) => {
        pub const TOOLS: &[WorkbenchAdapter] = &[$(WorkbenchAdapter {
            name: stringify!($name), description: $description, parameters: $schema,
            handler: WorkbenchHandler::$kind($name),
        }),+];
    };
}

tools! {
    SavedRead model_assembly(empty_schema): "Read saved assembly definitions, occurrences, joints, and motion studies.",
    SavedRead model_assembly_bom(empty_schema): "Read the exact saved assembly bill of materials.",
    SavedRead inspect_assembly(inspect_schema): "Inspect one saved definition, occurrence, joint, or study by native ID.",
    DraftEdit create_assembly_definition(definition_schema): "Create an empty definition and its initial occurrence in the draft.",
    DraftEdit create_assembly_definition_from_body(body_schema): "Create a component from one exact authored body in the draft.",
    DraftEdit update_assembly_definition(rename_schema): "Rename one assembly definition in the draft.",
    DraftEdit remove_assembly_definition(remove_definition_schema): "Remove an assembly definition and its occurrences after explicit cascade selection.",
    DraftEdit create_assembly_instance(instance_schema): "Add an occurrence of an existing definition with an optional relative translation in millimeters.",
    DraftEdit update_assembly_instance(placement_schema): "Set the grounding or translate one occurrence in the draft.",
    DraftEdit remove_assembly_instance(remove_instance_schema): "Remove an occurrence, with explicit cascade selection to remove its last definition.",
    DraftEdit create_assembly_joint(joint_schema): "Create a named as-built joint between two existing assembly occurrences.",
    DraftEdit update_assembly_joint(joint_edit_schema): "Change a joint name or suppression state in the draft.",
    DraftEdit remove_assembly_joint(joint_id_schema): "Remove the specified joint in the draft.",
    DraftEdit drive_assembly_joint(drive_schema): "Drive one joint in the draft using its native millimeters or degrees.",
    DraftEdit create_assembly_motion_study(study_schema): "Create a motion study with bounded piecewise-linear joint tracks.",
    DraftEdit update_assembly_motion_study(update_study_schema): "Replace the name, length, and joint tracks of a motion study.",
    DraftEdit remove_assembly_motion_study(study_id_schema): "Remove a saved motion study in the draft.",
    SavedRead sample_assembly_motion_study(sample_schema): "Solve up to 32 ordered study steps in a private copy of the saved assembly.",
    SavedRead inspect_motion_clearance(clearance_schema): "Check interference between selected occurrences over a saved motion study.",
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}

fn empty_schema() -> Value {
    schema(json!({}), &[])
}
fn id() -> Value {
    json!({"type":"integer","minimum":1,"maximum":9_007_199_254_740_991u64})
}
fn name() -> Value {
    json!({"type":"string","minLength":1,"maxLength":120})
}
fn amount() -> Value {
    json!({"type":"number","minimum":-MAX_DISTANCE,"maximum":MAX_DISTANCE})
}
fn offset() -> Value {
    json!({"type":"array","items":amount(),"minItems":3,"maxItems":3})
}
fn boolean() -> Value {
    json!({"type":"boolean"})
}

fn inspect_schema() -> Value {
    schema(
        json!({"kind":{"enum":["definition","occurrence","joint","study"]},"id":id()}),
        &["kind", "id"],
    )
}
fn definition_schema() -> Value {
    schema(json!({"name":name(),"grounded":boolean()}), &["name"])
}
fn body_schema() -> Value {
    schema(
        json!({"body":{"type":"string","minLength":1,"maxLength":256}}),
        &["body"],
    )
}
fn rename_schema() -> Value {
    schema(
        json!({"definitionId":id(),"name":name()}),
        &["definitionId", "name"],
    )
}
fn instance_schema() -> Value {
    schema(
        json!({"definitionId":id(),"translationMm":offset()}),
        &["definitionId"],
    )
}
fn placement_schema() -> Value {
    schema(
        json!({"instanceId":id(),"grounded":boolean(),"translationMm":offset()}),
        &["instanceId"],
    )
}

fn remove_definition_schema() -> Value {
    schema(
        json!({"definitionId":id(),"cascade":boolean()}),
        &["definitionId"],
    )
}

fn remove_instance_schema() -> Value {
    schema(
        json!({"instanceId":id(),"cascade":boolean()}),
        &["instanceId"],
    )
}
fn joint_schema() -> Value {
    schema(
        json!({"name":name(),"kind":{"enum":["rigid","revolute","slider","cylindrical","pin_slot","ball"]},
        "firstInstanceId":id(),"secondInstanceId":id()}),
        &["name", "kind", "firstInstanceId", "secondInstanceId"],
    )
}
fn joint_id_schema() -> Value {
    schema(json!({"jointId":id()}), &["jointId"])
}
fn joint_edit_schema() -> Value {
    schema(
        json!({"jointId":id(),"name":name(),"suppressed":boolean()}),
        &["jointId"],
    )
}
fn drive_schema() -> Value {
    schema(
        json!({"jointId":id(),"value":amount()}),
        &["jointId", "value"],
    )
}
fn study_schema() -> Value {
    let points = json!({"type":"array","minItems":2,"maxItems":32,"items":{"type":"array","minItems":2,"maxItems":2,"items":amount()}});
    let track = schema(
        json!({"jointId":id(),"points":points}),
        &["jointId", "points"],
    );
    schema(
        json!({"name":name(),"steps":{"type":"integer","minimum":1,"maximum":1000},
        "tracks":{"type":"array","minItems":1,"maxItems":16,"items":track}}),
        &["name", "steps", "tracks"],
    )
}

fn update_study_schema() -> Value {
    let mut schema = study_schema();
    schema["properties"]["studyId"] = id();
    schema["required"]
        .as_array_mut()
        .expect("required list")
        .push(json!("studyId"));
    schema
}

fn study_id_schema() -> Value {
    schema(json!({"studyId":id()}), &["studyId"])
}

fn clearance_schema() -> Value {
    schema(
        json!({"studyId":id(),"instanceIds":{"type":"array","items":id(),"minItems":2,"maxItems":16,"uniqueItems":true},
        "sampleCount":{"type":"integer","minimum":2,"maximum":MAX_SAMPLES}}),
        &["studyId", "instanceIds", "sampleCount"],
    )
}
fn sample_schema() -> Value {
    schema(
        json!({"studyId":id(),"steps":{"type":"array","minItems":1,"maxItems":MAX_SAMPLES,
        "items":{"type":"number","minimum":0,"maximum":1000}}}),
        &["studyId", "steps"],
    )
}

fn invalid(message: impl Into<String>) -> AutomationError {
    AutomationError::new("invalid-arguments", message)
}
fn missing() -> AutomationError {
    AutomationError::new(
        "unknown-assembly-item",
        "That saved assembly item does not exist.",
    )
}
fn check_id(id: u64) -> Result<u64> {
    (1..=9_007_199_254_740_991)
        .contains(&id)
        .then_some(id)
        .ok_or_else(|| invalid("Use a positive safe integer assembly ID."))
}
fn check_name(value: &str, max: usize) -> Result<&str> {
    if value.trim() != value
        || value.is_empty()
        || value.chars().count() > max
        || value.chars().any(char::is_control)
    {
        Err(invalid(format!(
            "Use a name of 1–{max} characters without surrounding whitespace or control characters."
        )))
    } else {
        Ok(value)
    }
}
fn check_amount(value: f64) -> Result<f64> {
    (value.is_finite() && value.abs() <= MAX_DISTANCE)
        .then_some(value)
        .ok_or_else(|| invalid("Numeric assembly values must be finite and within ±100000."))
}
fn check_offset(value: [f64; 3]) -> Result<[f64; 3]> {
    for coordinate in value {
        check_amount(coordinate)?;
    }
    Ok(value)
}

fn model_assembly(s: &NativeSession, args: Value) -> Result<Value> {
    let _: cad::Empty = decode(args)?;
    let mut snapshot = s.assembly_snapshot().map_err(cad::geometry)?;
    snapshot.components.retain(|component| component.id != 0);
    let occurrences: usize = snapshot
        .components
        .iter()
        .map(|component| component.occurrences.len())
        .sum();
    if snapshot.components.len() > MAX_ASSEMBLY_ITEMS
        || occurrences > MAX_ASSEMBLY_ITEMS
        || snapshot.joints.len() > MAX_JOINTS
        || snapshot.studies.len() > MAX_ASSEMBLY_ITEMS
    {
        return Err(AutomationError::new(
            "assembly-limit",
            "Inspect an individual assembly item to narrow this read.",
        ));
    }
    cad::bounded_query(
        json!({"definitions":snapshot.components,"joints":snapshot.joints,"motionStudies":snapshot.studies}),
    )
}

fn model_assembly_bom(s: &NativeSession, args: Value) -> Result<Value> {
    let _: cad::Empty = decode(args)?;
    let rows = s.assembly_snapshot().map_err(cad::geometry)?.rows;
    if rows.len() > MAX_ASSEMBLY_ITEMS {
        return Err(AutomationError::new(
            "assembly-limit",
            "The bill of materials exceeds the 256-row tool limit.",
        ));
    }
    cad::bounded_query(json!({"rows":rows}))
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum InspectKind {
    Definition,
    Occurrence,
    Joint,
    Study,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Inspect {
    kind: InspectKind,
    id: u64,
}

fn inspect_assembly(s: &NativeSession, args: Value) -> Result<Value> {
    let Inspect { kind, id } = decode(args)?;
    let id = check_id(id)?;
    let assembly = s.assembly_snapshot().map_err(cad::geometry)?;
    let value = match kind {
        InspectKind::Definition => json!(
            assembly
                .components
                .iter()
                .find(|c| c.id == id)
                .ok_or_else(missing)?
        ),
        InspectKind::Occurrence => {
            let (definition, occurrence) = assembly
                .components
                .iter()
                .find_map(|c| c.occurrences.iter().find(|o| o.id == id).map(|o| (c.id, o)))
                .ok_or_else(missing)?;
            json!({"definitionId":definition,"occurrence":occurrence})
        }
        InspectKind::Joint => json!(
            assembly
                .joints
                .iter()
                .find(|j| j.id == id)
                .ok_or_else(missing)?
        ),
        InspectKind::Study => json!(
            assembly
                .studies
                .iter()
                .find(|m| m.id == id)
                .ok_or_else(missing)?
        ),
    };
    cad::bounded_query(value)
}

fn apply(s: &mut NativeSession, command: &str, args: Value) -> Result<Value> {
    s.apply(command, &args).map_err(cad::geometry)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    name: String,
    grounded: Option<bool>,
}

fn create_assembly_definition(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Definition { name, grounded } = decode(args)?;
    let mut params = json!({"name":check_name(&name,120)?,"activate":false});
    if let Some(grounded) = grounded {
        params["grounded"] = json!(grounded);
    }
    apply(s, "component.create", params)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    body: String,
}

fn create_assembly_definition_from_body(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Body { body } = decode(args)?;
    apply(
        s,
        "component.from_bodies",
        json!({"bodies":[check_name(&body,256)?]}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rename {
    definition_id: u64,
    name: String,
}

fn update_assembly_definition(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Rename {
        definition_id,
        name,
    } = decode(args)?;
    apply(
        s,
        "component.rename",
        json!({"component":check_id(definition_id)?,"name":check_name(&name,120)?}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RemoveDefinition {
    definition_id: u64,
    #[serde(default)]
    cascade: bool,
}

fn remove_assembly_definition(s: &mut NativeSession, args: Value) -> Result<Value> {
    let RemoveDefinition {
        definition_id,
        cascade,
    } = decode(args)?;
    let id = check_id(definition_id)?;
    if !cascade {
        return Err(invalid(
            "Deleting a definition removes its occurrences and dependents. Set cascade to explicitly accept that effect.",
        ));
    }
    apply(s, "component.delete", json!({"component":id}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RemoveInstance {
    instance_id: u64,
    #[serde(default)]
    cascade: bool,
}

fn remove_assembly_instance(s: &mut NativeSession, args: Value) -> Result<Value> {
    let RemoveInstance {
        instance_id,
        cascade,
    } = decode(args)?;
    let id = check_id(instance_id)?;
    let state = s.assembly_snapshot().map_err(cad::geometry)?;
    let component = state
        .components
        .iter()
        .find(|c| c.occurrences.iter().any(|o| o.id == id))
        .ok_or_else(missing)?;
    if !cascade && (component.occurrences.len() == 1 || !state.joints.is_empty()) {
        return Err(invalid(
            "Explicit cascade is required to remove the last occurrence or remove occurrences in a jointed assembly.",
        ));
    }
    apply(s, "selection.delete", json!({"occurrences":[id]}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Instance {
    definition_id: u64,
    #[serde(default)]
    translation_mm: [f64; 3],
}

fn create_assembly_instance(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Instance {
        definition_id,
        translation_mm,
    } = decode(args)?;
    apply(
        s,
        "occurrence.copy",
        json!({"component":check_id(definition_id)?,"translate":check_offset(translation_mm)?}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Placement {
    instance_id: u64,
    grounded: Option<bool>,
    translation_mm: Option<[f64; 3]>,
}

fn update_assembly_instance(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Placement {
        instance_id,
        grounded,
        translation_mm,
    } = decode(args)?;
    let id = check_id(instance_id)?;
    let mut commands = Vec::new();
    if grounded == Some(false) {
        commands.push((
            "occurrence.ground",
            json!({"occurrence":id,"grounded":false}),
        ));
    }
    if let Some(translation) = translation_mm {
        commands.push((
            "occurrence.move",
            json!({"occurrence":id,"translate":check_offset(translation)?}),
        ));
    }
    if grounded == Some(true) {
        commands.push((
            "occurrence.ground",
            json!({"occurrence":id,"grounded":true}),
        ));
    }
    if commands.is_empty() {
        return Err(invalid("Choose grounding, translation, or both."));
    }
    let changes = s.apply_batch(&commands).map_err(cad::geometry)?;
    Ok(json!({"instanceId":id,"results":changes}))
}

#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum JointKind {
    Rigid,
    Revolute,
    Slider,
    Cylindrical,
    PinSlot,
    Ball,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Joint {
    name: String,
    kind: JointKind,
    first_instance_id: u64,
    second_instance_id: u64,
}

fn create_assembly_joint(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Joint {
        name,
        kind,
        first_instance_id,
        second_instance_id,
    } = decode(args)?;
    if first_instance_id == second_instance_id {
        return Err(invalid("Choose two different occurrences."));
    }
    apply(
        s,
        "joint.as_built",
        json!({"type":kind,"name":check_name(&name,120)?,"a":check_id(first_instance_id)?,"b":check_id(second_instance_id)?}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JointChange {
    joint_id: u64,
    name: Option<String>,
    suppressed: Option<bool>,
}

fn update_assembly_joint(s: &mut NativeSession, args: Value) -> Result<Value> {
    let JointChange {
        joint_id,
        name,
        suppressed,
    } = decode(args)?;
    let mut params = json!({"joint":check_id(joint_id)?});
    if name.is_none() && suppressed.is_none() {
        return Err(invalid("Choose a name or suppression change."));
    }
    if let Some(name) = name {
        params["name"] = json!(check_name(&name, 120)?);
    }
    if let Some(suppressed) = suppressed {
        params["suppressed"] = json!(suppressed);
    }
    apply(s, "joint.edit", params)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JointId {
    joint_id: u64,
}

fn remove_assembly_joint(s: &mut NativeSession, args: Value) -> Result<Value> {
    let JointId { joint_id } = decode(args)?;
    apply(s, "joint.delete", json!({"joint":check_id(joint_id)?}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Drive {
    joint_id: u64,
    value: f64,
}

fn drive_assembly_joint(s: &mut NativeSession, args: Value) -> Result<Value> {
    let Drive { joint_id, value } = decode(args)?;
    apply(
        s,
        "joint.drive",
        json!({"joint":check_id(joint_id)?,"value":check_amount(value)?}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Track {
    joint_id: u64,
    points: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Study {
    name: String,
    steps: u16,
    tracks: Vec<Track>,
}

fn create_assembly_motion_study(s: &mut NativeSession, args: Value) -> Result<Value> {
    edit_study(s, decode(args)?, None)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StudyUpdate {
    study_id: u64,
    name: String,
    steps: u16,
    tracks: Vec<Track>,
}

fn update_assembly_motion_study(s: &mut NativeSession, args: Value) -> Result<Value> {
    let StudyUpdate {
        study_id,
        name,
        steps,
        tracks,
    } = decode(args)?;
    edit_study(
        s,
        Study {
            name,
            steps,
            tracks,
        },
        Some(check_id(study_id)?),
    )
}

fn edit_study(s: &mut NativeSession, edit: Study, existing: Option<u64>) -> Result<Value> {
    let Study {
        name,
        steps,
        tracks,
    } = edit;
    if !(1..=1000).contains(&steps) || !(1..=16).contains(&tracks.len()) {
        return Err(invalid("Use 1–1000 steps and 1–16 joint tracks."));
    }
    let mut ids = std::collections::BTreeSet::new();
    let mut keys = Vec::with_capacity(tracks.len());
    for track in tracks {
        if !ids.insert(check_id(track.joint_id)?)
            || !(2..=32).contains(&track.points.len())
            || track.points.windows(2).any(|p| p[0][0] >= p[1][0])
        {
            return Err(invalid(
                "Use unique joints with 2–32 strictly ordered keyframes each.",
            ));
        }
        for [step, value] in &track.points {
            if !(0.0..=f64::from(steps)).contains(step) {
                return Err(invalid("Keyframe steps must lie within the study."));
            }
            check_amount(*value)?;
        }
        keys.push(json!({"joint":track.joint_id,"points":track.points}));
    }
    let mut params = json!({"name":check_name(&name,120)?,"steps":steps,"keys":keys});
    if let Some(id) = existing {
        params["study"] = json!(id);
    }
    apply(s, "motion.study", params)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StudyId {
    study_id: u64,
}

fn remove_assembly_motion_study(s: &mut NativeSession, args: Value) -> Result<Value> {
    let StudyId { study_id } = decode(args)?;
    apply(s, "motion.delete", json!({"study":check_id(study_id)?}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Samples {
    study_id: u64,
    steps: Vec<f64>,
}

fn sample_assembly_motion_study(s: &NativeSession, args: Value) -> Result<Value> {
    let Samples { study_id, steps } = decode(args)?;
    let id = check_id(study_id)?;
    if !(1..=MAX_SAMPLES).contains(&steps.len())
        || steps.iter().any(|step| !(0.0..=1000.0).contains(step))
        || steps.windows(2).any(|steps| steps[0] >= steps[1])
    {
        return Err(invalid(
            "Choose 1–32 strictly increasing steps in the range 0–1000.",
        ));
    }
    let bytes = s.save_archive_bytes().map_err(cad::geometry)?;
    if bytes.len() > cad::MAX_CANDIDATE_BYTES {
        return Err(AutomationError::new(
            "assembly-limit",
            "The source exceeds the private archive limit.",
        ));
    }
    let (mut candidate, _) = NativeSession::from_archive_bytes(&bytes).map_err(cad::geometry)?;
    let studies = apply(&mut candidate, "motion.list", json!({}))?;
    let end = studies["studies"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|study| study["id"].as_u64() == Some(id))
        .and_then(|study| study["steps"].as_f64())
        .ok_or_else(missing)?;
    if steps.last().is_some_and(|step| *step > end) {
        return Err(invalid("Sample steps must lie within the saved study."));
    }
    let mut samples = Vec::with_capacity(steps.len());
    for step in steps {
        samples.push(cad::bounded_query(apply(
            &mut candidate,
            "motion.play",
            json!({"study":id,"step":step}),
        )?)?);
    }
    cad::bounded_query(json!({"studyId":id,"samples":samples}))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Clearance {
    study_id: u64,
    instance_ids: Vec<u64>,
    sample_count: usize,
}

fn inspect_motion_clearance(s: &NativeSession, args: Value) -> Result<Value> {
    let Clearance {
        study_id,
        instance_ids,
        sample_count,
    } = decode(args)?;
    let id = check_id(study_id)?;
    if !(2..=16).contains(&instance_ids.len()) || !(2..=MAX_SAMPLES).contains(&sample_count) {
        return Err(invalid("Select 2–16 occurrences and 2–32 motion samples."));
    }
    let expected = instance_ids.len();
    let ids = instance_ids
        .into_iter()
        .map(check_id)
        .collect::<Result<std::collections::BTreeSet<_>>>()?;
    if ids.len() != expected {
        return Err(invalid("Select unique occurrences."));
    }
    let archive = s.save_archive_bytes().map_err(cad::geometry)?;
    if archive.len() > cad::MAX_CANDIDATE_BYTES {
        return Err(invalid("The source exceeds the private archive limit."));
    }
    let (mut candidate, _) = NativeSession::from_archive_bytes(&archive).map_err(cad::geometry)?;
    cad::bounded_query(apply(
        &mut candidate,
        "motion.interference",
        json!({"study":id,"occurrences":ids,"samples":sample_count,"budget_s":15}),
    )?)
}
