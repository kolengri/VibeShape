use std::collections::BTreeSet;

use solidcore_record::{
    Plane, Vec2, Vec3,
    brep::{Curve, Loop},
};
use solidcraft_engine::{
    doc::{ModelState, construct::ConstructGeom},
    geom::{PlaneGeom, Vec2Geom, Vec3Geom},
    kernel::Body,
    sketch::CurveKind,
};

use super::{
    Axis, Fdm, FdmVariant, WebStopPlane,
    geometry::{self, err, extrude, polygon},
};
use crate::Error;

const EDGE_TOLERANCE: f64 = 1e-6;
const MAX_EXTENSION: f64 = 1_000.0;

pub(super) fn tools(input: &Fdm, model: &ModelState) -> Result<Vec<Body>, Error> {
    let FdmVariant::Web {
        sketch,
        lines,
        thickness,
        depth,
        reverse,
        rib,
        extend_to_walls,
        stop_plane,
    } = &input.variant
    else {
        return Err(err("Expected a web or rib"));
    };
    geometry::fdm_positive(&[*thickness, *depth])?;
    if *rib && (*extend_to_walls || stop_plane.is_some()) {
        return Err(err(
            "Only a Web can stop at a plane or extend to cavity walls",
        ));
    }
    let mut ids = BTreeSet::new();
    if !(1..=64).contains(&lines.len()) || lines.iter().any(|id| !ids.insert(id)) {
        return Err(err("Select 1 to 64 distinct straight sketch lines"));
    }
    let solved = model
        .sketch(*sketch)
        .ok_or_else(|| err("The reinforcement sketch is unavailable at this step"))?;
    let frame = solved.plane;
    let direction = if *reverse { -1.0 } else { 1.0 };
    let depth = match stop_plane {
        None => direction * depth,
        Some(stop) => {
            let (origin, normal) = plane(model, stop)?;
            if frame.normal().dot(normal).abs() < 1.0 - 1e-8 {
                return Err(err("The Web stop plane must run parallel to its sketch"));
            }
            let distance = (origin - frame.origin).dot(frame.normal());
            if !(EDGE_TOLERANCE..=MAX_EXTENSION).contains(&(distance * direction)) {
                return Err(err(
                    "The Web stop plane is outside the chosen extrusion direction or reach",
                ));
            }
            distance
        }
    };
    let walls = if *extend_to_walls {
        let target = input
            .target
            .as_deref()
            .ok_or_else(|| err("Select the Web's exact target"))?;
        let body = super::target(model, target)?;
        rectangles(body, &frame)?
    } else {
        Vec::new()
    };

    let mut shapes = Vec::new();
    for id in lines {
        let (mut a, mut b) = line(solved, id)?;
        let tangent = (b - a)
            .normalized()
            .ok_or_else(|| err("The reinforcement line is too short"))?;
        let side = Vec2::new(-tangent.y, tangent.x);
        if *extend_to_walls {
            let half = *thickness / 2.0;
            a = a - tangent * extension(&walls, &frame, a, -tangent, side * half, depth)?;
            b = b + tangent * extension(&walls, &frame, b, tangent, side * half, depth)?;
        }
        let (outline, start, end) = if *rib {
            let tip = b + side * depth;
            (
                vec![[a.x, a.y], [b.x, b.y], [tip.x, tip.y]],
                -thickness / 2.0,
                thickness / 2.0,
            )
        } else {
            let offset = side * (*thickness / 2.0);
            let shape =
                [a - offset, b - offset, b + offset, a + offset].map(|point| [point.x, point.y]);
            (shape.to_vec(), depth.min(0.0), depth.max(0.0))
        };
        shapes.push(extrude(frame, polygon(outline), start, end)?);
    }
    Ok(shapes)
}

pub(super) fn plane(model: &ModelState, plane: &WebStopPlane) -> Result<(Vec3, Vec3), Error> {
    match plane {
        WebStopPlane::Origin(axis) => {
            let normal = match axis {
                Axis::X => Vec3::X,
                Axis::Y => Vec3::Y,
                Axis::Z => Vec3::Z,
            };
            Ok((Vec3::ZERO, normal))
        }
        WebStopPlane::Datum(id) => {
            let datum = model
                .construct
                .iter()
                .find(|datum| datum.feature == *id)
                .and_then(|datum| {
                    if let ConstructGeom::Plane(plane) = datum.geom {
                        Some(plane)
                    } else {
                        None
                    }
                })
                .ok_or_else(|| err("The Web stop datum is unavailable"))?;
            Ok((datum.origin, datum.normal()))
        }
        WebStopPlane::Explicit { point, normal } => {
            if point.iter().any(|n| !(-100_000.0..=100_000.0).contains(n))
                || normal.iter().any(|n| !n.is_finite() || n.abs() > 1e8)
            {
                return Err(err("The Web stop plane is out of bounds"));
            }
            let normal = Vec3::from(*normal)
                .normalized()
                .ok_or_else(|| err("The stop plane needs a nonzero normal"))?;
            Ok((Vec3::from(*point), normal))
        }
    }
}

