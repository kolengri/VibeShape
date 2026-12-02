//! Read-only measurements and authored relationships for revision-pinned queries.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::doc::{ParamUser, persistent_name};

use crate::{
    Error, NativeSession,
    inspection::{self, Element, Kind, Reference},
};

use super::invalid;

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

impl Page {
    fn entries<T: Serialize>(&self, rows: &[T]) -> Result<Value, Error> {
        let start = self.offset.unwrap_or_default();
        let limit = self.limit.unwrap_or(50);
        if !(1..=100).contains(&limit) || start > rows.len() {
            return Err(invalid(
                "Use a valid page offset and a limit between 1 and 100.",
            ));
        }
        let end = (start + limit).min(rows.len());
        Ok(
            json!({"total":rows.len(),"nextOffset":(end < rows.len()).then_some(end),"items":&rows[start..end]}),
        )
    }
}

pub fn parts(session: &NativeSession, page: Page) -> Result<Value, Error> {
    let state = session.engine.world_state()?;
    let rows: Vec<_> = state.bodies.iter().map(|b| json!({
        "body":b.name,"feature":b.feature,"source":b.source_name,"visible":session.engine.body_visible(&b.name),
        "geometry":if b.body.is_mesh() { "mesh" } else { "brep" },
    })).collect();
    page.entries(&rows)
}

pub fn edges(session: &NativeSession, body: &str, page: Page) -> Result<Value, Error> {
    let result = session
        .engine
        .scratch()
        .execute("model.edges", &json!({"body":body}))?;
    let rows = result["edges"]
        .as_array()
        .ok_or_else(|| invalid("Edge data is unavailable."))?;
    let mut result = page.entries(rows)?;
    result["body"] = json!(body);
    Ok(result)
}

pub fn sketch(session: &NativeSession, id: u64) -> Result<Value, Error> {
    Ok(session
        .engine
        .scratch()
        .execute("sketch.inspect", &json!({"sketch":id}))?)
}

pub fn variable_usage(
    session: &NativeSession,
    name: &str,
    transitive: bool,
    page: Page,
) -> Result<Value, Error> {
    let doc = &session.engine.doc;
    if doc.param(name).is_none() {
        return Err(invalid("The named variable does not exist."));
    }
    let mut pending = VecDeque::from([(name.to_owned(), 1)]);
    let mut visited = BTreeSet::from([name.to_owned()]);
    let mut rows = Vec::new();
    while let Some((variable, distance)) = pending.pop_front() {
        for user in doc.param_users(&variable) {
            if transitive
                && let ParamUser::Parameter { name } = &user
                && visited.insert(name.clone())
            {
                pending.push_back((name.clone(), distance + 1));
            }
            rows.push(json!({"variable":variable,"distance":distance,"user":user}));
        }
    }
    page.entries(&rows)
}

pub(crate) fn input_features(
    prior: &[solidcraft_engine::doc::Feature],
    feature: &solidcraft_engine::doc::Feature,
) -> BTreeSet<u64> {
    let mut inputs: BTreeSet<_> = crate::recipes::dependencies(prior, feature)
        .into_iter()
        .collect();
    inputs.extend(
        feature
            .face_names
            .iter()
            .chain(&feature.edge_names)
            .flat_map(|name| name.split('|'))
            .filter_map(persistent_name::made_by)
            .filter(|id| prior.iter().any(|f| f.id == *id)),
    );
    inputs
}

pub fn related_features(
    session: &NativeSession,
    id: u64,
    downstream: bool,
    transitive: bool,
    page: Page,
) -> Result<Value, Error> {
    let doc = &session.engine.doc;
    if doc.feature(id).is_none() {
        return Err(invalid("The feature does not exist."));
    }
    let mut features = doc.features.clone();
    let mut adjacency: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for index in 0..features.len() {
        let current = features[index].id;
        features[index].body_names = crate::recipes::outputs(&session.engine, current);
        let feature = &features[index];
        let sources = input_features(&features[..index], feature);
        for parent in sources {
            let (origin, destination) = if downstream {
                (parent, current)
            } else {
                (current, parent)
            };
            adjacency.entry(origin).or_default().insert(destination);
        }
    }
    let mut visited = BTreeSet::from([id]);
    let mut pending = VecDeque::from([(id, 0)]);
    let mut rows = Vec::new();
    while let Some((node, distance)) = pending.pop_front() {
        for next in adjacency.get(&node).into_iter().flatten().copied() {
            if visited.insert(next)
                && let Some(feature) = doc.feature(next)
            {
                rows.push(json!({"feature":next,"name":feature.name,"kind":feature.kind.kind_key(),"suppressed":feature.suppressed,"distance":distance+1}));
                if transitive {
                    pending.push_back((next, distance + 1));
                }
            }
        }
    }
    let mut result = page.entries(&rows)?;
    result["coverage"] = json!("authored references and evaluated body outputs");
    Ok(result)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub body: String,
    pub kind: Kind,
    pub index: Option<usize>,
    pub name: Option<String>,
    #[serde(default)]
    pub point: usize,
}

pub fn measure(session: &NativeSession, targets: &[Target]) -> Result<Value, Error> {
    if !(1..=2).contains(&targets.len()) {
        return Err(invalid("Select one or two faces or edges."));
    }
    let state = session.engine.world_state()?;
    let mut elements: Vec<Element> = Vec::with_capacity(targets.len());
    for target in targets {
        let index = match (&target.name, target.index) {
            (None, Some(id)) => id,
            (Some(name), None) if !name.is_empty() => {
                let body = state
                    .body(&target.body)
                    .ok_or_else(|| invalid("Unknown body name."))?;
                let names = match target.kind {
                    Kind::Edge => solidcraft_engine::doc::naming::edge_names(body),
                    Kind::Face => solidcraft_engine::doc::naming::face_names(body).to_vec(),
                };
                let mut matches = names.iter().enumerate().filter(|(_, key)| *key == name);
                let (index, _) = matches
                    .next()
                    .ok_or_else(|| invalid("The persistent topology name is unavailable."))?;
                if matches.next().is_some() {
                    return Err(invalid("The topology name is ambiguous."));
                }
                index
            }
            _ => {
                return Err(invalid(
                    "Select exactly one persistent topology name or a revision-local index.",
                ));
            }
        };
        let element = session.inspect_element(Reference {
            body: target.body.clone(),
            kind: target.kind,
            index,
        })?;
        if target.point >= element.points.len() {
            return Err(invalid("Select a point returned for this face or edge."));
        }
        elements.push(element);
    }
    let pair = if let [a, b] = &elements[..] {
        let pair = inspection::compare(a, targets[0].point, b, targets[1].point)
            .ok_or_else(|| invalid("The selected points cannot be compared."))?;
        Some(
            json!({"pointDistanceMm":pair.distance_mm,"angleDegrees":pair.angle_deg,"parallelPlaneSeparationMm":pair.plane_separation_mm}),
        )
    } else {
        None
    };
    let selected: Vec<_> = elements
        .iter()
        .zip(targets)
        .map(|(e, t)| json!({"geometry":e,"point":e.points[t.point]}))
        .collect();
    Ok(json!({"targets":selected,"pair":pair}))
}
