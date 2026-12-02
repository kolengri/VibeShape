#![forbid(unsafe_code)]

//! In-process CAD backend for the Rune workbench.

mod archive;
pub mod assembly;
pub mod automation_adapters;
pub mod component_library;
pub mod customizer;
pub mod drawings;
pub mod fabrication;
pub mod history;
mod import;
pub mod inspection;
mod policy;
pub mod print_optimization;
pub mod recipes;
mod scene;
pub mod sketch_inference;
pub mod texture;
pub mod units;
pub mod variable_table;

use std::fmt;
use std::sync::{Arc, OnceLock};

use serde_json::Value;
use solidcraft_engine::{Session, Snapshot, doc, io, schema::ParamCheck, sketch::SolveStatus};

pub use archive::{ARCHIVE_MAGIC, ArchiveHistory};
pub use drawings::{DrawingFormat, DrawingSnapshot};
pub use policy::CommandDescriptor;
pub use scene::{BodyEntry, BodyMesh, Capture};
pub use vibeshape_exchange::{ImportFormat, ImportRequest};

/// Pinned engine types for CPU rendering, camera transforms and picking.
pub mod display {
    pub use solidcore_record::Vec3;
    pub use solidcore_tess::Mesh;
    pub use solidcraft_viewport::{vec::Bounds, *};
}

