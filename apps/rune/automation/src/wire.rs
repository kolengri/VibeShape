//! Bounded host frames for an authenticated live Rune attachment.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use sha2::{Digest, Sha256};
use vibeshape_projects::{ProjectKind, ProjectSummary, ProjectVersion};

pub mod scope;

pub const VERSION: u32 = 1;
pub const MAX_HEADER_BYTES: usize = 64 * 1024;
pub const MAX_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Descriptor {
    pub version: u32,
    pub socket: String,
    pub secret: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Version {
    pub project_id: u64,
    pub head_revision: u64,
    pub loaded_revision: u64,
}

impl From<ProjectVersion> for Version {
    fn from(value: ProjectVersion) -> Self {
        Self {
            project_id: value.id,
            head_revision: value.head_revision,
            loaded_revision: value.loaded_revision,
        }
    }
}

impl From<Version> for ProjectVersion {
    fn from(value: Version) -> Self {
        Self {
            id: value.project_id,
            head_revision: value.head_revision,
            loaded_revision: value.loaded_revision,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Project {
    pub version: Version,
    pub name: String,
    pub kind: ProjectKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_at: Option<u64>,
}

impl Project {
    pub fn from_summary(summary: ProjectSummary, version: ProjectVersion) -> Self {
        Self {
            version: version.into(),
            name: summary.name,
            kind: summary.kind,
            modified_at: summary.modified_at,
        }
    }

    pub fn summary(&self) -> ProjectSummary {
        ProjectSummary {
            id: self.version.project_id,
            name: self.name.clone(),
            kind: self.kind,
            revision: self.version.head_revision,
            modified_at: self.modified_at,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub secret: String,
    pub owner: String,
    pub command: Command,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Command {
    Hello,
    Watch,
    CheckPair,
    Offer {
        project_id: u64,
    },
    Load {
        expected: Version,
    },
    ReviewPair {
        client: String,
        project: Project,
    },
    ReviewCommit {
        client: String,
        project: Project,
        draft_id: String,
        draft_revision: u64,
        digest: String,
        summary: Value,
    },
    ReviewScope {
        client: String,
        expected: Version,
        action: scope::Action,
        payload_sha256: String,
    },
    Scope {
        expected: Version,
        action: scope::Action,
    },
    Commit {
        expected: Version,
        project_kind: ProjectKind,
    },
    Close,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", deny_unknown_fields)]
pub enum Reply {
    Hello {
        project_id: u64,
        project_kind: ProjectKind,
    },
    Offered {
        project: Project,
    },
    Loaded {
        project: Project,
    },
    Decision {
        approved: bool,
    },
    Committed {
        project: Project,
    },
    Scoped {
        data: Value,
    },
    Closed,
    Paired,
    Error {
        message: String,
    },
}

pub fn prefix(header_bytes: usize, payload_bytes: usize) -> io::Result<[u8; 8]> {
    if !(1..=MAX_HEADER_BYTES).contains(&header_bytes) || payload_bytes > MAX_PAYLOAD_BYTES {
        return Err(invalid_frame());
    }
    let mut prefix = [0; 8];
    prefix[..4].copy_from_slice(&(header_bytes as u32).to_be_bytes());
    prefix[4..].copy_from_slice(&(payload_bytes as u32).to_be_bytes());
    Ok(prefix)
}

pub fn lengths(prefix_bytes: [u8; 8]) -> io::Result<(usize, usize)> {
    let header = u32::from_be_bytes(prefix_bytes[..4].try_into().expect("fixed header")) as usize;
    let payload = u32::from_be_bytes(prefix_bytes[4..].try_into().expect("fixed header")) as usize;
    prefix(header, payload)?;
    Ok((header, payload))
}

pub fn write_frame<T: Serialize>(
    mut output: impl Write,
    header: &T,
    payload: &[u8],
) -> io::Result<()> {
    let header = serde_json::to_vec(header)?;
    output.write_all(&prefix(header.len(), payload.len())?)?;
    output.write_all(&header)?;
    output.write_all(payload)?;
    output.flush()
}

pub fn read_frame<T: DeserializeOwned>(mut input: impl Read) -> io::Result<(T, Vec<u8>)> {
    let mut prefix = [0; 8];
    input.read_exact(&mut prefix)?;
    let (header, payload) = lengths(prefix)?;
    let mut header_bytes = vec![0; header];
    input.read_exact(&mut header_bytes)?;
    let header = serde_json::from_slice(&header_bytes)?;
    let mut data = vec![0; payload];
    input.read_exact(&mut data)?;
    Ok((header, data))
}

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn valid_secret(secret: &str) -> bool {
    secret.len() == 64 && secret.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Decode a Windows pairing endpoint. Its numeric address must be IPv4 localhost.
pub fn loopback_endpoint(value: &str) -> io::Result<std::net::SocketAddrV4> {
    value
        .strip_prefix("tcp://")
        .and_then(|value| value.parse::<std::net::SocketAddrV4>().ok())
        .filter(|address| *address.ip() == std::net::Ipv4Addr::LOCALHOST && address.port() != 0)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid paired editor loopback endpoint",
            )
        })
}

fn invalid_frame() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid paired automation frame length",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_summary_preserves_the_original_timestamp() {
        let summary = ProjectSummary {
            id: 8,
            name: "Fixture".into(),
            kind: ProjectKind::General,
            revision: 3,
            modified_at: Some(1730000000),
        };
        let version = ProjectVersion {
            loaded_revision: 2,
            ..summary.version()
        };
        let project = Project::from_summary(summary.clone(), version);
        let json = serde_json::to_value(project).unwrap();
        assert_eq!(json["modifiedAt"], 1730000000);
        let restored: Project = serde_json::from_value(json).unwrap();
        assert_eq!(restored.summary(), summary);
        assert_eq!(ProjectVersion::from(restored.version), version);
    }

    #[test]
    fn windows_descriptor_requires_numeric_ipv4_localhost_and_a_nonzero_port() {
        assert_eq!(
            loopback_endpoint("tcp://127.0.0.1:49123").unwrap().port(),
            49123
        );
        for invalid in [
            "tcp://0.0.0.0:49123",
            "tcp://127.0.0.2:49123",
            "tcp://[::1]:49123",
            "tcp://localhost:49123",
            "tcp://127.0.0.1:0",
            "/tmp/editor.sock",
        ] {
            assert!(loopback_endpoint(invalid).is_err(), "{invalid}");
        }
    }
}
