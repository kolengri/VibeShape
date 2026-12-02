//! Typed fabrication operations backed by exact SolidCraft solids and native feature history.

mod geometry;
mod types;
mod web;

pub use types::*;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcore_record::brep::{Brep, part};
use solidcore_record::{Plane, Vec2, Vec3};
use solidcraft_engine::{
    Session, Snapshot,
    doc::{Document, FeatureKind, ModelState, Operation, TimelineGroup},
    kernel::{Body, BoolOp, NativeRecordBody, records_from_bodies},
};

use crate::{Capture, Error, NativeSession, check_model, policy, scene};
use geometry::{change, err, valid_solid};

const KEY: &str = "org.vibeshape.fabrication";
const MAX_FEATURES: usize = 128;

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    version: u8,
    features: Vec<FabricationFeature>,
}

impl NativeSession {
    pub fn fabrication_snapshot(&self) -> Result<FabricationSnapshot, Error> {
        policy::without_files(|| snapshot(&self.engine, self.source_revision()))
    }

    /// Copy the exact face centroid in world millimeters as a non-associative mount point.
    pub fn mount_face_center(&self, body: &str, face: u32) -> Result<[f64; 3], Error> {
        policy::without_files(|| {
            let element = self.inspect_element(crate::inspection::Reference {
                body: body.into(),
                kind: crate::inspection::Kind::Face,
                index: face as usize,
            })?;
            element
                .points
                .first()
                .map(|point| point.xyz)
                .ok_or_else(|| err("The picked face has no centroid"))
        })
    }

    /// Materialize the exact, non-fused compound in its authored member order.
    pub fn compound_geometry(&self, feature: u64) -> Result<Brep, Error> {
        let ledger = ledger(&self.engine.doc)?;
        let input = ledger
            .features
            .iter()
            .find_map(|entry| match &entry.spec {
                FabricationSpec::Compound(input) if entry.id == feature => Some(input),
                _ => None,
            })
            .ok_or_else(|| err("The compound feature is unavailable"))?;
        let result = self
            .engine
            .model
            .result(feature)
            .filter(|result| !result.skipped)
            .ok_or_else(|| err("The compound is outside the active timeline"))?;
        compound_record(&result.state, input)
    }

    pub fn preview_fabrication(
        &self,
        request: &FabricationRequest,
    ) -> Result<Capture<FabricationSnapshot>, Error> {
        self.check_fabrication_revision(request)?;
        policy::without_files(|| {
            let mut candidate = self.engine.scratch();
            prepare(&mut candidate, request)?;
            check_model(&candidate)?;
            scene::capture(
                &candidate,
                snapshot(&candidate, self.source_revision())?,
                self.source_revision(),
            )
        })
    }

    pub fn apply_fabrication(
        &mut self,
        request: &FabricationRequest,
    ) -> Result<Capture<FabricationSnapshot>, Error> {
        self.check_fabrication_revision(request)?;
        self.fabricate(request, |engine, revision| {
            scene::capture(engine, snapshot(engine, revision)?, revision)
        })
    }

    pub(crate) fn replay_fabrication(&mut self, request: &FabricationRequest) -> Result<(), Error> {
        self.fabricate(request, |_, _| Ok(()))
    }

