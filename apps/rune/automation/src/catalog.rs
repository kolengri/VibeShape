//! One capability registry for MCP discovery and the embedded assistant.

use serde::Serialize;
use serde_json::{Value, json};
use vibeshape_projects::ProjectKind;

pub const MAX_CHUNK_BYTES: usize = 90 * 1024;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub read_only: bool,
}

const COMMON: &[&str] = &[
    "model_info",
    "prepare_project_backup",
    "read_export_chunk",
    "discard_export",
    "model_history_state",
];
const GENERAL: &[&str] = &[
    "create_draft",
    "create_box",
    "stage_design_recipe",
    "export_design_recipe",
    "inspect_body",
    "preview_draft",
    "commit_draft",
    "discard_draft",
    "prepare_model_export",
    "export_model",
    "render_preview",
    "list_lightweighting_materials",
];

pub(crate) const IMPORT_TOOLS: &[&str] = &[
    "begin_import_upload",
    "append_import_chunk",
    "inspect_import_upload",
    "stage_import_upload",
    "commit_import_upload",
    "discard_import_upload",
    "begin_planar_import_upload",
    "append_planar_import_chunk",
    "inspect_planar_import_upload",
    "commit_planar_import_upload",
    "discard_planar_import_upload",
];

pub(crate) const SEMANTIC_READS: &[&str] = &[
    "model_history_state",
    "model_history",
    "model_folders",
    "model_variables",
    "model_tree",
    "model_entity",
    "model_measurements",
    "model_body_measurements",
    "model_body_topology",
    "draft_measurements",
    "draft_tree",
    "draft_entity",
    "draft_variables",
    "draft_body_measurements",
    "draft_body_topology",
    "model_variable_customizer",
];

pub(crate) const SEMANTIC_EDITS: &[&str] = &[
    "stage_primitive",
    "create_cylinder",
    "create_cone",
    "create_sphere",
    "create_torus",
    "remove_feature",
    "remove_sketch",
    "set_feature_suppressed",
    "rename_feature",
    "move_history_item",
    "create_variable",
    "set_variable_expression",
    "rename_variable",
    "remove_variable",
    "change_metadata",
    "set_variable_customizer",
    "undo_model",
    "redo_model",
    "create_sketch",
    "create_extrude",
    "create_revolve",
    "create_datum_plane",
    "create_datum_point",
    "create_boolean",
    "create_union",
    "create_body_subtract",
    "create_scale",
    "create_placement",
];

pub(crate) fn builtin_allowed(kind: ProjectKind, name: &str) -> bool {
    #[cfg(feature = "cad")]
    let name = crate::assembly_adapter::canonical_draft_tool(name);
    COMMON.contains(&name)
        || (kind == ProjectKind::General
            && [GENERAL, SEMANTIC_READS, SEMANTIC_EDITS, IMPORT_TOOLS]
                .iter()
                .any(|tools| tools.contains(&name)))
}

pub(crate) fn builtin_catalog(kind: ProjectKind) -> Vec<ToolSpec> {
    let mut specs: Vec<_> = COMMON
        .iter()
        .copied()
        .chain(
            [GENERAL, SEMANTIC_READS, SEMANTIC_EDITS, IMPORT_TOOLS]
                .into_iter()
                .flatten()
                .copied()
                .filter(|name| !COMMON.contains(name) && builtin_allowed(kind, name)),
        )
        .map(tool)
        .collect();
    #[cfg(feature = "cad")]
    if kind == ProjectKind::General {
        specs.extend(
            crate::assembly_adapter::DRAFT_ALIASES
                .iter()
                .map(|(alias, canonical)| {
                    let mut spec = tool(canonical);
                    spec.name = alias;
                    spec
                }),
        );
    }
    specs
}

pub(crate) fn allowed(kind: ProjectKind, name: &str) -> bool {
    if builtin_allowed(kind, name) || job_allowed(kind, name) {
        return true;
    }
    #[cfg(feature = "cad")]
    if kind == ProjectKind::General {
        return crate::adapters::REGISTERED
            .iter()
            .any(|adapter| adapter.name == name);
    }
    false
}

pub fn tool_catalog(kind: ProjectKind) -> Vec<ToolSpec> {
    let mut catalog = builtin_catalog(kind);
    catalog.extend(job_catalog(kind));
    #[cfg(feature = "cad")]
    if kind == ProjectKind::General {
        catalog.extend(
            crate::adapters::REGISTERED
                .iter()
                .copied()
                .map(crate::adapter::WorkbenchAdapter::specification),
        );
    }
    catalog
}

