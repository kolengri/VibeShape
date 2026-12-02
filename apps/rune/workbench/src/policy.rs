use serde_json::Value;
use solidcraft_engine::{
    doc::{Document, FeatureKind, drawing::template::BUILT_INS},
    find_command,
    io::vfs::{self, PathScope},
};

use crate::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    /// Parameter guide for the workbench palette.
    pub params: &'static str,
}

const COMMANDS: &[&str] = &[
    "sketch.create",
    "sketch.draw.dimensioned",
    "sketch.edit",
    "sketch.finish",
    "sketch.cancel",
    "sketch.inspect",
    "sketch.solve",
    "sketch.point",
    "sketch.point.divide",
    "sketch.line",
    "sketch.line.midpoint",
    "sketch.rectangle.two_point",
    "sketch.rectangle.center",
    "sketch.rectangle.three_point",
    "sketch.rectangle.rounded",
    "sketch.circle.center",
    "sketch.circle.two_point",
    "sketch.circle.three_point",
    "sketch.arc.center_point",
    "sketch.arc.three_point",
    "sketch.arc.tangent",
    "sketch.ellipse",
    "sketch.spline.control_knots",
    "sketch.slot.center_point",
    "sketch.polygon.circumscribed",
    "sketch.text",
    "sketch.edit_text",
    "sketch.break",
    "sketch.break_link",
    "sketch.chamfer.equal_distance",
    "sketch.pattern.rectangular",
    "sketch.pattern.circular",
    "sketch.move",
    "sketch.transform",
    "sketch.spline.fit_point",
    "sketch.spline.control_point",
    "sketch.slot.center_to_center",
    "sketch.polygon.inscribed",
    "sketch.construction",
    "sketch.dimension",
    "sketch.constraint.coincident",
    "sketch.constraint.collinear",
    "sketch.constraint.concentric",
    "sketch.constraint.equal",
    "sketch.constraint.fix",
    "sketch.constraint.horizontal",
    "sketch.constraint.midpoint",
    "sketch.constraint.parallel",
    "sketch.constraint.perpendicular",
    "sketch.constraint.pierce",
    "sketch.constraint.symmetry",
    "sketch.constraint.tangent",
    "sketch.constraint.vertical",
    "sketch.move_point",
    "sketch.delete",
    "sketch.trim",
    "sketch.trim.path",
    "sketch.extend",
    "sketch.fillet",
    "sketch.offset",
    "sketch.mirror",
    "sketch.project",
    "sketch.repair_link",
    "sketch.remove_link",
    "construct.plane",
    "construct.plane.offset",
    "construct.plane.at_angle",
    "construct.axis",
    "construct.point",
    "construct.point.vertex",
    "solid.box",
    "solid.cylinder",
    "solid.cone",
    "solid.sphere",
    "solid.torus",
    "solid.extrude",
    "solid.revolve",
    "solid.combine",
    "solid.fillet",
    "solid.chamfer",
    "solid.hole",
    "solid.thread",
    "solid.shell",
    "surface.thicken",
    "surface.offset",
    "solid.draft",
    "solid.sweep",
    "solid.pipe",
    "solid.loft",
    "solid.coil",
    "solid.mirror",
    "solid.pattern.rectangular",
    "solid.pattern.circular",
    "solid.pattern.path",
    "solid.split_body",
    "solid.split_face",
    "solid.offset_face",
    "solid.press_pull",
    "solid.move",
    "solid.align",
    "solid.scale",
    "solid.remove",
    "body.rename",
    "model.faces",
    "model.edges",
    "model.body_features",
    "view.pick",
    "select.set",
    "select.clear",
    "browser.visibility",
    "appearance.assign",
    "appearance.chain",
    "appearance.list",
    "material.assign",
    "material.list",
    "inspect.measure",
    "inspect.interference",
    "document.inspect",
    "document.revision",
    "parameters.add",
    "parameters.change",
    "parameters.list",
    "parameters.rename",
    "parameters.delete",
    "timeline.inspect",
    "timeline.edit",
    "timeline.rename",
    "timeline.group",
    "timeline.rename_group",
    "timeline.move_to_group",
    "timeline.ungroup",
    "timeline.suppress",
    "timeline.reorder",
    "timeline.roll_to",
    "timeline.roll_to_end",
    "timeline.delete",
    "edit.undo",
    "edit.redo",
    "component.create",
    "component.from_bodies",
    "component.activate",
    "component.list",
    "component.rename",
    "component.delete",
    "component.properties",
    "joint.origin",
    "joint.create",
    "joint.list",
    "joint.inspect",
    "joint.edit",
    "joint.delete",
    "joint.as_built",
    "joint.rigid_group",
    "joint.drive",
    "joint.limits",
    "joint.motion_link",
    "joint.solve",
    "occurrence.copy",
    "occurrence.move",
    "occurrence.ground",
    "selection.delete",
    "assembly.constraint.create",
    "assembly.constraint.edit",
    "assembly.bom",
    "motion.list",
    "motion.study",
    "motion.play",
    "motion.interference",
    "motion.delete",
    "drawing.create",
    "drawing.list",
    "drawing.inspect",
    "drawing.open",
    "drawing.close",
    "drawing.sheet.add",
    "drawing.sheet.set",
    "drawing.sheet.delete",
    "drawing.set",
    "drawing.update",
    "drawing.view.base",
    "drawing.view.projected",
    "drawing.view.inspect",
    "drawing.view.snapshot",
    "drawing.view.standard",
    "drawing.view.detail",
    "drawing.view.section",
    "drawing.view.edit",
    "drawing.view.move",
    "drawing.dimension.add",
    "drawing.dimension.edit",
    "drawing.dimension.inspect",
];

