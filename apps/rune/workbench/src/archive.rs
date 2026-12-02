use std::io::{self, Cursor, Read, Write};

use flate2::{Compression, bufread::ZlibDecoder, write::ZlibEncoder};

use base64::{Engine as _, display::Base64Display, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vibeshape_exchange::{ImportFormat, ImportRequest};
use vibeshape_recipes::Recipe;

use crate::{
    Error, NativeSession, component_library::ComponentEdit, fabrication::FabricationRequest,
    variable_table::VariableTable,
};

pub const ARCHIVE_MAGIC: [u8; 8] = *b"VSHWB001";

const ENGINE: &str = include_str!("../engine-revision.txt").trim_ascii_end();
const PAGE_BYTES: usize = 16 * 1024 * 1024;
// A 64 MiB source import can expand to 86 MiB of JSON. Bound both stored and decoded data.
const MAX_EDIT_BYTES: usize = 96 * 1024 * 1024;
const PLAIN_EDIT_BYTES: usize = 64 * 1024;
const COMPRESSED_EDIT: u8 = b'z';
const PAGE: u8 = b'P';
const BASE_IS_HEAD: u32 = u32::MAX;
const MAX_PAGE_BYTES: usize = MAX_EDIT_BYTES.div_ceil(3) * 4 + 2;
const ARCHIVE_LIMIT: usize = vibeshape_document::MAX_GENERAL_ARCHIVE_BYTES;
const COMPRESSED_BASE: u32 = 1 << 31;
const PAGE_COMMANDS: usize = 4_096;
const SHA_BYTES: usize = 32;
const HEAD_HEADER: usize = ARCHIVE_MAGIC.len() + 4 + SHA_BYTES;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ArchiveHistory {
    Restored,
    HeadOnly { reason: String },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EditRef<'a> {
    Apply((&'a str, &'a Value)),
    Batch(&'a [(&'a str, Value)]),
    Import(ImportRef<'a>),
    Fabrication(&'a FabricationRequest),
    Component(&'a ComponentEdit),
    Recipe(&'a Recipe),
    VariableTable(&'a VariableTable),
    Checkpoint(#[serde(serialize_with = "encode_source")] &'a [u8]),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Edit {
    Apply((String, Value)),
    Batch(Vec<(String, Value)>),
    Import(StoredImport),
    Fabrication(FabricationRequest),
    Component(ComponentEdit),
    Recipe(Recipe),
    VariableTable(VariableTable),
    #[serde(alias = "assistant_checkpoint")]
    Checkpoint(String),
}

#[derive(Serialize)]
pub(super) struct ImportRef<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<vibeshape_exchange::ImportOptions>,
    format: ImportFormat,
    name: &'a str,
    #[serde(serialize_with = "encode_source")]
    bytes: &'a [u8],
}

#[derive(Deserialize)]
struct StoredImport {
    #[serde(default)]
    options: vibeshape_exchange::ImportOptions,
    format: ImportFormat,
    name: String,
    bytes: String,
}

fn encode_source<S: Serializer>(bytes: &&[u8], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&Base64Display::new(bytes, &STANDARD))
}

pub(crate) struct Journal {
    seed: u64,
    base: Vec<u8>,
    pages: Vec<u8>,
    edits: Vec<u8>,
    command_count: usize,
    compressed_base: bool,
    replaying: bool,
}

impl Journal {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            seed,
            base: Vec::new(),
            pages: Vec::new(),
            edits: Vec::new(),
            command_count: 0,
            compressed_base: false,
            replaying: false,
        }
    }

    pub(crate) fn set_base(&mut self, base: Vec<u8>) {
        if base.len() > PLAIN_EDIT_BYTES
            && let Ok(packed) =
                compress(base.len() - 1, base.len(), |writer| writer.write_all(&base))
        {
            self.base = packed;
            self.compressed_base = true;
        } else {
            self.base = base;
        }
    }

    pub(super) fn prepare(
        &self,
        edit: &EditRef<'_>,
        head_len: impl FnOnce() -> Result<usize, Error>,
    ) -> Result<Prepared, Error> {
        if self.replaying {
            return Ok(Prepared {
                page: None,
                line: Vec::new(),
                count: 0,
            });
        }
        let count = match edit {
            EditRef::Batch(commands) => commands.len(),
            EditRef::Recipe(recipe) => recipe.history.len().saturating_add(recipe.variables.len()),
            _ => 1,
        };
        if count == 0 || count > PAGE_COMMANDS {
            return Err(history_limit());
        }
        let mut line = Vec::new();
        let mut plain = LimitedWriter::new(&mut line, PLAIN_EDIT_BYTES);
        if serde_json::to_writer(&mut plain, edit).is_err() {
            let compressed_limit = MAX_EDIT_BYTES;
            let packed = compress(compressed_limit, MAX_EDIT_BYTES, |writer| {
                serde_json::to_writer(writer, edit).map_err(io::Error::other)
            })
            .map_err(|_| history_limit())?;
            line.clear();
            line.push(COMPRESSED_EDIT);
            let mut encoded = base64::write::EncoderWriter::new(&mut line, &STANDARD);
            encoded
                .write_all(&packed)
                .and_then(|_| encoded.finish().map(|_| ()))
                .map_err(|error| Error::Design(error.to_string()))?;
        }
        line.push(b'\n');
        let rollover = !self.edits.is_empty()
            && (self.command_count + count > PAGE_COMMANDS
                || self.edits.len() + line.len() > PAGE_BYTES);
        let page = if rollover {
            // Compress a complete page once. Earlier pages remain byte-for-byte unchanged.
            let packed = compress(
                self.edits.len() + self.edits.len() / 100 + 1024,
                MAX_PAGE_BYTES,
                |w| w.write_all(&self.edits),
            )
            .map_err(|error| Error::Design(error.to_string()))?;
            let mut frame = Vec::with_capacity(5 + packed.len());
            frame.push(PAGE);
            frame.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            frame.extend(packed);
            Some(frame)
        } else {
            None
        };
        let payload = 12
            + ENGINE.len()
            + self.base.len()
            + self.pages.len()
            + page.as_ref().map_or(self.edits.len(), Vec::len)
            + line.len();
        // Small journals can always coexist with a maximum-size design. Larger histories use
        // the actual space left by this candidate in the same project/file quota.
        if payload > PAGE_BYTES && payload + HEAD_HEADER + SHA_BYTES + head_len()? > ARCHIVE_LIMIT {
            return Err(history_limit());
        }
        Ok(Prepared { page, line, count })
    }

    pub(super) fn commit(&mut self, edit: Prepared) {
        if let Some(page) = edit.page {
            self.pages.extend(page);
            self.edits.clear();
            self.command_count = 0;
        }
        self.edits.extend_from_slice(&edit.line);
        self.command_count += edit.count;
    }

    fn append(&self, out: &mut Vec<u8>) {
        let checksum_at = out.len();
        out.extend_from_slice(&[0; SHA_BYTES]);
        let payload_at = out.len();
        let use_head = !self.base.is_empty() && self.pages.is_empty() && self.edits.is_empty();
        let base_len = if use_head {
            BASE_IS_HEAD
        } else {
            self.base.len() as u32
                | if self.compressed_base {
                    COMPRESSED_BASE
                } else {
                    0
                }
        };
        out.extend_from_slice(&base_len.to_le_bytes());
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(ENGINE.as_bytes());
        if !use_head {
            out.extend_from_slice(&self.base);
        }
        out.extend_from_slice(&self.pages);
        out.extend_from_slice(&self.edits);
        let digest = hash(&out[payload_at..]);
        out[checksum_at..payload_at].copy_from_slice(&digest);
    }
}

pub(super) struct Prepared {
    page: Option<Vec<u8>>,
    line: Vec<u8>,
    count: usize,
}

impl<'a> EditRef<'a> {
    pub(super) fn import(request: &'a ImportRequest) -> Self {
        Self::Import(ImportRef {
            options: (request.options != Default::default()).then_some(request.options),
            format: request.format,
            name: &request.name,
            bytes: &request.bytes,
        })
    }
}

fn history_limit() -> Error {
    Error::Design("This edit exceeds the project archive size limit. The current model and its Undo and Redo history are intact.".into())
}

fn compress(
    max: usize,
    raw_limit: usize,
    encode: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<Vec<u8>> {
    let mut packed = Vec::new();
    let mut encoder = ZlibEncoder::new(LimitedWriter::new(&mut packed, max), Compression::fast());
    encode(&mut LimitedWriter::new(&mut encoder, raw_limit))?;
    encoder.finish()?;
    Ok(packed)
}

fn decompress(packed: &[u8], maximum: usize) -> Result<Vec<u8>, String> {
    let mut decoder = ZlibDecoder::new(packed);
    let mut bytes = Vec::new();
    decoder
        .by_ref()
        .take(maximum as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "The compressed replay record is invalid".to_owned())?;
    if bytes.len() > maximum || !decoder.get_ref().is_empty() {
        return Err("The compressed replay record exceeds its limit or has trailing data".into());
    }
    Ok(bytes)
}

struct LimitedWriter<W> {
    inner: W,
    remaining: usize,
}

impl<W: Write> LimitedWriter<W> {
    fn new(inner: W, remaining: usize) -> Self {
        Self { inner, remaining }
    }
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > self.remaining {
            return Err(io::Error::other(
                "Archive replay journal exceeds its byte budget",
            ));
        }
        let written = self.inner.write(data)?;
        self.remaining -= written;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) fn hash(bytes: &[u8]) -> [u8; SHA_BYTES] {
    Sha256::digest(bytes).into()
}

pub(crate) fn save(session: &NativeSession) -> Result<Vec<u8>, Error> {
    let head = session.save_bytes()?;
    if head.len() > solidcraft_engine::io::MAX_DESIGN_BYTES {
        return Err(Error::Design(
            "Design exceeds the native file size limit".into(),
        ));
    }
    let head_len = u32::try_from(head.len())
        .map_err(|_| Error::Design("Archive head exceeds the format's size limit".into()))?;
    let mut out = Vec::with_capacity(HEAD_HEADER + head.len());
    out.extend_from_slice(&ARCHIVE_MAGIC);
    out.extend_from_slice(&head_len.to_le_bytes());
    out.extend_from_slice(&hash(&head));
    out.extend_from_slice(&head);
    session.journal.append(&mut out);
    Ok(out)
}

pub(crate) fn verified_head(bytes: &[u8]) -> Result<(&[u8], &[u8]), Error> {
    let invalid = || Error::Design("Invalid workbench archive head".into());
    let (header, data) = bytes.split_at_checked(HEAD_HEADER).ok_or_else(invalid)?;
    if bytes.len() > ARCHIVE_LIMIT || !header.starts_with(&ARCHIVE_MAGIC) {
        return Err(invalid());
    }
    let head_len = u32::from_le_bytes(header[8..12].try_into().expect("fixed header")) as usize;
    let (head, journal) = data.split_at_checked(head_len).ok_or_else(invalid)?;
    if head_len > solidcraft_engine::io::MAX_DESIGN_BYTES || hash(head) != header[12..] {
        return Err(Error::Design(
            "Workbench archive head checksum mismatch".into(),
        ));
    }

    Ok((head, journal))
}

pub(crate) fn open(bytes: &[u8]) -> Result<(NativeSession, ArchiveHistory), Error> {
    let (head, journal) = verified_head(bytes)?;
    match replay(journal, head, &|| false) {
        Ok(session) => Ok((session, ArchiveHistory::Restored)),
        Err(reason) => Ok((
            NativeSession::from_bytes(head)?,
            ArchiveHistory::HeadOnly { reason },
        )),
    }
}

const CANCELLED: &str = "Archive validation was cancelled.";

fn check_cancelled(cancelled: &impl Fn() -> bool) -> Result<(), String> {
    if cancelled() {
        Err(CANCELLED.into())
    } else {
        Ok(())
    }
}

pub(super) fn open_reviewed(
    bytes: &[u8],
    cancelled: impl Fn() -> bool,
) -> Result<NativeSession, Error> {
    check_cancelled(&cancelled).map_err(Error::Design)?;
    let (head, journal) = verified_head(bytes)?;
    replay(journal, head, &cancelled).map_err(|reason| {
        Error::Design(format!(
            "The candidate did not rebuild with its reviewed history. {reason}"
        ))
    })
}

fn replay(
    journal: &[u8],
    head: &[u8],
    cancelled: &impl Fn() -> bool,
) -> Result<NativeSession, String> {
    check_cancelled(cancelled)?;
    if journal.is_empty() {
        return Err("The archive has no replay journal".into());
    }
    let corrupt = || "The replay journal is invalid or truncated".to_owned();
    let (expected, payload) = journal.split_at_checked(SHA_BYTES).ok_or_else(corrupt)?;
    if hash(payload) != expected {
        return Err(corrupt());
    }

    let (header, data) = payload
        .split_at_checked(12 + ENGINE.len())
        .ok_or_else(corrupt)?;
    if &header[12..] != ENGINE.as_bytes() {
        return Err("The replay journal uses a different engine revision".into());
    }
    let base_field = u32::from_le_bytes(header[..4].try_into().expect("fixed header"));
    let base_len = (base_field & !COMPRESSED_BASE) as usize;
    let seed = u64::from_le_bytes(header[4..12].try_into().expect("fixed header"));
    let unpacked;
    let (base, mut edits) = if base_field == BASE_IS_HEAD {
        if !data.is_empty() {
            return Err(corrupt());
        }
        (head, data)
    } else {
        let (stored, rest) = data.split_at_checked(base_len).ok_or_else(corrupt)?;
        if base_field & COMPRESSED_BASE != 0 {
            unpacked = decompress(stored, solidcraft_engine::io::MAX_DESIGN_BYTES)?;
            (unpacked.as_slice(), rest)
        } else {
            (stored, rest)
        }
    };
    let mut session = if base.is_empty() {
        NativeSession::new()
    } else {
        NativeSession::from_bytes(base).map_err(|error| error.to_string())?
    };
    session.engine.seed_ids(seed);
    session.journal.seed = seed;

    session.journal.replaying = true;
    let encoded = edits;
    while let Some(frame) = edits.strip_prefix(&[PAGE]) {
        check_cancelled(cancelled)?;
        let (len, rest) = frame.split_at_checked(4).ok_or_else(corrupt)?;
        let len = u32::from_le_bytes(len.try_into().expect("fixed frame header")) as usize;
        let (packed, tail) = rest.split_at_checked(len).ok_or_else(corrupt)?;
        let page = decompress(packed, MAX_PAGE_BYTES)?;
        if page.is_empty() {
            return Err(corrupt());
        }
        replay_page(&mut session, &page, cancelled)?;
        edits = tail;
    }
    session.journal.command_count = replay_page(&mut session, edits, cancelled)?;
    check_cancelled(cancelled)?;
    session
        .journal
        .pages
        .extend_from_slice(&encoded[..encoded.len() - edits.len()]);
    session.journal.edits.extend_from_slice(edits);
    session.journal.replaying = false;
    let actual = session.save_bytes().map_err(|error| error.to_string())?;
    if actual != head && !equivalent_containers(&actual, head).unwrap_or(false) {
        return Err("Replayed commands do not reproduce the saved design head".into());
    }
    Ok(session)
}

/// serde_json feature unification can change object key order between desktop and CLI builds.
/// Compare the full native container, preserving array order and every opaque resource byte.
fn equivalent_containers(actual: &[u8], stored: &[u8]) -> Option<bool> {
    let mut actual = zip::ZipArchive::new(Cursor::new(actual)).ok()?;
    let mut stored = zip::ZipArchive::new(Cursor::new(stored)).ok()?;
    if actual.has_duplicate_names() || stored.has_duplicate_names() || actual.len() != stored.len()
    {
        return Some(false);
    }
    let mut remaining = solidcraft_engine::io::MAX_DESIGN_BYTES as u64;
    for index in 0..actual.len() {
        let mut a = actual.by_index(index).ok()?;
        let name = a.name().ok()?;
        let mut b = stored.by_name(&name).ok()?;
        let json = matches!(name.as_ref(), "document.json" | "container.json");
        if !json && a.size() != b.size() {
            return Some(false);
        }
        let budget = a.size().max(b.size());
        remaining = remaining.checked_sub(budget)?;
        if json {
            let read = |r: &mut dyn Read| {
                let mut bytes = Vec::new();
                r.take(budget + 1).read_to_end(&mut bytes).ok()?;
                (bytes.len() as u64 <= budget).then_some(bytes)
            };
            let left = read(&mut a)?;
            let right = read(&mut b)?;
            if left != right
                && serde_json::from_slice::<Value>(&left).ok()?
                    != serde_json::from_slice::<Value>(&right).ok()?
            {
                return Some(false);
            }
        } else {
            let mut first = [0; 8192];
            let mut second = [0; 8192];
            let mut left = budget;
            while left != 0 {
                let size = left.min(first.len() as u64) as usize;
                a.read_exact(&mut first[..size]).ok()?;
                b.read_exact(&mut second[..size]).ok()?;
                if first[..size] != second[..size] {
                    return Some(false);
                }
                left -= size as u64;
            }
            if a.read(&mut first[..1]).ok()? != 0 || b.read(&mut second[..1]).ok()? != 0 {
                return Some(false);
            }
        }
    }
    Some(true)
}

fn replay_page(
    session: &mut NativeSession,
    edits: &[u8],
    cancelled: &impl Fn() -> bool,
) -> Result<usize, String> {
    let corrupt = || "The replay page is invalid or truncated".to_owned();
    if edits.len() > MAX_PAGE_BYTES {
        return Err(corrupt());
    }
    let mut command_count: usize = 0;
    for line in edits.split_inclusive(|byte| *byte == b'\n') {
        check_cancelled(cancelled)?;
        let unpacked;
        let json = if let Some(data) = line.strip_prefix(&[COMPRESSED_EDIT]) {
            let data = data.strip_suffix(b"\n").ok_or_else(corrupt)?;
            let packed = STANDARD.decode(data).map_err(|_| corrupt())?;
            unpacked = decompress(&packed, MAX_EDIT_BYTES)?;
            unpacked.as_slice()
        } else {
            line
        };
        let edit: Edit = serde_json::from_slice(json).map_err(|_| corrupt())?;
        let count = match &edit {
            Edit::Apply(_)
            | Edit::Import(_)
            | Edit::Fabrication(_)
            | Edit::Component(_)
            | Edit::VariableTable(_)
            | Edit::Checkpoint(_) => 1,
            Edit::Batch(commands) => commands.len(),
            Edit::Recipe(recipe) => recipe.history.len().saturating_add(recipe.variables.len()),
        };
        command_count = command_count.saturating_add(count);
        if count == 0 || command_count > PAGE_COMMANDS {
            return Err("The replay journal exceeds its command budget".into());
        }
        match edit {
            Edit::Apply((id, params)) => session.apply(&id, &params).map(|_| ()),
            Edit::Batch(mut commands) => {
                let borrowed: Vec<_> = commands
                    .iter_mut()
                    .map(|(id, params)| (id.as_str(), std::mem::take(params)))
                    .collect();
                session.apply_batch(&borrowed).map(|_| ())
            }
            Edit::Import(source) => {
                let bytes = STANDARD.decode(source.bytes).map_err(|_| corrupt())?;
                let mut request = ImportRequest::new(source.format, source.name, bytes)
                    .map_err(|error| error.to_string())?;
                request.options = source.options;
                session.import(&request, |_, _, _| Ok(()))
            }
            Edit::Fabrication(request) => session.replay_fabrication(&request),
            Edit::Component(edit) => session.apply_component(&edit).map(|_| ()),
            Edit::Recipe(recipe) => session.replay_recipe(&recipe),
            Edit::VariableTable(table) => session.replace_variable_table(&table).map(|_| ()),
            Edit::Checkpoint(source) => {
                let head = STANDARD.decode(source).map_err(|_| corrupt())?;
                session.adopt_design_checkpoint(&head)
            }
        }
        .map_err(|error| format!("A command failed during archive replay: {error}"))?;
    }
    Ok(command_count)
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
