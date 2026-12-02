use sketch_solver::{Along, Constraint, Pair, Sketch, Status};
use vibeshape_document::Dimensions;
use vibeshape_geometry::{Solid, extrude};

/// The XY rectangle has the same seven driving constraints as createRectangleSketch.
fn rectangle(width: f64, depth: f64) -> Result<[[f64; 2]; 4], Box<dyn std::error::Error>> {
    let mut sketch = Sketch::new();
    let a = sketch.point(Some([0.0, 0.0]))?;
    let b = sketch.point(Some([width, 0.0]))?;
    let c = sketch.point(Some([width, depth]))?;
    let d = sketch.point(Some([0.0, depth]))?;
    let base = sketch.line(a, b)?;
    let right = sketch.line(b, c)?;
    let top = sketch.line(c, d)?;
    let left = sketch.line(d, a)?;
    for constraint in [
        Constraint::Fix {
            entity: a,
            at: None,
        },
        Constraint::Horizontal(Pair::Line(base)),
        Constraint::Vertical(Pair::Line(right)),
        Constraint::Horizontal(Pair::Line(top)),
        Constraint::Vertical(Pair::Line(left)),
        Constraint::Distance {
            a,
            b,
            value: width,
            along: Along::X,
        },
        Constraint::Distance {
            a: b,
            b: c,
            value: depth,
            along: Along::Y,
        },
    ] {
        sketch.add(constraint)?;
    }
    let solution = sketch.solve();
    if solution.status != Status::Solved || solution.dof != 0 {
        return Err("The rectangle constraints could not be fully solved.".into());
    }
    let mut profile = [[0.0; 2]; 4];
    for (point, id) in profile.iter_mut().zip([a, b, c, d]) {
        *point = solution
            .point(id)
            .ok_or("Missing solved rectangle vertex.")?;
    }
    Ok(profile)
}

pub fn rebuild(dimensions: Dimensions) -> Result<Solid, String> {
    let profile = rectangle(dimensions.width, dimensions.depth).map_err(|e| e.to_string())?;
    extrude(&profile, dimensions.height).map_err(|e| e.to_string())
}
