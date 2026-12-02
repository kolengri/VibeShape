use super::{Controls, Point, distance};
use serde_json::{Value, json};

#[derive(Default, Debug, Copy, Clone, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Point,
    Line,
    Polyline,
    #[default]
    Rectangle,
    Circle,
    ThreePointCircle,
    CenterArc,
    TangentArc,
    FitSpline,
    LineSlot,
    Arc,
    MidpointLine,
    CenterRectangle,
    AlignedRectangle,
    CenterAligned,
    Ellipse,
    EllipticalArc,
    CubicBezier,
    InscribedPolygon,
    CircumscribedPolygon,
    Slot,
    CenterSlot,
    Text,
    Trim,
    Extend,
    Split,
}

impl Tool {
    pub fn instruction(self) -> &'static str {
        match self {
            Self::Select => "Select points or curves to constrain.",
            Self::Point | Self::Text => "Choose an insertion point.",
            Self::Line => "Choose the start and end points.",
            Self::Polyline => "Choose successive vertices. Press Escape to stop the chain.",
            Self::Rectangle => "Choose opposite corners.",
            Self::Circle => "Choose the center and a point on the circle.",
            Self::ThreePointCircle => "Choose three points on the circle.",
            Self::CenterArc => "Choose the center, start and end of the arc.",
            Self::TangentArc => {
                "Choose an existing curve endpoint, then the end of the tangent arc."
            }
            Self::FitSpline => "Choose the fit points, then finish the spline.",
            Self::LineSlot => "Choose an existing straight line as the slot centerline.",
            Self::Arc => "Choose the start, a point on the arc, and the end.",
            Self::MidpointLine | Self::CenterSlot => "Choose the midpoint and an end.",
            Self::CenterRectangle => "Choose the center and a corner.",
            Self::AlignedRectangle => "Choose two corners along one side, then the opposite side.",
            Self::CenterAligned => "Choose the center, one end of the centerline, then the side.",
            Self::Ellipse => "Choose the center, major axis end, and a point on the ellipse.",
            Self::EllipticalArc => {
                "Choose the center, major and minor axis ends, then the start and end directions."
            }
            Self::CubicBezier => "Choose the start, two control points, then the end.",
            Self::InscribedPolygon => "Choose the center and a corner.",
            Self::CircumscribedPolygon => "Choose the center and a side midpoint.",
            Self::Slot => "Choose the centers of the rounded ends.",
            Self::Trim => "Click a piece to trim it or drag across several.",
            Self::Extend | Self::Split => "Click the curve where it should change.",
        }
    }

    pub fn command(self, c: &Controls) -> Result<Option<(&'static str, Value)>, String> {
        let pts = c.anchors.as_slice();
        let data = match (self, pts) {
            (Self::Point, [p]) => ("sketch.point", json!({"point":p})),
            (Self::Line | Self::Polyline, [a, b]) => ("sketch.line", json!({"points":[a,b]})),
            (Self::MidpointLine, [a, b]) => ("sketch.line.midpoint", json!({"mid":a,"end":b})),
            (Self::Rectangle, [a, b]) => ("sketch.rectangle.two_point", json!({"p0":a,"p1":b})),
            (Self::CenterRectangle, [a, b]) => {
                ("sketch.rectangle.center", json!({"center":a,"corner":b}))
            }
            (Self::AlignedRectangle, [a, b, d]) => (
                "sketch.rectangle.three_point",
                json!({"p0":a,"p1":b,"p2":d}),
            ),
            (Self::CenterAligned, [o, a, b]) => {
                let v = [a[0] - o[0], a[1] - o[1]];
                let d = v[0].hypot(v[1]);
                if d == 0. {
                    return Err("Choose a nonzero centerline.".into());
                }
                let n = [-v[1] / d, v[0] / d];
                let width = (b[0] - o[0]) * n[0] + (b[1] - o[1]) * n[1];
                let p = |x: f64, y: f64| {
                    [
                        o[0] + x * v[0] + y * width * n[0],
                        o[1] + x * v[1] + y * width * n[1],
                    ]
                };
                (
                    "sketch.rectangle.three_point",
                    json!({"p0":p(-1.,-1.),"p1":p(1.,-1.),"p2":p(1.,1.)}),
                )
            }
            (Self::ThreePointCircle, [a, b, d]) => {
                ("sketch.circle.three_point", json!({"p0":a,"p1":b,"p2":d}))
            }
            (Self::CenterArc, [o, a, b]) => (
                "sketch.arc.center_point",
                json!({"center":o,"start":a,"end":b}),
            ),
            (Self::Circle, [c, p]) => (
                "sketch.circle.center",
                json!({"center":c,"radius":distance(*c,*p)}),
            ),
            (Self::Arc, [a, m, b]) => (
                "sketch.arc.three_point",
                json!({"start":a,"through":m,"end":b}),
            ),
            (Self::Ellipse, [c, a, b]) => {
                ("sketch.ellipse", json!({"center":c,"major":a,"minor":b}))
            }
            (Self::EllipticalArc, [o, u, v, start, end]) => (
                "sketch.spline.control_knots",
                ellipse_arc(*o, *u, *v, *start, *end)?,
            ),
            (Self::CubicBezier, [_, _, _, _]) => (
                "sketch.spline.control_point",
                json!({"points":pts,"degree":3}),
            ),
            (Self::InscribedPolygon | Self::CircumscribedPolygon, [o, p]) => {
                let n = c
                    .sides
                    .text
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (3..=200).contains(n))
                    .ok_or("Use 3 to 200 polygon sides.")?;
                let id = if self == Self::InscribedPolygon {
                    "sketch.polygon.inscribed"
                } else {
                    "sketch.polygon.circumscribed"
                };
                (
                    id,
                    json!({"center":o,"radius":distance(*o,*p),"sides":n,"angle":(p[1]-o[1]).atan2(p[0]-o[0]).to_degrees()}),
                )
            }
            (Self::Slot, [a, b]) => (
                "sketch.slot.center_to_center",
                json!({"p0":a,"p1":b,"width":c.dimension.text.trim()}),
            ),
            (Self::CenterSlot, [a, b]) => (
                "sketch.slot.center_point",
                json!({"center":a,"end":b,"width":c.dimension.text.trim()}),
            ),
            (Self::Text, [p]) => (
                "sketch.text",
                json!({"at":p,"text":c.words.text,"height":c.dimension.text.trim()}),
            ),
            _ => return Ok(None),
        };
        Ok(Some(data))
    }
}

