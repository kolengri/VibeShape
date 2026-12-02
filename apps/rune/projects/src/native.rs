use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::state::{Changes, Checkpoint, MAX_CATALOG_BYTES, Record, State, key};
use crate::{Error, LoadedProject, Operation, Reply};

const CATALOG: &str = "catalog.json";
const LOCK: &str = "catalog.lock";

#[derive(Debug, Clone)]
pub struct ProjectStore {
    root: PathBuf,
}

impl ProjectStore {
    pub fn open_default() -> Result<Self, Error> {
        if let Some(path) = std::env::var_os("VIBESHAPE_PROJECTS_DIR").filter(|p| !p.is_empty()) {
            return Ok(Self::at(PathBuf::from(path)));
        }
        Ok(Self::at(
            data_directory()?.join("VibeShape").join("Rune Projects"),
        ))
    }

    pub fn at(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn execute(&self, operation: Operation) -> Result<Reply, Error> {
        fs::create_dir_all(&self.root).map_err(storage)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join(LOCK))
            .map_err(storage)?;
        lock.lock().map_err(storage)?;
        let operation = match operation {
            Operation::CompareHeadAndComponents { version, operation } => {
                self.load_catalog()?.check_exact_head(version)?;
                Operation::Components(operation)
            }
            other => other,
        };
        if let Operation::Components(op) = operation {
            use crate::components::{self, Work};
            let path = self.root.join(components::INDEX);
            let current = read_bytes(&path, components::INDEX_LIMIT).map_err(storage)?;
            let reply = match components::prepare(op, current.as_deref())? {
                Work::Read(pin, record) => {
                    let bytes = read_bytes(&self.root.join(components::key(pin)), record.bytes)
                        .map_err(storage)?;
                    record.verify(pin, bytes)?
                }
                Work::Complete {
                    result,
                    index,
                    data,
                } => {
                    if let Some((pin, bytes)) = data {
                        atomic_write(&self.root.join(components::key(pin)), &bytes)
                            .map_err(storage)?;
                        sync_directory(&self.root).map_err(storage)?;
                    }
                    if let Some(bytes) = index {
                        atomic_write(&path, &bytes).map_err(storage)?;
                        sync_directory(&self.root).map_err(storage)?;
                    }
                    result
                }
            };
            return Ok(Reply::Components(reply));
        }
        let mut state = self.load_catalog()?;
        match operation {
            Operation::LoadActive => {
                let project = state
                    .active_record()
                    .map(|record| self.load(record))
                    .transpose()?;
                Ok(Reply::Loaded {
                    catalog: state.catalog(),
                    project,
                })
            }
            Operation::Load(id) => Ok(Reply::Loaded {
                project: Some(self.load(state.record(id)?)?),
                catalog: state.catalog(),
            }),
            Operation::LoadHead(version) => {
                let record = state.record(version.id)?;
                let head = record.exact_head(version)?;
                let project = self
                    .load_checkpoint(record, head)?
                    .ok_or(Error::Unrecoverable(record.id))?;
                Ok(Reply::Loaded {
                    catalog: state.catalog(),
                    project: Some(project),
                })
            }
            Operation::Duplicate { version, name } => {
                let record = state.record(version.id)?;
                let head = record.exact_head(version)?;
                let source = self
                    .load_checkpoint(record, head)?
                    .ok_or(Error::Unrecoverable(record.id))?;
                let changes = state.copy(&name, source)?;
                self.commit(state, changes)
            }
            other => {
                let changes = state.change(other)?;
                self.commit(state, changes)
            }
        }
    }

    fn load_catalog(&self) -> Result<State, Error> {
        let current = read_bytes(&self.root.join(CATALOG), MAX_CATALOG_BYTES).map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData {
                Error::InvalidCatalog(error.to_string())
            } else {
                storage(error)
            }
        })?;
        State::decode(current.as_deref())
    }

    fn commit(&self, state: State, changes: Changes) -> Result<Reply, Error> {
        if changes.changed {
            let catalog = state.encode()?;
            if let Some((key, bytes)) = changes.write {
                atomic_write(&self.root.join(key), &bytes).map_err(storage)?;
                sync_directory(&self.root).map_err(storage)?;
            }
            atomic_write(&self.root.join(CATALOG), &catalog).map_err(storage)?;
            // Preserve old payloads until the catalog replacement has reached the directory.
            if sync_directory(&self.root).is_ok() {
                for key in changes.remove {
                    let _ = fs::remove_file(self.root.join(key));
                }
            }
        }
        Ok(Reply::Catalog(state.catalog()))
    }

    pub fn preferences(&self) -> Result<Option<Vec<u8>>, Error> {
        read_bytes(&self.root.join("preferences.json"), 4096).map_err(storage)
    }

    pub fn save_preferences(&self, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > 4096 {
            return Err(Error::DataLimit(4096));
        }
        fs::create_dir_all(&self.root).map_err(storage)?;
        atomic_write(&self.root.join("preferences.json"), bytes).map_err(storage)
    }

    fn load(&self, record: &Record) -> Result<LoadedProject, Error> {
        let read = |checkpoint| self.load_checkpoint(record, checkpoint);
        if let Some(project) = read(record.head)? {
            return Ok(project);
        }
        if let Some(previous) = record.previous
            && let Some(project) = read(previous)?
        {
            return Ok(project);
        }
        Err(Error::Unrecoverable(record.id))
    }

    fn load_checkpoint(
        &self,
        record: &Record,
        checkpoint: Checkpoint,
    ) -> Result<Option<LoadedProject>, Error> {
        let path = self.root.join(key(record.id, checkpoint.revision));
        match read_bytes(&path, checkpoint.bytes) {
            Ok(bytes) => Ok(bytes.and_then(|bytes| record.load(checkpoint, bytes).ok())),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Ok(None),
            Err(error) => Err(storage(error)),
        }
    }
}

fn storage(error: io::Error) -> Error {
    Error::Storage(error.to_string())
}

fn read_bytes(path: &Path, max: usize) -> io::Result<Option<Vec<u8>>> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !info.is_file() || info.len() > max as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file within the byte limit",
        ));
    }
    let file = File::open(path)?;
    let opened = file.metadata()?;
    if !opened.is_file() || opened.len() > max as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a regular file within the byte limit",
        ));
    }
    let mut bytes = Vec::with_capacity(opened.len() as usize);
    file.take(max as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file exceeds its byte limit",
        ));
    }
    Ok(Some(bytes))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    vibeshape_document::write_file_atomically(path, |out| out.write_all(bytes))
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn data_directory() -> Result<PathBuf, Error> {
    let env = |name| {
        std::env::var_os(name)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    };
    let home = || env("HOME");
    #[cfg(target_os = "macos")]
    let data = home().map(|path| path.join("Library").join("Application Support"));
    #[cfg(target_os = "windows")]
    let data =
        env("LOCALAPPDATA").or_else(|| home().map(|path| path.join("AppData").join("Local")));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let data = env("XDG_DATA_HOME")
        .filter(|path| path.is_absolute())
        .or_else(|| home().map(|path| path.join(".local").join("share")));
    data.ok_or_else(|| Error::Storage("could not find the application data directory".into()))
}
