use std::fmt;
use std::fs::{File, metadata};
use std::io::{Read, Write};
use std::marker::PhantomData;
use std::path::Path;

use serde::de::{
    Error as _, MapAccess, SeqAccess, Visitor,
    value::{MapAccessDeserializer, StringDeserializer},
};
use serde::{Deserialize, Deserializer, Serialize};
use tempfile::NamedTempFile;

use super::{
    Checkpoint, Dimensions, Document, DocumentError, FILE_EXTENSION, MAX_FILE_BYTES,
    MAX_HISTORY_CHECKPOINTS, Variable,
};
use crate::parameters::{MAX_VARIABLES, Parameters};

const VERSION: u64 = 2;
// The header, cursor and trailing delimiters occupy fewer than 1 KiB.
pub(crate) const HISTORY_BYTE_BUDGET: usize = MAX_FILE_BYTES - 1024;
const CHECKPOINT_INDENT: usize = 6;

#[derive(Deserialize)]
struct Header {
    #[serde(rename = "format", deserialize_with = "deserialize_label")]
    _format: Format,
    version: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeFile<C> {
    #[serde(deserialize_with = "deserialize_label")]
    format: Format,
    version: u64,
    #[serde(deserialize_with = "deserialize_label")]
    units: Units,
    #[serde(deserialize_with = "deserialize_object")]
    model: ModelV1,
    #[serde(
        deserialize_with = "deserialize_object",
        bound(deserialize = "C: Deserialize<'de>")
    )]
    history: History<C>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History<C> {
    cursor: usize,
    #[serde(
        deserialize_with = "deserialize_checkpoints",
        bound(deserialize = "C: Deserialize<'de>")
    )]
    checkpoints: Vec<C>,
}

#[derive(Deserialize)]
#[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
struct JsonObject<T>(#[serde(deserialize_with = "deserialize_object")] T);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Format {
    VibeshapeRune,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Units {
    Mm,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Plane {
    Xy,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelV1 {
    #[serde(deserialize_with = "deserialize_label")]
    kind: Kind,
    #[serde(deserialize_with = "deserialize_label")]
    plane: Plane,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    RectangleExtrusion,
}

fn deserialize_checkpoints<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    deserialize_records::<_, _, MAX_HISTORY_CHECKPOINTS>(deserializer, DocumentError::HistoryLimit)
}

pub(crate) fn deserialize_variables<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Variable>, D::Error> {
    deserialize_records::<_, _, MAX_VARIABLES>(deserializer, DocumentError::VariableLimit)
}

fn deserialize_records<'de, D: Deserializer<'de>, T: Deserialize<'de>, const LIMIT: usize>(
    deserializer: D,
    limit_error: DocumentError,
) -> Result<Vec<T>, D::Error> {
    struct Records<T, const LIMIT: usize>(PhantomData<T>, DocumentError);

    impl<'de, T: Deserialize<'de>, const LIMIT: usize> Visitor<'de> for Records<T, LIMIT> {
        type Value = Vec<T>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("an array of JSON objects")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Self::Value, A::Error> {
            let mut records = Vec::new();
            while let Some(JsonObject(record)) = items.next_element()? {
                if records.len() == LIMIT {
                    return Err(A::Error::custom(self.1));
                }
                records.push(record);
            }
            Ok(records)
        }
    }

    deserializer.deserialize_seq(Records::<T, LIMIT>(PhantomData, limit_error))
}

fn deserialize_label<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    T::deserialize(StringDeserializer::new(String::deserialize(deserializer)?))
}

// Serde structs also accept positional sequences unless the format requires a map.
fn deserialize_object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    struct Object<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a JSON object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    deserializer.deserialize_map(Object(PhantomData))
}

fn parse_object<'de, T: Deserialize<'de>>(bytes: &'de [u8]) -> Result<T, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let value = deserialize_object(&mut deserializer)?;
    deserializer.end()?;
    Ok(value)
}

fn check_extension(path: &Path) -> Result<(), DocumentError> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(FILE_EXTENSION))
    {
        Ok(())
    } else {
        Err(DocumentError::InvalidExtension)
    }
}

pub(super) fn open(path: &Path) -> Result<Document, DocumentError> {
    check_extension(path)?;
    if !metadata(path)?.is_file() {
        return Err(DocumentError::NotRegularFile);
    }
    let file = File::open(path)?;
    let info = file.metadata()?;
    if !info.is_file() {
        return Err(DocumentError::NotRegularFile);
    }
    if info.len() > MAX_FILE_BYTES as u64 {
        return Err(DocumentError::FileTooLarge);
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Document::from_bytes(&bytes)
}

pub(super) fn decode(bytes: &[u8]) -> Result<Document, DocumentError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(DocumentError::FileTooLarge);
    }

    let header: Header = parse_object(bytes)?;
    match header.version {
        1 => {
            let NativeFile::<Dimensions> { history, .. } = parse_object(bytes)?;
            Document::from_checkpoints(
                history
                    .checkpoints
                    .into_iter()
                    .map(Checkpoint::from_dimensions),
                history.cursor,
            )
        }
        VERSION => {
            let NativeFile::<Parameters> { history, .. } = parse_object(bytes)?;
            Document::from_checkpoints(
                history.checkpoints.into_iter().map(Checkpoint::new),
                history.cursor,
            )
        }
        version => Err(DocumentError::UnsupportedVersion(version)),
    }
}

pub(crate) fn checkpoint_bytes(parameters: &Parameters) -> Result<usize, DocumentError> {
    struct Size(usize);

    impl Write for Size {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len()
                + CHECKPOINT_INDENT * bytes.iter().filter(|&&byte| byte == b'\n').count();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // Include the first line's indentation and the trailing comma and newline.
    let mut size = Size(CHECKPOINT_INDENT + 2);
    serde_json::to_writer_pretty(&mut size, parameters)?;
    Ok(size.0)
}

pub(super) fn encode(document: &Document) -> Result<Vec<u8>, DocumentError> {
    let file = NativeFile {
        format: Format::VibeshapeRune,
        version: VERSION,
        units: Units::Mm,
        model: ModelV1 {
            kind: Kind::RectangleExtrusion,
            plane: Plane::Xy,
        },
        history: History {
            cursor: document.cursor,
            checkpoints: document
                .history
                .iter()
                .map(|checkpoint| &checkpoint.parameters)
                .collect(),
        },
    };
    let mut bytes = serde_json::to_vec_pretty(&file)?;
    if bytes.len() >= MAX_FILE_BYTES {
        return Err(DocumentError::FileTooLarge);
    }
    bytes.push(b'\n');
    Ok(bytes)
}

pub(super) fn save(path: &Path, document: &Document) -> Result<(), DocumentError> {
    check_extension(path)?;
    let bytes = document.to_bytes()?;
    write_file_atomically(path, |out| out.write_all(&bytes))?;
    Ok(())
}

/// Encode beside the destination, then replace it after the bytes have reached disk.
/// Callers publishing several files retain control of the directory sync between replacements.
pub fn write_file_atomically(
    path: &Path,
    encode: impl FnOnce(&mut dyn Write) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = NamedTempFile::new_in(parent)?;
    {
        let mut writer = std::io::BufWriter::new(temporary.as_file_mut());
        encode(&mut writer)?;
        writer.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}
