use serde::{Deserialize, Serialize};

use crate::{ImportError, ImportFormat};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportOptions {
    #[serde(default)]
    pub source_unit: Option<SourceUnit>,
    /// None preserves imports into the current sketch. An explicit plane starts a new sketch.
    #[serde(default)]
    pub plane: Option<ImportPlane>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportPlane {
    Xy,
    Xz,
    Yz,
}

impl ImportPlane {
    pub fn label(self) -> &'static str {
        match self {
            Self::Xy => "XY",
            Self::Xz => "XZ",
            Self::Yz => "YZ",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceUnit {
    #[serde(alias = "um")]
    Micrometer,
    #[serde(alias = "mm")]
    Millimeter,
    #[serde(alias = "cm")]
    Centimeter,
    #[serde(alias = "m")]
    Meter,
    #[serde(alias = "in")]
    Inch,
    #[serde(alias = "ft")]
    Foot,
    #[serde(rename = "px")]
    Pixel,
    Declared,
}

impl SourceUnit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Micrometer => "um",
            Self::Millimeter => "mm",
            Self::Centimeter => "cm",
            Self::Meter => "m",
            Self::Inch => "in",
            Self::Foot => "ft",
            Self::Pixel => "px",
            Self::Declared => "declared",
        }
    }

    pub(crate) fn mm(self) -> Option<f64> {
        match self {
            Self::Pixel => Some(25.4 / 96.0),
            Self::Declared => None,
            _ => solidcraft_engine::doc::point_cloud::unit_scale(self.symbol()),
        }
    }
}

impl ImportFormat {
    pub fn unitless(self) -> bool {
        matches!(self, Self::Stl | Self::Obj | Self::Brep)
    }
    pub fn planar(self) -> bool {
        matches!(self, Self::Dxf | Self::Svg)
    }
}

impl ImportOptions {
    pub fn validate(self, format: ImportFormat) -> Result<(), ImportError> {
        if self.plane.is_some() && !format.planar() {
            return Err(ImportError::InvalidSource(
                "Choose a sketch plane only for SVG or DXF.",
            ));
        }
        let Some(unit) = self.source_unit else {
            return Ok(());
        };
        if !format.unitless() && !format.planar() {
            return Err(ImportError::InvalidSource(
                "This format defines its own physical units.",
            ));
        }
        if (unit == SourceUnit::Declared && format != ImportFormat::Dxf)
            || (unit == SourceUnit::Pixel && format != ImportFormat::Svg)
        {
            return Err(ImportError::InvalidSource(
                "This source unit is unavailable for the selected format.",
            ));
        }
        Ok(())
    }
}
