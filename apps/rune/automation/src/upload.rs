//! Project-pinned byte ingress for the existing workbench import path.

use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vibeshape_exchange::{ImportFormat, ImportOptions, ImportPlane, ImportRequest, SourceUnit};
use vibeshape_projects::{ProjectId, ProjectVersion};
use vibeshape_workbench::NativeSession;

use crate::{
    cad::{Result, bounded_query, geometry},
    catalog::MAX_CHUNK_BYTES,
    local::AutomationError,
};

pub(crate) const MAX_BYTES: usize = 6 * 1024 * 1024;
const MAX_BASE64: usize = 4 * MAX_CHUNK_BYTES.div_ceil(3);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Begin {
    pub(crate) project_id: ProjectId,
    pub(crate) revision: u64,
    filename: String,
    format: ImportFormat,
    byte_length: usize,
    sha256: String,
    #[serde(default, alias = "unit")]
    source_unit: Option<SourceUnit>,
    #[serde(default)]
    plane: Option<ImportPlane>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BeginPlanar {
    project_id: ProjectId,
    revision: u64,
    filename: String,
    byte_length: usize,
    sha256: String,
    #[serde(default, alias = "unit")]
    source_unit: Option<SourceUnit>,
    #[serde(default)]
    plane: Option<ImportPlane>,
}

impl BeginPlanar {
    pub(crate) fn resolve(self) -> Result<Begin> {
        let format = [ImportFormat::Svg, ImportFormat::Dxf]
            .into_iter()
            .find(|format| format.accepts_name(&self.filename))
            .ok_or_else(|| {
                AutomationError::new("invalid-arguments", "Choose an SVG or DXF filename.")
            })?;
        Ok(Begin {
            project_id: self.project_id,
            revision: self.revision,
            filename: self.filename,
            format,
            byte_length: self.byte_length,
            sha256: self.sha256,
            source_unit: self.source_unit,
            plane: self.plane,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Append {
    pub(crate) upload_id: String,
    offset: usize,
    base64: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Handle {
    pub(crate) upload_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Stage {
    pub(crate) upload_id: String,
    pub(crate) upload_version: u64,
    pub(crate) draft_id: String,
    pub(crate) draft_revision: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Commit {
    pub(crate) upload_id: String,
    pub(crate) upload_version: u64,
}

pub(crate) struct Upload {
    pub(crate) id: String,
    pub(crate) base: ProjectVersion,
    pub(crate) touched_ms: u64,
    pub(crate) planar: bool,
    request: Arc<ImportRequest>,
    expected_bytes: usize,
    digest: String,
    hasher: Sha256,
    version: u64,
    inspected: bool,
}

impl Upload {
    pub(crate) fn new(
        args: Begin,
        id: String,
        base: ProjectVersion,
        now_ms: u64,
        planar: bool,
    ) -> Result<Self> {
        let format = args.format;
        let options = ImportOptions {
            source_unit: args.source_unit,
            plane: args.plane,
        };
        options
            .validate(format)
            .map_err(|e| AutomationError::new("invalid-arguments", e.to_string()))?;
        let maximum = format.maximum_bytes().min(MAX_BYTES);
        if !(1..=maximum).contains(&args.byte_length) {
            return Err(AutomationError::new(
                "upload-limit",
                format!("This format accepts 1–{maximum} bytes."),
            ));
        }
        if args.sha256.len() != 64
            || !args
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(AutomationError::new(
                "invalid-arguments",
                "Use the lowercase hexadecimal SHA-256 of the entire upload.",
            ));
        }
        if args.filename.trim().is_empty()
            || args.filename.len() > 255
            || args
                .filename
                .chars()
                .any(|character| character.is_control() || matches!(character, '/' | '\\' | ':'))
            || !format.accepts_name(&args.filename)
        {
            return Err(AutomationError::new(
                "invalid-arguments",
                "Use a display filename with the selected format's extension.",
            ));
        }
        Ok(Self {
            id,
            base,
            touched_ms: now_ms,
            planar,
            request: Arc::new(ImportRequest {
                format,
                name: args.filename,
                bytes: Vec::new(),
                options,
            }),
            expected_bytes: args.byte_length,
            digest: args.sha256,
            hasher: Sha256::new(),
            version: 0,
            inspected: false,
        })
    }

    pub(crate) fn view(&self) -> Value {
        let received = self.request.bytes.len();
        let ready = received == self.expected_bytes;
        json!({
            "uploadId": self.id,
            "projectId": self.base.id,
            "baseRevision": self.base.head_revision,
            "uploadVersion": self.version,
            "filename": self.request.name,
            "format": self.request.format,
            "sourceUnit": self.request.options.source_unit,
            "plane": self.request.options.plane,
            "byteLength": self.expected_bytes,
            "receivedBytes": received,
            "sha256": ready.then_some(&self.digest),
            "status": if ready { "ready" } else { "uploading" },
            "chunkMaxBytes": MAX_CHUNK_BYTES,
        })
    }

    pub(crate) fn append(&mut self, args: Append, now_ms: u64) -> Result<Value> {
        if args.offset != self.request.bytes.len() {
            return Err(AutomationError::new(
                "upload-offset",
                "Resume at the upload's current receivedBytes offset.",
            ));
        }
        if !(4..=MAX_BASE64).contains(&args.base64.len()) {
            return Err(AutomationError::new(
                "upload-limit",
                "Provide a nonempty standard base64 chunk of at most 90 KiB decoded.",
            ));
        }
        let bytes = STANDARD.decode(args.base64).map_err(|_| {
            AutomationError::new("invalid-arguments", "The chunk is not standard base64.")
        })?;
        if bytes.is_empty()
            || bytes.len() > MAX_CHUNK_BYTES
            || args.offset + bytes.len() > self.expected_bytes
        {
            return Err(AutomationError::new(
                "upload-limit",
                "The chunk exceeds the remaining declared size or the chunk limit.",
            ));
        }
        let mut hasher = self.hasher.clone();
        hasher.update(&bytes);
        if args.offset + bytes.len() == self.expected_bytes
            && format!("{:x}", hasher.clone().finalize()) != self.digest
        {
            return Err(AutomationError::new(
                "upload-digest",
                "The uploaded byte stream does not match the declared SHA-256.",
            ));
        }
        Arc::get_mut(&mut self.request)
            .expect("only staged uploads share their bytes")
            .bytes
            .extend_from_slice(&bytes);
        self.hasher = hasher;
        self.version += 1;
        self.touched_ms = now_ms;
        Ok(self.view())
    }

    pub(crate) fn inspect(&mut self, source: &[u8], now_ms: u64) -> Result<Value> {
        if self.request.bytes.len() != self.expected_bytes {
            return Ok(json!({"upload":self.view()}));
        }
        self.request.validate_envelope().map_err(geometry)?;
        let mut design = crate::cad::editable_workbench(source)?;
        let geometry = apply(&mut design, &self.request)?;
        let result = bounded_query(json!({"upload":self.view(),"geometry":geometry}))?;
        self.inspected = true;
        self.touched_ms = now_ms;
        Ok(result)
    }

    pub(crate) fn staged(&self, version: u64) -> Result<Arc<ImportRequest>> {
        if self.version != version || !self.inspected {
            return Err(AutomationError::new(
                "upload-uninspected",
                "Inspect the complete upload at its current uploadVersion before staging.",
            ));
        }
        Ok(Arc::clone(&self.request))
    }
}

pub(crate) fn apply(design: &mut NativeSession, request: &ImportRequest) -> Result<Value> {
    let capture = design.import_with_capture(request).map_err(geometry)?;
    bounded_query(json!({"operation":"import","receipt":capture.reply}))
}
