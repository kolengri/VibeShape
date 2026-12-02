//! Discover desktop slicers and pass a local STL or 3MF to a chosen application.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::{PreparedPrint, PrintExportFormat};

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_CACHE_FILES: usize = 32;
const RETENTION: Duration = Duration::from_secs(24 * 60 * 60);
const HANDOFF_PREFIX: &str = "handoff-";
const HANDOFF_FILENAME: &str = "VibeShape Print.3mf";
const STL_FILENAME: &str = "VibeShape Print.stl";
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Supported desktop slicers, in default selection order.
#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SlicerId {
    OrcaSlicer,
    BambuStudio,
    PrusaSlicer,
    SnapmakerOrca,
    UltiMakerCura,
    Custom,
}

impl SlicerId {
    pub fn name(self) -> &'static str {
        match self {
            Self::OrcaSlicer => "OrcaSlicer",
            Self::BambuStudio => "Bambu Studio",
            Self::PrusaSlicer => "PrusaSlicer",
            Self::SnapmakerOrca => "Snapmaker Orca",
            Self::UltiMakerCura => "UltiMaker Cura",
            Self::Custom => "Custom slicer",
        }
    }
}

struct Installation {
    id: SlicerId,
    override_key: &'static str,
    executable_names: &'static [&'static str],
    mac_executables: &'static [&'static str],
    windows_executable: &'static str,
}

const INSTALLATIONS: &[Installation] = &[
    Installation {
        id: SlicerId::OrcaSlicer,
        override_key: "VIBESHAPE_SLICER_ORCA_SLICER",
        executable_names: &["orca-slicer", "OrcaSlicer"],
        mac_executables: &["OrcaSlicer.app/Contents/MacOS/OrcaSlicer"],
        windows_executable: "OrcaSlicer/orca-slicer.exe",
    },
    Installation {
        id: SlicerId::BambuStudio,
        override_key: "VIBESHAPE_SLICER_BAMBU_STUDIO",
        executable_names: &["bambu-studio", "BambuStudio"],
        mac_executables: &["BambuStudio.app/Contents/MacOS/BambuStudio"],
        windows_executable: "Bambu Studio/bambu-studio.exe",
    },
    Installation {
        id: SlicerId::PrusaSlicer,
        override_key: "VIBESHAPE_SLICER_PRUSA_SLICER",
        executable_names: &["prusa-slicer", "PrusaSlicer"],
        mac_executables: &[
            "PrusaSlicer.app/Contents/MacOS/PrusaSlicer",
            "Original Prusa Drivers/PrusaSlicer.app/Contents/MacOS/PrusaSlicer",
        ],
        windows_executable: "Prusa3D/PrusaSlicer/prusa-slicer.exe",
    },
    Installation {
        id: SlicerId::SnapmakerOrca,
        override_key: "VIBESHAPE_SLICER_SNAPMAKER_ORCA",
        executable_names: &["snapmaker-orca", "SnapmakerOrca"],
        mac_executables: &[
            "Snapmaker Orca.app/Contents/MacOS/Snapmaker Orca",
            "Snapmaker Orca.app/Contents/MacOS/Snapmaker_Orca",
        ],
        windows_executable: "Snapmaker Orca/snapmaker-orca.exe",
    },
    Installation {
        id: SlicerId::UltiMakerCura,
        override_key: "VIBESHAPE_SLICER_ULTIMAKER_CURA",
        executable_names: &["ultimaker-cura", "UltiMaker-Cura", "cura"],
        mac_executables: &["UltiMaker Cura.app/Contents/MacOS/UltiMaker-Cura"],
        windows_executable: "UltiMaker Cura/UltiMaker-Cura.exe",
    },
];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Platform {
    Mac,
    Windows,
    Linux,
}

impl Platform {
    fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

#[derive(Clone, Debug)]
enum LaunchTarget {
    Bundle(PathBuf),
    Executable(PathBuf),
}

#[derive(Clone, Debug)]
pub struct SlicerApplication {
    pub id: SlicerId,
    target: LaunchTarget,
}

impl SlicerApplication {
    pub fn name(&self) -> &'static str {
        self.id.name()
    }

    pub fn path(&self) -> &Path {
        match &self.target {
            LaunchTarget::Bundle(path) | LaunchTarget::Executable(path) => path,
        }
    }

