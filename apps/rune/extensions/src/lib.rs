#![forbid(unsafe_code)]

//! Local declarative UI packages. Packages carry data and request two UI-only capabilities.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_PACKAGE_BYTES: usize = 64 * 1024;
pub const MAX_PACKAGES: usize = 16;
pub const EXAMPLE: &[u8] = include_bytes!("print-fit.vsui.json");
const MAX_STORE_BYTES: usize = 1_100_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u8,
    pub profile: String,
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub license: String,
    pub capabilities: [Capability; 2],
    pub commands: Vec<Command>,
    pub panels: Vec<Panel>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Capability {
    #[serde(rename = "ui.command")]
    Command,
    #[serde(rename = "ui.panel")]
    Panel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub label: String,
    pub panel_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub id: String,
    pub title: String,
    pub description: String,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub step: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub constant: f64,
    pub terms: Vec<Term>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Term {
    pub input_id: String,
    pub coefficient: f64,
}

#[derive(Clone, Debug)]
pub struct Package {
    manifest: Manifest,
    source: String,
    integrity: String,
}

#[derive(Clone, Debug)]
pub struct Installed {
    pub package: Package,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    entries: Vec<Installed>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl Package {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_PACKAGE_BYTES {
            return Err(err("A plugin cannot exceed 64 KiB"));
        }
        let source = std::str::from_utf8(bytes).map_err(|_| err("The plugin must be UTF-8"))?;
        let manifest: Manifest = serde_json::from_str(source)
            .map_err(|error| err(format!("Invalid plugin: {error}")))?;
        validate_manifest(&manifest)?;
        use std::fmt::Write as _;
        let mut integrity = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            write!(integrity, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(Self {
            manifest,
            source: source.to_owned(),
            integrity,
        })
    }

    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn integrity(&self) -> &str {
        &self.integrity
    }
}

impl Panel {
    pub fn calculate(&self, inputs: &[f64]) -> Result<Vec<f64>, Error> {
        if inputs.len() != self.inputs.len()
            || inputs.iter().zip(&self.inputs).any(|(value, input)| {
                !value.is_finite() || *value < input.min || *value > input.max
            })
        {
            return Err(err("Enter a number within each declared input range"));
        }
        self.outputs
            .iter()
            .map(|output| {
                let mut value = output.constant;
                for term in &output.terms {
                    let position = self
                        .inputs
                        .iter()
                        .position(|input| input.id == term.input_id)
                        .ok_or_else(|| err("Plugin formula refers to an unknown input"))?;
                    value += term.coefficient * inputs[position];
                }
                if value.is_finite() {
                    Ok(value)
                } else {
                    Err(err("Plugin calculation exceeded the numeric range"))
                }
            })
            .collect()
    }
}

impl Store {
    pub fn entries(&self) -> &[Installed] {
        &self.entries
    }

    pub fn install(&mut self, package: Package) -> Result<(), Error> {
        let manifest = &package.manifest;
        if let Some(entry) = self.entries.iter_mut().find(|entry| {
            let existing = entry.package.manifest();
            existing.id == manifest.id && existing.version == manifest.version
        }) {
            if entry.package.integrity != package.integrity {
                return Err(err(
                    "Different bytes are installed under the same plugin ID and version",
                ));
            }
            *entry = Installed {
                package,
                enabled: true,
            };
        } else {
            if self.entries.len() >= MAX_PACKAGES {
                return Err(err("At most 16 plugins can be installed"));
            }
            self.entries.push(Installed {
                package,
                enabled: true,
            });
        }
        Ok(())
    }

    pub fn set_enabled(&mut self, integrity: &str, enabled: bool) -> Result<(), Error> {
        self.entries
            .iter_mut()
            .find(|entry| entry.package.integrity == integrity)
            .ok_or_else(|| err("The plugin is not installed"))?
            .enabled = enabled;
        Ok(())
    }

    pub fn remove(&mut self, integrity: &str) -> Result<(), Error> {
        let old = self.entries.len();
        self.entries
            .retain(|entry| entry.package.integrity != integrity);
        if self.entries.len() == old {
            return Err(err("The plugin is not installed"));
        }
        Ok(())
    }

    pub fn open(&self, integrity: &str, command: &str) -> Result<&Panel, Error> {
        let entry = self
            .entries
            .iter()
            .find(|entry| entry.enabled && entry.package.integrity == integrity)
            .ok_or_else(|| err("The plugin is disabled or unavailable"))?;
        let manifest = entry.package.manifest();
        let command = manifest
            .commands
            .iter()
            .find(|item| item.id == command)
            .ok_or_else(|| err("The plugin command is unavailable"))?;
        manifest
            .panels
            .iter()
            .find(|panel| panel.id == command.panel_id)
            .ok_or_else(|| err("The plugin panel is unavailable"))
    }

    pub fn from_storage(stored: Option<&str>) -> Result<Self, Error> {
        let Some(stored) = stored else {
            return Ok(Self::default());
        };
        let invalid =
            || err("Installed plugin data is corrupt. Clear installed plugins to recover.");
        if stored.len() > MAX_STORE_BYTES {
            return Err(invalid());
        }
        let store: SavedStore = serde_json::from_str(stored).map_err(|_| invalid())?;
        if store.schema_version != 1 || store.plugins.len() > MAX_PACKAGES {
            return Err(invalid());
        }
        let mut entries = Vec::new();
        let mut ids = BTreeSet::new();
        for row in store.plugins {
            let package = Package::from_bytes(row.source.as_bytes()).map_err(|_| invalid())?;
            if row.integrity != package.integrity
                || row.grants[0] == row.grants[1]
                || !ids.insert((
                    package.manifest.id.clone(),
                    package.manifest.version.clone(),
                ))
            {
                return Err(invalid());
            }
            entries.push(Installed {
                package,
                enabled: row.enabled,
            });
        }
        Ok(Self { entries })
    }

    pub fn to_storage(&self) -> Result<String, Error> {
        let rows: Vec<_> = self
            .entries
            .iter()
            .map(|entry| SavedRef {
                source: &entry.package.source,
                integrity: &entry.package.integrity,
                enabled: entry.enabled,
                grants: entry.package.manifest.capabilities,
            })
            .collect();
        let raw = serde_json::to_string(&serde_json::json!({"schemaVersion": 1, "plugins": rows}))
            .map_err(|error| err(error.to_string()))?;
        if raw.len() > MAX_STORE_BYTES {
            return Err(err("Installed packages exceed the storage limit"));
        }
        Ok(raw)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SavedStore {
    schema_version: u8,
    plugins: Vec<Saved>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    source: String,
    integrity: String,
    enabled: bool,
    grants: [Capability; 2],
}

#[derive(Serialize)]
struct SavedRef<'a> {
    source: &'a str,
    integrity: &'a str,
    enabled: bool,
    grants: [Capability; 2],
}

fn validate_manifest(manifest: &Manifest) -> Result<(), Error> {
    let invalid = || err("Invalid declarative UI plugin manifest");
    if manifest.schema_version != 1
        || manifest.profile != "declarative-ui"
        || !reverse_domain(&manifest.id)
        || !version(&manifest.version)
        || !label(&manifest.name, 120)
        || size(&manifest.description) > 600
        || !label(&manifest.license, 80)
        || manifest.capabilities[0] == manifest.capabilities[1]
        || !(1..=4).contains(&manifest.commands.len())
        || !(1..=4).contains(&manifest.panels.len())
    {
        return Err(invalid());
    }
    let mut panel_ids = BTreeSet::new();
    for panel in &manifest.panels {
        if !local_id(&panel.id)
            || !panel_ids.insert(panel.id.as_str())
            || !label(&panel.title, 120)
            || size(&panel.description) > 600
            || !(1..=8).contains(&panel.inputs.len())
            || !(1..=8).contains(&panel.outputs.len())
        {
            return Err(invalid());
        }
        let mut input_ids = BTreeSet::new();
        for input in &panel.inputs {
            if !local_id(&input.id)
                || !input_ids.insert(input.id.as_str())
                || !label(&input.label, 120)
                || size(&input.unit) > 24
                || ![input.min, input.max, input.default, input.step]
                    .into_iter()
                    .all(bounded)
                || input.min >= input.max
                || !(input.min..=input.max).contains(&input.default)
                || input.step <= 0.0
            {
                return Err(invalid());
            }
        }
        let mut output_ids = BTreeSet::new();
        for output in &panel.outputs {
            if !local_id(&output.id)
                || !output_ids.insert(output.id.as_str())
                || !label(&output.label, 120)
                || size(&output.unit) > 24
                || !bounded(output.constant)
                || !(1..=8).contains(&output.terms.len())
                || output.terms.iter().any(|term| {
                    !input_ids.contains(term.input_id.as_str()) || !bounded(term.coefficient)
                })
            {
                return Err(invalid());
            }
        }
    }
    let mut command_ids = BTreeSet::new();
    if manifest.commands.iter().any(|command| {
        !local_id(&command.id)
            || !command_ids.insert(command.id.as_str())
            || !label(&command.label, 120)
            || !panel_ids.contains(command.panel_id.as_str())
    }) {
        return Err(invalid());
    }
    Ok(())
}

fn size(text: &str) -> usize {
    text.encode_utf16().count()
}

fn label(text: &str, max: usize) -> bool {
    let text = text.trim();
    !text.is_empty() && size(text) <= max
}

fn bounded(value: f64) -> bool {
    (-1e9..=1e9).contains(&value)
}

fn token(id: &str) -> bool {
    matches!(id.as_bytes().first(), Some(b'a'..=b'z'))
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && id != "constructor"
        && id != "prototype"
}

fn local_id(id: &str) -> bool {
    id.len() <= 48 && token(id)
}

fn reverse_domain(id: &str) -> bool {
    id.len() <= 160 && id.contains('.') && id.split('.').all(token)
}

fn version(version: &str) -> bool {
    version.len() <= 32
        && version.split('.').count() == 3
        && version.split('.').all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|c| c.is_ascii_digit())
        })
}

