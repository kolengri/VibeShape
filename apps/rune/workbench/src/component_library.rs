//! Frozen component source capture and transactional assembly edits.
use std::sync::Arc;

use base64::{Engine as _, display::Base64Display, engine::general_purpose::STANDARD};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Value, json};
use solidcraft_engine::{Session, Snapshot, doc, io};

use crate::{Capture, Error, NativeSession, archive, check_model, policy, scene};

const METADATA_KEY: &str = "vibeshape.component_library";
const SOURCE_LIMIT: usize = 64 << 20;
const MAX_VERSION: u32 = 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ComponentSource {
    Body(String),
    Definition(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LibraryBinding {
    pub item: [u8; 16],
    pub version: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ComponentSourceChoice {
    pub source: ComponentSource,
    pub name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ComponentReference {
    pub definition: u64,
    pub name: String,
    pub binding: LibraryBinding,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ComponentLibrarySnapshot {
    pub sources: Vec<ComponentSourceChoice>,
    pub references: Vec<ComponentReference>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ComponentEdit {
    Insert {
        name: String,
        #[serde(with = "source_bytes")]
        source: Vec<u8>,
        binding: Option<LibraryBinding>,
    },
    Update {
        definition: u64,
        #[serde(with = "source_bytes")]
        source: Vec<u8>,
        binding: LibraryBinding,
    },
    Detach {
        definition: u64,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FrozenSource {
    schema: u32,
    feature: u64,
    binding: Option<LibraryBinding>,
    sha256: [u8; 32],
    #[serde(with = "source_bytes")]
    source: Vec<u8>,
}

impl FrozenSource {
    fn new(feature: u64, binding: Option<LibraryBinding>, source: &[u8]) -> Self {
        Self {
            schema: 1,
            feature,
            binding,
            sha256: archive::hash(source),
            source: source.to_vec(),
        }
    }

    fn from_component(component: &doc::Component) -> Result<Option<Self>, Error> {
        let Some(value) = component.metadata.0.get(METADATA_KEY) else {
            return Ok(None);
        };
        let record = Self::deserialize(value).map_err(invalid)?;
        check_binding(record.binding)?;
        if record.schema != 1
            || record.source.is_empty()
            || record.source.len() > SOURCE_LIMIT
            || archive::hash(&record.source) != record.sha256
        {
            return Err(invalid("Invalid frozen component source."));
        }
        Ok(Some(record))
    }

    fn store(&self, component: &mut doc::Component) -> Result<(), Error> {
        component.metadata.0.insert(
            METADATA_KEY.into(),
            serde_json::to_value(self).map_err(invalid)?,
        );
        Ok(())
    }
}

impl NativeSession {
    pub fn component_library_snapshot(&self) -> Result<ComponentLibrarySnapshot, Error> {
        policy::without_files(|| {
            let engine = &self.engine;
            let state = engine.model.state();
            let mut snapshot = ComponentLibrarySnapshot::default();
            for body in &state.bodies {
                if engine.doc.model_body_component(body) == 0 && engine.body_visible(&body.name) {
                    snapshot.sources.push(ComponentSourceChoice {
                        source: ComponentSource::Body(body.name.clone()),
                        name: body.name.clone(),
                    });
                }
            }
            for component in &engine.doc.components {
                if let Some(record) = component.metadata.0.get(METADATA_KEY) {
                    let binding = record
                        .get("binding")
                        .ok_or_else(|| invalid("Invalid component binding."))?;
                    if let Some(binding) =
                        Option::<LibraryBinding>::deserialize(binding).map_err(invalid)?
                    {
                        snapshot.references.push(ComponentReference {
                            definition: component.id,
                            name: component.name.clone(),
                            binding,
                        });
                    }
                } else if !state.bodies.iter().any(|body| {
                    engine
                        .doc
                        .component_within(engine.doc.model_body_component(body), component.id)
                }) || !engine.can_extract_component_source(component.id)
                {
                    continue;
                }
                snapshot.sources.push(ComponentSourceChoice {
                    source: ComponentSource::Definition(component.id),
                    name: component.name.clone(),
                });
            }
            Ok(snapshot)
        })
    }

    /// The caller can publish these bytes without changing the model or its history.
    pub fn capture_component(&self, source: &ComponentSource) -> Result<Vec<u8>, Error> {
        policy::without_files(|| {
            let mut candidate = self.engine.scratch();
            let definition = match source {
                ComponentSource::Body(body) => {
                    let state = candidate.model.state();
                    let selected = state
                        .body(body)
                        .filter(|model| candidate.doc.model_body_component(model) == 0)
                        .ok_or_else(|| invalid("Choose an available authored body."))?;
                    if !candidate.body_visible(&selected.name) {
                        return Err(invalid("Choose an available authored body."));
                    }
                    candidate.active_component = 0;
                    candidate.active_occurrence_path = None;
                    let reply =
                        candidate.execute("component.from_bodies", &json!({ "bodies": [body] }))?;
                    id(&reply["components"][0], "component")?
                }
                ComponentSource::Definition(definition) => {
                    if let Some(record) =
                        FrozenSource::from_component(component(&candidate, *definition)?)?
                    {
                        read_source(&record.source)?;
                        return Ok(record.source);
                    }
                    *definition
                }
            };
            let document = candidate.extract_component_source(definition)?;
            let bytes = io::write_design_container(&document).map_err(invalid)?;
            read_source(&bytes)?;
            Ok(bytes)
        })
    }

    pub fn apply_component_with_capture(
        &mut self,
        edit: &ComponentEdit,
    ) -> Result<Capture<Value>, Error> {
        self.apply_component_edit(edit, scene::capture)
    }

    pub(crate) fn apply_component(&mut self, edit: &ComponentEdit) -> Result<Value, Error> {
        self.apply_component_edit(edit, |_, result, _| Ok(result))
    }

    fn apply_component_edit<T>(
        &mut self,
        edit: &ComponentEdit,
        prepare: impl FnOnce(&Session, Value, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.transact(
            crate::archive::EditRef::Component(edit),
            None,
            |before, candidate| {
                if before.active_sketch.is_some() {
                    return Err(invalid(
                        "Finish editing the sketch before changing the assembly.",
                    ));
                }
                let (reply, label) = edit.evaluate(candidate)?;
                check_model(candidate)?;
                candidate.undo.clear();
                candidate.undo.push(Snapshot::of(before, label));
                Ok(reply)
            },
            prepare,
        )
    }
}

impl ComponentEdit {
    fn evaluate(&self, engine: &mut Session) -> Result<(Value, &'static str), Error> {
        match self {
            Self::Insert {
                name,
                source,
                binding,
            } => {
                if name.trim() != name
                    || name.is_empty()
                    || name.chars().count() > 120
                    || name.chars().any(char::is_control)
                {
                    return Err(invalid("Enter a component name up to 120 characters."));
                }
                check_binding(*binding)?;
                let verified = read_source(source)?;
                let reply = if let Some(meshes) = verified.engine.frozen_source_meshes()? {
                    let mut reply = engine.execute(
                        "component.create",
                        &json!({"name": name, "parent": 0, "activate": false, "grounded": true}),
                    )?;
                    let definition = id(&reply, "component")?;
                    let kind = doc::FeatureKind::MeshImport {
                        file: name.clone(),
                        meshes,
                    };
                    let feature = engine
                        .doc_mut()
                        .add_feature(kind, Some(name))
                        .map_err(invalid)?;
                    if let Some(feature) = engine.doc_mut().feature_mut(feature) {
                        feature.component = definition;
                    }
                    engine.refresh();
                    reply["feature"] = json!(feature);
                    reply
                } else {
                    let document =
                        serde_json::to_string(&verified.engine.design()).map_err(invalid)?;
                    insert_held_design(engine, name, document)?
                };
                let definition = id(&reply, "component")?;
                let occurrence = id(&reply, "occurrence")?;
                let feature = id(&reply, "feature")?;
                engine.doc_mut().links.remove(&definition);
                engine.execute(
                    "occurrence.ground",
                    &json!({ "occurrence": occurrence, "grounded": true }),
                )?;
                FrozenSource::new(feature, *binding, source)
                    .store(component_mut(engine, definition)?)?;
                Ok((reply, "Insert library component"))
            }
            Self::Update {
                definition,
                source,
                binding,
            } => {
                check_binding(Some(*binding))?;
                let old = reference(engine, *definition)?;
                if old
                    .binding
                    .is_none_or(|pin| pin.item != binding.item || pin == *binding)
                {
                    return Err(invalid(
                        "Choose a different version of the referenced library item.",
                    ));
                }
                let verified = read_source(source)?;
                let warnings =
                    engine.replace_frozen_component(*definition, old.feature, &verified.engine)?;
                FrozenSource::new(old.feature, Some(*binding), source)
                    .store(component_mut(engine, *definition)?)?;
                Ok((
                    json!({ "component": definition, "warnings": warnings }),
                    "Update library reference",
                ))
            }
            Self::Detach { definition } => {
                let mut record = reference(engine, *definition)?;
                record.binding = None;
                record.store(component_mut(engine, *definition)?)?;
                Ok((
                    json!({ "component": definition }),
                    "Detach library reference",
                ))
            }
        }
    }
}

fn insert_held_design(engine: &mut Session, name: &str, document: String) -> Result<Value, Error> {
    let prior = engine.command_check();
    engine.set_command_check(Some(Arc::new(|id, params, _| {
        if id == "component.insert_design"
            && params.get("document").and_then(Value::as_str).is_some()
            && params.get("path").is_none()
        {
            return Ok(());
        }
        policy::validate_command(id, params).map_err(|error| error.to_string())
    })));
    let result = engine.execute(
        "component.insert_design",
        &json!({"name": name, "document": document, "structure": false, "parent": 0}),
    );
    engine.set_command_check(prior);
    Ok(result?)
}

fn reference(engine: &Session, definition: u64) -> Result<FrozenSource, Error> {
    let mut record = FrozenSource::from_component(component(engine, definition)?)?
        .filter(|record| record.binding.is_some())
        .ok_or_else(|| invalid("Choose a pinned library reference."))?;
    let imported = |feature: &&doc::Feature| {
        feature.component == definition
            && matches!(
                feature.kind,
                doc::FeatureKind::Import { .. } | doc::FeatureKind::MeshImport { .. }
            )
    };
    if !engine
        .doc
        .feature(record.feature)
        .as_ref()
        .is_some_and(imported)
    {
        let mut matches = engine.doc.features.iter().filter(imported);
        record.feature = matches
            .next()
            .filter(|_| matches.next().is_none())
            .ok_or_else(|| invalid("The frozen component's geometry is missing."))?
            .id;
    }
    Ok(record)
}

pub(crate) fn validate_document(document: &doc::Document) -> Result<(), Error> {
    for component in &document.components {
        FrozenSource::from_component(component)?;
    }
    Ok(())
}

fn read_source(source: &[u8]) -> Result<NativeSession, Error> {
    if source.is_empty() || source.len() > SOURCE_LIMIT {
        return Err(invalid(
            "The captured component exceeds its source size limit.",
        ));
    }
    let verified = NativeSession::from_bytes(source)?;
    if verified.engine.world_state()?.bodies.is_empty() {
        return Err(invalid("The captured component has no geometry."));
    }
    Ok(verified)
}

fn check_binding(binding: Option<LibraryBinding>) -> Result<(), Error> {
    if binding.is_some_and(|pin| pin.item == [0; 16] || !(1..=MAX_VERSION).contains(&pin.version)) {
        return Err(invalid("Invalid component library version."));
    }
    Ok(())
}

fn component(engine: &Session, definition: u64) -> Result<&doc::Component, Error> {
    engine
        .doc
        .components
        .iter()
        .find(|c| c.id == definition)
        .ok_or_else(|| invalid("The component definition no longer exists."))
}

fn component_mut(engine: &mut Session, definition: u64) -> Result<&mut doc::Component, Error> {
    engine
        .doc_mut()
        .components
        .iter_mut()
        .find(|c| c.id == definition)
        .ok_or_else(|| invalid("The component definition no longer exists."))
}

fn id(reply: &Value, key: &str) -> Result<u64, Error> {
    reply[key]
        .as_u64()
        .ok_or_else(|| invalid(format!("The CAD command omitted {key}.")))
}

fn invalid(error: impl std::fmt::Display) -> Error {
    Error::Design(error.to_string())
}

mod source_bytes {
    use super::*;

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.collect_str(&Base64Display::new(bytes, &STANDARD))
        } else {
            bytes.serialize(serializer)
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        if deserializer.is_human_readable() {
            let encoded = String::deserialize(deserializer)?;
            if encoded.len() > SOURCE_LIMIT.div_ceil(3) * 4 {
                return Err(serde::de::Error::custom(
                    "component source exceeds its size limit",
                ));
            }
            STANDARD.decode(encoded).map_err(serde::de::Error::custom)
        } else {
            Vec::<u8>::deserialize(deserializer)
        }
    }
}

#[cfg(test)]
#[path = "component_library_tests.rs"]
mod tests;
