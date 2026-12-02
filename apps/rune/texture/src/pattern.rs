use std::f64::consts::TAU;

use crate::{Axis, HeightMap, Layer, Pattern, Projection};

pub(crate) fn smoothstep(value: f64) -> f64 {
    let clamped = value.clamp(0.0, 1.0);
    clamped * clamped * (3.0 - 2.0 * clamped)
}

fn lattice_noise(x: u32, y: u32) -> f64 {
    let value = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263));
    let value = (value ^ (value >> 13)).wrapping_mul(1_274_126_177);
    f64::from(value ^ (value >> 16)) / f64::from(u32::MAX)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a * (1.0 - t) + b * t
}

fn wrap(value: f64) -> f64 {
    value - value.floor()
}

fn periodic_noise(x: f64, y: f64) -> f64 {
    let (x, y) = (x * 16.0, y * 16.0);
    let (i, j) = (x.floor() as u32, y.floor() as u32);
    let (dx, dy) = (smoothstep(x.fract()), smoothstep(y.fract()));
    lerp(
        lerp(lattice_noise(i, j), lattice_noise((i + 1) % 16, j), dx),
        lerp(
            lattice_noise(i, (j + 1) % 16),
            lattice_noise((i + 1) % 16, (j + 1) % 16),
            dx,
        ),
        dy,
    )
}

/// The same seamless procedural grayscale maps as the original VibeShape relief gallery.
pub fn sample_pattern(pattern: Pattern, u: f64, v: f64) -> f64 {
    let (x, y) = (wrap(u), wrap(v));
    match pattern {
        Pattern::Noise => periodic_noise(x, y),
        Pattern::Ridges => (1.0 + (x * TAU).cos()) / 2.0,
        Pattern::Dots => 1.0 - smoothstep((x - 0.5).hypot(y - 0.5) / 0.4),
        Pattern::Knurling => (1.0 + ((x + y) * TAU).cos()) * (1.0 + ((x - y) * TAU).cos()) / 4.0,
        Pattern::Hexagons => {
            let dx = (wrap(x + (y * 2.0).floor() * 0.5) - 0.5).abs() * 2.0;
            let dy = (wrap(y * 2.0) - 0.5).abs() * 2.0;
            1.0 - smoothstep((dx.max(dx * 0.5 + dy * 0.75) - 0.65).abs() / 0.15)
        }
        Pattern::Wood => {
            (1.0 + ((x * 6.0 + (y * TAU).sin() * 0.25 + periodic_noise(x, y) * 0.3) * TAU).sin())
                / 2.0
        }
    }
}

pub(crate) struct Sampler<'a> {
    layer: &'a Layer,
    sin: f64,
    cos: f64,
}

impl<'a> Sampler<'a> {
    pub(crate) fn new(layer: &'a Layer) -> Self {
        let (sin, cos) = layer.rotation_deg.to_radians().sin_cos();
        Self { layer, sin, cos }
    }

    fn image(&self, x: f64, y: f64) -> f64 {
        let u = (x * self.cos - y * self.sin + self.layer.offset_mm[0]) / self.layer.size_mm[0];
        let v = (x * self.sin + y * self.cos + self.layer.offset_mm[1]) / self.layer.size_mm[1];
        match &self.layer.map {
            HeightMap::Builtin { pattern } => sample_pattern(*pattern, u, v),
            HeightMap::Image {
                width,
                height,
                pixels,
            } => {
                let (w, h) = (i32::from(*width), i32::from(*height));
                let (x, y) = (wrap(u) * f64::from(w) - 0.5, wrap(-v) * f64::from(h) - 0.5);
                let (i, j) = (x.floor() as i32, y.floor() as i32);
                let (dx, dy) = (wrap(x), wrap(y));
                let pixel = |i: i32, j: i32| {
                    let index = (j.rem_euclid(h) * w + i.rem_euclid(w)) as usize;
                    f64::from(pixels[index]) / 255.0
                };
                lerp(
                    lerp(pixel(i, j), pixel(i + 1, j), dx),
                    lerp(pixel(i, j + 1), pixel(i + 1, j + 1), dx),
                    dy,
                )
            }
        }
    }

    pub(crate) fn sample(
        &self,
        p: [f64; 3],
        n: [f64; 3],
        center: [f64; 3],
        radii: [f64; 3],
    ) -> f64 {
        let axis = match self.layer.axis {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        };
        let permute = |v: [f64; 3]| [v[(axis + 1) % 3], v[(axis + 2) % 3], v[axis]];
        let [x, y, z] = permute(p);
        match self.layer.projection {
            Projection::Planar => self.image(x, y),
            Projection::Triplanar => {
                let [a, b, c] = permute(n).map(|n| n.powi(4));
                let total = a + b + c;
                if total == 0.0 {
                    return 0.0;
                }
                (self.image(y, z) * a + self.image(z, x) * b + self.image(x, y) * c) / total
            }
            projection => {
                let [x, y, z] = permute(std::array::from_fn(|i| p[i] - center[i]));
                let radius = radii[axis];
                let meridian = y.atan2(x) * radius;
                if projection == Projection::Cylindrical {
                    return self.image(meridian, z);
                }
                let length = x.hypot(y).hypot(z);
                let latitude = if length > 0.0 {
                    (z / length).clamp(-1.0, 1.0).asin()
                } else {
                    0.0
                };
                self.image(meridian, latitude * radius)
            }
        }
    }
}
