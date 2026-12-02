//! Bounded OPC and mesh admission before the pinned SolidCraft 3MF reader.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read};

use roxmltree::{Document, Node, ParsingOptions};
use solidcraft_engine::io as cad_io;
use zip::{CompressionMethod, ZipArchive};

use crate::{ImportError, MAX_MESH_TRIANGLES, MIB};

const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const ROOT_MODEL: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
const THUMBNAIL: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail";
const MAX_ENTRIES: usize = 512;
const MAX_PART_BYTES: u64 = 32 * MIB as u64;
const MAX_EXPANDED_BYTES: u64 = 64 * MIB as u64;
const MAX_OBJECTS: usize = 128;
const MAX_VERTICES: usize = 3 * MAX_MESH_TRIANGLES;

const INVALID: ImportError =
    ImportError::InvalidSource("The 3MF package is malformed or has unsupported geometry.");
const ARCHIVE_LIMIT: ImportError =
    ImportError::ComplexityLimit("The 3MF ZIP exceeds its entry or expanded byte budget.");
const MESH_LIMIT: ImportError =
    ImportError::ComplexityLimit("The 3MF exceeds 128 placed meshes or 300,000 triangles.");

pub(super) fn check(bytes: &[u8]) -> Result<(), ImportError> {
    let entries = count_entries(bytes)?;
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    if zip.len() != entries || zip.offset() != 0 {
        return Err(INVALID);
    }
    let mut names = BTreeSet::new();
    let mut expanded = 0u64;
    for index in 0..entries {
        let entry = zip.by_index(index).map_err(|_| INVALID)?;
        let name = std::str::from_utf8(entry.name_raw()).map_err(|_| INVALID)?;
        if !canonical_path(if entry.is_dir() {
            name.trim_end_matches('/')
        } else {
            name
        }) || !names.insert(name.to_ascii_lowercase())
            || entry.is_symlink()
            || entry.encrypted()
            || !matches!(
                entry.compression(),
                CompressionMethod::Stored | CompressionMethod::Deflated
            )
        {
            return Err(INVALID);
        }
        expanded = expanded.saturating_add(entry.size());
        if entry.size() > MAX_PART_BYTES
            || expanded > MAX_EXPANDED_BYTES
            || entry.size()
                > entry
                    .compressed_size()
                    .saturating_mul(200)
                    .saturating_add(4096)
        {
            return Err(ARCHIVE_LIMIT);
        }
    }

    let types = read_part(&mut zip, "[Content_Types].xml")?;
    let types = xml(&types)?;
    if !types.root_element().has_tag_name((TYPES, "Types"))
        || elements(types.root_element()).any(|node| {
            !node.has_tag_name((TYPES, "Default")) && !node.has_tag_name((TYPES, "Override"))
        })
    {
        return Err(INVALID);
    }
    let relationships = read_part(&mut zip, "_rels/.rels")?;
    let r = xml(&relationships)?;
    if !r.root_element().has_tag_name((RELS, "Relationships")) {
        return Err(INVALID);
    }
    let mut root = None;
    for relationship in elements(r.root_element()) {
        if !relationship.has_tag_name((RELS, "Relationship"))
            || !matches!(
                relationship.attribute("TargetMode"),
                None | Some("Internal")
            )
        {
            return Err(INVALID);
        }
        let path = relationship.attribute("Target").ok_or(INVALID)?;
        let path = path.strip_prefix('/').unwrap_or(path);
        if !canonical_path(path) || zip.index_for_name(path).is_none() {
            return Err(INVALID);
        }
        match relationship.attribute("Type") {
            Some(ROOT_MODEL) if root.is_none() => root = Some(path),
            Some(THUMBNAIL) => {}
            _ => return Err(INVALID),
        }
    }
    let root = root.ok_or(INVALID)?;
    if !root.to_ascii_lowercase().ends_with(".model")
        || names
            .iter()
            .any(|name| name.ends_with(".model") && !root.eq_ignore_ascii_case(name))
    {
        return Err(ImportError::InvalidSource(
            "3MF import requires one root model part.",
        ));
    }
    let model = read_part(&mut zip, root)?;
    check_model(&xml(&model)?)?;
    drop(model);
    drop(zip);

    let (objects, warnings) =
        cad_io::read_3mf(bytes).map_err(|error| ImportError::Engine(error.to_string()))?;
    if warnings
        .iter()
        .any(|warning| warning.starts_with("build item "))
    {
        return Err(ImportError::Engine(format!(
            "3MF placement could not be read. {}",
            warnings.join(" ")
        )));
    }
    if objects.is_empty() || objects.len() > MAX_OBJECTS {
        return Err(MESH_LIMIT);
    }
    for object in &objects {
        check_mesh(object)?;
    }
    Ok(())
}

