use crate::{ImportError, ImportFormat, MAX_MESH_TRIANGLES};

const OBJ_ELEMENT_LIMIT: usize = 3 * MAX_MESH_TRIANGLES;
const OBJ_NAME_LIMIT: usize = 4096;
const ASCII_STL_VERTEX_LIMIT: usize = 3 * MAX_MESH_TRIANGLES;

pub(super) fn check(format: ImportFormat, bytes: &[u8]) -> Result<(), ImportError> {
    match format {
        ImportFormat::Step | ImportFormat::StepMesh => {
            let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
            let start = bytes
                .iter()
                .position(|byte| !byte.is_ascii_whitespace())
                .unwrap_or(bytes.len());
            if !bytes[start..].starts_with(b"ISO-10303-21;") {
                return Err(ImportError::InvalidSource(
                    "The source is not an ISO 10303-21 STEP file.",
                ));
            }
        }
        ImportFormat::Stl => check_stl(bytes)?,
        ImportFormat::Obj => check_obj(bytes)?,
        ImportFormat::ThreeMf => crate::three_mf::check(bytes)?,
        ImportFormat::Dxf | ImportFormat::Svg | ImportFormat::F3d | ImportFormat::Brep => {}
    }
    Ok(())
}

fn check_stl(bytes: &[u8]) -> Result<(), ImportError> {
    if let Some(header) = bytes.get(80..84) {
        let declared = u32::from_le_bytes(header.try_into().expect("fixed size slice")) as usize;
        if declared != 0 && bytes.len() == 84usize.saturating_add(declared.saturating_mul(50)) {
            return mesh_limit(declared <= MAX_MESH_TRIANGLES);
        }
    }
    let head = &bytes[..bytes.len().min(512)];
    let start = head
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(head.len());
    if !head[start..].starts_with(b"solid") {
        return Err(ImportError::InvalidSource(
            "The binary STL length does not match its triangle count.",
        ));
    }
    let mut vertices = 0usize;
    let mut facets = 0usize;
    let mut pending = 0usize;
    for line in bytes.split(|&byte| byte == b'\n') {
        let mut fields = fields(line);
        match fields.next() {
            Some(b"vertex") => {
                if fields.count() != 3 || pending == 3 {
                    return Err(ImportError::InvalidSource(
                        "The ASCII STL has a malformed facet.",
                    ));
                }
                pending += 1;
                vertices += 1;
                mesh_limit(vertices <= ASCII_STL_VERTEX_LIMIT)?;
            }
            Some(b"endfacet") => {
                if pending != 3 {
                    return Err(ImportError::InvalidSource(
                        "The ASCII STL has a malformed facet.",
                    ));
                }
                pending = 0;
                facets += 1;
                mesh_limit(facets <= MAX_MESH_TRIANGLES)?;
            }
            _ => {}
        }
    }
    if facets == 0 || pending != 0 {
        return Err(ImportError::InvalidSource(
            "The ASCII STL has no complete facets or ends inside a facet.",
        ));
    }
    Ok(())
}

fn check_obj(bytes: &[u8]) -> Result<(), ImportError> {
    let mut elements = 0usize;
    let mut triangles = 0usize;
    for line in bytes.split(|&byte| byte == b'\n') {
        let mut fields = fields(line.split(|&byte| byte == b'#').next().unwrap_or_default());
        match fields.next() {
            Some(b"v" | b"vn") => {
                elements += 1;
                mesh_limit(elements <= OBJ_ELEMENT_LIMIT)?;
            }
            Some(b"f") => {
                let corners = fields.count();
                triangles += corners.saturating_sub(2);
                mesh_limit(triangles <= MAX_MESH_TRIANGLES)?;
            }
            Some(b"g" | b"o") if line.len() > OBJ_NAME_LIMIT => {
                return Err(ImportError::ComplexityLimit(
                    "An OBJ object or group name exceeds the 4 KiB limit.",
                ));
            }
            _ => {}
        }
    }
    if triangles == 0 {
        return Err(ImportError::InvalidSource(
            "The OBJ source has no polygon faces.",
        ));
    }
    Ok(())
}

fn fields(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(u8::is_ascii_whitespace)
        .filter(|field| !field.is_empty())
}

fn mesh_limit(fits: bool) -> Result<(), ImportError> {
    fits.then_some(()).ok_or(ImportError::ComplexityLimit(
        "The mesh exceeds the supported geometry budget.",
    ))
}
