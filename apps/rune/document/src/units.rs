use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LengthUnit {
    Um,
    #[default]
    Mm,
    Cm,
    M,
    In,
    Ft,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AngleUnit {
    #[default]
    Deg,
    Rad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayUnits {
    pub length: LengthUnit,
    pub angle: AngleUnit,
}

impl LengthUnit {
    pub const ALL: [Self; 6] = [Self::Um, Self::Mm, Self::Cm, Self::M, Self::In, Self::Ft];
    pub fn label(self) -> &'static str {
        match self {
            Self::Um => "um",
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
            Self::Ft => "ft",
        }
    }
    pub fn mm(self) -> f64 {
        match self {
            Self::Um => 0.001,
            Self::Mm => 1.0,
            Self::Cm => 10.0,
            Self::M => 1000.0,
            Self::In => 25.4,
            Self::Ft => 304.8,
        }
    }
}
impl AngleUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Deg => "deg",
            Self::Rad => "rad",
        }
    }
    pub fn display(self, degrees: f64) -> f64 {
        match self {
            Self::Deg => degrees,
            Self::Rad => degrees.to_radians(),
        }
    }
}
impl DisplayUnits {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// Normalize a newly entered bare field while retaining explicitly unit-bearing expressions.
    pub fn length_expr(self, input: &str) -> String {
        literal(input, self.length.label())
    }
    pub fn angle_expr(self, input: &str) -> String {
        literal(input, self.angle.label())
    }
    pub fn length(self, mm: f64, power: i32) -> f64 {
        mm / self.length.mm().powi(power)
    }
}
fn literal(input: &str, unit: &str) -> String {
    let source = input.trim();
    if source.parse::<f64>().is_ok_and(f64::is_finite) {
        format!("{source} {unit}")
    } else {
        source.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;

    #[test]
    fn changing_units_in_place_round_trips_and_undo_preserves_authored_geometry() {
        let mut d = Document::default();
        let original = d.dimensions();
        let sources = d.dimension_expressions();
        let units = DisplayUnits {
            length: LengthUnit::In,
            angle: AngleUnit::Rad,
        };
        d.set_display_units(units).unwrap();
        assert_eq!(d.dimension_expressions(), sources);
        assert_eq!(d.dimensions(), original);
        let mut opened = Document::from_bytes(&d.to_bytes().unwrap()).unwrap();
        assert_eq!(opened.display_units(), units);
        assert!(opened.undo());
        assert!(opened.display_units().is_default());
        assert!(opened.redo());
        assert_eq!(opened.display_units(), units);
        let mut changed = sources;
        changed[0] = units.length_expr("2");
        opened.set_parameters(changed, vec![]).unwrap();
        assert_eq!(opened.dimensions().width, 50.8);
        assert_eq!(opened.display_units(), units);
        assert_eq!(units.length_expr("#width / 2"), "#width / 2");
        assert_eq!(units.angle_expr("90 deg"), "90 deg");
    }
}