pub(crate) fn job_allowed(kind: ProjectKind, name: &str) -> bool {
    #[cfg(feature = "cad")]
    {
        kind == ProjectKind::General && crate::jobs::NAMES.contains(&name)
    }
    #[cfg(not(feature = "cad"))]
    {
        let _ = (kind, name);
        false
    }
}
pub(crate) fn job_catalog(kind: ProjectKind) -> Vec<ToolSpec> {
    #[cfg(feature = "cad")]
    if kind == ProjectKind::General {
        return crate::jobs::NAMES
            .iter()
            .copied()
            .map(crate::jobs::spec)
            .collect();
    }
    let _ = kind;
    Vec::new()
}

fn tool(name: &'static str) -> ToolSpec {
    let id = json!({"type":"integer", "minimum": 1});
    let revision = json!({"type":"integer", "minimum": 0});
    let handle = json!({"type":"string","format":"uuid"});
    let length = json!({"type":"number","exclusiveMinimum":0,"maximum":100000});
    let draft = json!({"draftId":handle,"draftRevision":revision});
    let draft_fields: &[&str] = &["draftId", "draftRevision"];
    let (description, properties, required): (&str, Value, &[&str]) = match name {
        "model_info" => (
            "Read the paired project and its saved measurements. The first call requests host pairing.",
            json!({}),
            &[],
        ),
        "create_draft" => (
            "Create one private draft at the exact saved revision.",
            json!({"projectId": id, "baseRevision": revision}),
            &["projectId", "baseRevision"],
        ),
        "create_box" => (
            "Append an axis-aligned box in millimeters to the ordered private draft.",
            json!({
                "draftId":handle, "draftRevision":revision, "widthMm":length, "depthMm":length, "heightMm":length,
                "label":{"type":"string","minLength":1,"maxLength":120}
            }),
            &["draftId", "draftRevision", "widthMm", "depthMm", "heightMm"],
        ),
        "stage_design_recipe" => (
            "Stage a data-only v1 Rune recipe (128 KiB JSON) for independent append. Preview and host approval are required before publication.",
            json!({"draftId":handle,"draftRevision":revision,"recipe":{"type":"object","properties":{
                "format":{"const":"vibeshape.recipe"},"version":{"const":1},"name":{"type":"string"},
                "displayUnits":{"type":"object"},"variables":{"type":"array"},"sketches":{"type":"array"},
                "features":{"type":"array"},"history":{"type":"array"}},
                "required":["format","version","name","displayUnits","variables","sketches","features","history"],"additionalProperties":false}}),
            &["draftId", "draftRevision", "recipe"],
        ),
        "export_design_recipe" => (
            "Read a data-only v1 Rune recipe for the exact saved revision. Refuses unsupported authored content and recipes over 128 KiB.",
            json!({"projectId":id,"revision":revision}),
            &["projectId", "revision"],
        ),
        "inspect_body" => (
            "Read an exact solid's topology counts, bounds, surface area and volume at the specified saved revision.",
            json!({"projectId":id,"revision":revision,"body":{"type":"string","minLength":1,"maxLength":256}}),
            &["projectId", "revision", "body"],
        ),
        "preview_draft" => (
            "Rebuild the exact draft in a disposable CAD session and return a bounded geometry and operation summary.",
            draft,
            draft_fields,
        ),
        "commit_draft" => (
            "Request an independent host review of the exact preview and publish it if approved.",
            draft,
            draft_fields,
        ),
        "discard_draft" => ("Discard the current private draft.", draft, draft_fields),
        "render_preview" => {
            let parameters = json!({"type":"object","properties":{
                "quality":{"enum":["overview","detail"]},"body":{"type":"string","minLength":1},
                "views":{"type":"array","minItems":1,"maxItems":4,"uniqueItems":true,"items":{"enum":["isometric","front","back","left","right","top","bottom"]}},
                "camera":{"type":"object","properties":{"position":json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}),"target":json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}),"up":json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}),"viewHeightMm":length},"required":["position","target"],"additionalProperties":false}
            },"not":{"required":["camera","views"]},"additionalProperties":false});
            return ToolSpec {
                name,
                description: "Render a bounded orthographic PNG of a saved design or its exact current draft preview.",
                read_only: true,
                input_schema: scoped_read_schema(parameters),
            };
        }
        "list_lightweighting_materials" => (
            "List reference materials with mechanical properties, specimen basis, and source data sheets.",
            json!({}),
            &[],
        ),
        "export_model" | "prepare_model_export" => (
            "Prepare STEP, STL, OBJ, GLB or 3MF from the exact committed revision. Select a native body by name or export all bodies.",
            json!({"projectId":id,"revision":revision,"format":{"type":"string","enum":["step","stl","obj","glb","3mf"]},
                "body":{"type":"string","minLength":1,"maxLength":256}}),
            &["projectId", "revision", "format"],
        ),
        "prepare_project_backup" => (
            "Prepare a native .vshape-rune backup of the exact saved project.",
            json!({"projectId":id,"revision":revision}),
            &["projectId", "revision"],
        ),
        "read_export_chunk" => (
            "Read an offset and length from the prepared file as base64.",
            json!({
                "exportId":handle,"offset":revision,"length":{"type":"integer","minimum":1,"maximum":MAX_CHUNK_BYTES}
            }),
            &["exportId", "offset", "length"],
        ),
        "discard_export" => (
            "Release the prepared file from this connection.",
            json!({"exportId":handle}),
            &["exportId"],
        ),
        "begin_import_upload" => (
            "Begin one private upload at the exact saved revision. Source bytes must match the declared SHA-256. Select STEP, STEP as mesh, STL, OBJ, DXF, SVG, F3D, 3MF mesh or ASCII BRep. Optional sourceUnit sets unitless coordinates. For drawings, plane starts a new sketch.",
            json!({"projectId":id,"revision":revision,"filename":{"type":"string","minLength":1,"maxLength":255},
                "format":{"enum":["step","step_mesh","stl","obj","dxf","svg","f3d","three_mf","brep"]},
                "sourceUnit":{"enum":["micrometer","millimeter","centimeter","meter","inch","foot","px","declared"],"description":"For STL, OBJ, BREP, SVG or DXF. px is SVG only and declared is DXF only."},
                "plane":{"enum":["xy","xz","yz"],"description":"SVG and DXF only. Omit to use the current sketch or XY."},
                "byteLength":{"type":"integer","minimum":1,"maximum":6*1024*1024},
                "sha256":{"type":"string","pattern":"^[a-f0-9]{64}$"}}),
            &[
                "projectId",
                "revision",
                "filename",
                "format",
                "byteLength",
                "sha256",
            ],
        ),
        "begin_planar_import_upload" => (
            "Begin a private SVG or DXF upload at the saved revision. Rune imports editable curves. Select a plane for a new sketch. Omit unit for native dimensions.",
            json!({"projectId":id,"revision":revision,"filename":{"type":"string","minLength":1,"maxLength":255},
                "unit":{"enum":["um","mm","cm","m","in","ft","px","declared"],"description":"Physical drawing coordinate unit, SVG pixels, or required DXF header units."},
                "plane":{"enum":["xy","xz","yz"]},
                "byteLength":{"type":"integer","minimum":1,"maximum":4*1024*1024},
                "sha256":{"type":"string","pattern":"^[a-f0-9]{64}$"}}),
            &["projectId", "revision", "filename", "byteLength", "sha256"],
        ),
        "append_import_chunk" | "append_planar_import_chunk" => (
            "Append one standard base64 chunk at the exact received offset. The decoded limit is 90 KiB.",
            json!({"uploadId":handle,"offset":revision,
                "base64":{"type":"string","minLength":4,"maxLength":4*MAX_CHUNK_BYTES.div_ceil(3),
                    "pattern":"^[A-Za-z0-9+/]*={0,2}$"}}),
            &["uploadId", "offset", "base64"],
        ),
        "inspect_import_upload" | "inspect_planar_import_upload" => (
            "Read upload progress or validate the complete source in an isolated workbench and inspect its native import receipt.",
            json!({"uploadId":handle}),
            &["uploadId"],
        ),
        "stage_import_upload" => (
            "Append an inspected upload to the private draft. Then preview and request normal host approval to publish.",
            json!({"uploadId":handle,"uploadVersion":revision,"draftId":handle,"draftRevision":revision}),
            &["uploadId", "uploadVersion", "draftId", "draftRevision"],
        ),
        "commit_import_upload" | "commit_planar_import_upload" => (
            "Preview a complete inspected upload and request host approval for one editable import and one saved undo step.",
            json!({"uploadId":handle,"uploadVersion":revision}),
            &["uploadId", "uploadVersion"],
        ),
        "discard_import_upload" | "discard_planar_import_upload" => (
            "Release an upload and its retained source bytes.",
            json!({"uploadId":handle}),
            &["uploadId"],
        ),
        "model_history_state" => (
            "Read Undo and Redo availability at the exact saved revision.",
            json!({"projectId": id, "revision": revision}),
            &["projectId", "revision"],
        ),
        name if SEMANTIC_READS.contains(&name) => return semantic_read(name),
        name if SEMANTIC_EDITS.contains(&name) => return semantic_edit(name),
        _ => unreachable!("tool must belong to the supported catalog"),
    };
    let schema = json!({"type":"object","properties":properties,"required":required,"additionalProperties":false});
    ToolSpec {
        name,
        description,
        input_schema: schema,
        read_only: matches!(
            name,
            "model_info"
                | "read_export_chunk"
                | "export_design_recipe"
                | "inspect_body"
                | "list_lightweighting_materials"
                | "export_model"
        ) || SEMANTIC_READS.contains(&name),
    }
}

