// SPDX-License-Identifier: GPL-3.0-or-later
// The segment framing follows Extrudo c05d910395f514f4810d3fc76504ce6bb1c73da8.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use crate::ImportError;

use super::{Curve, Parameter, Report, Sketch};

const COMPONENT: &str = "E03784ED-5E19-4E14-B9F2-3B07017018CD";
const OCCURRENCE: &str = "CE2913AA-CFE0-4F04-9102-24424ED3BCFA";
const BODY_TO_COMPONENT: &str = "56225BC7-69B7-446A-9AEA-6AA25BC7806E";
const CUT_PASTE_BODIES: &str = "BA3059E4-4B23-4D02-9D18-E7BB95C991F3";
const MOVE: &str = "64E40C8E-E564-469C-8690-5C4E77C1B02C";
const TIMELINE: &str = "2F4C1849-1A5A-4F6C-A086-8DD445CBF94B";
const PARAMETER: &str = "7A6A3D31-BE74-4E19-9115-20642944C2E4";
const SKETCH: &str = "44A64366-4BD3-4B24-881A-F94C206E8F2D";
const SKETCH_FEATURE: &str = "8DA771B7-52ED-42FC-94E2-2353FE141373";
const PLANE: &str = "F47A46FB-DA27-4AFA-8A72-1B38FA596E23";
const POINT: &str = "C2CEDAE7-1716-47C1-B7B1-07B70081D0FB";
const LINE: &str = "DCA267ED-D615-4934-B64F-AD805E8003E2";
const CIRCLE: &str = "F0130424-8B7E-4092-93C9-1CA807482534";
const BODY: &str = "D3937028-C20C-4E65-B010-94AD418A5C20";
const BODY_CONTAINER: &str = "CD57BC48-50EC-47DC-975A-FB6DEA72F4DA";
const STREAMS: [&str; 2] = [
    "74CA4562-59F8-4C97-8AD1-F8297C21F9AA",
    "40DCC3F41D-E94F-B3B1-3E95-9B6ABE572C",
];

pub(super) const PLACEMENT: &str =
    "F3D component occurrences and body moves require a placed STEP export.";
const MAX_INDEX_ROWS: usize = 1_000_000;

/// Check placement-bearing record classes directly, including records that a
/// geometry codec might decline to project to its feature or assembly model.
pub(super) fn check_placements(bytes: &[u8]) -> Result<(), ImportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| invalid("Invalid normalized F3D archive."))?;
    let mut components = 0usize;
    let mut budget = MAX_INDEX_ROWS;
    for index in 0..archive.len() {
        let mut file = archive
            .by_index(index)
            .map_err(|_| invalid("Invalid F3D stream."))?;
        let name = file
            .name()
            .map_err(|_| invalid("Invalid F3D stream name."))?;
        if !is_design_meta(&name) {
            continue;
        }
        let mut meta = Vec::new();
        file.read_to_end(&mut meta).map_err(ImportError::Stage)?;
        components += segment_placement_count(&meta, &mut budget)?;
        if components > 1 {
            return Err(invalid(PLACEMENT));
        }
    }
    Ok(())
}