fn err(message: impl Into<String>) -> Error {
    Error(message.into())
}

#[cfg(target_arch = "wasm32")]
pub mod browser;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_calculator_permissions_and_storage_roundtrip() {
        let package = Package::from_bytes(EXAMPLE).unwrap();
        let id = package.integrity().to_owned();
        let mut store = Store::default();
        store.install(package).unwrap();
        assert_eq!(
            store
                .open(&id, "calculate-fit")
                .unwrap()
                .calculate(&[10.0, 0.2])
                .unwrap(),
            vec![10.4]
        );
        store.set_enabled(&id, false).unwrap();
        let bytes = store.to_storage().unwrap();
        let mut reopened = Store::from_storage(Some(&bytes)).unwrap();
        assert!(reopened.open(&id, "calculate-fit").is_err());
        reopened.set_enabled(&id, true).unwrap();
        assert!(
            reopened
                .open(&id, "calculate-fit")
                .unwrap()
                .calculate(&[10001.0, 0.2])
                .is_err()
        );
        let mut changed = EXAMPLE.to_vec();
        changed.push(b' ');
        assert!(
            reopened
                .install(Package::from_bytes(&changed).unwrap())
                .is_err()
        );
        reopened.remove(&id).unwrap();
        assert!(reopened.entries().is_empty());
        assert!(Store::from_storage(Some(&bytes.replace("print-fit", "print-wrong"))).is_err());
    }

    #[test]
    fn rejects_executable_payloads_invalid_references_and_duplicate_keys() {
        let raw = std::str::from_utf8(EXAMPLE).unwrap();
        for invalid in [
            raw.replace("\"ui.command\"", "\"network\""),
            raw.replace("\"panelId\": \"fit\"", "\"panelId\": \"absent\""),
            raw.replace(
                "\"schemaVersion\": 1,",
                "\"schemaVersion\": 1, \"schemaVersion\": 1,",
            ),
            raw.replace(
                "\"schemaVersion\": 1,",
                "\"schemaVersion\": 1, \"iframe\": \"<script>test</script>\",",
            ),
        ] {
            assert!(Package::from_bytes(invalid.as_bytes()).is_err());
        }
        assert!(Package::from_bytes(&vec![b' '; MAX_PACKAGE_BYTES + 1]).is_err());
    }
}