fn semantic_read(name: &'static str) -> ToolSpec {
    let (mut properties, mut required) = if name.starts_with("draft_") {
        (
            json!({"draftId":{"type":"string","format":"uuid"}, "draftRevision":{"type":"integer","minimum":0}}),
            vec!["draftId", "draftRevision"],
        )
    } else {
        (
            json!({"projectId":{"type":"integer","minimum":1}, "revision":{"type":"integer","minimum":0}}),
            vec!["projectId", "revision"],
        )
    };
    if matches!(name, "model_entity" | "draft_entity") {
        properties["featureId"] = json!({"type":"integer","minimum":1});
        required.push("featureId");
    }
    if name.contains("_body_") {
        properties["body"] = json!({"type":"string","minLength":1,"maxLength":256});
        required.push("body");
    }
    let description = match name {
        "model_history" | "model_tree" | "draft_tree" => {
            "Read ordered native History features, folders and variables at the exact saved revision or preview."
        }
        "model_folders" => "Read native History folder IDs, names, parents and feature membership.",
        "model_variables" | "draft_variables" => {
            "Read authored variable expressions, units and evaluated values."
        }
        "model_measurements" | "draft_measurements" => {
            "Measure the exact saved revision or preview in millimeters."
        }
        "model_entity" | "draft_entity" => {
            "Read one feature by its durable native History ID at the exact revision."
        }
        "model_body_measurements" | "draft_body_measurements" => {
            "Read one exact solid's physical measurements and bounds by its body name."
        }
        "model_body_topology" | "draft_body_topology" => {
            "Read an exact solid's face and edge counts by its body name."
        }
        "model_variable_customizer" => {
            "Read variable slider ranges and named configurations from the saved model."
        }
        _ => unreachable!(),
    };
    ToolSpec {
        name,
        description,
        read_only: true,
        input_schema: json!({"type":"object","properties":properties,"required":required,"additionalProperties":false}),
    }
}

