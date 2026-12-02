//! Immutable local component versions and CAS-protected searchable metadata.
use crate::{Error, state::validate_workbench};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

pub(crate) const INDEX: &str = "components.json";
pub(crate) const INDEX_LIMIT: usize = 16 << 20;
pub const SOURCE_LIMIT: usize = 64 << 20;

pub type ItemId = Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub item: Uuid,
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: Uuid,
    pub name: String,
    pub tags: Vec<String>,
    pub metadata_revision: u64,
    pub latest: u32,
}

#[derive(Debug)]
pub enum ComponentOp {
    List,
    Load(Pin),
    Publish {
        item: Option<(Uuid, u64)>,
        name: String,
        tags: Vec<String>,
        source: Vec<u8>,
    },
    Rename {
        item: Uuid,
        expected: u64,
        name: String,
        tags: Vec<String>,
    },
}

#[derive(Debug)]
pub enum ComponentReply {
    Items(Vec<Item>),
    Source { pin: Pin, source: Vec<u8> },
    Published { pin: Pin, items: Vec<Item> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    schema: u32,
    items: BTreeMap<Uuid, Stored>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    name: String,
    tags: Vec<String>,
    revision: u64,
    versions: Vec<Payload>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Payload {
    pub bytes: usize,
    sha256: [u8; 32],
}

impl Payload {
    pub fn verify(&self, pin: Pin, source: Option<Vec<u8>>) -> Result<ComponentReply, Error> {
        let source = source.ok_or_else(|| invalid("missing component version"))?;
        if source.len() != self.bytes || <[u8; 32]>::from(Sha256::digest(&source)) != self.sha256 {
            return Err(invalid("component version checksum mismatch"));
        }
        validate_workbench(&source)?;
        Ok(ComponentReply::Source { pin, source })
    }
}

pub(crate) enum Work {
    Read(Pin, Payload),
    Complete {
        result: ComponentReply,
        index: Option<Vec<u8>>,
        data: Option<(Pin, Vec<u8>)>,
    },
}

pub(crate) fn key(pin: Pin) -> String {
    format!("component-{}-{}.sc", pin.item, pin.version)
}

fn invalid(message: &str) -> Error {
    Error::InvalidData(message.into())
}

fn metadata(name: &str, tags: &[String]) -> Result<(), Error> {
    if name.trim() != name
        || name.is_empty()
        || name.chars().count() > 120
        || name.chars().any(char::is_control)
        || tags.len() > 32
        || tags.iter().any(|t| {
            t.trim() != t
                || t.is_empty()
                || t.chars().count() > 80
                || t.chars().any(char::is_control)
        })
    {
        return Err(invalid("invalid component name or tags"));
    }
    Ok(())
}

pub(crate) fn prepare(op: ComponentOp, bytes: Option<&[u8]>) -> Result<Work, Error> {
    let mut index: Index = if let Some(bytes) = bytes {
        if bytes.len() > INDEX_LIMIT {
            return Err(invalid("component catalog exceeds its size limit"));
        }
        serde_json::from_slice(bytes).map_err(|e| invalid(&e.to_string()))?
    } else {
        Index {
            schema: 1,
            items: BTreeMap::new(),
        }
    };
    if index.schema != 1 || index.items.len() > 10000 {
        return Err(invalid("unsupported component catalog"));
    }
    for s in index.items.values() {
        metadata(&s.name, &s.tags)?;
        if s.versions.is_empty()
            || s.versions.len() > 1024
            || s.versions.len() as u64 > s.revision
            || s.versions
                .iter()
                .any(|p| p.bytes == 0 || p.bytes > SOURCE_LIMIT)
        {
            return Err(invalid("invalid component version record"));
        }
    }
    let mut data = None;
    let changed = !matches!(op, ComponentOp::List);
    match op {
        ComponentOp::List => {}
        ComponentOp::Load(pin) => {
            let s = index
                .items
                .get(&pin.item)
                .ok_or_else(|| invalid("component not found"))?;
            let payload = pin
                .version
                .checked_sub(1)
                .and_then(|i| s.versions.get(i as usize))
                .ok_or_else(|| invalid("component version not found"))?;
            return Ok(Work::Read(pin, payload.clone()));
        }
        ComponentOp::Publish {
            item,
            name,
            tags,
            source,
        } => {
            metadata(&name, &tags)?;
            if source.len() > SOURCE_LIMIT {
                return Err(Error::DataLimit(SOURCE_LIMIT));
            }
            validate_workbench(&source)?;
            let id = if let Some((id, expected)) = item {
                if index.items.get(&id).map(|s| s.revision) != Some(expected) {
                    return Err(Error::StaleRevision);
                }
                id
            } else {
                if index.items.len() >= 10000 {
                    return Err(invalid("component library is full"));
                }
                Uuid::new_v4()
            };
            let s = index.items.entry(id).or_insert_with(|| Stored {
                name: String::new(),
                tags: Vec::new(),
                revision: 0,
                versions: vec![],
            });
            if s.versions.len() >= 1024 {
                return Err(invalid("component version limit reached"));
            }
            s.versions.push(Payload {
                bytes: source.len(),
                sha256: Sha256::digest(&source).into(),
            });
            s.name = name;
            s.tags = tags;
            s.revision = s.revision.checked_add(1).ok_or(Error::StaleRevision)?;
            data = Some((
                Pin {
                    item: id,
                    version: s.versions.len() as u32,
                },
                source,
            ));
        }
        ComponentOp::Rename {
            item,
            expected,
            name,
            tags,
        } => {
            metadata(&name, &tags)?;
            let s = index
                .items
                .get_mut(&item)
                .ok_or_else(|| invalid("component not found"))?;
            if s.revision != expected {
                return Err(Error::StaleRevision);
            }
            s.name = name;
            s.tags = tags;
            s.revision = s.revision.checked_add(1).ok_or(Error::StaleRevision)?;
        }
    }
    let items = index
        .items
        .iter()
        .map(|(id, s)| Item {
            id: *id,
            name: s.name.clone(),
            tags: s.tags.clone(),
            metadata_revision: s.revision,
            latest: s.versions.len() as u32,
        })
        .collect();
    let result = match &data {
        Some((pin, _)) => ComponentReply::Published { pin: *pin, items },
        None => ComponentReply::Items(items),
    };
    let index = changed
        .then(|| serde_json::to_vec(&index))
        .transpose()
        .map_err(|e| invalid(&e.to_string()))?;
    if index.as_ref().is_some_and(|b| b.len() > INDEX_LIMIT) {
        return Err(invalid("component catalog exceeds its size limit"));
    }
    Ok(Work::Complete {
        result,
        index,
        data,
    })
}
