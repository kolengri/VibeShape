use serde::Deserialize;
use serde_json::{Value, json};
use vibeshape_workbench::{
    NativeSession,
    automation_adapters::{
        drawing::{self, DrawingRequest},
        fabrication::FabricationEdit,
        texture::{self, TextureEdit},
    },
    fabrication::FabricationSpec,
};

use crate::{
    adapter::{AutomationError, PreparedFile, WorkbenchAdapter, WorkbenchHandler},
    cad::{arguments, geometry},
};

pub(crate) const ADAPTERS: &[WorkbenchAdapter] = &[
    edit(
        "create_connect_mounts",
        "Stage a tree or complete mount connector between explicit millimeter points.",
        || fabrication_schema("connect_mounts", false),
        |session, input| fabricate(session, input, FabricationKind::Mounts, false),
    ),
    edit(
        "update_connect_mounts",
        "Stage replacement of a native mount connector feature.",
        || fabrication_schema("connect_mounts", true),
        |session, input| fabricate(session, input, FabricationKind::Mounts, true),
    ),
    edit(
        "create_fdm",
        "Stage an editable FDM fabrication feature using the native typed variant.",
        || fabrication_schema("fdm", false),
        |session, input| fabricate(session, input, FabricationKind::Fdm, false),
    ),
    edit(
        "update_fdm",
        "Stage replacement of an existing native FDM fabrication feature.",
        || fabrication_schema("fdm", true),
        |session, input| fabricate(session, input, FabricationKind::Fdm, true),
    ),
    edit(
        "create_compound",
        "Stage an ordered, non-fused compound of distinct exact native bodies.",
        || fabrication_schema("compound", false),
        |session, input| fabricate(session, input, FabricationKind::Compound, false),
    ),
    edit(
        "update_compound",
        "Stage replacement of a native compound's ordered body membership.",
        || fabrication_schema("compound", true),
        |session, input| fabricate(session, input, FabricationKind::Compound, true),
    ),
    edit(
        "create_surface_texture",
        "Stage a native editable relief layer using a UUIDv7 and persistent face names.",
        || texture_edit_schema("create"),
        |session, input| relief(session, input, "create"),
    ),
    edit(
        "update_surface_texture",
        "Stage a patch to an existing relief layer or append mask strokes.",
        || texture_edit_schema("update"),
        |session, input| relief(session, input, "update"),
    ),
    edit(
        "remove_surface_texture",
        "Stage removal of an existing editable relief layer.",
        || texture_edit_schema("remove"),
        |session, input| relief(session, input, "remove"),
    ),
    WorkbenchAdapter {
        name: "model_surface_textures",
        description: "Read bounded editable relief summaries from the exact saved revision, optionally limited to one feature.",
        parameters: || object(json!({"feature":id()}), &[]),
        handler: WorkbenchHandler::SavedRead(read_relief),
    },
    WorkbenchAdapter {
        name: "model_fabrication_features",
        description: "Read authored fabrication features and current native body, datum and sketch targets.",
        parameters: || object(json!({}), &[]),
        handler: WorkbenchHandler::SavedRead(read_fabrication),
    },
    WorkbenchAdapter {
        name: "prepare_drawing_export",
        description: "Derive a one-sheet SVG, DXF or PDF from the exact committed solids without changing the model.",
        parameters: drawing_schema,
        handler: WorkbenchHandler::SavedExportWithMetadata(prepare_drawing),
    },
];

const fn edit(
    name: &'static str,
    description: &'static str,
    parameters: fn() -> Value,
    handle: fn(&mut NativeSession, Value) -> Result<Value, AutomationError>,
) -> WorkbenchAdapter {
    WorkbenchAdapter {
        name,
        description,
        parameters,
        handler: WorkbenchHandler::DraftEdit(handle),
    }
}

#[derive(PartialEq, Eq)]
enum FabricationKind {
    Mounts,
    Fdm,
    Compound,
}

fn fabricate(
    session: &mut NativeSession,
    input: Value,
    kind: FabricationKind,
    update: bool,
) -> Result<Value, AutomationError> {
    let edit: FabricationEdit = arguments(input)?;
    let actual = match &edit.spec {
        FabricationSpec::ConnectMounts(_) => FabricationKind::Mounts,
        FabricationSpec::Fdm(_) => FabricationKind::Fdm,
        FabricationSpec::Compound(_) => FabricationKind::Compound,
    };
    if edit.feature.is_some() != update || actual != kind {
        return Err(AutomationError::new(
            "invalid-arguments",
            "Select the matching fabrication kind and provide a feature ID only for an update.",
        ));
    }
    if let Some(id) = edit.feature {
        let history = session.fabrication_snapshot().map_err(geometry)?;
        let matches = history
            .features
            .iter()
            .find(|feature| feature.id == id)
            .is_some_and(|feature| {
                std::mem::discriminant(&feature.spec) == std::mem::discriminant(&edit.spec)
            });
        if !matches {
            return Err(AutomationError::new(
                "invalid-feature",
                "Choose an existing feature of the requested fabrication kind.",
            ));
        }
    }
    serde_json::to_value(edit.apply(session).map_err(geometry)?).map_err(geometry)
}

