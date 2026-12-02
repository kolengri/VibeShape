use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;
use ureq::{Body, http::Response};
use url::Url;

use super::release::{Platform, Update};

const TRANSFER_BUDGET: Duration = Duration::from_secs(10 * 60);
const IO_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Cancelled,
    Network,
    Response,
    Integrity,
    Destination,
    Occupied(PathBuf),
}

impl Failure {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Cancelled => "Download cancelled.",
            Self::Network => "The download was interrupted. Try again.",
            Self::Response => "GitHub returned an invalid installer download.",
            Self::Integrity => "The downloaded installer failed size or SHA-256 verification.",
            Self::Destination => "Could not save the installer at the selected location.",
            Self::Occupied(_) => "A file already exists at that location. Choose another name.",
        }
    }
}

#[derive(Default)]
enum Phase {
    #[default]
    Running,
    Cancelled,
    Publishing,
}

#[derive(Default)]
pub(super) struct Control(Mutex<Phase>);

impl Control {
    pub fn cancel(&self) -> bool {
        let mut phase = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*phase, Phase::Publishing) {
            return false;
        }
        *phase = Phase::Cancelled;
        true
    }

    pub fn check(&self) -> Result<(), Failure> {
        if matches!(
            *self.0.lock().unwrap_or_else(|e| e.into_inner()),
            Phase::Cancelled
        ) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
}

pub(super) struct Destination {
    pub path: PathBuf,
}

impl Destination {
    pub fn selected(path: &Path) -> Result<Self, Failure> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err(Failure::Destination);
        }
        match fs::symlink_metadata(path) {
            Ok(_) => Err(Failure::Occupied(path.into())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self { path: path.into() }),
            Err(_) => Err(Failure::Destination),
        }
    }

    fn publish(&self, verified: NamedTempFile, control: &Control) -> Result<(), Failure> {
        {
            let mut phase = control.0.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(*phase, Phase::Cancelled) {
                return Err(Failure::Cancelled);
            }
            *phase = Phase::Publishing;
        }
        // An exclusive publication protects even a file created after the Save dialog.
        verified.persist_noclobber(&self.path).map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                Failure::Occupied(self.path.clone())
            } else {
                Failure::Destination
            }
        })?;
        Ok(())
    }
}

fn redirect(from: &str, location: &str) -> Result<Url, Failure> {
    if location.is_empty()
        || location.len() > 8192
        || location.contains('\\')
        || location
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(Failure::Response);
    }
    let url = Url::parse(from)
        .and_then(|base| base.join(location))
        .map_err(|_| Failure::Response)?;
    if url.scheme() != "https"
        || url.host_str() != Some("release-assets.githubusercontent.com")
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(Failure::Response);
    }
    Ok(url)
}

pub(super) fn download(
    update: &Update,
    platform: Platform,
    destination: &Destination,
    control: &Control,
    progress: impl FnMut(u8),
) -> Result<(), Failure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .https_only(true)
        .timeout_resolve(Some(IO_TIMEOUT))
        .timeout_connect(Some(IO_TIMEOUT))
        .timeout_recv_response(Some(IO_TIMEOUT))
        .timeout_per_read(Some(IO_TIMEOUT))
        .build()
        .into();
    transfer(
        update,
        platform,
        destination,
        control,
        progress,
        |url, budget| {
            agent
                .get(url)
                .config()
                .timeout_global(Some(budget))
                .build()
                .header("Accept", "application/octet-stream")
                .header("Accept-Encoding", "identity")
                .header(
                    "User-Agent",
                    concat!("VibeShape-Rune/", env!("CARGO_PKG_VERSION")),
                )
                .call()
                .map_err(|_| Failure::Network)
        },
    )
}

fn transfer(
    update: &Update,
    platform: Platform,
    destination: &Destination,
    control: &Control,
    progress: impl FnMut(u8),
    get: impl FnMut(&str, Duration) -> Result<Response<Body>, Failure>,
) -> Result<(), Failure> {
    let verified = receive_verified(update, platform, destination, control, progress, get)?;
    destination.publish(verified, control)
}

fn receive_verified(
    update: &Update,
    platform: Platform,
    destination: &Destination,
    control: &Control,
    mut progress: impl FnMut(u8),
    mut get: impl FnMut(&str, Duration) -> Result<Response<Body>, Failure>,
) -> Result<NamedTempFile, Failure> {
    if !update.valid_for(platform) {
        return Err(Failure::Response);
    }
    let started = Instant::now();
    let mut request = |url: &str| {
        control.check()?;
        let remaining = TRANSFER_BUDGET
            .checked_sub(started.elapsed())
            .ok_or(Failure::Network)?;
        let response = get(url, remaining);
        control.check()?;
        response
    };
    let mut response = request(&update.download_url)?;
    if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        let location = response
            .headers()
            .get("location")
            .and_then(|h| h.to_str().ok())
            .ok_or(Failure::Response)?;
        let next = redirect(&update.download_url, location)?;
        drop(response);
        response = request(next.as_str())?;
    }
    if response.status() != 200 {
        return Err(Failure::Response);
    }
    if let Some(length) = response.headers().get("content-length") {
        if length.to_str().ok().and_then(|s| s.parse::<u64>().ok()) != Some(update.size) {
            return Err(Failure::Integrity);
        }
    }
    if response
        .headers()
        .get("content-encoding")
        .is_some_and(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"))
    {
        return Err(Failure::Response);
    }

    let parent = destination.path.parent().ok_or(Failure::Destination)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".rune-update-")
        .suffix(".partial")
        .tempfile_in(parent)
        .map_err(|_| Failure::Destination)?;
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut percentage = 0;
    let mut buffer = [0u8; 64 * 1024];
    let mut body = response.into_body().into_reader();
    loop {
        control.check()?;
        if started.elapsed() >= TRANSFER_BUDGET {
            return Err(Failure::Network);
        }
        let read = body.read(&mut buffer);
        control.check()?;
        let n = read.map_err(|_| Failure::Network)?;
        if n == 0 {
            break;
        }
        received += n as u64;
        if received > update.size {
            return Err(Failure::Integrity);
        }
        temp.write_all(&buffer[..n])
            .map_err(|_| Failure::Destination)?;
        hash.update(&buffer[..n]);
        let next = (received * 100 / update.size) as u8;
        if next > percentage {
            progress(next);
            percentage = next;
        }
    }
    if received != update.size
        || !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&update.sha256)
    {
        return Err(Failure::Integrity);
    }
    temp.as_file()
        .sync_all()
        .map_err(|_| Failure::Destination)?;
    Ok(temp)
}

#[cfg(test)]
mod tests;