    fn fabricate<T>(
        &mut self,
        request: &FabricationRequest,
        capture: impl FnOnce(&Session, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.transact(
            crate::archive::EditRef::Fabrication(request),
            None,
            |original, candidate| {
                prepare(candidate, request)?;
                check_model(candidate)?;
                candidate
                    .undo
                    .push(Snapshot::of(original, request.name.trim()));
                Ok(())
            },
            |candidate, (), revision| capture(candidate, revision),
        )
    }

    fn check_fabrication_revision(&self, request: &FabricationRequest) -> Result<(), Error> {
        if self.source_revision() != request.source_revision {
            return Err(err(
                "The source model changed. Refresh the fabrication draft.",
            ));
        }
        Ok(())
    }
}

fn snapshot(engine: &Session, source_revision: u64) -> Result<FabricationSnapshot, Error> {
    let model = engine.model.state();
    let bodies = model
        .bodies
        .iter()
        .filter(|body| body.source_name.is_none() && !body.body.is_mesh())
        .map(|body| body.name.clone())
        .collect();
    let sketches = model
        .sketches
        .iter()
        .filter_map(|sketch| {
            let lines = sketch
                .sketch
                .curves
                .iter()
                .filter(|curve| web::is_line(curve))
                .map(|curve| curve.id.clone())
                .collect::<Vec<_>>();
            (!lines.is_empty()).then(|| FabricationSketch {
                id: sketch.feature,
                name: sketch.name.clone(),
                lines,
            })
        })
        .collect();
    let features = ledger(&engine.doc)?
        .features
        .into_iter()
        .filter(|feature| {
            feature
                .steps
                .iter()
                .all(|id| engine.doc.feature(*id).is_some())
        })
        .collect();
    let planes = model
        .construct
        .iter()
        .filter(|item| {
            matches!(
                item.geom,
                solidcraft_engine::doc::construct::ConstructGeom::Plane(_)
            )
        })
        .map(|item| FabricationDatum {
            id: item.feature,
            name: item.name.clone(),
        })
        .collect();
    Ok(FabricationSnapshot {
        source_revision,
        bodies,
        sketches,
        planes,
        features,
    })
}

fn ledger(document: &Document) -> Result<Ledger, Error> {
    let Some(value) = document.metadata.0.get(KEY) else {
        return Ok(Ledger::default());
    };
    let ledger: Ledger =
        serde_json::from_value(value.clone()).map_err(|error| err(error.to_string()))?;
    let mut ids = BTreeSet::new();
    if ledger.version != 1
        || ledger.features.len() > MAX_FEATURES
        || ledger.features.iter().any(|entry| {
            entry.name.trim().is_empty()
                || entry.name.len() > 128
                || entry.steps.last() != Some(&entry.id)
                || !(entry.steps.len() == 1 || entry.steps.len() == 3)
                || entry.steps.iter().any(|step| !ids.insert(*step))
        })
    {
        return Err(err("Saved fabrication metadata is invalid or unsupported"));
    }
    Ok(ledger)
}

pub(crate) fn validate_document(document: &Document) -> Result<(), Error> {
    ledger(document).map(|_| ())
}

fn prepare(session: &mut Session, request: &FabricationRequest) -> Result<(), Error> {
    let name = request.name.trim();
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(err("Enter a fabrication feature name of 1 to 128 bytes"));
    }
    if session.active_sketch.is_some() || session.open_drawing.is_some() {
        return Err(err("Finish the current editor before applying fabrication"));
    }
    let mut ledger = ledger(&session.doc)?;
    let previous = request
        .feature
        .map(|id| {
            ledger
                .features
                .iter()
                .find(|entry| entry.id == id)
                .cloned()
                .ok_or_else(|| err("The fabrication feature no longer exists"))
        })
        .transpose()?;
    if previous.is_none() && ledger.features.len() >= MAX_FEATURES {
        return Err(err("The design already has 128 fabrication features"));
    }
    let first = previous.as_ref().map(|feature| feature.steps[0]);
    let suppressed = request.suppressed.unwrap_or_else(|| {
        first
            .and_then(|id| session.doc.feature(id))
            .is_some_and(|feature| feature.suppressed)
    });
    let model = first.map_or_else(
        || session.model.state(),
        |id| session.model.state_before(id),
    );
    let namespace = first.unwrap_or(session.doc.next_id.max(1));
    let plans = plans(request, &model, namespace)?;
    let steps = if let Some(previous) = &previous {
        if previous.steps.len() != plans.len() || !same_kind(&previous.spec, &request.spec) {
            return Err(err(
                "A fabrication edit must preserve its operation kind and target mode",
            ));
        }
        install_edit(session.doc_mut(), name, &previous.steps, plans)?;
        previous.steps.clone()
    } else {
        install_new(session.doc_mut(), name, plans)?
    };
    if steps.len() > 1 {
        let document = session.doc_mut();
        if let Some(group) = document
            .timeline_groups
            .iter_mut()
            .find(|group| group.features == steps)
        {
            group.name = name.to_owned();
        } else {
            let id = document
                .allocate_id()
                .map_err(|error| err(error.to_string()))?;
            document.timeline_groups.push(TimelineGroup {
                id,
                name: name.to_owned(),
                features: steps.clone(),
                ..TimelineGroup::default()
            });
        }
    }
    let id = *steps.last().expect("a fabrication plan has a result");
    ledger.version = 1;
    let entry = FabricationFeature {
        id,
        name: name.into(),
        spec: request.spec.clone(),
        steps: steps.clone(),
    };
    if let Some(old) = ledger.features.iter_mut().find(|entry| entry.id == id) {
        *old = entry;
    } else {
        ledger.features.push(entry);
    }
    let value = serde_json::to_value(ledger).map_err(|error| err(error.to_string()))?;
    // Use the engine's namespaced metadata size and depth limits.
    session
        .doc_mut()
        .metadata
        .set(solidcraft_engine::doc::metadata::Owner::Design, KEY, value)
        .map_err(|error| err(error.to_string()))?;
    set_suppressed(session, &steps, false)?;
    session.refresh();
    check_model(session)?;
    verify_result(session, id, request)?;
    if suppressed {
        set_suppressed(session, &steps, true)?;
        session.refresh();
        check_model(session)?;
    }
    Ok(())
}

