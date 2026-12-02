use std::collections::HashSet;
use std::io::Cursor;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    Catalog, Error, LoadedProject, MAX_GENERAL_BYTES, MAX_PROJECTS, Operation, ProjectData,
    ProjectId, ProjectKind, ProjectSummary, ProjectVersion, Revision,
};

pub(crate) const MAX_CATALOG_BYTES: usize = 256 * 1024;
const FORMAT: &str = "vibeshape-rune-project-library";
const SCHEMA_VERSION: u32 = 1;
const WORKBENCH_MAGIC: &[u8] = b"VSHWB001";
const MAX_WORKBENCH_PARTS: u16 = 10_000;

pub fn unix_time() -> Option<u64> {
    #[cfg(target_arch = "wasm32")]
    return Some((js_sys::Date::now() / 1000.0) as u64);
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|t| t.as_secs())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct State {
    format: String,
    schema_version: u32,
    next_id: ProjectId,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    active: Option<ProjectId>,
    projects: Vec<Record>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Record {
    pub id: ProjectId,
    name: String,
    pub kind: ProjectKind,
    pub head: Checkpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified_at: Option<u64>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub previous: Option<Checkpoint>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Checkpoint {
    pub revision: Revision,
    pub bytes: usize,
    digest: [u8; 32],
}

#[derive(Default)]
pub(crate) struct Changes {
    pub write: Option<(String, Vec<u8>)>,
    pub remove: Vec<String>,
    pub changed: bool,
}

impl State {
    pub fn decode(bytes: Option<&[u8]>) -> Result<Self, Error> {
        let Some(bytes) = bytes else {
            return Ok(Self {
                format: FORMAT.into(),
                schema_version: SCHEMA_VERSION,
                next_id: 1,
                active: None,
                projects: Vec::new(),
            });
        };
        let invalid = |message: &str| Error::InvalidCatalog(message.into());
        if bytes.len() > MAX_CATALOG_BYTES || bytes.first() != Some(&b'{') {
            return Err(invalid("unexpected catalog shape or byte length"));
        }
        let state: Self = serde_json::from_slice(bytes)
            .map_err(|error| Error::InvalidCatalog(error.to_string()))?;
        if state.format != FORMAT || state.schema_version != SCHEMA_VERSION || state.next_id == 0 {
            return Err(invalid("unsupported catalog format or version"));
        }
        if state.projects.len() > MAX_PROJECTS {
            return Err(invalid("too many project records"));
        }
        let mut ids = HashSet::new();
        for record in &state.projects {
            let name_valid = checked_name(&record.name).is_ok_and(|name| name == record.name);
            if record.id == 0
                || record.id >= state.next_id
                || !ids.insert(record.id)
                || !name_valid
                || !record.head.valid_for(record.kind)
                || record.previous.is_some_and(|previous| {
                    previous.revision >= record.head.revision || !previous.valid_for(record.kind)
                })
            {
                return Err(invalid("invalid or duplicate project record"));
            }
        }
        if state.active.is_some_and(|id| !ids.contains(&id)) {
            return Err(invalid("the active project is missing"));
        }
        Ok(state)
    }

    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let bytes =
            serde_json::to_vec(self).map_err(|error| Error::InvalidCatalog(error.to_string()))?;
        if bytes.len() > MAX_CATALOG_BYTES {
            return Err(Error::InvalidCatalog(
                "the catalog exceeds its byte limit".into(),
            ));
        }
        Ok(bytes)
    }

    pub fn catalog(&self) -> Catalog {
        Catalog {
            active: self.active,
            projects: self.projects.iter().map(Record::summary).collect(),
        }
    }

    pub fn record(&self, id: ProjectId) -> Result<&Record, Error> {
        self.projects
            .iter()
            .find(|record| record.id == id)
            .ok_or(Error::MissingProject)
    }

    pub fn active_record(&self) -> Option<&Record> {
        self.active.and_then(|id| self.record(id).ok())
    }

    pub fn change(&mut self, operation: Operation) -> Result<Changes, Error> {
        match &operation {
            Operation::CompareHeadAndList(version) => self.check_exact_head(*version)?,
            Operation::CompareHeadAndSave { version, .. }
            | Operation::CompareHeadAndCreate { version, .. }
            | Operation::CompareHeadAndActivate { version, .. }
            | Operation::CompareHeadAndRename { version, .. } => self.check_exact_head(*version)?,
            _ => {}
        }
        let mut changes = Changes::default();
        match operation {
            Operation::Create { name, data }
            | Operation::CompareHeadAndCreate { name, data, .. } => {
                return self.create(&name, data, true);
            }
            Operation::Save { version, data } | Operation::CompareHeadAndSave { version, data } => {
                let record = self.record_mut(version.id)?;
                let base = record.check_version(version)?;
                if record.kind != data.kind {
                    return Err(Error::KindMismatch);
                }
                let head = Checkpoint::new(next_revision(record.head.revision)?, &data)?;
                if base == record.head && head.bytes == base.bytes && head.digest == base.digest {
                    return Ok(changes);
                }
                changes.remove.extend(if base == record.head {
                    record
                        .previous
                        .map(|previous| key(record.id, previous.revision))
                } else {
                    // If the caller opened recovery bytes, keep that readable revision as the fallback.
                    Some(key(record.id, record.head.revision))
                });
                record.head = head;
                record.previous = Some(base);
                record.modified_at = unix_time();
                changes.write = Some((key(record.id, head.revision), data.bytes));
                changes.changed = true;
            }
            Operation::Activate(version)
            | Operation::CompareHeadAndActivate {
                target: version, ..
            } => {
                self.record(version.id)?.check_version(version)?;
                changes.changed = self.active != Some(version.id);
                self.active = Some(version.id);
            }
            Operation::Rename { id, name } => {
                changes.changed = self.rename(id, &name)?;
            }
            Operation::CompareHeadAndRename {
                version,
                expected_name,
                name,
            } => {
                if self.record(version.id)?.name != expected_name {
                    return Err(Error::StaleRevision);
                }
                changes.changed = self.rename(version.id, &name)?;
            }
            Operation::Delete(version) => {
                let record = self.record(version.id)?;
                record.exact_head(version)?;
                if self.active == Some(version.id) {
                    return Err(Error::ActiveProject);
                }
                changes.remove.push(key(record.id, record.head.revision));
                if let Some(previous) = record.previous {
                    changes.remove.push(key(record.id, previous.revision));
                }
                self.projects.retain(|record| record.id != version.id);
                changes.changed = true;
            }
            Operation::Duplicate { .. } => {
                return Err(Error::InvalidData(
                    "Duplication requires verified source bytes".into(),
                ));
            }
            Operation::Components(_) | Operation::CompareHeadAndComponents { .. } => {
                return Err(Error::InvalidData(
                    "Component operation requires its own catalog".into(),
                ));
            }
            Operation::List
            | Operation::CompareHeadAndList(_)
            | Operation::LoadActive
            | Operation::LoadHead(_)
            | Operation::Load(_) => {}
        }
        Ok(changes)
    }

    pub fn check_exact_head(&self, version: ProjectVersion) -> Result<(), Error> {
        self.record(version.id)?.exact_head(version)?;
        Ok(())
    }

    fn rename(&mut self, id: ProjectId, name: &str) -> Result<bool, Error> {
        let name = checked_name(name)?;
        let record = self.record_mut(id)?;
        if record.name == name {
            return Ok(false);
        }
        record.name = name.to_owned();
        record.modified_at = unix_time();
        Ok(true)
    }

    pub fn copy(&mut self, name: &str, source: LoadedProject) -> Result<Changes, Error> {
        self.record(source.version.id)?.exact_head(source.version)?;
        self.create(
            name,
            ProjectData {
                kind: source.summary.kind,
                bytes: source.bytes,
            },
            false,
        )
    }

    fn create(&mut self, name: &str, data: ProjectData, activate: bool) -> Result<Changes, Error> {
        if self.projects.len() == MAX_PROJECTS {
            return Err(Error::ProjectLimit);
        }
        let name = checked_name(name)?.to_owned();
        let head = Checkpoint::new(1, &data)?;
        let id = self.next_id;
        self.next_id = next_revision(id)?;
        if activate {
            self.active = Some(id);
        }
        self.projects.push(Record {
            id,
            name,
            kind: data.kind,
            head,
            previous: None,
            modified_at: unix_time(),
        });
        Ok(Changes {
            write: Some((key(id, head.revision), data.bytes)),
            changed: true,
            ..Changes::default()
        })
    }

    fn record_mut(&mut self, id: ProjectId) -> Result<&mut Record, Error> {
        self.projects
            .iter_mut()
            .find(|record| record.id == id)
            .ok_or(Error::MissingProject)
    }
}

impl Record {
    fn summary(&self) -> ProjectSummary {
        ProjectSummary {
            id: self.id,
            name: self.name.clone(),
            kind: self.kind,
            revision: self.head.revision,
            modified_at: self.modified_at,
        }
    }

    fn check_version(&self, version: ProjectVersion) -> Result<Checkpoint, Error> {
        if self.head.revision != version.head_revision {
            return Err(Error::StaleRevision);
        }
        if self.head.revision == version.loaded_revision {
            return Ok(self.head);
        }
        self.previous
            .filter(|previous| previous.revision == version.loaded_revision)
            .ok_or(Error::StaleRevision)
    }

    pub fn exact_head(&self, version: ProjectVersion) -> Result<Checkpoint, Error> {
        if self.head.revision != version.loaded_revision {
            return Err(Error::StaleRevision);
        }
        self.check_version(version)
    }

    pub fn load(&self, checkpoint: Checkpoint, bytes: Vec<u8>) -> Result<LoadedProject, Error> {
        if bytes.len() != checkpoint.bytes || digest(&bytes) != checkpoint.digest {
            return Err(Error::InvalidData(
                "checkpoint length or SHA-256 does not match".into(),
            ));
        }
        validate_data(self.kind, &bytes)?;
        Ok(LoadedProject {
            summary: self.summary(),
            version: ProjectVersion {
                id: self.id,
                head_revision: self.head.revision,
                loaded_revision: checkpoint.revision,
            },
            bytes,
        })
    }
}

impl Checkpoint {
    fn new(revision: Revision, data: &ProjectData) -> Result<Self, Error> {
        validate_data(data.kind, &data.bytes)?;
        Ok(Self {
            revision,
            bytes: data.bytes.len(),
            digest: digest(&data.bytes),
        })
    }

    fn valid_for(self, kind: ProjectKind) -> bool {
        self.revision != 0 && (1..=data_limit(kind)).contains(&self.bytes)
    }
}

fn next_revision(value: u64) -> Result<u64, Error> {
    value
        .checked_add(1)
        .ok_or_else(|| Error::InvalidCatalog("project revision limit reached".into()))
}

fn checked_name(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().take(121).count() > 120 || name.chars().any(char::is_control)
    {
        return Err(Error::InvalidName);
    }
    Ok(name)
}

pub(crate) fn key(id: ProjectId, revision: Revision) -> String {
    format!("project-{id}-{revision}.bin")
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn data_limit(kind: ProjectKind) -> usize {
    match kind {
        ProjectKind::Template => vibeshape_document::MAX_FILE_BYTES,
        ProjectKind::General => MAX_GENERAL_BYTES,
    }
}

fn validate_data(kind: ProjectKind, bytes: &[u8]) -> Result<(), Error> {
    let limit = data_limit(kind);
    if bytes.len() > limit {
        return Err(Error::DataLimit(limit));
    }
    match kind {
        ProjectKind::Template => vibeshape_document::Document::from_bytes(bytes)
            .map(|_| ())
            .map_err(|error| Error::InvalidData(error.to_string())),
        ProjectKind::General => validate_workbench(bytes),
    }
}

pub(crate) fn validate_workbench(bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX_GENERAL_BYTES {
        return Err(Error::DataLimit(MAX_GENERAL_BYTES));
    }
    let invalid = || Error::InvalidData("invalid or truncated general CAD container".into());
    let zip = if let Some(archive) = bytes.strip_prefix(WORKBENCH_MAGIC) {
        let (header, contents) = archive.split_at_checked(36).ok_or_else(invalid)?;
        let size = u32::from_le_bytes(header[..4].try_into().expect("fixed header")) as usize;
        let (head, journal) = contents.split_at_checked(size).ok_or_else(invalid)?;
        if digest(head) != header[4..] {
            return Err(invalid());
        }
        if !journal.is_empty() {
            let (expected, payload) = journal.split_at_checked(32).ok_or_else(invalid)?;
            if payload.is_empty() || digest(payload) != expected {
                return Err(invalid());
            }
        }
        head
    } else {
        bytes
    };
    if zip.len() > 256 << 20 || !zip.starts_with(b"PK\x03\x04") || !bounded_zip_directory(zip) {
        return Err(invalid());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|_| invalid())?;
    if archive.offset() != 0 || archive.has_duplicate_names() {
        return Err(invalid());
    }
    let end = archive.central_directory_start();
    for name in ["document.json", "container.json"] {
        let index = archive.index_for_name(name).ok_or_else(invalid)?;
        let part = archive.by_index_raw(index).map_err(|_| invalid())?;
        let part_end = part
            .data_start()
            .and_then(|start| start.checked_add(part.compressed_size()));
        if !part.is_file()
            || part.compressed_size() == 0
            || part_end.is_none_or(|offset| offset > end)
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn bounded_zip_directory(bytes: &[u8]) -> bool {
    const FOOTER: usize = 22;
    let Some(last) = bytes.len().checked_sub(FOOTER) else {
        return false;
    };
    let first = last.saturating_sub(u16::MAX as usize);
    for offset in (first..=last).rev() {
        let footer = &bytes[offset..offset + FOOTER];
        if footer[..4] != *b"PK\x05\x06" {
            continue;
        }
        let word = |at| u16::from_le_bytes([footer[at], footer[at + 1]]);
        if usize::from(word(20)) != last - offset {
            continue;
        }
        let parts = word(10);
        return word(4) == 0
            && word(6) == 0
            && word(8) == parts
            && (1..=MAX_WORKBENCH_PARTS).contains(&parts);
    }
    false
}
