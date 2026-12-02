//! Recipe declarations are validated against an independent source model before append.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU32, Ordering},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::{
    Session, Snapshot,
    doc::{AxisRef, Document, Feature, FeatureKind, Operation, Param, PlaneRef, expr},
};
use vibeshape_recipes::{
    Declaration, DisplayUnits, FeatureType, Item, Kind, LEGACY_PART, NATIVE_MODULE,
};
pub use vibeshape_recipes::{Recipe, RecipeDraft, Recorded, Recording, Summary};

use crate::{Capture, Error, NativeSession, archive, check_model, customizer, policy, scene};

mod legacy;

pub(crate) fn new_identity() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl NativeSession {
    pub fn preview_recipe(&self, recipe: &Recipe) -> Result<Capture<RecipeDraft>, Error> {
        policy::without_files(|| {
            let mut candidate = self.engine.scratch();
            let summary = prepare(&mut candidate, recipe)?;
            let draft = RecipeDraft {
                recipe: recipe.clone(),
                source_revision: self.source_revision(),
                session: self.recipe_identity,
                source_fingerprint: self.content_fingerprint()?,
                preview_fingerprint: fingerprint(&candidate)?,
                summary,
            };
            scene::capture(&candidate, draft, self.source_revision())
        })
    }

    pub fn apply_recipe(&mut self, draft: &RecipeDraft) -> Result<Capture<Summary>, Error> {
        if self.recipe_identity != draft.session
            || self.source_revision() != draft.source_revision
            || self.content_fingerprint()? != draft.source_fingerprint
        {
            return Err(invalid(
                "The design changed. Run and preview the recipe again.",
            ));
        }
        self.commit_recipe(&draft.recipe, |candidate, summary, revision| {
            if fingerprint(candidate)? != draft.preview_fingerprint {
                return Err(invalid("This recipe differs from the preview"));
            }
            scene::capture(candidate, summary, revision)
        })
    }

    pub(crate) fn replay_recipe(&mut self, recipe: &Recipe) -> Result<(), Error> {
        self.commit_recipe(recipe, |_, _, _| Ok(()))
    }

    fn commit_recipe<R>(
        &mut self,
        recipe: &Recipe,
        capture: impl FnOnce(&Session, Summary, u64) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.transact(
            crate::archive::EditRef::Recipe(recipe),
            None,
            |original, candidate| {
                let summary = prepare(candidate, recipe)?;
                candidate.undo.push(Snapshot::of(original, "Apply recipe"));
                Ok(summary)
            },
            capture,
        )
    }

    pub fn export_recipe(&self) -> Result<Recipe, Error> {
        policy::without_files(|| {
            let design = self.engine.design();
            export_limits(&design)?;
            to_recipe(&self.engine, &design, None)
        })
    }

    pub fn start_recipe_recording(&self) -> Result<Recording, Error> {
        editable(&self.engine)?;
        Ok(Recording {
            session: self.recipe_identity,
            existing: self
                .engine
                .doc
                .features
                .iter()
                .map(|feature| feature.id)
                .collect(),
        })
    }

    pub fn stop_recipe_recording(&self, recording: &Recording) -> Result<Recorded, Error> {
        if recording.session != self.recipe_identity {
            return Err(invalid("The recording belongs to a different open design"));
        }
        policy::without_files(|| {
            editable(&self.engine)?;
            let before: BTreeSet<_> = recording.existing.iter().copied().collect();
            let design = self.engine.design();
            let new: BTreeSet<_> = design
                .features
                .iter()
                .filter(|feature| !before.contains(&feature.id))
                .map(|feature| feature.id)
                .collect();
            if new.is_empty() {
                return Err(invalid(
                    "There are no surviving new History items to record",
                ));
            }
            let recipe = to_recipe(&self.engine, &design, Some(&new))?;
            Ok(Recorded {
                recorded: new.len(),
                dependencies: recipe.history.len() - new.len(),
                recipe,
            })
        })
    }
}

fn fingerprint(session: &Session) -> Result<[u8; 32], Error> {
    let bytes = solidcraft_engine::io::write_design_container(&session.design())
        .map_err(|error| invalid(error.to_string()))?;
    Ok(archive::hash(&bytes))
}

fn editable(session: &Session) -> Result<(), Error> {
    if session.active_sketch.is_some()
        || session.open_drawing.is_some()
        || session.doc.marker.is_some()
    {
        return Err(invalid(
            "Finish the current editor and return to the end of History first",
        ));
    }
    Ok(())
}

