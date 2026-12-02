// SPDX-License-Identifier: GPL-3.0-or-later
// The ASM record walk follows Extrudo c05d910395f514f4810d3fc76504ce6bb1c73da8.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::ImportError;

type Point = [f64; 3];
type Edge = (usize, usize, usize);

#[derive(Clone, Copy)]
struct WrittenEdge {
    step_id: usize,
    start: (Point, usize),
    end: (Point, usize),
}

struct Record<'a> {
    name: &'a str,
    pointers: Vec<usize>,
    sense: Option<bool>,
    vectors: Vec<Point>,
}

fn invalid() -> ImportError {
    ImportError::InvalidSource("The legacy F3D B-rep contains unsupported or invalid topology.")
}

fn take<'a>(input: &mut &'a [u8], length: usize) -> Result<&'a [u8], ImportError> {
    let (result, rest) = input.split_at_checked(length).ok_or_else(invalid)?;
    *input = rest;
    Ok(result)
}

fn byte(input: &mut &[u8]) -> Result<u8, ImportError> {
    Ok(take(input, 1)?[0])
}

fn read_records(mut input: &[u8]) -> Result<Vec<Record<'_>>, ImportError> {
    let maximum = (input.len() / 4).min(1_000_000);
    let width = match take(&mut input, 15)? {
        b"ASM BinaryFile4" => 4,
        b"ASM BinaryFile8" => 8,
        _ => return Err(invalid()),
    };
    take(&mut input, width * 4)?;
    for _ in 0..6 {
        let length = match byte(&mut input)? {
            6 => 8,
            7 => usize::from(byte(&mut input)?),
            _ => return Err(invalid()),
        };
        take(&mut input, length)?;
    }
    let mut records = Vec::new();
    let mut budget = maximum;
    while !input.is_empty() {
        budget = budget.checked_sub(1).ok_or_else(invalid)?;
        if byte(&mut input)? != 0x0d {
            return Err(invalid());
        }
        let length = usize::from(byte(&mut input)?);
        let name = std::str::from_utf8(take(&mut input, length)?).map_err(|_| invalid())?;
        if name == "End-of-ASM-data" || name == "Begin-of-ASM-History-Data" {
            break;
        }
        let mut record = Record {
            name,
            pointers: Vec::new(),
            sense: None,
            vectors: Vec::new(),
        };
        loop {
            let tag = byte(&mut input)?;
            if tag == 0x11 {
                break;
            }
            budget = budget.checked_sub(1).ok_or_else(invalid)?;
            match tag {
                0x0c => {
                    let value = take(&mut input, width)?;
                    let value = if width == 4 {
                        i64::from(i32::from_le_bytes(value.try_into().unwrap()))
                    } else {
                        i64::from_le_bytes(value.try_into().unwrap())
                    };
                    if value >= 0 {
                        record
                            .pointers
                            .push(usize::try_from(value).map_err(|_| invalid())?);
                    }
                }
                10 | 11 => {
                    record.sense.get_or_insert(tag == 10);
                }
                19 | 20 => {
                    let bytes = take(&mut input, 24)?;
                    let point = std::array::from_fn(|i| {
                        f64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap())
                    });
                    if !point
                        .iter()
                        .all(|coordinate| coordinate.is_finite() && coordinate.abs() <= 1e7)
                    {
                        return Err(invalid());
                    }
                    record.vectors.push(point);
                }
                2..=6 | 7..=9 | 18 | 21..=23 => {
                    let size = match tag {
                        2 => 1,
                        3 => 2,
                        4 | 21 | 23 => width,
                        5 => 4,
                        6 => 8,
                        7 => usize::from(byte(&mut input)?),
                        8 => usize::from(u16::from_le_bytes(
                            take(&mut input, 2)?.try_into().unwrap(),
                        )),
                        9 | 18 => usize::try_from(u64::from_le_bytes(
                            take(&mut input, 8)?.try_into().unwrap(),
                        ))
                        .map_err(|_| invalid())?,
                        22 => 16,
                        _ => unreachable!(),
                    };
                    take(&mut input, size)?;
                }
                _ => return Err(invalid()),
            }
        }
        records.push(record);
    }
    Ok(records)
}

struct Topology<'a>(Vec<Record<'a>>);

impl Topology<'_> {
    fn references(&self, record: usize, class: &str) -> impl Iterator<Item = usize> + '_ {
        let class = class.to_owned();
        self.0[record]
            .pointers
            .iter()
            .copied()
            .filter(move |&index| self.0.get(index).is_some_and(|entry| entry.name == class))
    }

    fn one(&self, record: usize, class: &str) -> Result<usize, ImportError> {
        let mut matches = self.references(record, class);
        let first = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some() {
            return Err(invalid());
        }
        Ok(first)
    }

    fn vector(&self, record: usize, index: usize) -> Result<Point, ImportError> {
        self.0[record]
            .vectors
            .get(index)
            .copied()
            .ok_or_else(invalid)
    }

    fn edge(&self, id: usize) -> Result<Edge, ImportError> {
        let vertices: Vec<_> = self.references(id, "vertex").collect();
        let [a, b] = vertices.as_slice() else {
            return Err(invalid());
        };
        let base = self.one(id, "straight-curve")?;
        Ok((*a, *b, base))
    }
}