#[derive(Debug)]
pub enum Error {
    CommandNotAllowed(String),
    InvalidParams(String),
    Engine(String),
    Model { feature: u64, message: String },
    Design(String),
    Exchange(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandNotAllowed(id) => {
                write!(f, "Command is unavailable in the workbench: {id}")
            }
            Self::InvalidParams(message) => write!(f, "Invalid command parameters: {message}"),
            Self::Engine(message) => f.write_str(message),
            Self::Model { feature, message } => write!(f, "Feature {feature}: {message}"),
            Self::Design(message) => write!(f, "Design: {message}"),
            Self::Exchange(message) => write!(f, "STEP export: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<solidcraft_engine::EngineError> for Error {
    fn from(error: solidcraft_engine::EngineError) -> Self {
        Self::Engine(error.to_string())
    }
}

/// Owns the editable document, its evaluated bodies, and its command history.
pub struct NativeSession {
    engine: Session,
    journal: archive::Journal,
    source_revision: u64,
    recipe_identity: u32,
    fingerprint: OnceLock<[u8; 32]>,
}

impl Default for NativeSession {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeSession {
    pub fn new() -> Self {
        Self::with_document(doc::Document::new("Untitled"))
    }

    /// The built-in commands available to a workbench palette.
    pub fn commands() -> &'static [CommandDescriptor] {
        static COMMANDS: OnceLock<Vec<CommandDescriptor>> = OnceLock::new();
        COMMANDS.get_or_init(policy::descriptors)
    }

    /// Apply one command transaction. Model and sketch failures are rejected before acceptance.
    pub fn apply(&mut self, command: &str, params: &Value) -> Result<Value, Error> {
        self.apply_one(command, params, |_, reply, _| Ok(reply))
    }

    /// Apply and capture the resulting scene before accepting the staged command.
    pub fn apply_with_capture(
        &mut self,
        command: &str,
        params: &Value,
    ) -> Result<Capture<Value>, Error> {
        self.apply_one(command, params, scene::capture)
    }

    fn apply_one<T>(
        &mut self,
        command: &str,
        params: &Value,
        prepare: impl FnOnce(&Session, Value, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        policy::validate_command(command, params)?;
        if command == "view.pick" {
            return policy::without_files(|| {
                let mut candidate = self.engine.scratch();
                let reply = candidate.execute(command, params)?;
                prepare(&candidate, reply, self.source_revision)
            });
        }

        let history = requires_live_history(command).then_some((command, params));
        self.transact(
            crate::archive::EditRef::Apply((command, params)),
            history,
            |_, candidate| evaluate_command(candidate, command, params),
            prepare,
        )
    }

    /// Apply ordered commands as one undoable edit in the model or the current drawing.
    /// Replies preserve input order. An unsuccessful command discards the entire sequence.
    pub fn apply_batch(&mut self, commands: &[(&str, Value)]) -> Result<Vec<Value>, Error> {
        self.apply_many(commands, |_, replies, _| Ok(replies))
    }

    /// Apply a single undoable batch and capture the resulting scene before acceptance.
    pub fn apply_batch_with_capture(
        &mut self,
        commands: &[(&str, Value)],
    ) -> Result<Capture<Vec<Value>>, Error> {
        self.apply_many(commands, scene::capture)
    }

    /// Evaluate the exact batch on an isolated model for a transient viewport preview.
    pub fn preview_batch(&self, commands: &[(&str, Value)]) -> Result<Vec<BodyMesh>, Error> {
        validate_batch(commands)?;
        policy::without_files(|| {
            let mut candidate = self.engine.scratch();
            evaluate_batch(&self.engine, &mut candidate, commands)?;
            let mut meshes = scene::visible_meshes(&candidate)?;
            texture::apply_to_meshes(&candidate, &mut meshes, false)?;
            Ok(meshes)
        })
    }

    fn apply_many<T>(
        &mut self,
        commands: &[(&str, Value)],
        prepare: impl FnOnce(&Session, Vec<Value>, u64) -> Result<T, Error>,
    ) -> Result<T, Error> {
        validate_batch(commands)?;
        if commands.is_empty() {
            return policy::without_files(|| {
                prepare(&self.engine, Vec::new(), self.source_revision)
            });
        }

        self.transact(
            crate::archive::EditRef::Batch(commands),
            None,
            |before, candidate| evaluate_batch(before, candidate, commands),
            prepare,
        )
    }

    fn transact<T, R>(
        &mut self,
        edit: archive::EditRef<'_>,
        history: Option<(&str, &Value)>,
        evaluate: impl FnOnce(&Session, &mut Session) -> Result<T, Error>,
        prepare: impl FnOnce(&Session, T, u64) -> Result<R, Error>,
    ) -> Result<R, Error> {
        policy::without_files(|| {
            let mut candidate = self.engine.scratch();
            if history.is_some() {
                candidate.undo.clone_from(&self.engine.undo);
                candidate.redo.clone_from(&self.engine.redo);
            }
            let reply = evaluate(&self.engine, &mut candidate)?;
            let changed = design_changed(&self.engine, &candidate);
            let revision = self.source_revision.saturating_add(u64::from(changed));
            let result = prepare(&candidate, reply, revision)?;
            let record = if !changed && matches!(edit, archive::EditRef::VariableTable(_)) {
                None
            } else {
                Some(self.journal.prepare(&edit, || {
                    io::write_design_container(&candidate.design())
                        .map(|bytes| bytes.len())
                        .map_err(|error| Error::Design(error.to_string()))
                })?)
            };

            let sketch_visibility = history.is_none().then(|| {
                (
                    candidate.visibility.hidden_sketches.clone(),
                    candidate.visibility.shown_sketches.clone(),
                )
            });
            if let Some((id, params)) = history {
                // Native history commands inspect and update the live stack. Preflight on
                // copies of the same entries, then let the live engine apply its history semantics.
                self.engine.execute(id, params)?;
            } else if changed {
                self.engine.accept_computed(candidate)?;
            } else {
                // A net no-op may select or enter an editor, but it does not consume history.
                let redo = self.engine.redo.clone();
                candidate.undo.clear();
                let accepted = self.engine.accept_computed(candidate);
                self.engine.redo = redo;
                accepted?;
            }
            if let Some((hidden, shown)) = sketch_visibility {
                // SolidCraft's background merge keeps the live viewer's sketch eyes.
                // This session owns the edit and its viewport together.
                self.engine.visibility.hidden_sketches = hidden;
                self.engine.visibility.shown_sketches = shown;
            }
            if let Some(record) = record {
                self.journal.commit(record);
            }
            self.source_revision = revision;
            if changed {
                self.fingerprint.take();
            }
            Ok(result)
        })
    }

    /// Advances only when a successful operation changes the persisted design.
    pub fn source_revision(&self) -> u64 {
        self.source_revision
    }

    /// Cached SHA-256 of the native design bytes. Undoing to identical content returns the same
    /// value even though the source revision advances.
    pub fn content_fingerprint(&self) -> Result<[u8; 32], Error> {
        if let Some(hash) = self.fingerprint.get() {
            return Ok(*hash);
        }
        let hash = archive::hash(&self.save_bytes()?);
        Ok(*self.fingerprint.get_or_init(|| hash))
    }

    /// The feature ID of the open model sketch, if any.
    pub fn active_sketch(&self) -> Option<u64> {
        self.engine.active_sketch
    }

    /// Inspect the active model sketch, including solved sketch-local curve polylines in mm.
    pub fn inspect_active_sketch(&self) -> Result<Option<Value>, Error> {
        policy::without_files(|| scene::active_sketch(&self.engine))
    }

    pub fn visible_meshes(&self) -> Result<Vec<BodyMesh>, Error> {
        policy::without_files(|| scene::visible_meshes(&self.engine))
    }

    /// SolidCraft's structured measurement of all evaluated occurrences, in millimeters.
    pub fn measurements(&self) -> Result<Value, Error> {
        policy::without_files(|| scene::measurements(&self.engine))
    }

    /// Export exact B-rep geometry as STEP bytes, preserving an assembly's occurrence structure.
    pub fn export_step_bytes(&self) -> Result<Vec<u8>, Error> {
        self.export_step_selection(None)
    }

    /// An individual occurrence is exported in world coordinates, even when hidden for display.
    pub fn export_step_selection(&self, body: Option<&str>) -> Result<Vec<u8>, Error> {
        policy::without_files(|| {
            let design = &self.engine.doc;
            let name = &design.name;
            let bytes = if body.is_some() || design.occurrences.is_empty() {
                let state = self.engine.world_state()?;
                if let Some(selected) = body {
                    if state.bodies.iter().filter(|b| b.name == selected).count() != 1 {
                        return Err(Error::Design(
                            "The export body is missing or ambiguous.".into(),
                        ));
                    }
                }
                let names = body.map(String::from);
                io::export_with_metadata(
                    &design.painted(&state),
                    names.as_slice(),
                    io::Format::Step,
                    body.unwrap_or(name),
                    &design.metadata,
                )
            } else {
                io::step_assembly(design, &design.painted(&self.engine.model.state()), name)
            };
            bytes.map_err(|error| Error::Exchange(error.to_string()))
        })
    }

    /// Serialize the editable native container, including authored visibility and drawings.
    pub fn save_bytes(&self) -> Result<Vec<u8>, Error> {
        policy::without_files(|| {
            io::write_design_container(&self.engine.design())
                .map_err(|error| Error::Design(error.to_string()))
        })
    }

    /// Replace the session only after a self-contained design has opened and rebuilt successfully.
    pub fn load_bytes(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.replace_loaded(Self::from_bytes(bytes)?);
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        policy::without_files(|| {
            let document =
                io::read_design(bytes).map_err(|error| Error::Design(error.to_string()))?;
            policy::validate_design(&document)?;
            component_library::validate_document(&document)?;
            customizer::validate(&document)?;
            let mut session = Self::with_document(document);
            check_model(&session.engine)?;
            session.journal.set_base(session.save_bytes()?);
            Ok(session)
        })
    }

    /// A native design head plus a bounded, validated replay journal for durable Undo/Redo.
    pub fn save_archive_bytes(&self) -> Result<Vec<u8>, Error> {
        archive::save(self)
    }

    /// Replace the session with a verified archive. A damaged journal can recover the saved head.
    pub fn load_archive_bytes(&mut self, bytes: &[u8]) -> Result<ArchiveHistory, Error> {
        let (candidate, history) = Self::from_archive_bytes(bytes)?;
        self.replace_loaded(candidate);
        Ok(history)
    }

    pub fn from_archive_bytes(bytes: &[u8]) -> Result<(Self, ArchiveHistory), Error> {
        let (mut session, history) = archive::open(bytes)?;
        session.source_revision = 0;
        Ok((session, history))
    }

    /// Validate the complete reviewed history before publishing an automation edit.
    pub fn from_reviewed_archive(
        bytes: &[u8],
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, Error> {
        let mut session = archive::open_reviewed(bytes, cancelled)?;
        session.source_revision = 0;
        Ok(session)
    }

    /// Restore the approved baseline as a single undoable edit to the current project.
    pub fn restore_assistant_checkpoint(&mut self, baseline_archive: &[u8]) -> Result<(), Error> {
        let (head, _) = archive::verified_head(baseline_archive)?;
        self.adopt_design_checkpoint(head)
    }

    /// Admit one validated design head as a single undoable edit on this session.
    pub fn adopt_design_checkpoint(&mut self, head: &[u8]) -> Result<(), Error> {
        if self.save_bytes()? == head {
            return Ok(());
        }
        let record = self
            .journal
            .prepare(&archive::EditRef::Checkpoint(head), || Ok(head.len()))?;
        let mut baseline = Self::from_bytes(head)?;
        baseline.display_meshes()?;
        baseline.measurements()?;
        let before = Snapshot::of(&self.engine, "Apply design checkpoint");
        baseline.engine.undo = std::mem::take(&mut self.engine.undo);
        baseline.engine.undo.push(before);
        self.engine.replace_design(baseline.engine);
        self.source_revision = self.source_revision.saturating_add(1);
        self.fingerprint.take();
        self.journal.commit(record);
        Ok(())
    }

    fn replace_loaded(&mut self, mut candidate: Self) {
        let changed = design_changed(&self.engine, &candidate.engine);
        candidate.source_revision = self.source_revision.saturating_add(u64::from(changed));
        *self = candidate;
    }

    fn with_document(document: doc::Document) -> Self {
        let seed = doc::ids::IdSource::from_entropy().seed();
        let mut engine = Session::new(document);
        engine.seed_ids(seed);
        engine.param_check = ParamCheck::Strict;
        engine.set_command_check(Some(Arc::new(|id, params, _| {
            policy::validate_command(id, params).map_err(|error| error.to_string())
        })));
        Self {
            engine,
            journal: archive::Journal::new(seed),
            source_revision: 0,
            recipe_identity: recipes::new_identity(),
            fingerprint: OnceLock::new(),
        }
    }
}

fn design_changed(before: &Session, after: &Session) -> bool {
    let before = before.design();
    let after = after.design();
    !std::ptr::eq(before.as_ref(), after.as_ref()) && before != after
}

fn requires_live_history(command: &str) -> bool {
    matches!(command, "edit.undo" | "edit.redo" | "sketch.cancel")
}

fn validate_batch(commands: &[(&str, Value)]) -> Result<(), Error> {
    for (command, params) in commands {
        policy::validate_command(command, params)?;
        if requires_live_history(command) {
            return Err(Error::InvalidParams(format!(
                "{command} must be applied individually"
            )));
        }
    }
    Ok(())
}

fn evaluate_batch(
    before: &Session,
    candidate: &mut Session,
    commands: &[(&str, Value)],
) -> Result<Vec<Value>, Error> {
    let mut replies = Vec::with_capacity(commands.len());
    let mut history_part = None;
    for (command, params) in commands {
        replies.push(evaluate_command(candidate, command, params)?);
        if let Some(snapshot) = candidate.undo.last() {
            let part = history_part.get_or_insert(snapshot.part);
            if *part != snapshot.part {
                return Err(Error::InvalidParams(
                    "a batch must use one model or drawing history".into(),
                ));
            }
        }
    }
    if let Some(part) = history_part {
        let mut before = Snapshot::of(before, "CAD batch");
        before.part = part;
        candidate.undo.truncate(1);
        candidate.undo[0] = before;
    }
    Ok(replies)
}

fn evaluate_command(engine: &mut Session, command: &str, params: &Value) -> Result<Value, Error> {
    let history = matches!(command, "edit.undo" | "edit.redo");
    let web = if history {
        None
    } else {
        Some(fabrication::web_sources(engine)?)
    };
    let grouped = if matches!(command, "timeline.suppress" | "timeline.delete") {
        fabrication::grouped_timeline_parameters(engine, params)?
    } else {
        None
    };
    let undo_before = engine.undo.len();
    let reply = match command {
        "timeline.delete" if params.get("groups").is_none() && params.get("group").is_none() => {
            history::repair::delete(engine, params)?
        }
        history::repair::REPLACE => history::repair::replace(engine, params)?,
        sketch_inference::APPLY => sketch_inference::apply(engine, params)?,
        sketch_inference::ellipse_arc::EDIT => {
            sketch_inference::ellipse_arc::apply(engine, params)?
        }
        _ => engine.execute(command, grouped.as_ref().unwrap_or(params))?,
    };
    if command == "sketch.transform" {
        sketch_inference::ellipse_arc::follow_transform(engine, params)?;
    }
    sketch_inference::ellipse_arc::refresh_parameters(engine, command, &reply)?;
    if command.starts_with("parameters.") && engine.undo.len() > undo_before + 1 {
        engine.undo.truncate(undo_before + 1);
    }
    customizer::follow_parameter(engine, command, params, &reply)?;
    if command == "timeline.delete" {
        fabrication::prune_deleted(engine)?;
    }
    let refresh_webs = matches!(command, "sketch.finish" | "timeline.suppress");
    if let Some(web) = web.filter(|web| !web.is_empty() || refresh_webs) {
        fabrication::update_web_sources(engine, &web, refresh_webs)?;
    }
    check_model(engine)?;
    Ok(reply)
}

fn check_model(engine: &Session) -> Result<(), Error> {
    history::repair::validate(&engine.doc)?;
    for feature in &engine.model.results {
        if let Some(message) = &feature.error {
            return Err(Error::Model {
                feature: feature.id,
                message: message.clone(),
            });
        }
    }
    for sketch in &engine.model.state().sketches {
        if sketch.report.status == SolveStatus::Failed {
            return Err(Error::Model {
                feature: sketch.feature,
                message: format!("Sketch solve failed for {}", sketch.name),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