    /// The user selected this absolute application path from the desktop file picker.
    pub fn custom(path: &Path) -> Result<Self, HandoffError> {
        if !path.is_absolute() {
            return Err(HandoffError::InvalidApplication(path.to_owned()));
        }
        let platform = Platform::current();
        let target = inspect(path, platform)
            .or_else(|| {
                if platform != Platform::Mac {
                    return None;
                }
                let bundle = path.canonicalize().ok()?;
                (has_extension(&bundle, "app")
                    && bundle.join("Contents/Info.plist").is_file()
                    && bundle.join("Contents/MacOS").is_dir())
                .then_some(LaunchTarget::Bundle(bundle))
            })
            .ok_or_else(|| HandoffError::InvalidApplication(path.to_owned()))?;
        Ok(Self {
            id: SlicerId::Custom,
            target,
        })
    }
}

/// Resolve known slicers from absolute overrides, common installations and PATH.
pub fn discover() -> Vec<SlicerApplication> {
    discover_with(Platform::current(), Path::new("/Applications"), |key| {
        env::var_os(key)
    })
}

fn discover_with(
    platform: Platform,
    system_applications: &Path,
    environment: impl Fn(&str) -> Option<OsString>,
) -> Vec<SlicerApplication> {
    let path = environment("PATH").unwrap_or_default();
    let path_dirs: Vec<_> = env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    let user_applications = absolute(environment("HOME")).map(|home| home.join("Applications"));
    let windows_roots: Vec<_> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(|key| absolute(environment(key)))
        .collect();
    INSTALLATIONS
        .iter()
        .filter_map(|installation| {
            let mut candidates = Vec::new();
            candidates.extend(absolute(environment(installation.override_key)));
            match platform {
                Platform::Mac => {
                    for executable in installation.mac_executables {
                        candidates.push(system_applications.join(executable));
                        if let Some(home) = &user_applications {
                            candidates.push(home.join(executable));
                        }
                    }
                }
                Platform::Windows => {
                    candidates.extend(
                        windows_roots
                            .iter()
                            .map(|root| root.join(installation.windows_executable)),
                    );
                }
                Platform::Linux => {}
            }
            for directory in &path_dirs {
                for name in installation.executable_names {
                    let mut candidate = directory.join(name);
                    if platform == Platform::Windows {
                        candidate.set_extension("exe");
                    }
                    candidates.push(candidate);
                }
            }
            candidates.into_iter().find_map(|candidate| {
                inspect(&candidate, platform).map(|target| SlicerApplication {
                    id: installation.id,
                    target,
                })
            })
        })
        .collect()
}

fn inspect(candidate: &Path, platform: Platform) -> Option<LaunchTarget> {
    let executable = candidate.canonicalize().ok()?;
    let metadata = executable.metadata().ok()?;
    if !metadata.is_file() || (platform == Platform::Windows && !has_extension(&executable, "exe"))
    {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    if platform == Platform::Mac
        && let Some(bundle) = executable.ancestors().nth(3)
        && has_extension(bundle, "app")
        && executable
            .parent()
            .is_some_and(|parent| parent.ends_with("Contents/MacOS"))
    {
        return bundle
            .join("Contents/Info.plist")
            .is_file()
            .then(|| LaunchTarget::Bundle(bundle.into()));
    }
    Some(LaunchTarget::Executable(executable))
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

fn absolute(value: Option<OsString>) -> Option<PathBuf> {
    value.map(PathBuf::from).filter(|path| path.is_absolute())
}

/// Select the first supported installed slicer in the original product order.
pub fn default_application(applications: &[SlicerApplication]) -> Option<&SlicerApplication> {
    applications.iter().min_by_key(|application| application.id)
}

#[derive(Debug)]
pub struct HandoffReceipt {
    pub slicer: SlicerId,
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum HandoffError {
    NoInstalledSlicer,
    SlicerUnavailable(SlicerId),
    InvalidApplication(PathBuf),
    Busy,
    CacheFull,
    Storage(io::Error),
    Export(io::Error),
    Launch {
        slicer: SlicerId,
        path: PathBuf,
        source: io::Error,
    },
}

impl fmt::Display for HandoffError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoInstalledSlicer => write!(f, "No supported desktop slicer was found."),
            Self::SlicerUnavailable(id) => write!(
                f,
                "{} was not found. Choose an installed slicer.",
                id.name()
            ),
            Self::InvalidApplication(path) => write!(
                f,
                "Cannot open the slicer at {}. Choose an installed application or an executable file.",
                path.display()
            ),
            Self::Busy => write!(f, "A slicer handoff is already in progress."),
            Self::CacheFull => write!(f, "The slicer handoff cache is full."),
            Self::Storage(error) => write!(f, "Could not save the slicer handoff. {error}"),
            Self::Export(error) => write!(f, "Could not write the slicer mesh. {error}"),
            Self::Launch {
                slicer,
                path,
                source,
            } => write!(
                f,
                "Could not open {}. {source} The exported mesh is at {}.",
                slicer.name(),
                path.display(),
            ),
        }
    }
}

