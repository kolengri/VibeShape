use std::f64::consts::{FRAC_PI_2, TAU};

use solidcore_record::{Loop2, Plane, Region2, Seg2, Vec2, Vec3};
use solidcraft_engine::{
    doc::ModelState,
    geom::{PlaneGeom, Vec3Geom},
    kernel::{self, Body, BoolOp},
};

use super::{Axis, ConnectMounts, ConnectionMode, Fdm, FdmVariant};
use crate::Error;

const MIN: f64 = 0.001;
const MAX: f64 = 100_000.0;
const THROUGH: f64 = 1e-4;

pub(super) fn err(message: impl Into<String>) -> Error {
    Error::Design(message.into())
}

fn exact<T>(value: solidcraft_engine::kernel::Result<T>) -> Result<T, Error> {
    value.map_err(|error| err(error.to_string()))
}

pub(super) fn valid_solid(body: &Body) -> Result<f64, Error> {
    let count = body.record().material_regions().len();
    body.volume_at(1e-6)
        .filter(|v| v.is_finite() && *v > 0.0 && count == 1 && !body.is_mesh())
        .ok_or_else(|| err("Fabrication requires one connected exact solid with positive volume"))
}

pub(super) fn positive(values: &[f64]) -> Result<(), Error> {
    if values.iter().all(|v| (MIN..=MAX).contains(v)) {
        Ok(())
    } else {
        Err(err(
            "Fabrication dimensions must be finite and between 0.001 and 100,000 mm",
        ))
    }
}

pub(super) fn fdm_positive(values: &[f64]) -> Result<(), Error> {
    if values.iter().all(|value| *value > 0.0 && *value <= 1_000.0) {
        Ok(())
    } else {
        Err(err("FDM dimensions must be positive and at most 1,000 mm"))
    }
}

fn bounded(value: f64) -> Result<(), Error> {
    if (0.0..=1_000.0).contains(&value) {
        Ok(())
    } else {
        Err(err(
            "FDM clearance must be nonnegative and at most 1,000 mm",
        ))
    }
}

fn count(value: u8, min: u8, max: u8) -> Result<(), Error> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(err(format!("Enter a count of {min} to {max}")))
    }
}