fn is_design_meta(name: &str) -> bool {
    let Some(folder) = name.strip_suffix("/MetaStream.dat") else {
        return false;
    };
    let leaf = folder.rsplit('/').next().unwrap_or(folder);
    ["Design", "DesignSegmentType"].iter().any(|marker| {
        leaf.rsplit_once(marker).is_some_and(|(prefix, suffix)| {
            (marker != &"Design" || prefix.is_empty())
                && prefix.bytes().all(|byte| byte.is_ascii_alphabetic())
                && !suffix.is_empty()
                && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
    })
}

pub(super) fn legacy(bytes: &[u8]) -> Result<super::Prepared, ImportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| invalid("Invalid normalized F3D archive."))?;
    let names = archive
        .file_names()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| invalid("Invalid F3D stream name."))?;
    let mut designs: Vec<_> = names
        .iter()
        .map(|name| name.as_ref())
        .filter(|name| is_design_meta(name))
        .collect();
    designs.sort_unstable_by_key(|&name| (!name.contains("[Active]/"), name));
    let meta_name = designs
        .first()
        .ok_or_else(|| invalid("F3D has no design segment."))?
        .to_string();
    let folder = meta_name.strip_suffix("/MetaStream.dat").unwrap();
    let prefix = folder
        .rsplit_once('/')
        .map_or(String::new(), |(prefix, _)| format!("{prefix}/"));
    let meta = read_member(&mut archive, &meta_name)?;
    let bulk = read_member(&mut archive, &format!("{folder}/BulkStream.dat"))?;
    let rows = records(&meta, &bulk)?;
    let bodies: Vec<_> = rows.iter().filter(|(_, row)| row.kind == BODY).collect();
    let [(body_id, body)] = bodies.as_slice() else {
        return Err(invalid("Legacy F3D requires one unambiguous body carrier."));
    };
    if !body_visible(body.data) {
        return Err(invalid(
            "No supported visible solid bodies were recovered from F3D.",
        ));
    }

    let containers: Vec<_> = rows
        .values()
        .filter(|row| row.kind == BODY_CONTAINER)
        .filter_map(|row| {
            let refs = references(row.data, &rows);
            refs.contains(body_id).then_some(refs)
        })
        .collect();
    let [refs] = containers.as_slice() else {
        return Err(invalid("Legacy F3D body has no unambiguous carrier."));
    };
    let streams: Vec<_> = refs
        .iter()
        .filter_map(|id| rows.get(id))
        .filter(|row| STREAMS.contains(&row.kind.as_str()))
        .filter_map(|row| stream_name(row.data))
        .collect();
    let [stream] = streams.as_slice() else {
        return Err(invalid("Legacy F3D body has no unambiguous stream name."));
    };
    let shape = read_member(&mut archive, &format!("{prefix}Breps.BlobParts/{stream}"))?;
    let step = super::legacy_brep::planar_step(&shape)?;

    let mut report = Report::default();
    let mut sketches = Vec::new();
    let mut parameters = Vec::new();
    for row in rows.values().filter(|row| row.kind == PARAMETER) {
        match parameter(row) {
            Ok(Some(parameter)) if parameters.len() < 100 => parameters.push(parameter),
            Ok(None) => {}
            _ => report.issue(&row.name, "Unsupported F3D parameter record."),
        }
    }
    let mut timeline_ids = BTreeSet::new();
    for row in rows.values().filter(|row| row.kind == TIMELINE) {
        let mut reader = row.members()?;
        reader.reference()?;
        let count = reader.count(4096)?;
        for _ in 0..count {
            let id = reader
                .reference()?
                .ok_or_else(|| invalid("Missing F3D timeline item."))?;
            if !timeline_ids.insert(id) {
                return Err(invalid("Duplicate F3D timeline item."));
            }
        }
        if !reader.0.is_empty() {
            return Err(invalid("Unsupported F3D timeline record."));
        }
    }
    let mut by_sketch = BTreeMap::<u64, Vec<&Row<'_>>>::new();
    for row in rows.values() {
        if let Some(owner) = owner_at_end(row.data, &rows) {
            by_sketch.entry(owner).or_default().push(row);
        }
    }
    for id in timeline_ids {
        report.source_features += 1;
        if let Some(row) = rows.get(&id) {
            let (name, suppressed) = feature_name(row);
            if suppressed {
                report.issue(&name, "Suppressed source history is not transferred.");
            } else if row.kind == SKETCH_FEATURE || row.kind == SKETCH {
                let resource_id = if row.kind == SKETCH {
                    Some(id)
                } else {
                    references(row.data, &rows)
                        .into_iter()
                        .find(|other| rows[other].kind == SKETCH)
                };
                let recovered = resource_id.and_then(|id| {
                    let curves = by_sketch.get(&id).map(Vec::as_slice).unwrap_or_default();
                    sketch(&rows[&id], curves, &rows).ok()
                });
                match recovered {
                    Some(mut sketch) if sketches.len() < 128 => {
                        sketch.name = name;
                        sketches.push(sketch);
                    }
                    _ => report.issue(&name, "Unsupported F3D sketch geometry or placement."),
                }
            } else {
                report.issue(
                    &name,
                    "Unsupported F3D timeline record. Exact body retained.",
                );
            }
        } else {
            report.issue("Timeline item", "The source record is missing.");
        }
    }
    Ok(super::Prepared {
        step,
        sketches,
        parameters,
        report,
        body_count: 1,
        cylinder: None,
    })
}

