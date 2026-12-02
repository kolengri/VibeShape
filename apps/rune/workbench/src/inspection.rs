use crate::{Error, NativeSession};
use serde::{Deserialize, Serialize};
use solidcore_record::{Vec3, brep::Curve};
use solidcraft_viewport::vec::Vec3Ops;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Face,
    Edge,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Reference {
    pub body: String,
    pub kind: Kind,
    pub index: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BodySummary {
    pub faces: usize,
    pub edges: usize,
    pub area_mm2: f64,
    pub volume_mm3: Option<f64>,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    pub label: String,
    pub xyz: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Element {
    pub reference: Reference,
    pub area_mm2: Option<f64>,
    pub length_mm: Option<f64>,
    pub diameter_mm: Option<f64>,
    pub points: Vec<Point>,
    /// Unit direction of a straight edge or normal of a planar face.
    pub direction: Option<[f64; 3]>,
}

fn error(e: impl std::fmt::Display) -> Error {
    Error::Engine(format!("Topology measurement: {e}"))
}

impl NativeSession {
    pub fn inspect_body(&self, name: &str) -> Result<BodySummary, Error> {
        let state = self.engine.world_state()?;
        let body = state
            .body(name)
            .filter(|b| !b.body.is_mesh())
            .ok_or_else(|| error("select an exact solid"))?;
        let reply = self
            .engine
            .scratch()
            .execute("inspect.measure", &serde_json::json!({"bodies":[name]}))?;
        let row = &reply["bodies"][0];
        let bounds = &row["bbox"];
        Ok(BodySummary {
            faces: body.body.face_count(),
            edges: body.body.edge_count(),
            area_mm2: row["area_mm2"]
                .as_f64()
                .ok_or_else(|| error("surface area unavailable"))?,
            volume_mm3: row["volume_mm3"].as_f64(),
            min: serde_json::from_value(bounds["min"].clone()).map_err(error)?,
            max: serde_json::from_value(bounds["max"].clone()).map_err(error)?,
        })
    }

    pub fn inspect_element(&self, reference: Reference) -> Result<Element, Error> {
        let state = self.engine.world_state()?;
        let source = state
            .body(&reference.body)
            .filter(|b| !b.body.is_mesh())
            .ok_or_else(|| error("select an exact solid"))?;
        let record = source.body.record();
        let (body, order) = solidcore_ops::Body::from_record(record, true).map_err(error)?;
        let mut result = Element {
            reference,
            area_mm2: None,
            length_mm: None,
            diameter_mm: None,
            points: vec![],
            direction: None,
        };
        let idx = result.reference.index;
        let mut point = |label: &str, xyz| {
            result.points.push(Point {
                label: label.to_owned(),
                xyz,
            })
        };
        match result.reference.kind {
            Kind::Face => {
                let properties = body.face_centroid(&order, idx, 1e-8).map_err(error)?;
                result.area_mm2 = Some(properties.area);
                point("Centroid", properties.centroid);
                result.direction = body
                    .face_plane_normal(&order, idx)
                    .map_err(error)?
                    .map(|unit| unit.value);
            }
            Kind::Edge => {
                let edge = record
                    .edges
                    .get(idx)
                    .ok_or_else(|| error("edge is no longer available"))?;
                let [a, b] = edge.vertices.map(|i| record.vertices[i as usize].point);
                result.length_mm = Some(body.edge_length(&order, idx, 1e-8).map_err(error)?);
                point("Midpoint", body.edge_middle(&order, idx).map_err(error)?);
                point("Start", a);
                if a != b {
                    point("End", b);
                }
                match &edge.curve {
                    Curve::Line { .. } => {
                        result.direction =
                            (Vec3::from(b) - Vec3::from(a)).normalized().map(Into::into)
                    }
                    Curve::Circle { frame, radius } => {
                        result.diameter_mm = Some(2.0 * radius);
                        point("Center", frame.origin);
                    }
                    Curve::Ellipse { frame, .. } => point("Center", frame.origin),
                    _ => {}
                }
            }
        }
        Ok(result)
    }
}

pub struct Comparison {
    pub distance_mm: f64,
    pub angle_deg: Option<f64>,
    pub plane_separation_mm: Option<f64>,
}

pub fn compare(a: &Element, ai: usize, b: &Element, bi: usize) -> Option<Comparison> {
    let a_point = Vec3::from(a.points.get(ai)?.xyz);
    let b_point = Vec3::from(b.points.get(bi)?.xyz);
    let delta = b_point - a_point;
    let mut result = Comparison {
        distance_mm: delta.len(),
        angle_deg: None,
        plane_separation_mm: None,
    };
    if let (Some(u), Some(v)) = (a.direction, b.direction) {
        let (u, v) = (Vec3::from(u), Vec3::from(v));
        let angle = u.cross(v).len().atan2(u.dot(v).abs());
        result.angle_deg = Some(if a.reference.kind == b.reference.kind {
            angle.to_degrees()
        } else {
            90.0 - angle.to_degrees()
        });
        if a.reference.kind == Kind::Face && b.reference.kind == Kind::Face && angle < 1e-9 {
            result.plane_separation_mm = Some(delta.dot(u).abs());
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_circle_and_parallel_planes_survive_view_and_file_round_trip() {
        let mut s = NativeSession::new();
        s.apply(
            "solid.cylinder",
            &json!({"radius":4,"height":10,"body_name":"Pin"}),
        )
        .unwrap();
        let fingerprint = s.content_fingerprint().unwrap();
        let summary = s.inspect_body("Pin").unwrap();
        let reference = |kind, index| Reference {
            body: "Pin".into(),
            kind,
            index,
        };
        let rim = (0..summary.edges)
            .map(|i| s.inspect_element(reference(Kind::Edge, i)).unwrap())
            .find(|e| e.diameter_mm.is_some())
            .unwrap();
        assert_eq!(rim.diameter_mm, Some(8.0));
        assert!((rim.length_mm.unwrap() - 8.0 * std::f64::consts::PI).abs() < 1e-6);
        let caps: Vec<_> = (0..summary.faces)
            .map(|i| s.inspect_element(reference(Kind::Face, i)).unwrap())
            .filter(|f| f.direction.is_some())
            .collect();
        assert_eq!(caps.len(), 2);
        let measured = compare(&caps[0], 0, &caps[1], 0).unwrap();
        assert!((measured.plane_separation_mm.unwrap() - 10.).abs() < 1e-7);
        assert!(measured.angle_deg.unwrap() < 1e-8);
        assert!((caps[0].area_mm2.unwrap() - 16. * std::f64::consts::PI).abs() < 1e-6);
        assert!(
            s.inspect_element(reference(Kind::Edge, summary.edges))
                .is_err()
        );
        assert_eq!(s.content_fingerprint().unwrap(), fingerprint);
        let (reopened, _) =
            NativeSession::from_archive_bytes(&s.save_archive_bytes().unwrap()).unwrap();
        assert_eq!(reopened.inspect_body("Pin").unwrap().edges, summary.edges);
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SurfaceHit {
    pub body: String,
    pub point: [f64; 3],
    pub face: u32,
    pub normal: Option<[f64; 3]>,
    pub edge: Option<HitEdge>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct HitEdge {
    pub index: u32,
}

impl crate::NativeSession {
    /// Distinct visible faces under one viewport point, ordered from front to back.
    pub fn pick_face_stack(
        &self,
        origin: [f64; 3],
        direction: [f64; 3],
    ) -> Result<Vec<SurfaceHit>, crate::Error> {
        const LIMIT: usize = 16;
        let length = direction.into_iter().fold(0.0_f64, f64::hypot);
        if !length.is_finite() || length == 0.0 || !origin.iter().all(|v| v.is_finite()) {
            return Err(crate::Error::InvalidParams(
                "The picking ray is invalid.".into(),
            ));
        }
        let [x, y, z] = direction.map(|v| v / length);
        let direction = Vec3::new(x, y, z);
        let mut origin = Vec3::new(origin[0], origin[1], origin[2]);
        let world = self.engine.world_state()?;
        let visible: Vec<_> = world
            .bodies
            .iter()
            .filter(|b| self.engine.body_visible(&b.name))
            .collect();
        let geometry: Vec<_> = visible.iter().map(|b| &b.body).collect();
        let mut faces = Vec::<SurfaceHit>::new();
        for _ in 0..LIMIT {
            let answers =
                solidcraft_engine::kernel::fire_rays_at(&geometry, &[(origin, direction)], false);
            let mut rows = Vec::new();
            for answer in answers.into_iter().flatten() {
                rows.push((
                    answer.body,
                    answer
                        .hit
                        .map_err(|e| crate::Error::Design(e.to_string()))?,
                ));
            }
            rows.sort_by(|a, b| a.1.depth.total_cmp(&b.1.depth));
            let Some((_, front)) = rows.first() else {
                break;
            };
            let depth = front.depth;
            let point = front.point;
            let epsilon = 1e-6_f64
                .max(point.x.abs().max(point.y.abs()).max(point.z.abs()) * f64::EPSILON * 32.0);
            for (index, hit) in rows
                .into_iter()
                .take_while(|(_, h)| h.depth <= depth + epsilon)
            {
                let body = &visible[index].name;
                if !faces
                    .iter()
                    .any(|f| f.body == *body && f.face == hit.face as u32)
                {
                    faces.push(SurfaceHit {
                        body: body.clone(),
                        face: hit.face as u32,
                        point: [hit.point.x, hit.point.y, hit.point.z],
                        normal: Some([hit.normal.x, hit.normal.y, hit.normal.z]),
                        edge: hit.edge.map(|i| HitEdge { index: i as u32 }),
                    });
                    if faces.len() == LIMIT {
                        return Ok(faces);
                    }
                }
            }
            origin = point + direction * epsilon;
        }
        Ok(faces)
    }
}