fn count_entries(bytes: &[u8]) -> Result<usize, ImportError> {
    let last = bytes.len().checked_sub(22).ok_or(INVALID)?;
    let tail = (last.saturating_sub(65_535)..=last)
        .rev()
        .find_map(|at| {
            let tail = &bytes[at..];
            (tail.starts_with(b"PK\x05\x06")
                && 22 + u16::from_le_bytes([tail[20], tail[21]]) as usize == tail.len())
            .then_some(tail)
        })
        .ok_or(INVALID)?;
    let count = u16::from_le_bytes([tail[10], tail[11]]) as usize;
    if !(1..=MAX_ENTRIES).contains(&count) {
        return Err(ARCHIVE_LIMIT);
    }
    if tail[4..8] != [0; 4] || tail[8..10] != tail[10..12] {
        return Err(INVALID);
    }
    Ok(count)
}

fn canonical_path(path: &str) -> bool {
    path.len() <= 255
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | '%' | '?' | '#' | ':'))
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".."))
}

fn read_part(zip: &mut ZipArchive<Cursor<&[u8]>>, path: &str) -> Result<Vec<u8>, ImportError> {
    let part = zip.by_name(path).map_err(|_| INVALID)?;
    let size = part.size();
    let mut data = Vec::new();
    part.take(size + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() as u64 != size {
        return Err(INVALID);
    }
    Ok(data)
}

fn xml(data: &[u8]) -> Result<Document<'_>, ImportError> {
    Document::parse_with_options(
        std::str::from_utf8(data).map_err(|_| INVALID)?,
        ParsingOptions {
            nodes_limit: (MAX_VERTICES + MAX_MESH_TRIANGLES + 4096) as u32,
            ..Default::default()
        },
    )
    .map_err(|_| INVALID)
}

fn elements<'a, 'input: 'a>(node: Node<'a, 'input>) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(Node::is_element)
}

fn one<'a, 'input: 'a>(node: Node<'a, 'input>, tag: &str) -> Result<Node<'a, 'input>, ImportError> {
    let mut children = elements(node).filter(|child| child.has_tag_name((CORE, tag)));
    let child = children.next().ok_or(INVALID)?;
    if children.next().is_some() {
        return Err(INVALID);
    }
    Ok(child)
}

fn id(node: Node<'_, '_>, attribute: &str) -> Result<u32, ImportError> {
    node.attribute(attribute)
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&value| (1..=i32::MAX as u32).contains(&value))
        .ok_or(INVALID)
}

enum Object {
    Mesh { vertices: usize, triangles: usize },
    Components(Vec<u32>),
}

fn check_model(model: &Document<'_>) -> Result<(), ImportError> {
    let root = model.root_element();
    if !root.has_tag_name((CORE, "model"))
        || root
            .attribute("requiredextensions")
            .is_some_and(|ext| !ext.trim().is_empty())
        || !matches!(
            root.attribute("unit"),
            None | Some("micron" | "millimeter" | "centimeter" | "inch" | "foot" | "meter")
        )
        || elements(root).any(|node| {
            node.tag_name().namespace() != Some(CORE)
                || !matches!(node.tag_name().name(), "metadata" | "resources" | "build")
        })
    {
        return Err(INVALID);
    }
    let mut objects = BTreeMap::new();
    let mut resource_ids = BTreeSet::new();
    let mut raw_vertices = 0;
    let mut raw_triangles = 0;
    for node in elements(one(root, "resources")?) {
        let resource_id = id(node, "id")?;
        if !resource_ids.insert(resource_id) {
            return Err(INVALID);
        }
        if resource_ids.len() > MAX_OBJECTS * 2 {
            return Err(MESH_LIMIT);
        }
        if node.has_tag_name((CORE, "basematerials")) {
            continue;
        }
        if !node.has_tag_name((CORE, "object"))
            || !matches!(node.attribute("type"), None | Some("model"))
        {
            return Err(INVALID);
        }
        let children: Vec<_> = elements(node).collect();
        let [content] = children.as_slice() else {
            return Err(INVALID);
        };
        let object = if content.has_tag_name((CORE, "mesh")) {
            if elements(*content).count() != 2 {
                return Err(INVALID);
            }
            let vertices = leaf_count(one(*content, "vertices")?, "vertex")?;
            let triangles = leaf_count(one(*content, "triangles")?, "triangle")?;
            raw_vertices += vertices;
            raw_triangles += triangles;
            if raw_vertices > MAX_VERTICES || raw_triangles > MAX_MESH_TRIANGLES {
                return Err(MESH_LIMIT);
            }
            Object::Mesh {
                vertices,
                triangles,
            }
        } else if content.has_tag_name((CORE, "components")) {
            Object::Components(references(elements(*content), "component")?)
        } else {
            return Err(INVALID);
        };
        if objects.len() >= MAX_OBJECTS {
            return Err(MESH_LIMIT);
        }
        objects.insert(resource_id, object);
    }
    let build = references(elements(one(root, "build")?), "item")?;
    for &object in objects.keys() {
        count_geometry(&objects, object, &mut Vec::new(), &mut [0; 3])?;
    }
    let mut budget = [0; 3];
    for object in build {
        count_geometry(&objects, object, &mut Vec::new(), &mut budget)?;
    }
    Ok(())
}