fn feature_name(row: &Row<'_>) -> (String, bool) {
    let data = row.data;
    for at in (4.max(data.len().saturating_sub(65_536))..data.len()).rev() {
        let mut reader = Reader(&data[at..]);
        let Ok(count @ 3..=40) = reader.u32() else {
            continue;
        };
        let Ok(kind) = reader.take(count as usize * 2) else {
            continue;
        };
        if !kind[0].is_ascii_uppercase()
            || !kind.chunks_exact(2).all(|pair| {
                pair[1] == 0 && (pair[0].is_ascii_alphabetic() || matches!(pair[0], b' ' | b'-'))
            })
        {
            continue;
        }
        let Ok(ordinal @ 1..=4096) = reader.u32() else {
            continue;
        };
        let state = u32::from_le_bytes(data[at - 4..at].try_into().unwrap());
        let kind: String = kind
            .chunks_exact(2)
            .map(|pair| char::from(pair[0]))
            .collect();
        let renamed = matches!(reader.u32(), Ok(0))
            .then(|| reader.wide(120).ok())
            .flatten()
            .filter(|name| !name.trim().is_empty());
        return (
            renamed.unwrap_or_else(|| {
                if row.name.is_empty() {
                    format!("{kind}{ordinal}")
                } else {
                    row.name.clone()
                }
            }),
            state == u32::MAX,
        );
    }
    (row.name.clone(), false)
}

fn read_member(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
) -> Result<Vec<u8>, ImportError> {
    let mut file = archive
        .by_name(name)
        .map_err(|_| invalid("A required F3D stream is missing."))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data).map_err(ImportError::Stage)?;
    Ok(data)
}

struct Row<'a> {
    kind: String,
    version: u32,
    name: String,
    data: &'a [u8],
    base: &'a [u8],
}

impl<'a> Row<'a> {
    fn members(&self) -> Result<Reader<'a>, ImportError> {
        let mut reader = Reader(self.data);
        if reader.u8()? != 0 {
            return Err(invalid("Unsupported F3D record prologue."));
        }
        match reader.u8()? {
            0 => {}
            1 => {
                let count = reader.count(64)?;
                for _ in 0..count {
                    reader.string(256)?;
                    if reader.string(256)? != "IntrinsicMetaTypeuint64" {
                        return Err(invalid("Unsupported F3D record property."));
                    }
                    reader.take(8)?;
                }
            }
            _ => return Err(invalid("Invalid F3D record prologue.")),
        }
        Ok(reader)
    }
}

fn records<'a>(meta: &[u8], bulk: &'a [u8]) -> Result<BTreeMap<u64, Row<'a>>, ImportError> {
    let mut reader = Reader(meta);
    read_header(&mut reader)?;
    let count = reader.count(MAX_INDEX_ROWS)?;
    let mut kinds = BTreeMap::new();
    let mut budget = MAX_INDEX_ROWS;
    for ordinal in 0..count {
        let guid = reader.string(64)?.to_ascii_uppercase();
        reader.string(64)?;
        let version = reader.u32()?;
        reader.string(256)?;
        let count = reader.count(MAX_INDEX_ROWS)?;
        charge(&mut budget, count)?;
        for _ in 0..count {
            let id = reader.u64()?;
            if kinds.insert(id, (ordinal, guid.clone(), version)).is_some() {
                return Err(invalid("Duplicate F3D record identity."));
            }
        }
    }
    let named = reader.count(MAX_INDEX_ROWS)?;
    reader.take(named * 8)?;
    let mut read_index = || -> Result<Vec<(u64, usize)>, ImportError> {
        let count = reader.count(MAX_INDEX_ROWS)?;
        charge(&mut budget, count)?;
        (0..count)
            .map(|_| Ok((reader.u64()?, reader.position()?)))
            .collect()
    };
    let mut primary = read_index()?;
    let secondary: BTreeMap<_, _> = read_index()?.into_iter().collect();
    primary.sort_unstable_by_key(|row| row.1);
    let mut records = BTreeMap::new();
    for (index, &(id, start)) in primary.iter().enumerate() {
        let end = primary.get(index + 1).map_or(bulk.len(), |row| row.1);
        let (tag, kind, version) = kinds
            .remove(&id)
            .ok_or_else(|| invalid("Missing F3D record type."))?;
        let bound = secondary.get(&id).copied().unwrap_or(end);
        if start >= bound || bound > end {
            return Err(invalid("Invalid F3D derived record boundary."));
        }
        let mut frame = Reader(
            bulk.get(start..bound)
                .ok_or_else(|| invalid("Invalid F3D record extent."))?,
        );
        let (actual, name) = frame_header(&mut frame, id)?;
        if actual != tag + 256 {
            return Err(invalid("F3D record class tag disagrees with its type."));
        }
        let mut base = Reader(
            bulk.get(bound..end)
                .ok_or_else(|| invalid("Invalid F3D base record extent."))?,
        );
        if !base.0.is_empty() {
            frame_header(&mut base, id)?;
        }
        if records
            .insert(
                id,
                Row {
                    kind,
                    version,
                    name,
                    data: frame.0,
                    base: base.0,
                },
            )
            .is_some()
        {
            return Err(invalid("Duplicate F3D record index."));
        }
    }
    Ok(records)
}