fn set_suppressed(session: &mut Session, steps: &[u64], suppressed: bool) -> Result<(), Error> {
    let document = session.doc_mut();
    for &step in steps {
        document
            .feature_mut(step)
            .ok_or_else(|| err("A fabrication timeline step is missing"))?
            .suppressed = suppressed;
    }
    Ok(())
}

fn same_kind(before: &FabricationSpec, after: &FabricationSpec) -> bool {
    match (before, after) {
        (FabricationSpec::Fdm(a), FabricationSpec::Fdm(b)) => {
            std::mem::discriminant(&a.variant) == std::mem::discriminant(&b.variant)
                && a.target.is_some() == b.target.is_some()
        }
        _ => std::mem::discriminant(before) == std::mem::discriminant(after),
    }
}

struct Plan {
    kind: FeatureKind,
    bodies: Option<Vec<String>>,
}

fn plans(
    request: &FabricationRequest,
    model: &ModelState,
    namespace: u64,
) -> Result<Vec<Plan>, Error> {
    match &request.spec {
        FabricationSpec::ConnectMounts(input) => {
            let body = geometry::connect(input)?;
            Ok(vec![records(
                "Connect Mounts",
                &[(request.name.trim().to_owned(), body)],
            )?])
        }
        FabricationSpec::Compound(input) => {
            let mut names = BTreeSet::new();
            if !(2..=8).contains(&input.bodies.len())
                || input.bodies.iter().any(|name| !names.insert(name))
            {
                return Err(err(
                    "A compound requires two to eight distinct exact bodies",
                ));
            }
            compound_record(model, input)?;
            Ok(vec![Plan {
                kind: identity(&input.bodies),
                bodies: None,
            }])
        }
        FabricationSpec::Fdm(input) => {
            let mut tools = geometry::fdm(input, model)?;
            if let Some(name) = &input.target {
                if matches!(input.variant, FdmVariant::CalibrationCoupon { .. }) {
                    return Err(err("A calibration coupon creates its own body"));
                }
                let source = target(model, name)?;
                let mut solid = source.clone();
                if let Some(body) = tools.independent.take() {
                    tools.adds.push(body);
                }
                for body in &tools.adds {
                    solid = change(&solid, body, BoolOp::Union)?;
                }
                for body in &tools.cuts {
                    solid = change(&solid, body, BoolOp::Cut)?;
                }
                let add_count = tools.adds.len();
                let bodies: Vec<_> = tools
                    .adds
                    .into_iter()
                    .chain(tools.cuts)
                    .enumerate()
                    .map(|(i, body)| (format!("Fabrication {namespace} tool {}", i + 1), body))
                    .collect();
                if bodies.iter().any(|(name, _)| {
                    model.body(name).is_some() || model.reserved_body_names.contains(name)
                }) {
                    return Err(err("A fabrication tool name collides with another body"));
                }
                let names: Vec<_> = bodies.iter().map(|(name, _)| name.clone()).collect();
                let join = material(name, &names[..add_count], Operation::Join);
                let cut = material(name, &names[add_count..], Operation::Cut);
                Ok(vec![records("Fabrication Tools", &bodies)?, join, cut])
            } else {
                let body = tools
                    .independent
                    .ok_or_else(|| err("Select an exact target body for this FDM operation"))?;
                valid_solid(&body)?;
                Ok(vec![records(
                    "Fabrication",
                    &[(request.name.trim().to_owned(), body)],
                )?])
            }
        }
    }
}

