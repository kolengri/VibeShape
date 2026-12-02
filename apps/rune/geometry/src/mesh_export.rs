//! Geometry-only exchange for outward-wound, right-handed Z-up triangle slices in millimeters.

use std::borrow::Cow;
use std::collections::{HashMap, hash_map::Entry};
use std::io::{self, Write};

use gltf::binary::{Glb, Header};
use serde_json::json;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{ExportFormat, Triangle};

type Point = [f64; 3];

/// Writes one mesh as STL, OBJ, GLB, or 3MF.
///
/// STL and OBJ retain the input coordinates. GLB rotates into Y-up meters, and
/// rejects triangles that collapse or reverse at float32 precision. OBJ and GLB
/// omit authored normals. 3MF requires a closed, consistently wound mesh with
/// positive signed volume and writes one Core model object in millimeters.
/// STEP requires a B-rep and is available through [crate::Solid::export].
pub fn export(format: ExportFormat, triangles: &[Triangle], writer: impl Write) -> io::Result<()> {
    export_parts(
        format,
        &[Part {
            name: "Body 1",
            color: None,
            triangles,
        }],
        writer,
    )
}

/// A named occurrence in world coordinates. An optional color is linear RGB.
pub struct Part<'a> {
    pub name: &'a str,
    pub color: Option<[f32; 3]>,
    pub triangles: &'a [Triangle],
}

struct IndexedPart<'a> {
    name: &'a str,
    color: Option<[f32; 3]>,
    mesh: IndexedMesh,
}