const EDIT_FIELDS: &[&str] = &[
    "angle",
    "angle2",
    "axis",
    "base",
    "center",
    "centred",
    "corner",
    "count",
    "diameter",
    "direction",
    "distance",
    "edges",
    "extent",
    "faces",
    "factor",
    "height",
    "length",
    "major_radius",
    "minor_radius",
    "offset",
    "operation",
    "pitch",
    "radius",
    "radius1",
    "radius2",
    "symmetric",
    "tangent_chain",
    "targets",
    "thickness",
    "turns",
    "width",
];

const EXTENT_FIELDS: &[&str] = &[
    "distance",
    "distance2",
    "direction",
    "from",
    "from_level",
    "from_curved_level",
    "to",
    "start_offset",
    "taper",
    "taper2",
];

pub(crate) fn descriptors() -> Vec<CommandDescriptor> {
    COMMANDS
        .iter()
        .filter_map(|id| find_command(id).filter(|spec| spec.planned.is_none()))
        .map(|spec| CommandDescriptor {
            id: spec.id,
            label: spec.label,
            params: match spec.id {
                "timeline.edit" => "feature: ID or name. set: geometric fields such as length, radius, or extent.distance. Use timeline.inspect for the current values.",
                "drawing.create" => "name?: text, template?: built-in template name, standard_views?: boolean, first_sheet_name?: text. Uses the current design.",
                "view.pick" => "rays: one {origin:[x,y,z],dir:[x,y,z]} in world coordinates. bodies?: [names]. Returns the nearest visible surface or null.",
                _ => spec.params,
            },
        })
        .collect()
}

pub(crate) fn validate_command(command: &str, params: &Value) -> Result<(), Error> {
    if command == crate::sketch_inference::ellipse_arc::EDIT {
        return crate::sketch_inference::ellipse_arc::validate(params);
    }
    if command == crate::history::repair::REPLACE {
        return serde_json::from_value::<crate::history::repair::Replacement>(params.clone())
            .map(|_| ())
            .map_err(|e| Error::InvalidParams(e.to_string()));
    }
    if command == crate::sketch_inference::APPLY {
        return crate::sketch_inference::validate(params);
    }
    if command == crate::texture::SET {
        if params["values"].get(crate::customizer::KEY).is_some() {
            return crate::customizer::validate_change(params);
        }
        if params["values"].get(crate::units::KEY).is_some() {
            return crate::units::validate_change(params);
        }
        return crate::texture::validate_change(params);
    }
    if !crate::NativeSession::commands()
        .iter()
        .any(|descriptor| descriptor.id == command)
    {
        return Err(Error::CommandNotAllowed(command.into()));
    }
    let params = params
        .as_object()
        .ok_or_else(|| Error::InvalidParams("expected a JSON object".into()))?;
    if params
        .get("live")
        .is_some_and(|value| value != &Value::Bool(false))
    {
        return Err(Error::InvalidParams(
            "live gestures require a dedicated editing session".into(),
        ));
    }
    if command == "view.pick"
        && (params
            .get("rays")
            .and_then(Value::as_array)
            .is_none_or(|rays| rays.len() != 1)
            || params
                .keys()
                .any(|key| !matches!(key.as_str(), "rays" | "bodies")))
    {
        return Err(Error::InvalidParams(
            "view.pick requires one ray and accepts only an optional body filter".into(),
        ));
    }
    if command == "sketch.draw.dimensioned" {
        let creator = params
            .get("command")
            .and_then(Value::as_str)
            .filter(|id| id.starts_with("sketch.") && *id != command)
            .ok_or_else(|| Error::InvalidParams("Choose a supported sketch shape".into()))?;
        let inputs = params
            .get("params")
            .ok_or_else(|| Error::InvalidParams("Missing shape parameters".into()))?;
        validate_command(creator, inputs)?;
    }
    if command == "timeline.edit" {
        let changes = params
            .get("set")
            .and_then(Value::as_object)
            .ok_or_else(|| Error::InvalidParams("timeline.edit requires a set object".into()))?;
        for (field, value) in changes {
            let allowed = match field.as_str() {
                "extent" => value.as_object().is_some_and(|extent| {
                    extent
                        .keys()
                        .all(|field| EXTENT_FIELDS.contains(&field.as_str()))
                }),
                field => field.strip_prefix("extent.").map_or_else(
                    || {
                        EDIT_FIELDS.contains(&field)
                            || crate::automation_adapters::modeling::edit_field(field)
                    },
                    |field| EXTENT_FIELDS.contains(&field),
                ),
            };
            if !allowed {
                return Err(Error::InvalidParams(format!(
                    "unsupported edit field {field}"
                )));
            }
        }
    }
    if matches!(command, "sketch.text" | "sketch.edit_text") {
        crate::automation_adapters::modeling::validate_text(params)?;
    }
    if command == "assembly.bom" && params.contains_key("path") {
        return Err(Error::InvalidParams(
            "Use the bill of materials export action to save a file.".into(),
        ));
    }
    if command == "selection.delete"
        && (params.len() != 1
            || params
                .get("occurrences")
                .and_then(Value::as_array)
                .is_none_or(|ids| ids.len() != 1 || ids[0].as_u64().is_none_or(|id| id == 0)))
    {
        return Err(Error::InvalidParams(
            "Delete one explicitly identified assembly occurrence.".into(),
        ));
    }
    if command == "drawing.create" {
        let local = params.get("source").is_none_or(Value::is_null);
        let built_in = params.get("template").is_none_or(|value| {
            value.is_null() || value.as_str().is_some_and(|name| BUILT_INS.contains(&name))
        });
        if !local || !built_in {
            return Err(Error::InvalidParams(
                "drawing.create requires the current design and a built-in template".into(),
            ));
        }
    }
    Ok(())
}

