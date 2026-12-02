use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use semver::Version;
use serde::{Deserialize, Serialize};

const REPOSITORY: &str = "https://github.com/kolengri/VibeShape";
const RELEASES: &str =
    "https://api.github.com/repos/kolengri/VibeShape/releases?per_page=100&page=1";
const TAG_PREFIX: &str = "rune-v";
const MAX_RELEASES: usize = 100;
const MAX_METADATA: u64 = 4 * 1024 * 1024;
const MAX_INSTALLER: u64 = 4 * 1024 * 1024 * 1024;
const MAX_STAMP: u64 = 256;
const REGULAR_INTERVAL: u64 = 24 * 60 * 60;
const RETRY_INTERVAL: u64 = 2 * 60 * 60;
const PACKAGE_MARKER: &str = "rune-release\n";

#[derive(Clone, Copy)]
pub(super) enum Platform {
    MacArm64,
    MacX64,
    WindowsX64,
}

impl Platform {
    pub fn current() -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => Some(Self::MacArm64),
            ("macos", "x86_64") => Some(Self::MacX64),
            ("windows", "x86_64") => Some(Self::WindowsX64),
            _ => None,
        }
    }

    fn asset_name(self, version: &Version) -> String {
        let suffix = match self {
            Self::MacArm64 => "mac-arm64.dmg",
            Self::MacX64 => "mac-x64.dmg",
            Self::WindowsX64 => "win-x64.zip",
        };
        format!("VibeShape-Rune-{version}-{suffix}")
    }

    pub fn packaged(self, executable: &Path) -> bool {
        let Some(directory) = executable.parent() else {
            return false;
        };
        let marker = match self {
            Self::MacArm64 | Self::MacX64 => {
                if !executable.ends_with("Contents/MacOS/VibeShape") {
                    return false;
                }
                let Some(contents) = directory.parent() else {
                    return false;
                };
                contents.join("Resources/rune-release")
            }
            Self::WindowsX64 => {
                if !executable.ends_with("VibeShape.exe") {
                    return false;
                }
                directory.join("rune-release")
            }
        };
        read_small(&marker, PACKAGE_MARKER.len() as u64)
            .is_some_and(|bytes| bytes == PACKAGE_MARKER.as_bytes())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Update {
    pub version: Version,
    pub file_name: String,
    pub size: u64,
    pub sha256: String,
    pub download_url: String,
    pub release_url: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Network,
    InvalidMetadata,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

fn select(bytes: &[u8], installed: &Version, platform: Platform) -> Result<Option<Update>, Error> {
    if bytes.len() as u64 > MAX_METADATA {
        return Err(Error::InvalidMetadata);
    }
    let releases: Vec<Release> =
        serde_json::from_slice(bytes).map_err(|_| Error::InvalidMetadata)?;
    if releases.len() > MAX_RELEASES {
        return Err(Error::InvalidMetadata);
    }
    Ok(releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| {
            let version = Version::parse(release.tag_name.strip_prefix(TAG_PREFIX)?).ok()?;
            if version <= *installed || !version.pre.is_empty() || !version.build.is_empty() {
                return None;
            }
            let name = platform.asset_name(&version);
            let download_url =
                format!("{REPOSITORY}/releases/download/{}/{name}", release.tag_name);
            let mut matching_assets = release.assets.iter().filter(|asset| asset.name == name);
            let asset = matching_assets.next()?;
            let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
            if matching_assets.next().is_some()
                || asset.state != "uploaded"
                || !(1..=MAX_INSTALLER).contains(&asset.size)
                || asset.browser_download_url != download_url
                || hash.len() != 64
                || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return None;
            }
            Some(Update {
                version,
                file_name: name,
                size: asset.size,
                sha256: hash.to_ascii_lowercase(),
                download_url,
                release_url: format!("{REPOSITORY}/releases/tag/{}", release.tag_name),
            })
        })
        .max_by(|a, b| a.version.cmp(&b.version)))
}

