use crate::{Point, Triangle};

pub(crate) const GEOMETRY_EPSILON: f64 = 1e-7;

pub(crate) fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|axis| a[axis] + b[axis])
}

pub(crate) fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|axis| a[axis] - b[axis])
}

pub(crate) fn scale(point: Point, factor: f64) -> Point {
    point.map(|component| component * factor)
}

pub(crate) fn dot([x, y, z]: Point, [a, b, c]: Point) -> f64 {
    x * a + y * b + z * c
}

pub(crate) fn cross([x, y, z]: Point, [a, b, c]: Point) -> Point {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}

pub(crate) fn length([x, y, z]: Point) -> f64 {
    x.hypot(y).hypot(z)
}

pub(crate) fn area_vector([a, b, c]: Triangle) -> Point {
    cross(sub(b, a), sub(c, a))
}

pub(crate) fn centroid([a, b, c]: Triangle) -> Point {
    add(a, scale(add(sub(b, a), sub(c, a)), 1.0 / 3.0))
}

pub(crate) fn signed_tetrahedron([a, b, c]: Triangle, origin: Point) -> f64 {
    let [a, b, c] = [a, b, c].map(|point| sub(point, origin));
    dot(a, cross(b, c)) / 6.0
}