/// Recover a single visible, straight-edged planar solid from the minimal
/// legacy ASM carrier. Polygonal faces become exact STEP planes and lines.
pub(super) fn planar_step(bytes: &[u8]) -> Result<Vec<u8>, ImportError> {
    let topology = Topology(read_records(bytes)?);
    let bodies: Vec<_> = topology
        .0
        .iter()
        .enumerate()
        .filter_map(|(id, record)| (record.name == "body").then_some(id))
        .collect();
    let [body] = bodies.as_slice() else {
        return Err(invalid());
    };
    let lump = topology.one(*body, "lump")?;
    let shell = topology.one(lump, "shell")?;
    if topology.references(shell, "shell").next().is_some()
        || topology.0[*body].pointers.iter().any(|&pointer| {
            topology
                .0
                .get(pointer)
                .is_some_and(|record| record.name == "transform")
        })
    {
        return Err(invalid());
    }

    let mut step = Step::new();
    let mut faces = Vec::new();
    let mut edges = BTreeMap::new();
    let mut vertices = BTreeMap::new();
    let mut seen_faces = BTreeSet::new();
    let mut seen_loops = BTreeSet::new();
    let mut seen_coedges = BTreeSet::new();
    let mut incidence = BTreeMap::<usize, (usize, i32)>::new();
    let mut face = Some(topology.one(shell, "face")?);
    while let Some(id) = face {
        if !seen_faces.insert(id) || faces.len() >= 16_384 {
            return Err(invalid());
        }
        let plane = topology.one(id, "plane-surface")?;
        let origin = topology.vector(plane, 0)?;
        let normal = topology.vector(plane, 1)?;
        let x = if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let dot = normal.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
        let reference = std::array::from_fn(|i| x[i] - dot * normal[i]);
        let axis = step.axis(origin, normal, reference);
        let plane = step.add(format_args!("PLANE('',#{axis})"));
        let mut bounds = Vec::new();
        let face_forward = topology.0[id].sense.unwrap_or(true);
        let mut loop_id = Some(topology.one(id, "loop")?);
        while let Some(lid) = loop_id {
            if !seen_loops.insert(lid) {
                return Err(invalid());
            }
            let first = topology.one(lid, "coedge")?;
            let mut used = BTreeSet::new();
            let mut loop_edges = Vec::new();
            let mut current = first;
            loop {
                if !used.insert(current)
                    || seen_coedges.len() >= 65_536
                    || !seen_coedges.insert(current)
                {
                    return Err(invalid());
                }
                let coedge = topology.one(current, "edge")?;
                let edge = if let Some(record) = edges.get(&coedge) {
                    *record
                } else {
                    let (a, b, curve) = topology.edge(coedge)?;
                    let mut make_vertex = |vertex| -> Result<_, ImportError> {
                        let point = topology.vector(topology.one(vertex, "point")?, 0)?;
                        let key = point.map(|axis| (axis * 1.0e8).round() as i64);
                        let reference = *vertices.entry(key).or_insert_with(|| {
                            let point = step.point(point);
                            step.add(format_args!("VERTEX_POINT('',#{point})"))
                        });
                        Ok((point, reference))
                    };
                    let (start, a) = make_vertex(a)?;
                    let (end, b) = make_vertex(b)?;
                    if a == b {
                        return Err(invalid());
                    }
                    let direction = topology.vector(curve, 1)?;
                    let forward = (0..3)
                        .map(|i| (end[i] - start[i]) * direction[i])
                        .sum::<f64>()
                        > 0.0;
                    let origin = step.point(topology.vector(curve, 0)?);
                    let direction = step.direction(direction);
                    let vector = step.add(format_args!("VECTOR('',#{direction},1.0)"));
                    let line = step.add(format_args!("LINE('',#{origin},#{vector})"));
                    let edge = WrittenEdge {
                        step_id: step.add(format_args!(
                            "EDGE_CURVE('',#{a},#{b},#{line},{})",
                            sense(forward)
                        )),
                        start: (start, a),
                        end: (end, b),
                    };
                    edges.insert(coedge, edge);
                    edge
                };
                loop_edges.push(edge);
                current = topology
                    .references(current, "coedge")
                    .next()
                    .ok_or_else(invalid)?;
                if current == first {
                    break;
                }
            }
            let mut oriented = connected_loop(&loop_edges, true)
                .or_else(|| connected_loop(&loop_edges, false))
                .ok_or_else(invalid)?;
            let signed_area = oriented
                .iter()
                .map(|(edge, forward)| {
                    let (a, b) = if *forward {
                        (edge.start.0, edge.end.0)
                    } else {
                        (edge.end.0, edge.start.0)
                    };
                    let a = std::array::from_fn::<_, 3, _>(|index| a[index] - origin[index]);
                    let b = std::array::from_fn::<_, 3, _>(|index| b[index] - origin[index]);
                    normal[0] * (a[1] * b[2] - a[2] * b[1])
                        + normal[1] * (a[2] * b[0] - a[0] * b[2])
                        + normal[2] * (a[0] * b[1] - a[1] * b[0])
                })
                .sum::<f64>();
            if signed_area.abs() <= 1e-14 {
                return Err(invalid());
            }
            let outer = bounds.is_empty();
            let reverse = (signed_area > 0.) != (face_forward == outer);
            if reverse {
                oriented.reverse();
            }
            let oriented: Vec<_> = oriented
                .into_iter()
                .map(|(edge, forward)| {
                    let forward = forward != reverse;
                    let (count, balance) = incidence.entry(edge.step_id).or_default();
                    *count += 1;
                    *balance += if forward { 1 } else { -1 };
                    step.add(format_args!(
                        "ORIENTED_EDGE('',*,*,#{},{})",
                        edge.step_id,
                        sense(forward)
                    ))
                })
                .collect();
            let loop_ref = step.add(format_args!("EDGE_LOOP('',({}))", references(&oriented)));
            let bound = if bounds.is_empty() {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            bounds.push(step.add(format_args!("{bound}('',#{loop_ref},.T.)")));
            loop_id = topology.references(lid, "loop").next();
        }
        let forward = sense(face_forward);
        faces.push(step.add(format_args!(
            "ADVANCED_FACE('',({}),#{plane},{forward})",
            references(&bounds)
        )));
        face = topology.references(id, "face").next();
    }
    if faces.len() < 4
        || incidence
            .values()
            .any(|&(count, balance)| (count, balance) != (2, 0))
    {
        return Err(invalid());
    }
    let shell = step.add(format_args!("CLOSED_SHELL('',({}))", references(&faces)));
    let solid = step.add(format_args!("MANIFOLD_SOLID_BREP('F3D body',#{shell})"));
    Ok(step.finish(solid))
}

fn connected_loop(edges: &[WrittenEdge], forward: bool) -> Option<Vec<(WrittenEdge, bool)>> {
    let (&first, remaining) = edges.split_first()?;
    let (begin, mut previous) = if forward {
        (first.start.1, first.end.1)
    } else {
        (first.end.1, first.start.1)
    };
    let mut result = vec![(first, forward)];
    for &edge in remaining {
        let edge_forward = edge.start.1 == previous;
        if !edge_forward && edge.end.1 != previous {
            return None;
        }
        previous = if edge_forward {
            edge.end.1
        } else {
            edge.start.1
        };
        result.push((edge, edge_forward));
    }
    (previous == begin && result.len() >= 3).then_some(result)
}

fn sense(value: bool) -> &'static str {
    if value { ".T." } else { ".F." }
}