fn prepare(candidate: &mut Session, recipe: &Recipe) -> Result<Summary, Error> {
    editable(candidate)?;
    recipe.validate().map_err(recipe_error)?;
    let mut source = source_document(recipe)?;
    let user_variables: BTreeSet<_> = source
        .params
        .iter()
        .filter(|param| !param.model)
        .map(|param| param.name.clone())
        .collect();
    let sliders = customizer::read(&source)?;
    if candidate.doc.params.len() + source.params.len() > solidcraft_engine::doc::MAX_PARAMS {
        return Err(invalid("The recipe exceeds the model parameter limit"));
    }
    let used_params = candidate
        .doc
        .all_param_exprs()
        .into_iter()
        .map(|(name, _, _)| name)
        .chain(
            candidate
                .doc
                .text_params
                .iter()
                .map(|param| param.name.clone()),
        )
        .collect();
    let renames = rename_params(&mut source, used_params)?;
    let evaluated = Session::new(source);
    check_model(&evaluated)?;

    let mut used_bodies: BTreeSet<String> = candidate
        .model
        .state()
        .bodies
        .iter()
        .map(|body| body.name.clone())
        .collect();
    used_bodies.extend(candidate.doc.reserved_body_names.iter().cloned());
    used_bodies.extend(
        candidate
            .doc
            .features
            .iter()
            .flat_map(|f| f.body_names.iter().cloned()),
    );

    let mut ids = BTreeMap::new();
    let mut names = BTreeMap::new();
    let mut bodies = BTreeMap::new();
    for feature in &evaluated.doc.features {
        let mut copy = feature.clone();
        let added = outputs(&evaluated, feature.id);
        validate_isolated(feature, &bodies)?;
        copy.id = 0;
        let name_taken = |name: &str| {
            candidate
                .doc
                .features
                .iter()
                .any(|entry| solidcraft_engine::doc::same_feature_name(&entry.name, name))
        };
        if name_taken(&copy.name) {
            copy.name = solidcraft_engine::doc::copy_name(&copy.name, name_taken);
        }
        copy.kind.remap_refs(&ids, &names);
        copy.kind.remap_bodies(&bodies);
        for participant in &mut copy.participants {
            *participant = bodies
                .get(participant)
                .ok_or_else(|| invalid("Missing recipe participant"))?
                .clone();
        }
        // Reserve all created body names before admitting the next declaration.
        copy.requested_body_names = added
            .iter()
            .map(|name| {
                let new = if used_bodies.contains(name) {
                    solidcraft_engine::doc::copy_name(name, |test| used_bodies.contains(test))
                } else {
                    name.clone()
                };
                used_bodies.insert(new.clone());
                bodies.insert(name.clone(), new.clone());
                new
            })
            .collect();
        copy.body_names = std::mem::take(&mut copy.requested_body_names);
        ids.insert(
            feature.id,
            candidate
                .doc_mut()
                .insert_feature(copy.clone(), Vec::new())
                .map_err(doc_error)?,
        );
        names.insert(feature.name.clone(), copy.name);
    }
    // Sketch dimensions refer to model parameters in the reconstructed source.
    candidate
        .doc_mut()
        .params
        .extend(evaluated.doc.params.iter().cloned());
    if !sliders.is_empty() {
        let aliases: BTreeMap<_, _> = renames
            .iter()
            .map(|(from, to)| (from.as_str(), to.as_str()))
            .collect();
        let mut destination = customizer::read(&candidate.doc)?;
        destination.extend(sliders.into_iter().map(|(name, slider)| {
            let name = aliases
                .get(name.as_str())
                .map_or(name.as_str(), |renamed| *renamed)
                .to_owned();
            (name, slider)
        }));
        save_sliders(candidate.doc_mut(), destination)?;
    }
    candidate
        .doc_mut()
        .param_comments
        .extend(evaluated.doc.param_comments.clone());
    for id in ids.values() {
        candidate.doc_mut().name_feature_inputs(*id);
    }
    candidate.refresh();
    check_model(candidate)?;
    let reservations = ids
        .values()
        .copied()
        .filter(|id| {
            candidate
                .model
                .result(*id)
                .is_some_and(|result| !result.skipped)
        })
        .flat_map(|id| outputs(candidate, id))
        .filter(|name| solidcraft_engine::doc::is_counted_body_name(name))
        .collect::<BTreeSet<_>>();
    if !reservations.is_subset(&candidate.doc.reserved_body_names) {
        candidate.doc_mut().reserved_body_names.extend(reservations);
        candidate.refresh();
        check_model(candidate)?;
    }
    Ok(Summary {
        sketches: recipe.sketches.len(),
        features: recipe.features.len(),
        variables: user_variables.len(),
        variable_renames: renames
            .into_iter()
            .filter(|(from, _)| user_variables.contains(from))
            .collect(),
    })
}

