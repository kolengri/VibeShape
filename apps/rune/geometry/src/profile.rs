use robust::{Coord, orient2d};

use crate::{GeometryError, MAX_COORDINATE_MM, MIN_FEATURE_MM};

type Point = [f64; 2];

pub(super) fn validate(points: &[Point]) -> Result<(&[Point], f64), GeometryError> {
    if !points.iter().flatten().copied().all(f64::is_finite) {
        return Err(GeometryError::NonFiniteCoordinate);
    }
    if points
        .iter()
        .flatten()
        .any(|value| value.abs() > MAX_COORDINATE_MM)
    {
        return Err(GeometryError::CoordinateOutOfRange);
    }
    let points = match points {
        [first, .., last] if first == last => &points[..points.len() - 1],
        _ => points,
    };
    let count = points.len();
    if count < 3 {
        return Err(GeometryError::TooFewVertices);
    }

    let edges: Vec<_> = points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
        .collect();
    for (index, &(a, b)) in edges.iter().enumerate() {
        let edge_length = (b[0] - a[0]).hypot(b[1] - a[1]);
        if edge_length == 0.0 {
            return Err(GeometryError::DegenerateEdge);
        }
        if edge_length < MIN_FEATURE_MM {
            return Err(GeometryError::BelowResolution);
        }
        let c = edges[(index + 1) % count].1;
        if orientation(a, b, c) == 0.0 && !in_bounds(b, a, c) {
            return Err(GeometryError::NonSimpleProfile);
        }
    }
    for (index, &(a, b)) in edges.iter().enumerate() {
        for (next, &(c, d)) in edges.iter().enumerate().skip(index + 2) {
            if !(index == 0 && next == count - 1) && segments_intersect(a, b, c, d) {
                return Err(GeometryError::NonSimpleProfile);
            }
        }
    }
    for (index, &(a, b)) in edges.iter().enumerate() {
        for &point in points.iter().cycle().skip(index + 2).take(count - 2) {
            if distance_to_segment(point, a, b) < MIN_FEATURE_MM {
                return Err(GeometryError::BelowResolution);
            }
        }
    }

    // Sum a fan about the first vertex to avoid multiplying absolute positions.
    let mut twice_area = 0.0;
    let mut correction = 0.0;
    for pair in points[1..].windows(2) {
        let term = orientation(points[0], pair[0], pair[1]) - correction;
        let total = twice_area + term;
        correction = (total - twice_area) - term;
        twice_area = total;
    }
    let signed_area = twice_area / 2.0;
    if signed_area == 0.0 || !signed_area.is_finite() {
        return Err(GeometryError::DegenerateProfile);
    }
    Ok((points, signed_area))
}

fn orientation(a: Point, b: Point, c: Point) -> f64 {
    let coord = |[x, y]: Point| Coord { x, y };
    orient2d(coord(a), coord(b), coord(c))
}

fn distance_to_segment(point: Point, a: Point, b: Point) -> f64 {
    let [x, y] = [b[0] - a[0], b[1] - a[1]];
    let [dx, dy] = [point[0] - a[0], point[1] - a[1]];
    let parameter = ((dx * x + dy * y) / (x * x + y * y)).clamp(0.0, 1.0);
    (dx - parameter * x).hypot(dy - parameter * y)
}

fn in_bounds(point: Point, a: Point, b: Point) -> bool {
    (0..2).all(|axis| (a[axis].min(b[axis])..=a[axis].max(b[axis])).contains(&point[axis]))
}

fn segments_intersect(a: Point, b: Point, c: Point, d: Point) -> bool {
    let abc = orientation(a, b, c);
    let abd = orientation(a, b, d);
    let cda = orientation(c, d, a);
    let cdb = orientation(c, d, b);
    (abc == 0.0 && in_bounds(c, a, b))
        || (abd == 0.0 && in_bounds(d, a, b))
        || (cda == 0.0 && in_bounds(a, c, d))
        || (cdb == 0.0 && in_bounds(b, c, d))
        || (opposite_signs(abc, abd) && opposite_signs(cda, cdb))
}

fn opposite_signs(a: f64, b: f64) -> bool {
    (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0)
}