pub fn export_parts(
    format: ExportFormat,
    parts: &[Part<'_>],
    writer: impl Write,
) -> io::Result<()> {
    if format == ExportFormat::Step {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "STEP requires a B-rep",
        ));
    }
    if parts.is_empty() || parts.iter().any(|p| p.triangles.is_empty()) {
        return Err(invalid("the mesh needs at least one triangle"));
    }
    if format == ExportFormat::Stl {
        return write_stl(parts.iter().flat_map(|p| p.triangles), writer);
    }
    let parts = parts
        .iter()
        .map(|p| {
            if p.name.chars().any(char::is_control)
                || p.color
                    .is_some_and(|c| c.iter().any(|x| !x.is_finite() || !(0.0..=1.0).contains(x)))
            {
                return Err(invalid("body name or color is invalid"));
            }
            Ok(IndexedPart {
                name: p.name,
                color: p.color,
                mesh: IndexedMesh::new(p.triangles)?,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    match format {
        ExportFormat::Obj => write_obj(&parts, writer),
        ExportFormat::Glb => write_glb(&parts, writer),
        ExportFormat::ThreeMf => write_3mf(&parts, writer),
        _ => unreachable!(),
    }
}

struct IndexedMesh {
    vertices: Vec<Point>,
    faces: Vec<[u32; 3]>,
}

impl IndexedMesh {
    fn new(triangles: &[Triangle]) -> io::Result<Self> {
        if triangles.is_empty() {
            return Err(invalid("the mesh needs at least one triangle"));
        }
        let mut vertices = Vec::new();
        let mut indices = HashMap::new();
        let mut faces = Vec::with_capacity(triangles.len());
        for triangle in triangles {
            triangle_normal(triangle)?;
            let mut face = [0; 3];
            for (index, point) in face.iter_mut().zip(triangle) {
                let point = point.map(|value| if value == 0.0 { 0.0 } else { value });
                *index = match indices.entry(point.map(f64::to_bits)) {
                    Entry::Occupied(entry) => *entry.get(),
                    Entry::Vacant(entry) => {
                        let index = u32::try_from(vertices.len())
                            .map_err(|_| invalid("the mesh has too many vertices"))?;
                        vertices.push(point);
                        *entry.insert(index)
                    }
                };
            }
            faces.push(face);
        }
        Ok(Self { vertices, faces })
    }

    fn validate_print_mesh(&self) -> io::Result<()> {
        let mut edges = HashMap::new();
        let origin = self.vertices[0];
        let mut signed_volume = 0.0;
        for &[a, b, c] in &self.faces {
            for (start, end) in [(a, b), (b, c), (c, a)] {
                let forward = start < end;
                let edge = (start.min(end), start.max(end));
                match edges.entry(edge) {
                    Entry::Vacant(entry) => {
                        entry.insert(Some(forward));
                    }
                    Entry::Occupied(mut entry) if *entry.get() == Some(!forward) => {
                        entry.insert(None);
                    }
                    Entry::Occupied(_) => {
                        return Err(invalid("3MF requires oppositely wound faces at every edge"));
                    }
                }
            }
            let [a, b, c] = [a, b, c].map(|index| subtract(self.vertices[index as usize], origin));
            signed_volume += dot(a, cross(b, c)) / 6.0;
        }
        if edges.values().any(Option::is_some) || !signed_volume.is_finite() || signed_volume <= 0.0
        {
            return Err(invalid(
                "3MF requires a closed mesh with positive signed volume",
            ));
        }
        Ok(())
    }
}

fn write_stl<'a>(
    triangles: impl Iterator<Item = &'a Triangle>,
    mut writer: impl Write,
) -> io::Result<()> {
    writeln!(writer, "solid vibeshape")?;
    for triangle in triangles {
        let [x, y, z] = triangle_normal(triangle)?;
        writeln!(writer, "  facet normal {x:e} {y:e} {z:e}")?;
        writeln!(writer, "    outer loop")?;
        for &[x, y, z] in triangle {
            writeln!(writer, "      vertex {x:e} {y:e} {z:e}")?;
        }
        writeln!(writer, "    endloop")?;
        writeln!(writer, "  endfacet")?;
    }
    writeln!(writer, "endsolid vibeshape")
}

fn write_obj(parts: &[IndexedPart<'_>], mut writer: impl Write) -> io::Result<()> {
    writeln!(writer, "# VibeShape OBJ export")?;
    writeln!(writer, "# Units: millimeters. Axes: right-handed, Z up.")?;
    let mut offset = 1u64;
    let vertex_colors = parts.iter().any(|part| part.color.is_some());
    for part in parts {
        writeln!(writer, "o {}", part.name)?;
        for &[x, y, z] in &part.mesh.vertices {
            if vertex_colors {
                let [r, g, b] = part.color.unwrap_or([1.0; 3]);
                writeln!(writer, "v {x} {y} {z} {r} {g} {b}")?;
            } else {
                writeln!(writer, "v {x} {y} {z}")?;
            }
        }
        for &face in &part.mesh.faces {
            let [a, b, c] = face.map(|ix| u64::from(ix) + offset);
            writeln!(writer, "f {a} {b} {c}")?;
        }
        offset += part.mesh.vertices.len() as u64;
    }
    Ok(())
}

fn write_glb(parts: &[IndexedPart<'_>], writer: impl Write) -> io::Result<()> {
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut binary = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let mesh = &part.mesh;
        let positions: Vec<_> = mesh
            .vertices
            .iter()
            .copied()
            .map(|point| {
                y_up(point).map(|value| {
                    let meters = (value * 0.001) as f32;
                    if meters == 0.0 { 0.0 } else { meters }
                })
            })
            .collect();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for point in &positions {
            for axis in 0..3 {
                if !point[axis].is_finite() {
                    return Err(invalid("GLB positions must be representable as float32"));
                }
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        for &face in &mesh.faces {
            let original = triangle_cross(face.map(|index| mesh.vertices[index as usize]));
            let encoded =
                triangle_cross(face.map(|index| positions[index as usize].map(f64::from)));
            let alignment = dot(y_up(original), encoded);
            if !alignment.is_finite() || alignment <= 0.0 {
                return Err(invalid(
                    "GLB float32 precision collapses or reverses a triangle",
                ));
            }
        }
        let base = views.len();
        let start = binary.len();
        binary.extend(positions.iter().flatten().flat_map(|v| v.to_le_bytes()));
        let indices = binary.len();
        binary.extend(mesh.faces.iter().flatten().flat_map(|v| v.to_le_bytes()));
        views
            .push(json!({"buffer":0,"byteOffset":start,"byteLength":indices-start,"target":34962}));
        views.push(json!({"buffer":0,"byteOffset":indices,"byteLength":binary.len()-indices,"target":34963}));
        accessors.push(json!({"bufferView":base,"componentType":5126,"type":"VEC3","count":positions.len(),"min":min,"max":max}));
        accessors.push(json!({"bufferView":base+1,"componentType":5125,"type":"SCALAR","count":mesh.faces.len()*3}));
        let mut primitive = json!({"attributes":{"POSITION":base},"indices":base+1,"mode":4});
        if let Some([r, g, b]) = part.color {
            primitive["material"] = json!(materials.len());
            materials.push(json!({"name":part.name,"pbrMetallicRoughness":{"baseColorFactor":[r,g,b,1.0],"metallicFactor":0.0,"roughnessFactor":0.7}}));
        }
        nodes.push(json!({"name":part.name,"mesh":i}));
        meshes.push(json!({"name":part.name,"primitives":[primitive]}));
    }
    let mut doc = json!({"asset":{"version":"2.0","generator":"VibeShape"},"scene":0,"scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],"nodes":nodes,"meshes":meshes,"buffers":[{"byteLength":binary.len()}],"bufferViews":views,"accessors":accessors});
    if !materials.is_empty() {
        doc["materials"] = json!(materials);
    }
    let json = serde_json::to_vec(&doc)?;
    let length = u32::try_from(28 + (json.len() as u64).next_multiple_of(4) + binary.len() as u64)
        .map_err(|_| invalid("the mesh exceeds the GLB 32-bit file size limit"))?;
    Glb {
        header: Header {
            magic: *b"glTF",
            version: 2,
            length,
        },
        json: Cow::Owned(json),
        bin: Some(Cow::Owned(binary)),
    }
    .to_writer(writer)
    .map_err(|error| match error {
        gltf::Error::Io(error) => error,
        error => io::Error::other(error),
    })
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

fn write_3mf(parts: &[IndexedPart<'_>], writer: impl Write) -> io::Result<()> {
    for p in parts {
        p.mesh.validate_print_mesh()?;
    }
    let mut archive = ZipWriter::new_stream(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    archive.start_file("[Content_Types].xml", options)?;
    archive.write_all(CONTENT_TYPES.as_bytes())?;
    archive.start_file("_rels/.rels", options)?;
    archive.write_all(RELATIONSHIPS.as_bytes())?;
    archive.start_file("3D/3dmodel.model", options)?;
    writeln!(
        archive,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Application">VibeShape</metadata>
  <resources>"#
    )?;
    let colors = parts.iter().filter_map(|p| p.color).collect::<Vec<_>>();
    let material_id = parts.len() + 1;
    if !colors.is_empty() {
        writeln!(archive, r#"<basematerials id="{material_id}">"#)?;
        for (i, c) in colors.iter().enumerate() {
            let [r, g, b] = c.map(|x| {
                let s = if x <= 0.0031308 {
                    12.92 * x
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                };
                (s * 255.).round() as u8
            });
            writeln!(
                archive,
                r##"<base name="Color {}" displaycolor="#{r:02X}{g:02X}{b:02X}FF"/>"##,
                i + 1
            )?;
        }
        writeln!(archive, "</basematerials>")?;
    }
    let mut color_index = 0;
    for (index, part) in parts.iter().enumerate() {
        let mesh = &part.mesh;
        let name = part
            .name
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        write!(
            archive,
            r#"<object id="{}" type="model" name="{name}""#,
            index + 1
        )?;
        if part.color.is_some() {
            write!(archive, r#" pid="{material_id}" pindex="{color_index}""#)?;
            color_index += 1;
        }
        writeln!(archive, "><mesh><vertices>")?;
        for &[x, y, z] in &mesh.vertices {
            writeln!(archive, r#"    <vertex x="{x}" y="{y}" z="{z}"/>"#)?;
        }
        writeln!(archive, "  </vertices><triangles>")?;
        for &[a, b, c] in &mesh.faces {
            writeln!(archive, r#"    <triangle v1="{a}" v2="{b}" v3="{c}"/>"#)?;
        }
        writeln!(archive, "</triangles></mesh></object>")?;
    }
    writeln!(archive, "</resources><build>")?;
    for id in 1..=parts.len() {
        writeln!(archive, r#"<item objectid="{id}"/>"#)?;
    }
    writeln!(archive, "</build></model>")?;
    archive.finish()?;
    Ok(())
}

fn y_up([x, y, z]: Point) -> Point {
    [x, z, -y]
}

pub(super) fn triangle_normal(triangle: &Triangle) -> io::Result<Point> {
    let normal = triangle_cross(*triangle);
    let length = normal[0].hypot(normal[1]).hypot(normal[2]);
    if length <= 0.0 || !length.is_finite() {
        return Err(invalid("triangles must be finite and have nonzero area"));
    }
    Ok(normal.map(|value| value / length))
}

fn triangle_cross([a, b, c]: Triangle) -> Point {
    cross(subtract(b, a), subtract(c, a))
}

fn subtract([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [a - x, b - y, c - z]
}

fn cross([a, b, c]: Point, [x, y, z]: Point) -> Point {
    [b * z - c * y, c * x - a * z, a * y - b * x]
}

fn dot([a, b, c]: Point, [x, y, z]: Point) -> f64 {
    a * x + b * y + c * z
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