fn compound_record(model: &ModelState, input: &Compound) -> Result<Brep, Error> {
    let records = input
        .bodies
        .iter()
        .map(|name| {
            let body = target(model, name)?;
            valid_solid(body)?;
            Ok(body.record())
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let compound = part::compound(&records)
        .map_err(|error| err(error.to_string()))?
        .brep;
    if compound.material_regions().len() != input.bodies.len() {
        return Err(err("A compound must retain every constituent solid"));
    }
    Ok(compound)
}

#[derive(PartialEq)]
pub(crate) struct WebSource {
    frame: Plane,
    lines: Vec<(Vec2, Vec2)>,
    stop: Option<(Vec3, Vec3)>,
    walls: Option<Arc<Brep>>,
}

pub(crate) fn web_sources(engine: &Session) -> Result<BTreeMap<u64, Option<WebSource>>, Error> {
    let records = ledger(&engine.doc)?;
    Ok(records
        .features
        .into_iter()
        .filter_map(|entry| {
            let FabricationSpec::Fdm(input) = entry.spec else {
                return None;
            };
            let FdmVariant::Web {
                sketch,
                lines,
                stop_plane,
                extend_to_walls,
                ..
            } = input.variant
            else {
                return None;
            };
            if entry.steps.iter().any(|id| {
                engine
                    .doc
                    .feature(*id)
                    .is_none_or(|feature| feature.suppressed)
            }) {
                return None;
            }
            let model = engine.model.state_before(entry.steps[0]);
            let resolved = (|| {
                let solved = model.sketch(sketch)?;
                let lines = lines
                    .iter()
                    .map(|line| web::line(solved, line))
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                let stop = match stop_plane.as_ref() {
                    Some(plane) => Some(web::plane(&model, plane).ok()?),
                    None => None,
                };
                let walls = if extend_to_walls {
                    Some(
                        target(&model, input.target.as_deref()?)
                            .ok()?
                            .shared_record(),
                    )
                } else {
                    None
                };
                Some(WebSource {
                    frame: solved.plane,
                    lines,
                    stop,
                    walls,
                })
            })();
            Some((entry.id, resolved))
        })
        .collect())
}

/// Rebuild the native Web tools when an upstream stock, solved line, or stop datum changes.
pub(crate) fn update_web_sources(
    engine: &mut Session,
    before: &BTreeMap<u64, Option<WebSource>>,
    refresh_after_edit: bool,
) -> Result<(), Error> {
    if engine.active_sketch.is_some() {
        return Ok(());
    }
    let mut after = web_sources(engine)?;
    let records = ledger(&engine.doc)?;
    for entry in records.features {
        let Some(current) = after.get(&entry.id) else {
            continue;
        };
        if refresh_after_edit || before.get(&entry.id) != Some(current) {
            if current.is_none() {
                return Err(err(format!(
                    "Reinforcement {} has a missing sketch line, target or datum",
                    entry.name
                )));
            }
            let first = entry.steps[0];
            let model = engine.model.state_before(first);
            let request = FabricationRequest {
                source_revision: 0,
                feature: Some(entry.id),
                name: entry.name.clone(),
                spec: entry.spec,
                suppressed: None,
            };
            let plan = plans(&request, &model, first)?;
            install_edit(engine.doc_mut(), &entry.name, &entry.steps, plan)?;
            engine.refresh();
            after = web_sources(engine)?;
        }
    }
    Ok(())
}

/// A timeline suppression or deletion of one native step addresses the entire fabrication edit.
pub(crate) fn grouped_timeline_parameters(
    engine: &Session,
    params: &Value,
) -> Result<Option<Value>, Error> {
    let features = ledger(&engine.doc)?.features;
    let Some(input) = params.as_object() else {
        return Ok(None);
    };
    if input.get("feature").is_some_and(|value| !value.is_null())
        && input.get("features").is_some_and(|value| !value.is_null())
        || input
            .get("features")
            .is_some_and(|value| !value.is_null() && !value.is_array())
    {
        return Ok(None);
    }
    let references: Vec<_> = if let Some(items) = input.get("features").and_then(Value::as_array) {
        items.iter().collect()
    } else {
        input.get("feature").into_iter().collect()
    };
    let mut ids = Vec::new();
    let mut expanded = false;
    for reference in references {
        let id = reference.as_u64().or_else(|| {
            reference
                .as_str()
                .and_then(|name| engine.doc.find_feature(name))
                .map(|feature| feature.id)
        });
        let Some(id) = id else { return Ok(None) };
        if let Some(entry) = features
            .iter()
            .find(|entry| entry.steps.len() > 1 && entry.steps.contains(&id))
        {
            ids.extend(entry.steps.iter().copied());
            expanded = true;
        } else {
            ids.push(id);
        }
    }
    if !expanded {
        return Ok(None);
    }
    let mut unique = BTreeSet::new();
    ids.retain(|id| unique.insert(*id));
    let mut params = input.clone();
    params.remove("feature");
    params.insert("features".into(), json!(ids));
    Ok(Some(Value::Object(params)))
}

pub(crate) fn prune_deleted(engine: &mut Session) -> Result<(), Error> {
    let mut records = ledger(&engine.doc)?;
    let count = records.features.len();
    records.features.retain(|entry| {
        entry
            .steps
            .iter()
            .all(|id| engine.doc.feature(*id).is_some())
    });
    if records.features.len() != count {
        let value = if records.features.is_empty() {
            Value::Null
        } else {
            serde_json::to_value(records).map_err(|error| err(error.to_string()))?
        };
        engine
            .doc_mut()
            .metadata
            .set(solidcraft_engine::doc::metadata::Owner::Design, KEY, value)
            .map_err(|error| err(error.to_string()))?;
    }
    Ok(())
}

fn target<'a>(model: &'a ModelState, name: &str) -> Result<&'a Body, Error> {
    model
        .body(name)
        .filter(|body| body.source_name.is_none() && !body.body.is_mesh())
        .map(|body| &body.body)
        .ok_or_else(|| {
            err(format!(
                "The exact body {name} is unavailable at the fabrication step"
            ))
        })
}