fn relief(
    session: &mut NativeSession,
    input: Value,
    operation: &str,
) -> Result<Value, AutomationError> {
    let edit: TextureEdit = arguments(input)?;
    let actual = match edit {
        TextureEdit::Create { .. } => "create",
        TextureEdit::Update { .. } => "update",
        TextureEdit::Remove { .. } => "remove",
    };
    if actual != operation {
        return Err(AutomationError::new(
            "invalid-arguments",
            "Use the relief operation named by the tool.",
        ));
    }
    serde_json::to_value(edit.apply(session).map_err(geometry)?).map_err(geometry)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReliefRead {
    feature: Option<u64>,
}

fn read_relief(session: &NativeSession, input: Value) -> Result<Value, AutomationError> {
    let input: ReliefRead = arguments(input)?;
    Ok(json!({"layers":texture::read(session,input.feature).map_err(geometry)?}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

fn read_fabrication(session: &NativeSession, input: Value) -> Result<Value, AutomationError> {
    let _: Empty = arguments(input)?;
    serde_json::to_value(session.fabrication_snapshot().map_err(geometry)?).map_err(geometry)
}

fn prepare_drawing(
    session: &NativeSession,
    input: Value,
) -> Result<(PreparedFile, Value), AutomationError> {
    let request: DrawingRequest = arguments(input)?;
    let drawing = drawing::prepare(session, &request).map_err(geometry)?;
    let file = PreparedFile {
        name: drawing.file_name(),
        mime_type: drawing.format.mime_type().into(),
        bytes: drawing.bytes,
    };
    Ok((
        file,
        json!({"format":drawing.format,"scale":drawing.scale,"fits":drawing.fits}),
    ))
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type":"object","properties":properties,"required":required,"additionalProperties":false})
}
fn id() -> Value {
    json!({"type":"integer","minimum":1})
}
fn number() -> Value {
    json!({"type":"number"})
}
fn boolean() -> Value {
    json!({"type":"boolean"})
}
fn text() -> Value {
    json!({"type":"string"})
}
fn choice(values: &[&str]) -> Value {
    json!({"type":"string","enum":values})
}
fn vector(size: usize) -> Value {
    json!({"type":"array","minItems":size,"maxItems":size,"items":number()})
}
fn target() -> Value {
    object(json!({"feature":id(),"body":text()}), &["feature", "body"])
}
fn tagged(name: &str, value: Value) -> Value {
    object(json!({(name):value}), &[name])
}

fn fabrication_schema(kind: &str, update: bool) -> Value {
    let spec = match kind {
        "connect_mounts" => object(
            json!({"points":{"type":"array","minItems":2,"items":vector(3)},"node_radius":number(),"strut_radius":number(),"mode":choice(&["tree","complete"])}),
            &["points", "node_radius", "strut_radius", "mode"],
        ),
        "compound" => object(
            json!({"bodies":{"type":"array","uniqueItems":true,"items":text()}}),
            &["bodies"],
        ),
        _ => object(
            json!({"target":text(),"origin":vector(3),"axis":choice(&["x","y","z"]),"variant":fdm_schema()}),
            &["origin", "axis", "variant"],
        ),
    };
    let mut fields = json!({"name":text(),"spec":tagged(kind,spec),"suppressed":boolean()});
    if update {
        fields["feature"] = id();
        object(fields, &["feature", "name", "spec"])
    } else {
        object(fields, &["name", "spec"])
    }
}

fn fdm_schema() -> Value {
    let shape = |name, numeric: &[&str], other: &[(&str, Value)], optional: &[(&str, Value)]| {
        let mut properties = serde_json::Map::new();
        for field in numeric {
            properties.insert((*field).into(), number());
        }
        for (field, schema) in other.iter().chain(optional) {
            properties.insert((*field).into(), schema.clone());
        }
        let required = numeric
            .iter()
            .copied()
            .chain(other.iter().map(|(field, _)| *field))
            .collect::<Vec<_>>();
        tagged(name, object(Value::Object(properties), &required))
    };
    let byte = json!({"type":"integer","minimum":0,"maximum":255});
    let bridge = object(json!({"count":byte,"width":number()}), &["count", "width"]);
    let stop = json!({"oneOf":[tagged("origin",choice(&["x","y","z"])),tagged("datum",id()),tagged("explicit",object(json!({"point":vector(3),"normal":vector(3)}),&["point","normal"]))]});
    json!({"oneOf":[
        shape("corner_relief",&["radius","depth"],&[],&[]),
        shape("seam_groove",&["length","width","depth"],&[],&[]),
        shape("teardrop_hole",&["diameter","depth","roof_angle_deg"],&[("flat_top",boolean())],&[]),
        shape("hex_seat",&["across_flats","depth","compliance","slot_width"],&[],&[]),
        shape("crush_ribs",&["hole_diameter","rib_height","rib_width","depth"],&[("count",byte.clone())],&[]),
        shape("flexible_sleeve",&["outer_diameter","inner_diameter","length","slot_width","slot_length"],&[("count",byte.clone())],&[]),
        shape("nut_pocket",&["across_flats","depth","clearance"],&[],&[]),
        shape("insert_pocket",&["diameter","depth","clearance"],&[],&[("boss",vector(2))]),
        shape("enclosure_joint",&["width","length","height","wall","clearance"],&[("groove",boolean())],&[]),
        shape("membrane",&["width","length","thickness"],&[],&[("bridges",bridge)]),
        shape("calibration_coupon",&["diameter_start","diameter_step","spacing","margin","thickness"],&[("hole_count",byte)],&[]),
        shape("web",&["thickness","depth"],&[("sketch",id()),("lines",json!({"type":"array","items":text()})),("reverse",boolean()),("rib",boolean())],&[("extend_to_walls",boolean()),("stop_plane",stop)])
    ]})
}

fn texture_edit_schema(operation: &str) -> Value {
    let mut fields =
        json!({"operation":{"const":operation},"layerId":{"type":"string","format":"uuid"}});
    let mut required = vec!["operation", "layerId"];
    match operation {
        "create" => {
            fields["target"] = target();
            fields["layer"] = layer(false);
            required.extend(["target", "layer"]);
        }
        "update" => {
            fields["patch"] = layer(true);
            fields["appendMaskStrokes"] = strokes();
        }
        _ => {}
    }
    object(fields, &required)
}

fn strokes() -> Value {
    let stroke = object(
        json!({"center":vector(3),"normal":vector(3),"radius_mm":number(),"hardness":number(),"erase":boolean()}),
        &["center", "normal", "radius_mm", "hardness", "erase"],
    );
    json!({"type":"array","items":stroke})
}

fn layer(patch: bool) -> Value {
    let builtin = object(
        json!({"pattern":choice(&["noise","ridges","dots","knurling","hexagons","wood"])}),
        &["pattern"],
    );
    let image = object(
        json!({"width":{"type":"integer","minimum":1,"maximum":256},"height":{"type":"integer","minimum":1,"maximum":256},"pixels":{"type":"string","contentEncoding":"base64","maxLength":87384}}),
        &["width", "height", "pixels"],
    );
    let name = |snake, camel| if patch { camel } else { snake };
    let mut props = json!({"enabled":boolean(),"faces":{"type":"array","items":text()},"map":{"oneOf":[tagged("builtin",builtin),tagged("image",image)]},
        "projection":choice(&["triplanar","planar","cylindrical","spherical"]),"axis":choice(&["x","y","z"]),
        (name("height_mm","heightMm")):number(), (name("size_mm","sizeMm")):vector(2), (name("offset_mm","offsetMm")):vector(2),
        (name("rotation_deg","rotationDeg")):number(), "direction":choice(&["outward","inward","centered"]), "invert":boolean(),
        (name("boundary_fade_mm","boundaryFadeMm")):number(),"blend":choice(&["replace","add"]),
        "mask":object(json!({"base":boolean(),"strokes":strokes()}), &["base","strokes"])});
    if patch {
        props["target"] = target();
    }
    let required = if patch {
        Vec::new()
    } else {
        props
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
    };
    object(props.clone(), &required)
}

fn drawing_schema() -> Value {
    let scale = json!({"oneOf":[object(json!({"mode":{"const":"auto"}}),&["mode"]),object(json!({"mode":{"const":"explicit"},"numerator":{"type":"integer","minimum":1,"maximum":1000},"denominator":{"type":"integer","minimum":1,"maximum":1000}}),&["mode","numerator","denominator"])]});
    let settings = object(
        json!({"views":{"type":"array","minItems":1,"maxItems":7,"uniqueItems":true,"items":choice(&["front","back","top","bottom","right","left","isometric"])},
        "projection":choice(&["first-angle","third-angle"]),"sheetSize":choice(&["iso-a4","iso-a3","iso-a2","iso-a1","iso-a0","us-letter","us-tabloid"]),
        "orientation":choice(&["landscape","portrait"]),"scale":scale,"units":choice(&["mm","in"]),"hiddenLines":boolean(),"dimensions":boolean(),
        "titleBlock":object(json!({"title":text(),"drawingNumber":text(),"author":text(),"date":text(),"material":text()}),&[])}),
        &[],
    );
    object(
        json!({"format":choice(&["svg","dxf","pdf"]),"target":target(),"settings":settings}),
        &["format"],
    )
}