fn semantic_edit(name: &'static str) -> ToolSpec {
    let positive = json!({"type":"number","exclusiveMinimum":0,"maximum":100000});
    let radius_zero = json!({"type":"number","minimum":0,"maximum":100000});
    let point = json!({"type":"array","minItems":3,"maxItems":3,"items":{"type":"number","minimum":-100000,"maximum":100000}});
    let label = json!({"type":"string","minLength":1,"maxLength":120});
    let id = json!({"type":"integer","minimum":1});
    let var = json!({"type":"string","minLength":1,"maxLength":96});
    let expression = json!({"type":"string","minLength":1,"maxLength":4096});
    let (description, values, fields): (_, _, &[&str]) = match name {
        "stage_primitive" => {
            let expr = json!({"type":"string","minLength":1,"maxLength":1024});
            let length = json!({"oneOf":[positive,expr]});
            let radial = json!({"oneOf":[radius_zero,expr]});
            let position =
                json!({"oneOf":[{"type":"number","minimum":-100000,"maximum":100000},expr]});
            let shape = |kind: &str, mut properties: Value, mut required: Vec<&str>| {
                properties["kind"] = json!({"const":kind});
                required.push("kind");
                json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
            };
            (
                "Create or update a primitive with millimeter values or native length expressions. Updates preserve the producer ID. Suppression and edits publish together.",
                json!({"featureId":id,"label":label,"centered":{"type":"boolean"},"suppressed":{"type":"boolean"},
                "origin":{"type":"array","minItems":3,"maxItems":3,"items":position},
                "shape":{"oneOf":[
                    shape("box",json!({"width":length,"depth":length,"height":length}),vec!["width","depth","height"]),
                    shape("cylinder",json!({"radius":length,"height":length}),vec!["radius","height"]),
                    shape("cone",json!({"radius":length,"height":length,"topRadius":radial}),vec!["radius","height"]),
                    shape("sphere",json!({"radius":length}),vec!["radius"]),
                    shape("torus",json!({"majorRadius":length,"minorRadius":length}),vec!["majorRadius","minorRadius"])
                ]}}),
                &["shape"],
            )
        }
        "create_cylinder" => (
            "Stage an independent Z-axis cylinder in millimeters.",
            json!({"radiusMm":positive,"heightMm":positive,"baseMm":point,"label":label}),
            &["radiusMm", "heightMm"],
        ),
        "create_cone" => (
            "Stage an independent Z-axis cone or frustum in millimeters.",
            json!({"radiusMm":positive,"topRadiusMm":radius_zero,"heightMm":positive,"baseMm":point,"label":label}),
            &["radiusMm", "heightMm"],
        ),
        "create_sphere" => (
            "Stage an independent sphere in millimeters.",
            json!({"radiusMm":positive,"centerMm":point,"label":label}),
            &["radiusMm"],
        ),
        "create_torus" => (
            "Stage an independent Z-axis ring torus in millimeters.",
            json!({"majorRadiusMm":positive,"minorRadiusMm":positive,"centerMm":point,"label":label}),
            &["majorRadiusMm", "minorRadiusMm"],
        ),
        "remove_feature" => (
            "Stage removal of a native History feature by ID.",
            json!({"featureId":id}),
            &["featureId"],
        ),
        "remove_sketch" => (
            "Stage removal of a native History sketch by ID.",
            json!({"sketchId":id}),
            &["sketchId"],
        ),
        "set_feature_suppressed" => (
            "Stage suppressing or enabling a native History feature.",
            json!({"featureId":id,"suppressed":{"type":"boolean"}}),
            &["featureId", "suppressed"],
        ),
        "rename_feature" => (
            "Stage renaming a native History feature.",
            json!({"featureId":id,"name":label}),
            &["featureId", "name"],
        ),
        "move_history_item" => (
            "Stage moving a native History feature after a specified feature, or to the beginning.",
            json!({"featureId":id,"afterFeatureId":{"type":["integer","null"],"minimum":1}}),
            &["featureId", "afterFeatureId"],
        ),
        "create_variable" | "set_variable_expression" => (
            "Stage authoring a native variable expression with units.",
            json!({"name":var,"expression":expression}),
            &["name", "expression"],
        ),
        "rename_variable" => (
            "Stage renaming a native variable and rewriting its authored references.",
            json!({"name":var,"newName":var}),
            &["name", "newName"],
        ),
        "remove_variable" => (
            "Stage deleting an unused native variable.",
            json!({"name":var}),
            &["name"],
        ),
        "change_metadata" => (
            "Stage creating, renaming or dissolving a Timeline folder, or moving features into a folder.",
            json!({"action":{"type":"string","enum":["createFolder","renameFolder","moveFeatures","dissolveFolder"]},"folderId":id,"parentId":id,"name":label,"featureIds":{"type":"array","maxItems":128,"uniqueItems":true,"items":id}}),
            &["action"],
        ),
        "set_variable_customizer" => (
            "Stage a native variable's bounded slider and named configurations.",
            json!({"name":var,"slider":{"type":["object","null"],"properties":{"dimension":{"enum":["length","angle","scalar"]},"group":{"type":"string","maxLength":80},"min":{"type":"number"},"max":{"type":"number"},"step":{"type":"number","exclusiveMinimum":0},"configurations":{"type":"object","maxProperties":64,"additionalProperties":{"type":"number"}}},"required":["dimension","group","min","max","step","configurations"],"additionalProperties":false}}),
            &["name", "slider"],
        ),
        "undo_model" => (
            "Stage one native Undo checkpoint for review and publication.",
            json!({}),
            &[],
        ),
        "redo_model" => (
            "Stage one native Redo checkpoint for review and publication.",
            json!({}),
            &[],
        ),
        "create_sketch" => (
            "Stage an editable rectangular or circular profile sketch on XY, XZ or YZ.",
            json!({"plane":{"enum":["XY","XZ","YZ"]},"label":label,"profile":{"oneOf":[
                {"type":"object","properties":{"kind":{"const":"rectangle"},"widthMm":positive,"depthMm":positive},"required":["kind","widthMm","depthMm"],"additionalProperties":false},
                {"type":"object","properties":{"kind":{"const":"circle"},"radiusMm":positive},"required":["kind","radiusMm"],"additionalProperties":false}
            ]}}),
            &["plane", "profile"],
        ),
        "create_extrude" => (
            "Stage a new solid from a saved closed sketch at a fixed signed distance.",
            json!({"sketchId":id,"distanceMm":{"type":"number","minimum":-100000,"maximum":100000,"not":{"const":0}},"label":label}),
            &["sketchId", "distanceMm"],
        ),
        "create_revolve" => (
            "Stage a new solid by revolving a saved closed sketch around X, Y or Z.",
            json!({"sketchId":id,"axis":{"enum":["X","Y","Z"]},"angleDegrees":{"type":"number","exclusiveMinimum":0,"maximum":360},"label":label}),
            &["sketchId", "axis", "angleDegrees"],
        ),
        "create_datum_plane" => (
            "Stage a plane offset from XY, XZ or YZ in millimeters.",
            json!({"plane":{"enum":["XY","XZ","YZ"]},"offsetMm":{"type":"number","minimum":-100000,"maximum":100000},"label":label}),
            &["plane", "offsetMm"],
        ),
        "create_datum_point" => (
            "Stage a construction point at absolute millimeter coordinates.",
            json!({"pointMm":point,"label":label}),
            &["pointMm"],
        ),
        "create_boolean" | "create_union" | "create_body_subtract" => {
            let body = json!({"type":"string","minLength":1,"maxLength":256});
            let mut props = json!({"target":body,"tools":{"type":"array","minItems":1,"maxItems":16,"uniqueItems":true,"items":body}});
            let (description, fields): (_, &[&str]) = match name {
                "create_boolean" => {
                    props["operation"] = json!({"enum":["join","cut","intersect"]});
                    (
                        "Stage joining, cutting or intersecting selected solid bodies.",
                        &["target", "tools", "operation"],
                    )
                }
                "create_union" => (
                    "Stage joining the specified solid bodies.",
                    &["target", "tools"],
                ),
                _ => (
                    "Stage cutting the specified tool bodies from the target.",
                    &["target", "tools"],
                ),
            };
            (description, props, fields)
        }
        "create_scale" => (
            "Stage a uniform scale of the selected native body.",
            json!({"body":{"type":"string","minLength":1,"maxLength":256},"factor":{"type":"number","exclusiveMinimum":0,"maximum":1000}}),
            &["body", "factor"],
        ),
        "create_placement" => (
            "Stage a millimeter translation of the selected native body.",
            json!({"body":{"type":"string","minLength":1,"maxLength":256},"translationMm":point}),
            &["body", "translationMm"],
        ),
        _ => unreachable!(),
    };
    let mut required = vec!["draftId", "draftRevision"];
    if !fields.is_empty() {
        required.push("parameters");
    }
    ToolSpec {
        name,
        description,
        read_only: false,
        input_schema: json!({"type":"object","properties":{
        "draftId":{"type":"string","format":"uuid"}, "draftRevision":{"type":"integer","minimum":0},
        "parameters":{"type":"object","properties":values,"required":fields,"additionalProperties":false}},"required":required,"additionalProperties":false}),
    }
}

pub(crate) fn scoped_read_schema(parameters: Value) -> Value {
    let revision = json!({"type":"integer","minimum":0});
    json!({"type":"object","oneOf":[
        {"properties":{"source":{"const":"model"},"projectId":{"type":"integer","minimum":1},"revision":revision,"parameters":parameters},"required":["source","projectId","revision","parameters"],"additionalProperties":false},
        {"properties":{"source":{"const":"draft"},"draftId":{"type":"string","format":"uuid"},"draftRevision":revision,"parameters":parameters},"required":["source","draftId","draftRevision","parameters"],"additionalProperties":false}
    ]})
}