fn records(name: &str, values: &[(String, Body)]) -> Result<Plan, Error> {
    let inputs: Vec<_> = values
        .iter()
        .map(|(name, body)| NativeRecordBody {
            name: name.clone(),
            body,
        })
        .collect();
    let (records, _) =
        records_from_bodies(name, &inputs).map_err(|error| err(error.to_string()))?;
    Ok(Plan {
        kind: FeatureKind::Import {
            file: name.into(),
            step: "".into(),
            components: Vec::new(),
            skip: Vec::new(),
            records: Some(records),
        },
        bodies: Some(values.iter().map(|(name, _)| name.clone()).collect()),
    })
}

fn identity(bodies: &[String]) -> FeatureKind {
    FeatureKind::Move {
        bodies: bodies.iter().map(|name| name.as_str().into()).collect(),
        translate: std::array::from_fn(|_| "0".into()),
        rotate_axis: None,
        rotate_about: None,
        origin: None,
        angle: None,
        copy: false,
        carry: Vec::new(),
        leave: Vec::new(),
        copy_frames: Vec::new(),
    }
}

fn material(body: &str, tools: &[String], operation: Operation) -> Plan {
    let kind = if tools.is_empty() {
        identity(&[body.to_owned()])
    } else {
        FeatureKind::Combine {
            target: body.into(),
            tools: tools.iter().map(|name| name.as_str().into()).collect(),
            operation,
            keep_tools: false,
            offset: None,
            offset_edges: Default::default(),
            offset_faces: Vec::new(),
            offset_radius: None,
            placement: Vec::new(),
        }
    };
    Plan { kind, bodies: None }
}