pub(super) fn connect(input: &ConnectMounts) -> Result<Body, Error> {
    positive(&[input.node_radius, input.strut_radius])?;
    if !(2..=16).contains(&input.points.len()) || input.node_radius < input.strut_radius {
        return Err(err(
            "Connect 2 to 16 mounts with node radius at least the strut radius",
        ));
    }
    let mut points = input.points.clone();
    if points
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || v.abs() + input.node_radius > MAX - MIN)
    {
        return Err(err(
            "Mount nodes must fit within ±99,999.999 mm on each axis",
        ));
    }
    points.sort_by(|a, b| {
        a[0].total_cmp(&b[0])
            .then(a[1].total_cmp(&b[1]))
            .then(a[2].total_cmp(&b[2]))
    });
    let points: Vec<Vec3> = points.into_iter().map(Vec3::from).collect();
    let mut edges = Vec::new();
    for (i, &from) in points.iter().enumerate() {
        for (j, &to) in points.iter().enumerate().skip(i + 1) {
            let length = (to - from).len();
            if length < MIN {
                return Err(err("Mounts must be at least 0.001 mm apart"));
            }
            edges.push((length, i, j));
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    if input.mode == ConnectionMode::Tree {
        let mut group: Vec<_> = (0..points.len()).collect();
        edges.retain(|&(_, i, j)| {
            let (a, b) = (group[i], group[j]);
            if a == b {
                return false;
            }
            for value in &mut group {
                if *value == b {
                    *value = a;
                }
            }
            true
        });
    }
    let mut bodies = Vec::with_capacity(points.len() + edges.len());
    for &point in &points {
        bodies.push(exact(kernel::sphere(point, input.node_radius))?);
    }
    for (length, i, j) in edges {
        let axis = (points[j] - points[i]) / length;
        bodies.push(exact(kernel::cylinder(
            points[i],
            axis,
            input.strut_radius,
            length,
        ))?);
    }
    let references: Vec<_> = bodies.iter().collect();
    let body = exact(kernel::union_all(&references))?;
    valid_solid(&body)?;
    Ok(body)
}

pub(super) struct Tools {
    pub adds: Vec<Body>,
    pub cuts: Vec<Body>,
    pub independent: Option<Body>,
}

impl Tools {
    fn cut(body: Body) -> Self {
        Self {
            adds: vec![],
            cuts: vec![body],
            independent: None,
        }
    }
    fn join(adds: Vec<Body>) -> Self {
        Self {
            adds,
            cuts: vec![],
            independent: None,
        }
    }
    fn independent(body: Body) -> Self {
        Self {
            adds: vec![],
            cuts: vec![],
            independent: Some(body),
        }
    }
}

pub(super) fn fdm(input: &Fdm, model: &ModelState) -> Result<Tools, Error> {
    if input.origin.iter().any(|n| !(-MAX..=MAX).contains(n)) {
        return Err(err("Fabrication origin must lie within ±100,000 mm"));
    }
    let (x, y) = match input.axis {
        Axis::X => (-Vec3::Z, Vec3::Y),
        Axis::Y => (Vec3::X, -Vec3::Z),
        Axis::Z => (Vec3::X, Vec3::Y),
    };
    let frame = Plane {
        origin: input.origin.into(),
        x,
        y,
    };
    let cylinder = |center, radius, depth| cylinder(frame, center, radius, depth);
    let box_at = |center, size| rectangle(frame, center, size, 0.0);
    let hex = |radius, depth| {
        extrude(
            frame,
            polygon(radial(6, |a| [radius * a.cos(), radius * a.sin()]).collect()),
            0.0,
            depth,
        )
    };
    let tools = match &input.variant {
        FdmVariant::CornerRelief { radius, depth } => {
            fdm_positive(&[*radius, *depth])?;
            Tools::cut(cylinder([0.0; 3], *radius, *depth)?)
        }
        FdmVariant::SeamGroove {
            length,
            width,
            depth,
        } => {
            fdm_positive(&[*length, *width, *depth])?;
            let support = Plane {
                origin: frame.origin - frame.x * (*length / 2.0),
                x: frame.y,
                y: frame.normal(),
            };
            let section = polygon(vec![[-width / 2.0, 0.0], [width / 2.0, 0.0], [0.0, *depth]]);
            Tools::cut(extrude(support, section, 0.0, *length)?)
        }
        FdmVariant::TeardropHole {
            diameter,
            depth,
            roof_angle_deg,
            flat_top,
        } => {
            fdm_positive(&[*diameter, *depth])?;
            if !(15.0..=75.0).contains(roof_angle_deg) {
                return Err(err("Teardrop roof flank angle must be 15 to 75 degrees"));
            }
            Tools::cut(teardrop(
                frame,
                diameter / 2.0,
                *depth,
                roof_angle_deg.to_radians(),
                *flat_top,
            )?)
        }
        FdmVariant::HexSeat {
            across_flats,
            depth,
            compliance,
            slot_width,
        } => {
            fdm_positive(&[*across_flats, *depth, *compliance, *slot_width])?;
            if slot_width >= &(across_flats / 3.0) {
                return Err(err("Hex seats must retain material between slots"));
            }
            let radius = across_flats / 3.0_f64.sqrt();
            let mut cuts = vec![hex(radius, *depth)?];
            for angle in radial(6, |a| a) {
                cuts.push(rectangle(
                    frame,
                    [radius + (compliance - slot_width) / 2.0, 0.0, 0.0],
                    [compliance + slot_width, *slot_width, *depth],
                    angle,
                )?);
            }
            // One cut tool, so a slot already covered by the hex is harmless.
            Tools::cut(exact(kernel::union_all(&cuts.iter().collect::<Vec<_>>()))?)
        }
        FdmVariant::CrushRibs {
            hole_diameter,
            rib_height,
            rib_width,
            depth,
            count: n,
        } => {
            fdm_positive(&[*hole_diameter, *rib_height, *rib_width, *depth])?;
            count(*n, 1, 32)?;
            if *rib_height >= hole_diameter / 2.0 {
                return Err(err("Crush ribs must retain a central opening"));
            }
            let ribs = radial(*n, |angle| {
                rectangle(
                    frame,
                    [hole_diameter / 2.0, 0.0, 0.0],
                    [rib_height * 2.0, *rib_width, *depth],
                    angle,
                )
            })
            .collect::<Result<_, _>>()?;
            Tools::join(ribs)
        }
        FdmVariant::FlexibleSleeve {
            outer_diameter,
            inner_diameter,
            length,
            slot_width,
            slot_length,
            count: n,
        } => {
            fdm_positive(&[
                *outer_diameter,
                *inner_diameter,
                *length,
                *slot_width,
                *slot_length,
            ])?;
            count(*n, 1, 32)?;
            if outer_diameter <= inner_diameter
                || slot_length >= length
                || slot_width * f64::from(*n) >= std::f64::consts::PI * inner_diameter
            {
                return Err(err(
                    "The sleeve needs a positive wall, an unslotted base and material between slots",
                ));
            }
            let outer = cylinder([0.0; 3], outer_diameter / 2.0, *length)?;
            let inner = cylinder(
                [0.0, 0.0, -THROUGH],
                inner_diameter / 2.0,
                length + THROUGH * 2.0,
            )?;
            let mut sleeve = change(&outer, &inner, BoolOp::Cut)?;
            for angle in radial(*n, |a| a) {
                let slot = rectangle(
                    frame,
                    [outer_diameter / 2.0, 0.0, length - slot_length],
                    [*outer_diameter, *slot_width, slot_length + THROUGH],
                    angle,
                )?;
                sleeve = change(&sleeve, &slot, BoolOp::Cut)?;
            }
            Tools::independent(sleeve)
        }
        FdmVariant::NutPocket {
            across_flats,
            depth,
            clearance,
        } => {
            fdm_positive(&[*across_flats, *depth])?;
            bounded(*clearance)?;
            Tools::cut(hex(
                (across_flats + 2.0 * clearance) / 3.0_f64.sqrt(),
                *depth,
            )?)
        }
        FdmVariant::InsertPocket {
            diameter,
            depth,
            clearance,
            boss,
        } => {
            fdm_positive(&[*diameter, *depth])?;
            bounded(*clearance)?;
            let adds = if let Some([boss_diameter, height]) = *boss {
                fdm_positive(&[boss_diameter, height])?;
                if boss_diameter <= diameter + 2.0 * clearance {
                    return Err(err("Insert bosses require a positive radial wall"));
                }
                vec![cylinder([0.0; 3], boss_diameter / 2.0, height)?]
            } else {
                Vec::new()
            };
            Tools {
                adds,
                cuts: vec![cylinder([0.0; 3], diameter / 2.0 + clearance, *depth)?],
                independent: None,
            }
        }
        FdmVariant::EnclosureJoint {
            width,
            length,
            height,
            wall,
            clearance,
            groove,
        } => {
            fdm_positive(&[*width, *length, *height, *wall])?;
            bounded(*clearance)?;
            if 2.0 * (wall + clearance) >= width.min(*length) {
                return Err(err("Enclosure joints must retain an interior opening"));
            }
            let clearance = if *groove { *clearance } else { 0.0 };
            let outer = box_at(
                [0.0; 3],
                [width + 2.0 * clearance, length + 2.0 * clearance, *height],
            )?;
            let inner = box_at(
                [0.0, 0.0, -THROUGH],
                [
                    width - 2.0 * (wall + clearance),
                    length - 2.0 * (wall + clearance),
                    height + 2.0 * THROUGH,
                ],
            )?;
            let ring = change(&outer, &inner, BoolOp::Cut)?;
            if *groove {
                Tools::cut(ring)
            } else {
                Tools::join(vec![ring])
            }
        }
        FdmVariant::Membrane {
            width,
            length,
            thickness,
            bridges,
        } => {
            fdm_positive(&[*width, *length, *thickness])?;
            if let Some(bridges) = bridges {
                count(bridges.count, 1, 32)?;
                fdm_positive(&[bridges.width])?;
                let spacing = width / f64::from(bridges.count);
                if bridges.width >= spacing {
                    return Err(err("Bridges must stay separated at the chosen width"));
                }
                let adds = (0..bridges.count)
                    .map(|i| {
                        box_at(
                            [(f64::from(i) + 0.5) * spacing - width / 2.0, 0.0, 0.0],
                            [bridges.width, *length, *thickness],
                        )
                    })
                    .collect::<Result<_, _>>()?;
                Tools::join(adds)
            } else {
                Tools::join(vec![box_at([0.0; 3], [*width, *length, *thickness])?])
            }
        }
        FdmVariant::CalibrationCoupon {
            diameter_start,
            diameter_step,
            hole_count,
            spacing,
            margin,
            thickness,
        } => {
            fdm_positive(&[
                *diameter_start,
                *diameter_step,
                *spacing,
                *margin,
                *thickness,
            ])?;
            count(*hole_count, 1, 32)?;
            let last = f64::from(*hole_count - 1);
            let largest = diameter_start + last * diameter_step;
            if largest > 1_000.0
                || (*hole_count > 1 && *spacing <= largest)
                || last * spacing + largest + 2.0 * margin > 1_000.0
            {
                return Err(err(
                    "Coupon dimensions must remain within 1,000 mm and its holes must stay separate",
                ));
            }
            let mut coupon = box_at(
                [0.0; 3],
                [
                    last * spacing + largest + 2.0 * margin,
                    largest + 2.0 * margin,
                    *thickness,
                ],
            )?;
            for i in 0..*hole_count {
                let tool = cylinder(
                    [(f64::from(i) - last / 2.0) * spacing, 0.0, -THROUGH],
                    (diameter_start + f64::from(i) * diameter_step) / 2.0,
                    thickness + 2.0 * THROUGH,
                )?;
                coupon = change(&coupon, &tool, BoolOp::Cut)?;
            }
            Tools::independent(coupon)
        }
        FdmVariant::Web { .. } => Tools::join(super::web::tools(input, model)?),
    };
    Ok(tools)
}

fn radial<T>(count: u8, f: impl Fn(f64) -> T) -> impl Iterator<Item = T> {
    (0..count).map(move |i| f(TAU * f64::from(i) / f64::from(count)))
}

fn rectangle(plane: Plane, center: [f64; 3], size: [f64; 3], rotation: f64) -> Result<Body, Error> {
    positive(&size)?;
    let [x, y, z] = center;
    let [w, l, h] = size;
    let (sin, cos) = rotation.sin_cos();
    let corners = [
        [x - w / 2.0, y - l / 2.0],
        [x + w / 2.0, y - l / 2.0],
        [x + w / 2.0, y + l / 2.0],
        [x - w / 2.0, y + l / 2.0],
    ]
    .map(|[x, y]| [x * cos - y * sin, x * sin + y * cos]);
    extrude(plane, polygon(corners.to_vec()), z, z + h)
}

fn cylinder(plane: Plane, center: [f64; 3], radius: f64, depth: f64) -> Result<Body, Error> {
    positive(&[radius, depth])?;
    let [x, y, z] = center;
    let base = plane.origin + plane.x * x + plane.y * y + plane.normal() * z;
    exact(kernel::cylinder(base, plane.normal(), radius, depth))
}

pub(super) fn polygon(mut points: Vec<[f64; 2]>) -> Loop2 {
    let area: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
        .sum();
    if area < 0.0 {
        points.reverse();
    }
    Loop2::polygon(
        &points
            .into_iter()
            .map(|[x, y]| Vec2::new(x, y))
            .collect::<Vec<_>>(),
    )
}

pub(super) fn extrude(plane: Plane, outline: Loop2, start: f64, end: f64) -> Result<Body, Error> {
    let mut bodies = exact(kernel::extrude(
        &plane,
        &[Region2 {
            outer: outline,
            holes: Vec::new(),
        }],
        start,
        end,
    ))?;
    if bodies.len() != 1 {
        return Err(err("Fabrication profile did not create one exact solid"));
    }
    Ok(bodies.remove(0))
}

fn teardrop(frame: Plane, radius: f64, depth: f64, angle: f64, flat: bool) -> Result<Body, Error> {
    let (sin, cos) = angle.sin_cos();
    let right = Vec2::new(radius * sin, radius * cos);
    let left = Vec2::new(-right.x, right.y);
    let apex = radius / cos;
    let mut path = vec![Seg2::Arc {
        center: Vec2::ZERO,
        radius,
        start: FRAC_PI_2 + angle,
        sweep: TAU - 2.0 * angle,
    }];
    let mut roof = vec![right];
    if flat {
        let x = (apex - radius) / angle.tan();
        roof.extend([Vec2::new(x, radius), Vec2::new(-x, radius)]);
    } else {
        roof.push(Vec2::new(0.0, apex));
    }
    roof.push(left);
    path.extend(roof.windows(2).map(|window| Seg2::Line {
        a: window[0],
        b: window[1],
    }));
    extrude(frame, Loop2 { segs: path }, 0.0, depth)
}

pub(super) fn change(source: &Body, tool: &Body, op: BoolOp) -> Result<Body, Error> {
    let before = valid_solid(source)?;
    let result = exact(kernel::boolean(source, tool, op))?
        .ok_or_else(|| err("Fabrication removed the entire target"))?;
    let after = valid_solid(&result)?;
    let change = if op == BoolOp::Cut {
        before - after
    } else {
        after - before
    };
    if change <= 1e-9 * before.max(1.0) {
        return Err(err("The fabrication tool did not change the target"));
    }
    Ok(result)
}