fn frame_header(reader: &mut Reader<'_>, expected: u64) -> Result<(usize, String), ImportError> {
    let tag = reader
        .string(8)?
        .parse()
        .map_err(|_| invalid("Invalid F3D record tag."))?;
    if reader.u64()? != expected {
        return Err(invalid("F3D record identifier disagrees with its index."));
    }
    Ok((tag, reader.string(4096)?.to_owned()))
}

fn body_visible(data: &[u8]) -> bool {
    let extent = data.len().min(4096);
    for at in 0..extent {
        if at != 10 && data.get(at.wrapping_sub(2)..at) != Some(&[0xf0, 0xbf]) {
            continue;
        }
        let mut reader = Reader(&data[at..]);
        let result = (|| {
            let index = reader.count(4096)?;
            let count = reader.count(8)?;
            reader.take(count + 3)?;
            Ok::<_, ImportError>((index, reader.u8()?, reader.u8()?))
        })();
        if let Ok((1..=4096, 0, 1)) = result {
            return matches!(reader.u8(), Ok(1));
        }
    }
    false
}

fn reference_prefix(data: &[u8], rows: &BTreeMap<u64, Row<'_>>) -> Option<u64> {
    if data.first() != Some(&1) {
        return None;
    }
    let mut reader = Reader(data);
    let id = reader.reference().ok().flatten()?;
    rows.contains_key(&id).then_some(id)
}

fn references(data: &[u8], rows: &BTreeMap<u64, Row<'_>>) -> BTreeSet<u64> {
    (0..data.len().min(1_000_000))
        .filter_map(|start| reference_prefix(&data[start..], rows))
        .collect()
}

fn owner_at_end(data: &[u8], rows: &BTreeMap<u64, Row<'_>>) -> Option<u64> {
    [11, 51].into_iter().find_map(|width| {
        let data = data.get(data.len().checked_sub(width)?..)?;
        let id = reference_prefix(data, rows)?;
        (rows.get(&id)?.kind == SKETCH).then_some(id)
    })
}

fn stream_name(data: &[u8]) -> Option<String> {
    for start in 0..data.len().min(1_000_000) {
        if !data[start..].starts_with(b"B\0R\0E\0P\0.\0") {
            continue;
        }
        let name: String = data[start..]
            .chunks_exact(2)
            .take(47)
            .take_while(|pair| pair[1] == 0 && pair[0].is_ascii_graphic())
            .map(|pair| char::from(pair[0]))
            .collect();
        let Some(stem) = name.strip_prefix("BREP.").and_then(|stem| {
            stem.strip_suffix(".smb")
                .or_else(|| stem.strip_suffix(".smbh"))
        }) else {
            continue;
        };
        if stem.len() == 36
            && stem.bytes().enumerate().all(|(index, byte)| {
                if [8, 13, 18, 23].contains(&index) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            })
        {
            return Some(name);
        }
    }
    None
}