impl std::error::Error for HandoffError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(error) | Self::Export(error) | Self::Launch { source: error, .. } => {
                Some(error)
            }
            _ => None,
        }
    }
}

/// Snapshot the prepared 3MF to a private per-user cache and open the slicer.
///
/// Pass `None` to use the first installed target. An explicit target must be
/// installed. A launch failure includes the saved file for recovery.
pub fn handoff(
    print: &PreparedPrint,
    target: Option<SlicerId>,
) -> Result<HandoffReceipt, HandoffError> {
    let applications = discover();
    let application = select_application(&applications, target)?;
    handoff_prepared(print, application, PrintExportFormat::ThreeMf)
}

/// Write the placed print using the same Rust writer as the prepared-print file actions.
pub fn handoff_prepared(
    print: &PreparedPrint,
    application: &SlicerApplication,
    format: PrintExportFormat,
) -> Result<HandoffReceipt, HandoffError> {
    handoff_with(
        &cache_path().map_err(HandoffError::Storage)?,
        application,
        format,
        |writer| print.export(format, writer),
        launch,
    )
}

/// Pass the bytes from the model's STL or 3MF exporter to the chosen local app.
pub fn handoff_model(
    bytes: &[u8],
    application: &SlicerApplication,
    format: PrintExportFormat,
) -> Result<HandoffReceipt, HandoffError> {
    if bytes.is_empty() {
        return Err(HandoffError::Export(io::Error::other(
            "The model export is empty.",
        )));
    }
    handoff_with(
        &cache_path().map_err(HandoffError::Storage)?,
        application,
        format,
        |writer| writer.write_all(bytes),
        launch,
    )
}

fn select_application(
    applications: &[SlicerApplication],
    target: Option<SlicerId>,
) -> Result<&SlicerApplication, HandoffError> {
    match target {
        Some(id) => applications
            .iter()
            .find(|app| app.id == id)
            .ok_or(HandoffError::SlicerUnavailable(id)),
        None => default_application(applications).ok_or(HandoffError::NoInstalledSlicer),
    }
}

fn cache_path() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("VIBESHAPE_SLICER_CACHE_DIR") {
        return absolute(Some(path)).ok_or_else(|| {
            io::Error::other("The slicer cache override must be an absolute path.")
        });
    }
    let home = || absolute(env::var_os("HOME"));
    let root = match Platform::current() {
        Platform::Mac => home().map(|path| path.join("Library/Caches")),
        Platform::Windows => absolute(env::var_os("LOCALAPPDATA")),
        Platform::Linux => absolute(env::var_os("XDG_CACHE_HOME"))
            .or_else(|| home().map(|path| path.join(".cache"))),
    };
    root.map(|root| root.join("VibeShape/rune-slicer-handoffs"))
        .ok_or_else(|| io::Error::other("The per-user cache directory is unavailable."))
}

fn handoff_with(
    cache: &Path,
    application: &SlicerApplication,
    format: PrintExportFormat,
    export: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    launch: impl FnOnce(&SlicerApplication, &Path) -> io::Result<()>,
) -> Result<HandoffReceipt, HandoffError> {
    prepare_cache(cache).map_err(HandoffError::Storage)?;
    let lock = private_file(&cache.join("handoff.lock"), false).map_err(HandoffError::Storage)?;
    lock.try_lock().map_err(|error| match error {
        TryLockError::WouldBlock => HandoffError::Busy,
        TryLockError::Error(error) => HandoffError::Storage(error),
    })?;
    let budget = cache_budget(cache, SystemTime::now())?;
    let directory = tempfile::Builder::new()
        .prefix(HANDOFF_PREFIX)
        .tempdir_in(cache)
        .map_err(HandoffError::Storage)?;
    let filename = match format {
        PrintExportFormat::ThreeMf => HANDOFF_FILENAME,
        PrintExportFormat::Stl => STL_FILENAME,
    };
    let path = directory.path().join(filename);
    {
        let mut file = private_file(&path, true).map_err(HandoffError::Storage)?;
        export(&mut BoundedWriter {
            file: &mut file,
            remaining: budget,
        })
        .map_err(HandoffError::Export)?;
        file.sync_all().map_err(HandoffError::Storage)?;
    }
    let path = directory.keep().join(filename);
    launch(application, &path).map_err(|source| HandoffError::Launch {
        slicer: application.id,
        path: path.clone(),
        source,
    })?;
    Ok(HandoffReceipt {
        slicer: application.id,
        path,
    })
}