// Each span is an exact rational quadratic of at most 90 degrees. Double internal knots join
// the spans in a single editable curve, with the original endpoints at parameter 0 and n.
fn ellipse_arc(
    o: Point,
    major: Point,
    minor: Point,
    start: Point,
    end: Point,
) -> Result<Value, String> {
    let a = distance(o, major);
    if a < 1e-8 {
        return Err("Choose a nonzero major axis.".into());
    }
    let u = [(major[0] - o[0]) / a, (major[1] - o[1]) / a];
    let v = [-u[1], u[0]];
    let component = |p: Point, axis: Point| (p[0] - o[0]) * axis[0] + (p[1] - o[1]) * axis[1];
    let b = component(minor, v).abs();
    if b < 1e-8 || distance(o, start) < 1e-8 || distance(o, end) < 1e-8 {
        return Err("Choose a minor axis and two distinct arc directions.".into());
    }
    let angle = |p| (component(p, v) / b).atan2(component(p, u) / a);
    let t = angle(start);
    let sweep = (angle(end) - t).rem_euclid(std::f64::consts::TAU);
    if sweep < 1e-8 || std::f64::consts::TAU - sweep < 1e-8 {
        return Err("Choose different arc directions.".into());
    }
    let count = (sweep / std::f64::consts::FRAC_PI_2).ceil() as usize;
    let step = sweep / count as f64;
    let weight = (step / 2.).cos();
    let point = |theta: f64, w: f64| {
        std::array::from_fn::<_, 2, _>(|i| {
            o[i] + (a * u[i] * theta.cos() + b * v[i] * theta.sin()) / w
        })
    };
    let mut pts = vec![point(t, 1.)];
    let mut weights = vec![1.];
    let mut knots = vec![0.; 3];
    for i in 1..=count {
        let next = t + step * i as f64;
        pts.extend([point(next - step / 2., weight), point(next, 1.)]);
        weights.extend([weight, 1.]);
        knots.extend([i as f64; 2]);
    }
    knots.push(count as f64);
    Ok(json!({"points":pts,"degree":2,"weights":weights,"knots":knots}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibeshape_workbench::NativeSession;

    #[test]
    fn arc_and_closed_profile_tools_solve_with_the_production_sketch_engine() {
        let cases: &[(Tool, &[Point])] = &[
            (Tool::CenterAligned, &[[0., 0.], [8., 6.], [-3., 4.]]),
            (Tool::ThreePointCircle, &[[3., 0.], [0., 3.], [-3., 0.]]),
            (Tool::CenterArc, &[[0., 0.], [4., 0.], [0., 4.]]),
            (Tool::Ellipse, &[[0., 0.], [8., 6.], [-3., 4.]]),
            (
                Tool::EllipticalArc,
                &[[0., 0.], [10., 0.], [0., 5.], [10., 0.], [-10., 0.]],
            ),
            (Tool::CubicBezier, &[[0., 0.], [2., 4.], [5., 7.], [8., 0.]]),
            (Tool::InscribedPolygon, &[[0., 0.], [6., 6.]]),
            (Tool::CircumscribedPolygon, &[[0., 0.], [6., 6.]]),
            (Tool::CenterSlot, &[[0., 0.], [10., 0.]]),
        ];
        for &(tool, anchors) in cases {
            let mut session = NativeSession::new();
            session
                .apply("sketch.create", &json!({"plane":"XY"}))
                .unwrap();
            let controls = Controls {
                anchors: anchors.to_vec(),
                ..Default::default()
            };
            let (id, params) = tool.command(&controls).unwrap().unwrap();
            session
                .apply(id, &params)
                .unwrap_or_else(|e| panic!("{tool:?} {params}: {e}"));
            let sketch = session.inspect_active_sketch().unwrap().unwrap();
            let curves = sketch["curves"].as_array().unwrap();
            assert!(!curves.is_empty(), "{tool:?}");
            if tool == Tool::EllipticalArc {
                let samples = curves[0]["polyline"].as_array().unwrap();
                assert!(samples.len() > 3);
                for sample in samples {
                    let p: Point = serde_json::from_value(sample.clone()).unwrap();
                    assert!(
                        ((p[0] / 10.).powi(2) + (p[1] / 5.).powi(2) - 1.).abs() < 1e-8,
                        "{p:?}"
                    );
                }
            }
        }
    }
}