fn leaf_count(parent: Node<'_, '_>, name: &str) -> Result<usize, ImportError> {
    elements(parent).try_fold(0, |count, node| {
        if node.has_tag_name((CORE, name)) && elements(node).next().is_none() {
            Ok(count + 1)
        } else {
            Err(INVALID)
        }
    })
}

fn references<'a, 'input: 'a>(
    nodes: impl Iterator<Item = Node<'a, 'input>>,
    expected: &str,
) -> Result<Vec<u32>, ImportError> {
    let mut result = Vec::new();
    for node in nodes {
        if !node.has_tag_name((CORE, expected))
            || node
                .attributes()
                .any(|attribute| attribute.name() == "path")
            || !matches!(node.attribute("printable"), None | Some("1" | "true"))
            || elements(node).next().is_some()
        {
            return Err(INVALID);
        }
        if result.len() >= MAX_OBJECTS {
            return Err(MESH_LIMIT);
        }
        result.push(id(node, "objectid")?);
    }
    if result.is_empty() {
        return Err(INVALID);
    }
    Ok(result)
}

fn count_geometry(
    objects: &BTreeMap<u32, Object>,
    object: u32,
    ancestors: &mut Vec<u32>,
    counts: &mut [usize; 3],
) -> Result<(), ImportError> {
    if ancestors.len() >= 16 || ancestors.contains(&object) {
        return Err(ImportError::InvalidSource(
            "3MF components are cyclic or exceed 16 levels.",
        ));
    }
    match objects.get(&object).ok_or(INVALID)? {
        Object::Mesh {
            vertices,
            triangles,
        } => {
            if *triangles < 4 || *vertices < 4 {
                return Err(INVALID);
            }
            counts[0] += 1;
            counts[1] += vertices;
            counts[2] += triangles;
            if counts[0] > MAX_OBJECTS || counts[1] > MAX_VERTICES || counts[2] > MAX_MESH_TRIANGLES
            {
                return Err(MESH_LIMIT);
            }
        }
        Object::Components(children) => {
            ancestors.push(object);
            for &child in children {
                count_geometry(objects, child, ancestors, counts)?;
            }
            ancestors.pop();
        }
    }
    Ok(())
}

fn check_mesh(object: &cad_io::MeshObject) -> Result<(), ImportError> {
    let mut edges = HashMap::<[u32; 2], (u8, i8)>::new();
    let point = |index: u32| {
        object
            .positions
            .get(index as usize)
            .copied()
            .map(<[f64; 3]>::from)
            .ok_or(INVALID)
    };
    let anchor = point(0)?;
    let mut volume = 0.0;
    for &[a, b, c] in &object.triangles {
        let [p, q, r] = [point(a)?, point(b)?, point(c)?];
        if a == b
            || a == c
            || b == c
            || [p, q, r]
                .into_iter()
                .flatten()
                .any(|v| !v.is_finite() || v.abs() > 1_000_000.0)
        {
            return Err(INVALID);
        }
        let diff = |a: [f64; 3], b: [f64; 3]| std::array::from_fn(|i| a[i] - b[i]);
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        if cross(diff(q, p), diff(r, p)) == [0.0; 3] {
            return Err(INVALID);
        }
        volume += diff(p, anchor)
            .into_iter()
            .zip(cross(diff(q, anchor), diff(r, anchor)))
            .map(|(a, b)| a * b)
            .sum::<f64>();
        for [start, end] in [[a, b], [b, c], [c, a]] {
            let record = edges.entry([start.min(end), start.max(end)]).or_default();
            if record.0 == 2 {
                return Err(INVALID);
            }
            record.0 += 1;
            record.1 += if start < end { 1 } else { -1 };
        }
    }
    if !volume.is_finite() || volume <= 0.0 || edges.values().any(|&value| value != (2, 0)) {
        return Err(ImportError::InvalidSource(
            "3MF mesh must be closed, consistently oriented, and have positive volume.",
        ));
    }
    Ok(())
}