impl Update {
    pub(super) fn valid_for(&self, platform: Platform) -> bool {
        let tag = format!("{TAG_PREFIX}{}", self.version);
        self.version.pre.is_empty()
            && self.version.build.is_empty()
            && self.file_name == platform.asset_name(&self.version)
            && (1..=MAX_INSTALLER).contains(&self.size)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && self.download_url
                == format!("{REPOSITORY}/releases/download/{tag}/{}", self.file_name)
    }
}

pub(super) fn check(installed: &Version, platform: Platform) -> Result<Option<Update>, Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .max_redirects(0)
        .build()
        .into();
    let mut response = agent
        .get(RELEASES)
        .header("User-Agent", format!("VibeShape-Rune/{installed}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2026-03-10")
        .call()
        .map_err(|_| Error::Network)?;
    if response.status() != 200 {
        return Err(Error::Network);
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_METADATA)
        .read_to_vec()
        .map_err(|error| match error {
            ureq::Error::BodyExceedsLimit(_) => Error::InvalidMetadata,
            _ => Error::Network,
        })?;
    select(&bytes, installed, platform)
}

#[derive(Serialize, Deserialize)]
struct Stamp {
    installed: String,
    attempted_at: u64,
    succeeded: bool,
}

fn due(stamp: Option<Stamp>, installed: &str, now: u64) -> bool {
    let Some(stamp) = stamp.filter(|stamp| stamp.installed == installed) else {
        return true;
    };
    let interval = if stamp.succeeded {
        REGULAR_INTERVAL
    } else {
        RETRY_INTERVAL
    };
    now.checked_sub(stamp.attempted_at)
        .is_none_or(|age| age >= interval)
}

pub(super) fn state_directory(platform: Platform) -> Option<PathBuf> {
    let environment = |key| {
        std::env::var_os(key)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    };
    let path = match platform {
        Platform::MacArm64 | Platform::MacX64 => {
            environment("HOME")?.join("Library/Application Support")
        }
        Platform::WindowsX64 => environment("LOCALAPPDATA")?,
    };
    path.is_absolute()
        .then(|| path.join("VibeShape").join("Rune Updates"))
}

fn read_small(path: &Path, limit: u64) -> Option<Vec<u8>> {
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 <= limit).then_some(data)
}

fn write_stamp(directory: &Path, stamp: &Stamp) -> Option<()> {
    let mut file = tempfile::NamedTempFile::new_in(directory).ok()?;
    serde_json::to_writer(&mut file, stamp).ok()?;
    file.flush().ok()?;
    file.persist(directory.join("check.json")).ok()?;
    Some(())
}

fn lock(directory: &Path) -> Option<File> {
    fs::create_dir_all(directory).ok()?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(directory.join("check.lock"))
        .ok()?;
    file.try_lock().ok()?;
    Some(file)
}

pub(super) fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn scheduled_check<T, E>(
    directory: Option<&Path>,
    installed: &str,
    automatic: bool,
    now: u64,
    fetch: impl FnOnce() -> Result<T, E>,
) -> Option<Result<T, E>> {
    let guard = directory.and_then(lock);
    if automatic && guard.is_none() {
        return None;
    }
    let directory = directory.filter(|_| guard.is_some());
    if automatic {
        let directory = directory?;
        let prior = read_small(&directory.join("check.json"), MAX_STAMP)
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        if !due(prior, installed, now)
            || write_stamp(
                directory,
                &Stamp {
                    installed: installed.into(),
                    attempted_at: now,
                    succeeded: false,
                },
            )
            .is_none()
        {
            return None;
        }
    }
    let result = fetch();
    if let Some(directory) = directory {
        let _ = write_stamp(
            directory,
            &Stamp {
                installed: installed.into(),
                attempted_at: now,
                succeeded: result.is_ok(),
            },
        );
    }
    Some(result)
}

#[cfg(test)]
mod tests;
