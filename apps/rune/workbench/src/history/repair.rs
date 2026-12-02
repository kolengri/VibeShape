//! Preserve authored feature inputs across deletion and revision-checked replacement.
use super::super::{Error, NativeSession, fabrication, recipes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::{Session, Snapshot, doc::Document};
use std::collections::{BTreeMap, BTreeSet};

pub const REPLACE: &str = "history.replace_input";
const KEY: &str = "vibeshape.history.missing-inputs";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub bodies: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Blocked {
    suppressed: bool,
    sources: Vec<Source>,
}

type Links = BTreeMap<u64, Blocked>;

fn invalid(reason: &str) -> Error {
    Error::InvalidParams(reason.into())
}

fn links(doc: &Document) -> Result<Links, Error> {
    match doc.metadata.0.get(KEY) {
        Some(value) => serde_json::from_value(value.clone()).map_err(|e| invalid(&e.to_string())),
        None => Ok(Links::new()),
    }
}

fn save(engine: &mut Session, links: &Links) {
    if links.is_empty() {
        engine.doc_mut().metadata.0.remove(KEY);
    } else {
        engine.doc_mut().metadata.0.insert(KEY.into(), json!(links));
    }
}

pub(super) fn missing(doc: &Document) -> BTreeMap<u64, Vec<Source>> {
    links(doc)
        .unwrap_or_default()
        .into_iter()
        .map(|(id, blocked)| (id, blocked.sources))
        .collect()
}

pub(crate) fn validate(doc: &Document) -> Result<(), Error> {
    for (id, blocked) in links(doc)? {
        if doc.feature(id).is_none_or(|f| !f.suppressed) || blocked.sources.is_empty() {
            return Err(invalid(
                "Repair the missing feature input before enabling this operation.",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeletePlan {
    pub requested: Vec<u64>,
    pub removed: Vec<Source>,
    pub affected: Vec<Source>,
}

fn source(engine: &Session, id: u64) -> Result<Source, Error> {
    let feature = engine
        .doc
        .feature(id)
        .ok_or_else(|| invalid("The selected feature no longer exists."))?;
    Ok(Source {
        id,
        name: feature.name.clone(),
        kind: feature.kind.kind_key().into(),
        bodies: recipes::outputs(engine, id),
    })
}

fn expanded(engine: &Session, ids: &[u64]) -> Result<BTreeSet<u64>, Error> {
    if ids.is_empty() {
        return Err(invalid("Select at least one feature."));
    }
    let params = json!({"features":ids});
    let grouped = fabrication::grouped_timeline_parameters(engine, &params)?.unwrap_or(params);
    serde_json::from_value(grouped["features"].clone()).map_err(|e| invalid(&e.to_string()))
}

fn plan(engine: &Session, requested: &[u64]) -> Result<(DeletePlan, Links), Error> {
    let removed = expanded(engine, requested)?;
    let removed_sources = removed
        .iter()
        .map(|id| source(engine, *id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut unavailable: BTreeMap<_, _> =
        removed_sources.iter().map(|s| (s.id, s.clone())).collect();
    let mut affected = Vec::new();
    let mut ledger = links(&engine.doc)?;
    let mut features = engine.doc.features.clone();
    for index in 0..features.len() {
        let id = features[index].id;
        features[index].body_names = recipes::outputs(engine, id);
        if removed.contains(&id) {
            ledger.remove(&id);
            continue;
        }
        let feature = &features[index];
        let dependencies = super::super::automation_adapters::inspection::input_features(
            &features[..index],
            feature,
        );
        let lost: Vec<_> = dependencies
            .iter()
            .filter_map(|id| unavailable.get(id).cloned())
            .collect();
        if lost.is_empty() {
            continue;
        }
        let blocked = ledger.entry(id).or_insert_with(|| Blocked {
            suppressed: feature.suppressed,
            sources: Vec::new(),
        });
        for item in lost {
            if !blocked.sources.iter().any(|old| old.id == item.id) {
                blocked.sources.push(item);
            }
        }
        let item = source(engine, id)?;
        unavailable.insert(id, item.clone());
        affected.push(item);
    }
    Ok((
        DeletePlan {
            requested: requested.into(),
            removed: removed_sources,
            affected,
        },
        ledger,
    ))
}

impl NativeSession {
    pub fn plan_delete(&self, ids: &[u64]) -> Result<DeletePlan, Error> {
        plan(&self.engine, ids).map(|(plan, _)| plan)
    }
}

pub(crate) fn delete(engine: &mut Session, params: &Value) -> Result<Value, Error> {
    let ids = params.get("feature").into_iter()
        .chain(params["features"].as_array().into_iter().flatten())
        .map(|value| value.as_u64().or_else(|| {
            value.as_str().and_then(|name| engine.doc.find_feature(name)).map(|f| f.id)
        }).ok_or_else(|| invalid("The selected feature is unavailable.")))
        .collect::<Result<Vec<_>, _>>()?;
    let (plan, ledger) = plan(engine, &ids)?;
    let before = Snapshot::of(engine, "Delete features");
    let remove: Vec<_> = plan.removed.iter().map(|s| s.id).collect();
    // Native sketch deletion cascades to its direct consumers. Disconnect their sketch IDs
    // inside this private transaction and restore the authored inputs on the retained rows.
    let suspended: BTreeMap<_, _> = remove.iter().map(|id| (*id, u64::MAX)).collect();
    let mut original = Vec::new();
    for item in &plan.affected {
        let f = engine.doc_mut().feature_mut(item.id).unwrap();
        f.suppressed = true;
        if f.kind
            .input_sketches()
            .iter()
            .any(|id| suspended.contains_key(id))
        {
            original.push((f.id, f.kind.clone()));
            f.kind.remap_refs(&suspended, &BTreeMap::new());
        }
    }
    let reply = engine.execute("timeline.delete", &json!({"features":remove}))?;
    let deleted: BTreeSet<u64> = serde_json::from_value(reply["deleted"].clone())
        .map_err(|_| invalid("The engine did not identify every removed feature."))?;
    if deleted != remove.iter().copied().collect() {
        return Err(invalid(
            "Select the complete owned feature group before deleting it.",
        ));
    }
    for (id, kind) in original {
        engine
            .doc_mut()
            .feature_mut(id)
            .ok_or_else(|| invalid("The deletion took an indirectly owned feature."))?
            .kind = kind;
    }
    if plan
        .affected
        .iter()
        .any(|s| engine.doc.feature(s.id).is_none())
    {
        return Err(invalid(
            "The selection includes an indirectly owned component.",
        ));
    }
    save(engine, &ledger);
    engine.refresh();
    *engine
        .undo
        .last_mut()
        .ok_or_else(|| invalid("The deletion produced no Undo checkpoint."))? = before;
    Ok(reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replacement {
    feature: u64,
    missing: u64,
    replacement: u64,
}

pub(crate) fn replace(engine: &mut Session, params: &Value) -> Result<Value, Error> {
    let change: Replacement =
        serde_json::from_value(params.clone()).map_err(|e| invalid(&e.to_string()))?;
    let mut ledger = links(&engine.doc)?;
    let new = source(engine, change.replacement)?;
    if ledger.contains_key(&new.id)
        || engine.doc.feature(new.id).unwrap().suppressed
        || engine.doc.feature_index(new.id) >= engine.doc.feature_index(change.feature)
    {
        return Err(invalid("Choose an available input earlier in History."));
    }
    let blocked = ledger
        .get_mut(&change.feature)
        .ok_or_else(|| invalid("This feature has no missing input."))?;
    let pos = blocked
        .sources
        .iter()
        .position(|s| s.id == change.missing)
        .ok_or_else(|| invalid("The missing input has changed."))?;
    let old = blocked.sources.remove(pos);
    let before = Snapshot::of(engine, "Replace feature input");
    let f = engine.doc_mut().feature_mut(change.feature).unwrap();
    if f.kind.input_sketches().contains(&old.id) && !new.kind.eq_ignore_ascii_case("sketch") {
        return Err(invalid("Choose a sketch for this profile."));
    }
    let referenced = f.kind.input_bodies();
    if old
        .bodies
        .iter()
        .any(|b| referenced.contains(b) || f.participants.contains(b))
        && old.bodies.len() != new.bodies.len()
    {
        return Err(invalid("The replacement has incompatible body outputs."));
    }
    let bodies: BTreeMap<_, _> = old.bodies.into_iter().zip(new.bodies).collect();
    f.remap_references_in_place(
        &BTreeMap::from([(old.id, new.id)]),
        &BTreeMap::from([(old.name, new.name)]),
        &bodies,
    )
    .map_err(|e| Error::Design(e.to_string()))?;
    // Downstream features that retained their input ID recover as their sources become valid.
    let order: Vec<_> = engine.doc.features.iter().map(|f| f.id).collect();
    let mut restored = BTreeSet::new();
    for id in order {
        let Some(blocked) = ledger.get_mut(&id) else {
            continue;
        };
        blocked.sources.retain(|s| !restored.contains(&s.id));
        if blocked.sources.is_empty() {
            engine.doc_mut().feature_mut(id).unwrap().suppressed = blocked.suppressed;
            ledger.remove(&id);
            restored.insert(id);
        }
    }
    save(engine, &ledger);
    engine.refresh();
    engine.undo.push(before);
    engine.redo.clear();
    Ok(json!({"feature":change.feature,"restored":restored}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deleted_profile_survives_as_an_editable_input_and_repairs_after_reopen() {
        let mut session = NativeSession::new();
        for (name, size) in [("Spare", 12), ("Original", 10)] {
            session
                .apply("sketch.create", &json!({"plane":"XY","name":name}))
                .unwrap();
            session
                .apply(
                    "sketch.rectangle.two_point",
                    &json!({"p0":[0,0],"p1":[size,5]}),
                )
                .unwrap();
            session.apply("sketch.finish", &json!({})).unwrap();
        }
        let sketch = session.engine.doc.find_feature("Original").unwrap().id;
        let spare = session.engine.doc.find_feature("Spare").unwrap().id;
        session
            .apply(
                "solid.extrude",
                &json!({"sketch":sketch,"distance":4,"body_name":"Plate"}),
            )
            .unwrap();
        let extrude = session.engine.doc.features.last().unwrap().id;
        assert_eq!(
            session.plan_delete(&[sketch]).unwrap().affected[0].id,
            extrude
        );
        session
            .apply("timeline.delete", &json!({"feature":sketch}))
            .unwrap();
        assert!(session.visible_meshes().unwrap().is_empty());
        let lost = session.history().features.pop().unwrap();
        assert_eq!(lost.id, extrude);
        assert!(lost.suppressed && lost.missing[0].id == sketch);
        let (mut session, history) =
            NativeSession::from_archive_bytes(&session.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(history, crate::ArchiveHistory::Restored);
        session.apply("edit.undo", &json!({})).unwrap();
        assert_eq!(
            session.measurements().unwrap()["total"]["volume_mm3"]
                .as_f64()
                .unwrap()
                .round(),
            200.
        );
        session.apply("edit.redo", &json!({})).unwrap();
        session
            .apply(
                REPLACE,
                &json!({"feature":extrude,"missing":sketch,"replacement":spare}),
            )
            .unwrap();
        assert!(
            session
                .history()
                .features
                .last()
                .unwrap()
                .missing
                .is_empty()
        );
        assert_eq!(
            session.measurements().unwrap()["total"]["volume_mm3"]
                .as_f64()
                .unwrap()
                .round(),
            240.
        );
        session.apply("edit.undo", &json!({})).unwrap();
        assert!(session.visible_meshes().unwrap().is_empty());
    }
}