fn references(items: &[usize]) -> String {
    items
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",")
}

struct Step {
    data: String,
    next: usize,
}

impl Step {
    fn new() -> Self {
        let data = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('F3D recovery'),'2;1');\nFILE_NAME('F3D body','1970-01-01T00:00:00',(''),(''),'VibeShape','VibeShape','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n\
            #1=APPLICATION_CONTEXT('automotive design');\n\
            #2=PRODUCT_CONTEXT('',#1,'mechanical');\n\
            #3=PRODUCT('F3D','F3D body','',(#2));\n\
            #4=PRODUCT_DEFINITION_FORMATION('','',#3);\n\
            #5=PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design');\n\
            #6=PRODUCT_DEFINITION('design','',#4,#5);\n\
            #7=PRODUCT_DEFINITION_SHAPE('','',#6);\n\
            #8=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));\n\
            #9=(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.));\n\
            #10=(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT());\n\
            #11=UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#8,'distance_accuracy_value','');\n\
            #12=(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#11)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#8,#9,#10)) REPRESENTATION_CONTEXT('',''));\n";
        Self {
            data: data.into(),
            next: 12,
        }
    }

    fn add(&mut self, entity: std::fmt::Arguments<'_>) -> usize {
        self.next += 1;
        writeln!(self.data, "#{}={entity};", self.next).expect("String writes are infallible");
        self.next
    }

    fn point(&mut self, point: Point) -> usize {
        let [x, y, z] = point.map(|axis| axis * 10.0);
        self.add(format_args!(
            "CARTESIAN_POINT('',({x:.14E},{y:.14E},{z:.14E}))"
        ))
    }

    fn direction(&mut self, [x, y, z]: Point) -> usize {
        self.add(format_args!("DIRECTION('',({x:.14E},{y:.14E},{z:.14E}))"))
    }

    fn axis(&mut self, point: Point, normal: Point, reference: Point) -> usize {
        let origin = self.point(point);
        let z = self.direction(normal);
        let x = self.direction(reference);
        self.add(format_args!("AXIS2_PLACEMENT_3D('',#{origin},#{z},#{x})"))
    }

    fn finish(mut self, body: usize) -> Vec<u8> {
        let axis = self.axis([0.; 3], [0., 0., 1.], [1., 0., 0.]);
        let representation = self.add(format_args!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{body},#{axis}),#12)"
        ));
        self.add(format_args!(
            "SHAPE_DEFINITION_REPRESENTATION(#7,#{representation})"
        ));
        self.data.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        self.data.into_bytes()
    }
}