fn prepare_cache(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    let metadata = path.symlink_metadata()?;
    if !metadata.is_dir() {
        return Err(io::Error::other(
            "The slicer handoff cache is not a directory.",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "The slicer handoff cache is accessible to other users.",
            ));
        }
    }
    Ok(())
}

fn private_file(path: &Path, new: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(new).create(!new);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn cache_budget(cache: &Path, now: SystemTime) -> Result<u64, HandoffError> {
    let (files, bytes) = prune_cache(cache, now).map_err(HandoffError::Storage)?;
    if files >= MAX_CACHE_FILES || bytes >= MAX_CACHE_BYTES {
        return Err(HandoffError::CacheFull);
    }
    Ok((MAX_CACHE_BYTES - bytes).min(MAX_FILE_BYTES))
}

fn prune_cache(cache: &Path, now: SystemTime) -> io::Result<(usize, u64)> {
    let mut files = 0;
    let mut bytes = 0u64;
    for entry in fs::read_dir(cache)? {
        let entry = entry?;
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(HANDOFF_PREFIX)
            || !entry.file_type()?.is_dir()
        {
            continue;
        }
        let directory = entry.path();
        let mut removed = false;
        for filename in [HANDOFF_FILENAME, STL_FILENAME] {
            let path = directory.join(filename);
            match path.symlink_metadata() {
                Ok(metadata) if metadata.is_file() => {
                    if expired(&metadata, now) && fs::remove_file(&path).is_ok() {
                        removed = true;
                    } else {
                        files += 1;
                        bytes = bytes.saturating_add(metadata.len());
                    }
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        if removed || expired(&entry.metadata()?, now) {
            let _ = fs::remove_dir(directory);
        }
    }
    Ok((files, bytes))
}

fn expired(metadata: &Metadata, now: SystemTime) -> bool {
    metadata
        .modified()
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_some_and(|age| age >= RETENTION)
}

struct BoundedWriter<'a> {
    file: &'a mut File,
    remaining: u64,
}

impl Write for BoundedWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(io::Error::other(
                "The mesh exceeds the available handoff size limit.",
            ));
        }
        let written = self.file.write(bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn invocation<'a>(target: &'a LaunchTarget, file: &'a Path) -> (&'a Path, Vec<&'a OsStr>) {
    match target {
        LaunchTarget::Bundle(bundle) => (
            Path::new("/usr/bin/open"),
            vec![OsStr::new("-a"), bundle.as_os_str(), file.as_os_str()],
        ),
        LaunchTarget::Executable(executable) => (executable, vec![file.as_os_str()]),
    }
}

fn launch(application: &SlicerApplication, file: &Path) -> io::Result<()> {
    let (program, args) = invocation(&application.target, file);
    let mut command = Command::new(program);
    command
        .args(args)
        .env_remove("ELECTRON_RUN_AS_NODE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if matches!(application.target, LaunchTarget::Bundle(_)) {
        let mut opener = command.spawn()?;
        let deadline = Instant::now() + LAUNCH_TIMEOUT;
        loop {
            if let Some(status) = opener.try_wait()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(io::Error::other(format!(
                        "The macOS opener returned {status}."
                    )))
                };
            }
            if Instant::now() >= deadline {
                let _ = opener.kill();
                let _ = opener.wait();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "The macOS opener timed out.",
                ));
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    // Report spawn acceptance and reap the slicer later without blocking the editor.
    let (accepted, result) = std::sync::mpsc::sync_channel(1);
    thread::Builder::new()
        .name("VibeShape slicer process".into())
        .spawn(move || match command.spawn() {
            Ok(mut child) => {
                let _ = accepted.send(Ok(()));
                let _ = child.wait();
            }
            Err(error) => {
                let _ = accepted.send(Err(error));
            }
        })?;
    result.recv().map_err(io::Error::other)?
}

#[cfg(test)]
mod tests;