pub(super) fn is_line(curve: &solidcraft_engine::sketch::Curve) -> bool {
    !curve.construction && !curve.centerline && matches!(curve.kind, CurveKind::Line { .. })
}

pub(super) fn line(
    solved: &solidcraft_engine::doc::SolvedSketch,
    id: &str,
) -> Result<(Vec2, Vec2), Error> {
    let invalid = || {
        err(format!(
            "Reinforcement line {id} is missing, construction, or invalid"
        ))
    };
    let curve = solved
        .sketch
        .curves
        .iter()
        .find(|curve| curve.id == id && is_line(curve))
        .ok_or_else(invalid)?;
    let CurveKind::Line { a, b } = curve.kind else {
        return Err(invalid());
    };
    let a = solved.sketch.point(a).ok_or_else(invalid)?;
    let b = solved.sketch.point(b).ok_or_else(invalid)?;
    if (b - a).len() <= EDGE_TOLERANCE {
        return Err(invalid());
    }
    Ok((a, b))
}

#[derive(Clone, Copy)]
struct Wall {
    origin: Vec3,
    normal: Vec3,
    sides: [Vec3; 2],
    spans: [f64; 2],
}

fn rectangles(body: &Body, frame: &Plane) -> Result<Vec<Wall>, Error> {
    let record = body.record();
    if record.faces.len() > 256 {
        return Err(err("Web wall extension supports up to 256 planar faces"));
    }
    let incompatible = || err("Web wall extension requires finite rectangular planar cavity walls");
    let mut walls = Vec::new();
    for (index, face) in record.faces.iter().enumerate() {
        let normal = body.planar_face(index).ok_or_else(incompatible)?.normal();
        if normal.dot(frame.normal()).abs() > 1e-8 {
            continue;
        }
        let [Loop::Edges { edges }] = face.loops.as_slice() else {
            return Err(incompatible());
        };
        if edges.len() != 4 {
            return Err(incompatible());
        }
        let mut points: Vec<Vec3> = Vec::new();
        for edge in edges {
            let edge = &record.edges[edge.edge as usize];
            if !matches!(edge.curve, Curve::Line { .. }) {
                return Err(incompatible());
            }
            for vertex in edge.vertices {
                let point = Vec3::from(record.vertices[vertex as usize].point);
                if points
                    .iter()
                    .all(|other| (point - *other).len() > EDGE_TOLERANCE)
                {
                    points.push(point);
                }
            }
        }
        if points.len() != 4 {
            return Err(incompatible());
        }
        let origin = points[0];
        let mut vectors = points[1..]
            .iter()
            .map(|point| *point - origin)
            .collect::<Vec<_>>();
        vectors.sort_by(|a, b| a.len2().total_cmp(&b.len2()));
        let span = [vectors[0].len(), vectors[1].len()];
        if span[0] <= EDGE_TOLERANCE
            || span[1] <= EDGE_TOLERANCE
            || vectors[0].dot(vectors[1]).abs() > 1e-7 * span[0] * span[1]
            || (vectors[0] + vectors[1] - vectors[2]).len() > EDGE_TOLERANCE
        {
            return Err(incompatible());
        }
        walls.push(Wall {
            origin,
            normal,
            sides: [vectors[0] / span[0], vectors[1] / span[1]],
            spans: span,
        });
    }
    Ok(walls)
}

fn extension(
    walls: &[Wall],
    frame: &Plane,
    endpoint: Vec2,
    direction: Vec2,
    across: Vec2,
    depth: f64,
) -> Result<f64, Error> {
    let normal = frame.normal();
    let on_plane = |v: Vec2| frame.x * v.x + frame.y * v.y;
    let ray = on_plane(direction);
    let half = on_plane(across);
    let base = frame.origin + on_plane(endpoint);
    let corners = [
        base - half,
        base + half,
        base - half + normal * depth,
        base + half + normal * depth,
    ];
    let mut hits = Vec::new();
    for wall in walls {
        let slope = wall.normal.dot(ray);
        if slope.abs() < 1e-8 {
            continue;
        }
        let mut distance = 0.0_f64;
        let covered = corners.iter().all(|corner| {
            let offset = wall.normal.dot(wall.origin - *corner) / slope;
            if !(-EDGE_TOLERANCE..=MAX_EXTENSION).contains(&offset) {
                return false;
            }
            let hit = *corner + ray * offset - wall.origin;
            distance = distance.max(offset);
            wall.sides.iter().zip(wall.spans).all(|(side, span)| {
                (-EDGE_TOLERANCE..=span + EDGE_TOLERANCE).contains(&hit.dot(*side))
            })
        });
        if covered {
            hits.push(distance);
        }
    }
    hits.sort_by(f64::total_cmp);
    let first = hits
        .first()
        .ok_or_else(|| err("No finite rectangular wall covers the whole Web endpoint"))?;
    if hits
        .get(1)
        .is_some_and(|second| (second - first).abs() <= EDGE_TOLERANCE)
    {
        return Err(err(
            "More than one wall covers the Web endpoint at the same distance",
        ));
    }
    Ok(*first + 1e-5)
}
