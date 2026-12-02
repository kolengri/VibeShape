use std::io::{self, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::math::{area_vector, dot};
use crate::mesh::{IndexedMesh, Weld, checked_mesh_bounds};
use crate::{MAX_PLACED_MESHES, Mesh, PreparedPrint};

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrintExportFormat {
    Stl,
    ThreeMf,
}

impl PreparedPrint {
    /// Writes the placed bodies and fins in millimeters using the given byte writer.
    ///
    /// STL stores one triangle stream. 3MF stores each named mesh separately
    /// and references them from one build item. Each 3MF mesh must be a single
    /// outward, edge-closed shell. This check covers topology and winding.
    pub fn export(&self, format: PrintExportFormat, writer: impl Write) -> io::Result<()> {
        let meshes: Vec<_> = self.meshes().collect();
        if meshes.is_empty() || meshes.len() > MAX_PLACED_MESHES {
            return Err(invalid("invalid number of print meshes"));
        }
        for (index, &mesh) in meshes.iter().enumerate() {
            checked_mesh_bounds(mesh, index)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        }
        match format {
            PrintExportFormat::Stl => write_stl(&meshes, writer),
            PrintExportFormat::ThreeMf => write_3mf(&meshes, writer),
        }
    }
}

fn write_stl(meshes: &[Mesh<'_>], mut writer: impl Write) -> io::Result<()> {
    let triangles = || meshes.iter().flat_map(|mesh| mesh.triangles);
    for &triangle in triangles() {
        let narrowed = triangle.map(|point| point.map(|coordinate| f64::from(coordinate as f32)));
        if dot(area_vector(triangle), area_vector(narrowed)) <= 0.0 {
            return Err(invalid(
                "STL float32 precision collapses or reverses a triangle",
            ));
        }
    }
    let count = u32::try_from(triangles().count())
        .map_err(|_| invalid("STL triangle count exceeds the format limit"))?;
    writer.write_all(&[0; 80])?;
    writer.write_all(&count.to_le_bytes())?;
    for triangle in triangles() {
        let mut record = [0; 50];
        // A zero normal tells STL readers to derive the normal from winding.
        for (coordinate, bytes) in triangle
            .iter()
            .flatten()
            .zip(record[12..48].as_chunks_mut::<4>().0)
        {
            *bytes = (*coordinate as f32).to_le_bytes();
        }
        writer.write_all(&record)?;
    }
    Ok(())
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

fn write_3mf(meshes: &[Mesh<'_>], writer: impl Write) -> io::Result<()> {
    let objects = meshes
        .iter()
        .map(|mesh| {
            let name = xml_name(mesh.name)?;
            let indexed = IndexedMesh::weld(mesh.triangles, Weld::Quantized(1e-7));
            if !indexed.is_single_shell_outward(1e-12, 1e-12) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "3MF mesh '{}' must be an outward closed single shell",
                        mesh.name
                    ),
                ));
            }
            Ok((name, indexed))
        })
        .collect::<io::Result<Vec<_>>>()?;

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
    for (index, (name, mesh)) in objects.iter().enumerate() {
        let id = index + 1;
        writeln!(
            archive,
            r#"    <object id="{id}" type="model" name="{name}"><mesh><vertices>"#
        )?;
        for &[x, y, z] in &mesh.vertices {
            writeln!(archive, r#"      <vertex x="{x}" y="{y}" z="{z}"/>"#)?;
        }
        writeln!(archive, "    </vertices><triangles>")?;
        for &[a, b, c] in &mesh.faces {
            writeln!(archive, r#"      <triangle v1="{a}" v2="{b}" v3="{c}"/>"#)?;
        }
        writeln!(archive, "    </triangles></mesh></object>")?;
    }
    let build_id = objects.len() + 1;
    writeln!(
        archive,
        r#"    <object id="{build_id}" type="model" name="Print copy"><components>"#
    )?;
    for id in 1..build_id {
        writeln!(archive, r#"      <component objectid="{id}"/>"#)?;
    }
    writeln!(
        archive,
        r#"    </components></object>
  </resources>
  <build><item objectid="{build_id}"/></build>
</model>"#
    )?;
    archive.finish()?;
    Ok(())
}

fn xml_name(name: &str) -> io::Result<String> {
    let mut escaped = String::new();
    for character in name.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\t' => escaped.push_str("&#x9;"),
            '\n' => escaped.push_str("&#xA;"),
            '\r' => escaped.push_str("&#xD;"),
            '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}' => {
                escaped.push(character)
            }
            _ => return Err(invalid("3MF mesh name contains an invalid XML character")),
        }
    }
    Ok(escaped)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