fn rename_params(
    source: &mut Document,
    mut used: BTreeSet<String>,
) -> Result<Vec<(String, String)>, Error> {
    let mut renames = Vec::new();
    let params: Vec<_> = source
        .all_param_exprs()
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    let originals: BTreeSet<_> = params.iter().collect();
    for param in &params {
        if used.insert(param.clone()) {
            continue;
        }
        let fresh = (2..)
            .map(|n| format!("{param}_{n}"))
            .find(|name| !used.contains(name) && !originals.contains(name))
            .expect("finite parameter names");
        source.rename_param(param, &fresh).map_err(doc_error)?;
        used.insert(fresh.clone());
        renames.push((param.clone(), fresh));
    }
    Ok(renames)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchDeclaration {
    id: String,
    native: Feature,
}

#[derive(Serialize, Deserialize)]
struct ParameterDeclaration {
    #[serde(flatten)]
    parameter: Param,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    customizer: Option<customizer::Slider>,
}

fn save_sliders(design: &mut Document, table: customizer::Table) -> Result<(), Error> {
    if !table.is_empty() {
        let value = serde_json::to_value(table).map_err(|error| invalid(error.to_string()))?;
        design.metadata.0.insert(customizer::KEY.into(), value);
    }
    customizer::validate(design)
}

fn source_document(recipe: &Recipe) -> Result<Document, Error> {
    let mut design = Document::new(&recipe.name);
    let native = recipe
        .features
        .iter()
        .all(|f| f.kind.module_id == NATIVE_MODULE)
        && recipe.sketches.iter().all(|s| s.get("native").is_some());
    let original = recipe
        .features
        .iter()
        .all(|f| legacy::is_module(&f.kind.module_id))
        && recipe.sketches.iter().all(|s| s.get("native").is_none());
    if !native && !original {
        return Err(invalid("Unsupported or mixed recipe feature registry"));
    }
    let variables: Vec<ParameterDeclaration> = if native {
        recipe
            .variables
            .iter()
            .cloned()
            .map(serde_json::from_value)
            .collect::<Result<_, _>>()
            .map_err(|error| invalid(format!("Invalid parameter: {error}")))?
    } else {
        legacy::variables(&recipe.variables)?
    };
    let mut sliders = customizer::Table::new();
    for variable in variables {
        if let Some(slider) = variable.customizer {
            sliders.insert(variable.parameter.name.clone(), slider);
        }
        design.params.push(variable.parameter);
    }
    save_sliders(&mut design, sliders)?;
    let mut legacy_refs = legacy::References::default();
    for item in &recipe.history {
        let mut output = None;
        let feature = match item.kind {
            Kind::Sketch if native => {
                let value = recipe
                    .sketches
                    .iter()
                    .find(|value| value["id"] == item.id)
                    .expect("declared sketch");
                let SketchDeclaration { id, native } = serde_json::from_value(value.clone())
                    .map_err(|error| invalid(format!("Invalid sketch: {error}")))?;
                if id != key(native.id) || !matches!(native.kind, FeatureKind::Sketch { .. }) {
                    return Err(invalid("Invalid sketch identity or kind"));
                }
                native
            }
            Kind::Sketch => {
                let value = recipe
                    .sketches
                    .iter()
                    .find(|value| value["id"] == item.id)
                    .expect("declared sketch");
                legacy::convert_sketch(value, &mut design)?
            }
            Kind::Feature => {
                let feature = recipe
                    .features
                    .iter()
                    .find(|feature| feature.id == item.id)
                    .expect("declared feature");
                if native {
                    read_native(feature, &design)?
                } else {
                    let (converted, body) =
                        legacy::convert_feature(feature, &design, &legacy_refs)?;
                    output = body;
                    converted
                }
            }
        };
        restrict_feature(&feature)?;
        validate_dependencies(&design.features, &feature)?;
        let id = design
            .insert_feature(feature, Vec::new())
            .map_err(doc_error)?;
        if !native {
            legacy_refs.insert(&item.id, id, output);
        }
    }
    validate_params(&design)?;
    policy::validate_design(&design)?;
    Ok(design)
}

fn validate_params(design: &Document) -> Result<(), Error> {
    let mut names = BTreeSet::new();
    for param in &design.params {
        if Document::param_name_problem(&param.name).is_some()
            || !names.insert(param.name.as_str())
            || param.name.len() > 96
            || param.expr.len() > 4096
            || param.comment.len() > 4096
            || param.unit.len() > 16
        {
            return Err(invalid("Invalid or duplicate recipe parameter"));
        }
    }
    let expressions = design.all_param_exprs();
    let available: BTreeSet<_> = expressions
        .iter()
        .map(|(name, _, _)| name.as_str())
        .collect();
    for (name, expression, _) in &expressions {
        if expr::references(expression)
            .iter()
            .any(|reference| !available.contains(reference.as_str()))
        {
            return Err(invalid(format!(
                "Parameter {name} has an external reference"
            )));
        }
    }
    for feature in &design.features {
        if feature.kind.expressions().into_iter().any(|expression| {
            expr::references(expression)
                .iter()
                .any(|reference| !available.contains(reference.as_str()))
        }) {
            return Err(invalid(format!(
                "{} has a parameter outside the recipe",
                feature.name
            )));
        }
    }
    Ok(())
}

fn read_native(declaration: &Declaration, design: &Document) -> Result<Feature, Error> {
    let feature: Feature = serde_json::from_value(declaration.parameters.clone())
        .map_err(|error| invalid(format!("Invalid native feature: {error}")))?;
    if declaration.kind.type_id != native_type(&feature)?
        || declaration.kind.module_version != "1.0.0"
        || declaration.kind.schema_version != 1
        || declaration.id != key(feature.id)
        || declaration.label != feature.name
        || declaration.suppressed != feature.suppressed
        || !declaration.references.is_empty()
        || !declaration.semantic_inputs.is_empty()
        || matches!(feature.kind, FeatureKind::Sketch { .. })
    {
        return Err(invalid(
            "Native declaration metadata does not match its feature",
        ));
    }
    if declaration.dependencies
        != dependencies(&design.features, &feature)
            .into_iter()
            .map(key)
            .collect::<Vec<_>>()
    {
        return Err(invalid(
            "Native declaration dependencies do not match its feature",
        ));
    }
    Ok(feature)
}

fn validate_dependencies(prior: &[Feature], feature: &Feature) -> Result<(), Error> {
    for id in feature.kind.input_sketches() {
        if !prior
            .iter()
            .any(|f| f.id == id && matches!(f.kind, FeatureKind::Sketch { .. }))
        {
            return Err(invalid("A required recipe sketch is unavailable"));
        }
    }
    // Construction plane references can be nested under local offset or flipped planes.
    let plane = match &feature.kind {
        FeatureKind::ConstructionPlane { plane } | FeatureKind::Sketch { plane, .. } => Some(plane),
        _ => None,
    };
    if let Some(plane) = plane {
        validate_plane(plane, prior)?;
    }
    Ok(())
}

fn validate_plane(plane: &PlaneRef, prior: &[Feature]) -> Result<(), Error> {
    match plane {
        PlaneRef::Origin { .. } | PlaneRef::Custom { .. } | PlaneRef::Placed { .. } => Ok(()),
        PlaneRef::Offset { base, .. } | PlaneRef::Flipped { base, .. } => {
            validate_plane(base, prior)
        }
        PlaneRef::AtAngle {
            base,
            line: None,
            pivot: None,
            ..
        } => validate_plane(base, prior),
        PlaneRef::Construction {
            feature,
            placement: None,
        } if prior.iter().any(|f| {
            f.id == feature.0 && matches!(f.kind, FeatureKind::ConstructionPlane { .. })
        }) =>
        {
            Ok(())
        }
        _ => Err(invalid(
            "Model-supported and external sketch planes require a native backup",
        )),
    }
}

fn validate_isolated(feature: &Feature, names: &BTreeMap<String, String>) -> Result<(), Error> {
    if feature
        .kind
        .input_bodies()
        .iter()
        .chain(&feature.participants)
        .any(|name| !names.contains_key(name))
    {
        return Err(invalid(format!(
            "{} refers to a body outside the recipe",
            feature.name
        )));
    }
    Ok(())
}

fn restrict_feature(feature: &Feature) -> Result<(), Error> {
    use FeatureKind::*;
    let supported = match &feature.kind {
        Box { operation, .. }
        | Sphere { operation, .. }
        | Torus { operation, .. }
        | Cone { operation, .. } => *operation == Operation::NewBody,
        Cylinder {
            operation,
            references,
            ..
        } => *operation == Operation::NewBody && references.is_empty(),
        ConstructionPlane { .. } => true,
        ConstructionPoint {
            def:
                solidcraft_engine::doc::construct::PointDef::At {
                    point: solidcraft_engine::doc::construct::GeoRef::Point { .. },
                },
        } => true,
        Sketch { sketch, .. } => {
            sketch.links.is_empty() && sketch.wires.is_empty() && sketch.wire_constraints.is_empty()
        }
        Extrude {
            extent,
            operation,
            targets,
            ..
        } => {
            !extent.through_all
                && !extent.through_all2
                && extent.to.is_none()
                && extent.to2.is_none()
                && extent.from.is_none()
                && (*operation == Operation::NewBody || !targets.is_empty())
        }
        Revolve {
            axis,
            to,
            operation,
            targets,
            ..
        } => {
            let independent_axis = match axis {
                AxisRef::SketchLine { sketch: None, .. }
                | AxisRef::SketchAxis { .. }
                | AxisRef::World { .. }
                | AxisRef::Line { .. } => true,
                _ => false,
            };
            independent_axis
                && to.is_none()
                && (*operation == Operation::NewBody || !targets.is_empty())
        }
        Loft {
            sections,
            rails,
            operation,
            targets,
            ..
        } => {
            rails.is_empty()
                && !sections.is_empty()
                && (*operation == Operation::NewBody || !targets.is_empty())
                && serde_json::to_value(sections).is_ok_and(|value| {
                    value.as_array().is_some_and(|sections| {
                        sections
                            .iter()
                            .all(|section| section.get("sketch").and_then(Value::as_u64).is_some())
                    })
                })
        }
        Combine {
            placement,
            offset_faces,
            ..
        } => placement.is_empty() && offset_faces.is_empty(),
        Scale { bodies, about, .. } => {
            !bodies.is_empty()
                && matches!(
                    about,
                    None | Some(solidcraft_engine::doc::ScaleAbout::Centre)
                        | Some(solidcraft_engine::doc::ScaleAbout::Pick {
                            at: solidcraft_engine::doc::construct::GeoRef::Point { .. }
                        })
                )
        }
        Move {
            bodies,
            rotate_about,
            carry,
            leave,
            copy_frames,
            ..
        } => {
            !bodies.is_empty()
                && rotate_about.is_none()
                && carry.is_empty()
                && leave.is_empty()
                && copy_frames.is_empty()
        }
        _ => false,
    };
    if !supported
        || feature.component != 0
        || feature.inserted
        || !feature.edge_refs.is_empty()
        || !feature.edge_names.is_empty()
        || !feature.face_names.is_empty()
        || !feature.link_faces.is_empty()
        || !feature.link_threads.is_empty()
        || feature.id == 0
        || feature.name.len() > 240
        || feature.name.chars().any(char::is_control)
        || feature.requested_body_names.len() + feature.body_names.len() > 508
    {
        return Err(invalid(format!(
            "{} contains unsupported authored content. Save a native backup.",
            feature.name
        )));
    }
    Ok(())
}

pub(crate) fn outputs(session: &Session, feature_id: u64) -> Vec<String> {
    let feature = session.doc.feature(feature_id).expect("output feature");
    let shown = session
        .model
        .result(feature_id)
        .map(|result| {
            result
                .state
                .bodies
                .iter()
                .filter(|body| body.feature == feature_id && body.source_name.is_none())
                .map(|body| body.name.clone())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if shown.is_empty() {
        feature.body_names.clone()
    } else {
        shown
    }
}

pub(crate) fn dependencies(prior: &[Feature], feature: &Feature) -> Vec<u64> {
    let inputs = feature.kind.input_sketches();
    let bodies = feature.kind.input_bodies();
    prior
        .iter()
        .filter(|parent| {
            inputs.contains(&parent.id)
                || feature.kind.names_feature(parent.id, &parent.name)
                || parent
                    .body_names
                    .iter()
                    .any(|name| bodies.contains(name) || feature.participants.contains(name))
        })
        .map(|parent| parent.id)
        .collect()
}

fn to_recipe(
    session: &Session,
    design: &Document,
    selected: Option<&BTreeSet<u64>>,
) -> Result<Recipe, Error> {
    let mut included = selected
        .cloned()
        .unwrap_or_else(|| design.features.iter().map(|f| f.id).collect());
    // Resolve body names as actually evaluated, including renamed outputs and boolean producers.
    let mut features = design.features.clone();
    for feature in &mut features {
        feature.body_names = outputs(session, feature.id);
    }
    for (index, feature) in features.iter().enumerate().rev() {
        if included.contains(&feature.id) {
            included.extend(dependencies(&features[..index], feature));
        }
    }
    let display = serde_json::to_value(crate::units::read(design)?)
        .map_err(|error| invalid(error.to_string()))?;
    let display_units: DisplayUnits =
        serde_json::from_value(display).map_err(|error| invalid(error.to_string()))?;
    let sliders = customizer::read(design)?;
    let mut recipe = Recipe {
        format: "vibeshape.recipe".into(),
        version: 1,
        name: design.name.clone(),
        display_units,
        variables: design
            .params
            .iter()
            .map(|param| {
                serde_json::to_value(ParameterDeclaration {
                    parameter: param.clone(),
                    customizer: sliders.get(&param.name).cloned(),
                })
                .expect("serializable parameter")
            })
            .collect(),
        sketches: Vec::new(),
        features: Vec::new(),
        history: Vec::new(),
    };
    let mut exported = Vec::new();
    for feature in features
        .into_iter()
        .filter(|feature| included.contains(&feature.id))
    {
        restrict_feature(&feature)?;
        validate_dependencies(&exported, &feature)?;
        let id = key(feature.id);
        let kind = if matches!(feature.kind, FeatureKind::Sketch { .. }) {
            recipe.sketches.push(json!({"id": id, "native": &feature}));
            Kind::Sketch
        } else {
            recipe.features.push(Declaration {
                schema_version: 1,
                id: id.clone(),
                label: feature.name.clone(),
                kind: FeatureType {
                    module_id: NATIVE_MODULE.into(),
                    module_version: "1.0.0".into(),
                    type_id: native_type(&feature)?,
                    schema_version: 1,
                },
                parameters: serde_json::to_value(&feature)
                    .map_err(|error| invalid(error.to_string()))?,
                dependencies: dependencies(&exported, &feature)
                    .into_iter()
                    .map(key)
                    .collect(),
                references: Vec::new(),
                semantic_inputs: Vec::new(),
                suppressed: feature.suppressed,
            });
            Kind::Feature
        };
        recipe.history.push(Item { kind, id });
        exported.push(feature);
    }
    recipe.validate().map_err(recipe_error)?;
    Ok(recipe)
}

fn export_limits(design: &Document) -> Result<(), Error> {
    let untouched = Document::new(&design.name);
    let mut data = serde_json::to_value(design).map_err(|error| invalid(error.to_string()))?;
    let default = serde_json::to_value(untouched).map_err(|error| invalid(error.to_string()))?;
    let map = data
        .as_object_mut()
        .expect("native design serializes as an object");
    for key in [
        "name",
        "units",
        "next_id",
        "reserved_body_names",
        "features",
        "params",
        "param_comments",
        "format",
        "format_pending",
    ] {
        map.remove(key);
    }
    if design
        .metadata
        .0
        .keys()
        .any(|key| !matches!(key.as_str(), crate::units::KEY | customizer::KEY))
        || !design.plugin_data.is_empty()
        || design.newer_file.is_some()
    {
        return Err(invalid("Project metadata requires a native backup"));
    }
    map.remove("metadata");
    if map
        .iter()
        .any(|(key, value)| default.get(key) != Some(value))
    {
        return Err(invalid(
            "This project contains content that requires a native backup",
        ));
    }
    if design
        .features
        .iter()
        .any(|f| !f.requested_body_names.is_empty())
    {
        return Err(invalid("Custom body names require a native backup"));
    }
    Ok(())
}

fn native_type(feature: &Feature) -> Result<String, Error> {
    let feature =
        serde_json::to_value(&feature.kind).map_err(|error| invalid(error.to_string()))?;
    let key = feature["type"]
        .as_str()
        .ok_or_else(|| invalid("Native feature type is missing"))?;
    Ok(format!("{NATIVE_MODULE}.{key}"))
}

fn key(id: u64) -> String {
    format!("sc-{id}")
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidParams(message.into())
}

fn recipe_error(error: vibeshape_recipes::Error) -> Error {
    invalid(error.to_string())
}

fn doc_error(error: solidcraft_engine::doc::DocError) -> Error {
    invalid(error.to_string())
}

#[cfg(test)]
mod tests;