fn parameter(row: &Row<'_>) -> Result<Option<Parameter>, ImportError> {
    if !matches!(row.version, 5 | 6 | 7 | 9) {
        return Err(invalid("Unsupported F3D parameter version."));
    }
    let mut reader = row.members()?;
    reader.u8()?;
    if row.version >= 9 {
        reader.u32()?;
    }
    if row.version >= 6 {
        reader.u32()?;
    }
    reader.wide(4096)?;
    if row.version >= 7 {
        reader.u8()?;
    }
    reader.u32()?;
    let owner = reader.reference()?;
    reader.wide(4096)?;
    let text = row.version >= 7 && reader.u32()? == 1;
    let flags = reader.take(if row.version >= 9 { 6 } else { 5 })?;
    let user = flags[4] == 1;
    reader.wide(4096)?;
    if row.version >= 7 {
        reader.wide(4096)?;
    }
    let unit = reader.wide(64)?.to_ascii_lowercase();
    let name = reader.wide(256)?;
    let value = reader.f64()?;
    reader.u8()?;
    reader.reference()?;
    if !reader.0.is_empty() {
        return Err(invalid("Unsupported F3D parameter payload."));
    }
    if !user || owner.is_some() {
        return Ok(None);
    }
    let (value, unit) = match unit.as_str() {
        "mm" | "cm" | "m" | "in" | "inch" | "ft" | "um" => (value * 10., "mm"),
        "deg" | "rad" => (value, "rad"),
        "" => (value, ""),
        _ => return Err(invalid("Unsupported F3D parameter unit.")),
    };
    if text {
        return Err(invalid("Unsupported F3D text parameter."));
    }
    Ok(Some(Parameter { name, value, unit }))
}