pub(crate) fn without_files<T>(action: impl FnOnce() -> T) -> T {
    vfs::scoped(Some(PathScope::default()), action)
}

/// Admit self-contained authored designs before asking the engine to evaluate their features.
pub(crate) fn validate_design(design: &Document) -> Result<(), Error> {
    crate::units::read(design)?;
    crate::texture::validate_document(design)?;
    crate::fabrication::validate_document(design)?;
    if design.newer_file.is_some()
        || !design.links.is_empty()
        || design.linked_bodies_left_out
        || !design.parts.is_empty()
        || !design.canvases.is_empty()
        || !design.point_clouds.is_empty()
        || !design.binary_data().is_empty()
        || !design.render.is_empty()
        || design.drawings.iter().any(|drawing| {
            drawing.newer_file.is_some()
                || drawing.sources.iter().any(|source| source.path.is_some())
        })
    {
        return Err(Error::Design(
            "Only supported self-contained workbench designs can be opened".into(),
        ));
    }

    for feature in &design.features {
        use FeatureKind::*;
        if !matches!(
            feature.kind,
            Sketch { .. }
                | Extrude { .. }
                | Revolve { .. }
                | Fillet { .. }
                | Chamfer { .. }
                | Box { .. }
                | Cylinder { .. }
                | Cone { .. }
                | Sphere { .. }
                | Torus { .. }
                | Combine { .. }
                | Hole { .. }
                | Thread { .. }
                | Shell { .. }
                | Thicken { .. }
                | Draft { .. }
                | Sweep { .. }
                | Pipe { .. }
                | Loft { .. }
                | Coil { .. }
                | Mirror { .. }
                | Pattern { .. }
                | ConstructionPlane { .. }
                | ConstructionAxis { .. }
                | ConstructionPoint { .. }
                | Split { .. }
                | SplitFace { .. }
                | OffsetFace { .. }
                | SurfaceOffset { .. }
                | Scale { .. }
                | Move { .. }
                | Remove { .. }
                | BodyTransfer { .. }
                | CapturePosition { .. }
                | Import { .. }
                | MeshImport { .. }
        ) {
            return Err(Error::Design(format!(
                "Unsupported feature in workbench design: {}",
                feature.name
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_palette_entry_is_an_implemented_unique_command() {
        let descriptors = descriptors();
        assert_eq!(descriptors.len(), COMMANDS.len());
        let unique: BTreeSet<_> = descriptors.iter().map(|descriptor| descriptor.id).collect();
        assert_eq!(descriptors.len(), unique.len());
        assert!(
            descriptors
                .iter()
                .all(|descriptor| !descriptor.label.is_empty())
        );
    }
}