fn install_new(document: &mut Document, name: &str, plans: Vec<Plan>) -> Result<Vec<u64>, Error> {
    let count = plans.len();
    let mut steps = Vec::with_capacity(count);
    for (index, plan) in plans.into_iter().enumerate() {
        let label = if index + 1 == count {
            name.to_owned()
        } else {
            format!("{name} · {}", index + 1)
        };
        let id = document
            .add_feature(plan.kind, Some(&label))
            .map_err(|error| err(error.to_string()))?;
        if let Some(names) = plan.bodies {
            let feature = document.feature_mut(id).expect("feature just inserted");
            feature.requested_body_names.clone_from(&names);
            feature.body_names = names;
        }
        steps.push(id);
    }
    Ok(steps)
}

fn install_edit(
    document: &mut Document,
    name: &str,
    steps: &[u64],
    plans: Vec<Plan>,
) -> Result<(), Error> {
    if document
        .features
        .iter()
        .any(|feature| feature.name == name && !steps.contains(&feature.id))
    {
        return Err(err("Another feature already has that name"));
    }
    for (index, (&id, plan)) in steps.iter().zip(plans).enumerate() {
        let feature = document
            .feature_mut(id)
            .ok_or_else(|| err("A fabrication timeline step is missing"))?;
        feature.kind = plan.kind;
        feature.name = if index + 1 == steps.len() {
            name.to_owned()
        } else {
            format!("{name} · {}", index + 1)
        };
        if let Some(names) = plan.bodies {
            // Editable independent results keep their existing body name so downstream features bind.
            if steps.len() != 1 {
                feature.requested_body_names.clone_from(&names);
                feature.body_names = names;
            }
        }
    }
    Ok(())
}

fn verify_result(
    session: &Session,
    feature: u64,
    request: &FabricationRequest,
) -> Result<(), Error> {
    let result = session
        .model
        .result(feature)
        .filter(|result| !result.skipped)
        .ok_or_else(|| err("The fabrication result is outside the active timeline"))?;
    let state = &result.state;
    match &request.spec {
        FabricationSpec::Compound(input) => {
            for name in &input.bodies {
                valid_solid(target(&state, name)?)?;
            }
        }
        FabricationSpec::Fdm(input) if input.target.is_some() => {
            valid_solid(target(
                &state,
                input.target.as_deref().expect("guarded target"),
            )?)?;
        }
        _ => {
            let mut made = state.bodies.iter().filter(|body| body.feature == feature);
            let one = made
                .next()
                .filter(|_| made.next().is_none())
                .ok_or_else(|| err("The fabrication feature did not create one exact solid"))?;
            valid_solid(&one.body)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