fn sketch(
    row: &Row<'_>,
    members: &[&Row<'_>],
    rows: &BTreeMap<u64, Row<'_>>,
) -> Result<Sketch, ImportError> {
    for placement in references(row.base, rows)
        .into_iter()
        .filter_map(|id| rows.get(&id))
        .filter(|r| r.kind == PLANE)
    {
        let mut reader = Reader(placement.data);
        if reader.take(2)? != [0, 0] {
            return Err(invalid("Unsupported F3D sketch placement."));
        }
        if reader.u8()? != 1 {
            for expected in [
                1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
            ] {
                if (reader.f64()? - expected).abs() >= 1e-8 {
                    return Err(invalid("Unsupported transformed F3D sketch."));
                }
            }
        }
    }
    let mut curves = Vec::new();
    for member in members {
        if member.kind == POINT {
            continue;
        }
        let curve = sketch_curve(member, rows)?;
        curves.push(curve);
    }
    if curves.is_empty() || curves.len() > 1662 {
        return Err(invalid(
            "F3D sketch has no supported curves or exceeds the curve limit.",
        ));
    }
    Ok(Sketch {
        name: row.name.clone(),
        curves,
    })
}

fn sketch_curve(row: &Row<'_>, rows: &BTreeMap<u64, Row<'_>>) -> Result<Curve, ImportError> {
    let mut reader = row.members()?;
    if reference_prefix(reader.0, rows).is_some() {
        reader.reference()?;
    }
    let point = reader.vec3()?;
    let vector = reader.vec3()?;
    reader.vec3()?;
    let (curve, flags) = if row.kind == CIRCLE && row.version == 0 {
        let radius = reader.f64()?;
        let begin = reader.f64()?;
        let end = reader.f64()?;
        reader.reference()?;
        if point[2].abs() >= 1e-8
            || (vector[2].abs() - 1.).abs() >= 1e-8
            || ((end - begin).abs() - std::f64::consts::TAU).abs() >= 1e-8
            || radius <= 0.
        {
            return Err(invalid("Unsupported F3D circular sketch geometry."));
        }
        (
            Curve::Circle {
                center: [point[0] * 10., point[1] * 10.],
                radius: radius * 10.,
            },
            [(51, 2), (54, 8), (58, 8)],
        )
    } else if row.kind == LINE && matches!(row.version, 1 | 2) {
        if reference_prefix(reader.0, rows)
            .and_then(|id| rows.get(&id))
            .is_none_or(|r| r.kind != POINT)
        {
            reader.vec3()?;
        }
        reader.reference()?;
        reader.reference()?;
        if point[2].abs() >= 1e-8 || (point[2] + vector[2]).abs() >= 1e-8 {
            return Err(invalid("Nonplanar F3D line."));
        }
        (
            Curve::Line {
                start: [point[0] * 10., point[1] * 10.],
                end: [(point[0] + vector[0]) * 10., (point[1] + vector[1]) * 10.],
            },
            [(49, 0), (52, 6), (56, 6)],
        )
    } else {
        return Err(invalid("Unsupported F3D sketch curve."));
    };
    let tail_length = if reader.0.len() > 80 {
        reader.0.len() - 40
    } else {
        reader.0.len()
    };
    if flags
        .iter()
        .any(|&(length, at)| tail_length == length && reader.0.get(at) == Some(&1))
    {
        return Err(invalid("F3D construction geometry is unsupported."));
    }
    Ok(curve)
}

fn read_header(reader: &mut Reader<'_>) -> Result<(), ImportError> {
    reader.string(256)?;
    reader.take(4)?;
    let asset_chars = reader.count(256)?;
    reader.take(asset_chars * 2)?;
    let serializer = reader.u32()?;
    reader.take(if serializer == 1234 { 12 } else { 4 })?;
    reader.string(256)?;
    reader.string(256)?;
    reader.take(8)?;
    Ok(())
}

fn segment_placement_count(bytes: &[u8], budget: &mut usize) -> Result<usize, ImportError> {
    let mut reader = Reader(bytes);
    read_header(&mut reader)?;
    let types = reader.count(MAX_INDEX_ROWS)?;
    charge(budget, types)?;
    let mut components = 0;
    for _ in 0..types {
        let guid = reader.string(64)?;
        reader.string(64)?;
        reader.u32()?;
        reader.string(256)?;
        let count = reader.count(MAX_INDEX_ROWS)?;
        charge(budget, count)?;
        reader.take(count * 8)?;
        if count == 0 {
            continue;
        }
        if [OCCURRENCE, BODY_TO_COMPONENT, CUT_PASTE_BODIES, MOVE]
            .iter()
            .any(|kind| guid.eq_ignore_ascii_case(kind))
        {
            return Err(invalid(PLACEMENT));
        }
        if guid.eq_ignore_ascii_case(COMPONENT) {
            components += count;
        }
    }
    let named = reader.count(MAX_INDEX_ROWS)?;
    charge(budget, named)?;
    reader.take(named * 8)?;
    for _ in 0..2 {
        let indexed = reader.count(MAX_INDEX_ROWS)?;
        charge(budget, indexed)?;
        reader.take(indexed * 16)?;
    }
    Ok(components)
}

fn invalid(message: &'static str) -> ImportError {
    ImportError::InvalidSource(message)
}

fn charge(budget: &mut usize, count: usize) -> Result<(), ImportError> {
    *budget = budget
        .checked_sub(count)
        .ok_or(ImportError::ComplexityLimit(
            "F3D record index exceeds its work budget.",
        ))?;
    Ok(())
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], ImportError> {
        let (data, rest) = self
            .0
            .split_at_checked(length)
            .ok_or_else(|| invalid("Truncated F3D design index."))?;
        self.0 = rest;
        Ok(data)
    }

    fn u32(&mut self) -> Result<u32, ImportError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u8(&mut self) -> Result<u8, ImportError> {
        Ok(self.take(1)?[0])
    }

    fn u64(&mut self) -> Result<u64, ImportError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn position(&mut self) -> Result<usize, ImportError> {
        usize::try_from(self.u64()?).map_err(|_| invalid("F3D record offset is too large."))
    }

    fn f64(&mut self) -> Result<f64, ImportError> {
        let value = f64::from_le_bytes(self.take(8)?.try_into().unwrap());
        if !value.is_finite() {
            return Err(invalid("Non-finite F3D scalar."));
        }
        Ok(value)
    }

    fn vec3(&mut self) -> Result<[f64; 3], ImportError> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }

    fn wide(&mut self, maximum: usize) -> Result<String, ImportError> {
        let count = self.count(maximum)?;
        let bytes = self.take(count * 2)?;
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|part| u16::from_le_bytes(part.try_into().unwrap()))
                .collect::<Vec<_>>(),
        )
        .map_err(|_| invalid("Invalid F3D UTF-16 string."))
    }

    fn reference(&mut self) -> Result<Option<u64>, ImportError> {
        match self.u8()? {
            0 => Ok(None),
            1 => {
                let id = self.u64()?;
                if self.0.starts_with(&[36, 0, 0, 0]) {
                    self.string(36)?;
                }
                if self.take(2)? == [0, 0] {
                    Ok(Some(id))
                } else {
                    Err(invalid("Unsupported nonlocal F3D reference."))
                }
            }
            _ => Err(invalid("Invalid F3D record reference.")),
        }
    }

    fn count(&mut self, maximum: usize) -> Result<usize, ImportError> {
        let count = self.u32()? as usize;
        if count > maximum {
            return Err(ImportError::ComplexityLimit(
                "F3D design index exceeds a record limit.",
            ));
        }
        Ok(count)
    }

    fn string(&mut self, maximum: usize) -> Result<&'a str, ImportError> {
        let length = self.count(maximum)?;
        std::str::from_utf8(self.take(length)?)
            .map_err(|_| invalid("Invalid F3D design-index text."))
    }
}
