use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FabricationRequest {
    pub source_revision: u64,
    pub feature: Option<u64>,
    pub name: String,
    pub spec: FabricationSpec,
    /// Omit to keep the current suppression state, or create an active feature.
    #[serde(default)]
    pub suppressed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FabricationSpec {
    ConnectMounts(ConnectMounts),
    Fdm(Fdm),
    Compound(Compound),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectMounts {
    pub points: Vec<[f64; 3]>,
    pub node_radius: f64,
    pub strut_radius: f64,
    pub mode: ConnectionMode,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Tree,
    Complete,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compound {
    /// Ordered, distinct exact bodies. Each preserves its native body identity.
    pub bodies: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fdm {
    pub target: Option<String>,
    pub origin: [f64; 3],
    pub axis: Axis,
    pub variant: FdmVariant,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    #[default]
    Z,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum FdmVariant {
    CornerRelief {
        radius: f64,
        depth: f64,
    },
    SeamGroove {
        length: f64,
        width: f64,
        depth: f64,
    },
    TeardropHole {
        diameter: f64,
        depth: f64,
        roof_angle_deg: f64,
        flat_top: bool,
    },
    HexSeat {
        across_flats: f64,
        depth: f64,
        compliance: f64,
        slot_width: f64,
    },
    CrushRibs {
        hole_diameter: f64,
        rib_height: f64,
        rib_width: f64,
        depth: f64,
        count: u8,
    },
    FlexibleSleeve {
        outer_diameter: f64,
        inner_diameter: f64,
        length: f64,
        slot_width: f64,
        slot_length: f64,
        count: u8,
    },
    NutPocket {
        across_flats: f64,
        depth: f64,
        clearance: f64,
    },
    InsertPocket {
        diameter: f64,
        depth: f64,
        clearance: f64,
        boss: Option<[f64; 2]>,
    },
    EnclosureJoint {
        width: f64,
        length: f64,
        height: f64,
        wall: f64,
        clearance: f64,
        groove: bool,
    },
    Membrane {
        width: f64,
        length: f64,
        thickness: f64,
        bridges: Option<Bridges>,
    },
    CalibrationCoupon {
        diameter_start: f64,
        diameter_step: f64,
        hole_count: u8,
        spacing: f64,
        margin: f64,
        thickness: f64,
    },
    Web {
        sketch: u64,
        lines: Vec<String>,
        thickness: f64,
        depth: f64,
        reverse: bool,
        rib: bool,
        #[serde(default)]
        extend_to_walls: bool,
        #[serde(default)]
        stop_plane: Option<WebStopPlane>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum WebStopPlane {
    Origin(Axis),
    Datum(u64),
    Explicit { point: [f64; 3], normal: [f64; 3] },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bridges {
    pub count: u8,
    pub width: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricationFeature {
    pub id: u64,
    pub name: String,
    pub spec: FabricationSpec,
    /// Native timeline features which implement this edit, from input tools to the result.
    pub steps: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricationSketch {
    pub id: u64,
    pub name: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricationSnapshot {
    pub source_revision: u64,
    pub bodies: Vec<String>,
    pub sketches: Vec<FabricationSketch>,
    pub planes: Vec<FabricationDatum>,
    pub features: Vec<FabricationFeature>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FabricationDatum {
    pub id: u64,
    pub name: String,
}
