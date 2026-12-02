//! Derive a one-sheet drawing from the exact committed CAD solids in a scratch session.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::drawings::{DrawingFormat, TITLE_BLOCK_FIELDS};
use crate::texture::BodyTarget;
use crate::{Error, NativeSession, archive, policy};

use super::invalid;

const MAX_BYTES: usize = 6 * 1024 * 1024;
const STANDARDS: [(u16, u16); 15] = [
    (50, 1),
    (20, 1),
    (10, 1),
    (5, 1),
    (2, 1),
    (1, 1),
    (1, 2),
    (1, 5),
    (1, 10),
    (1, 20),
    (1, 50),
    (1, 100),
    (1, 200),
    (1, 500),
    (1, 1000),
];

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingRequest {
    pub format: DrawingFormat,
    pub target: Option<BodyTarget>,
    #[serde(default)]
    pub settings: DrawingSettings,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct DrawingSettings {
    pub views: Vec<View>,
    pub projection: Projection,
    pub sheet_size: Paper,
    pub orientation: Orientation,
    pub scale: Scale,
    pub units: Units,
    pub hidden_lines: bool,
    pub dimensions: bool,
    pub title_block: TitleBlock,
}

impl Default for DrawingSettings {
    fn default() -> Self {
        Self {
            views: vec![View::Front, View::Top, View::Right, View::Isometric],
            projection: Projection::FirstAngle,
            sheet_size: Paper::IsoA3,
            orientation: Orientation::Landscape,
            scale: Scale::Auto,
            units: Units::Mm,
            hidden_lines: true,
            dimensions: true,
            title_block: TitleBlock::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Front,
    Back,
    Top,
    Bottom,
    Right,
    Left,
    Isometric,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Projection {
    FirstAngle,
    ThirdAngle,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paper {
    IsoA4,
    IsoA3,
    IsoA2,
    IsoA1,
    IsoA0,
    UsLetter,
    UsTabloid,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Landscape,
    Portrait,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "mode", rename_all = "lowercase", deny_unknown_fields)]
pub enum Scale {
    Auto,
    Explicit { numerator: u16, denominator: u16 },
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Mm,
    In,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct TitleBlock {
    pub title: String,
    pub drawing_number: String,
    pub author: String,
    pub date: String,
    pub material: String,
}

#[derive(Debug)]
pub struct PreparedDrawing {
    pub format: DrawingFormat,
    pub bytes: Vec<u8>,
    pub scale: (u16, u16),
    pub fits: bool,
}

impl PreparedDrawing {
    pub fn file_name(&self) -> String {
        format!("drawing.{}", self.format.extension())
    }
}

/// Build and export the sheet in memory, leaving the model and authored drawings untouched.
pub fn prepare(
    session: &NativeSession,
    request: &DrawingRequest,
) -> Result<PreparedDrawing, Error> {
    policy::without_files(|| prepare_inner(session, request))
}

fn prepare_inner(
    source: &NativeSession,
    request: &DrawingRequest,
) -> Result<PreparedDrawing, Error> {
    let settings = &request.settings;
    let unique: BTreeSet<_> = settings.views.iter().copied().collect();
    if unique.is_empty() || unique.len() != settings.views.len() {
        return Err(invalid("Select one to seven unique drawing views"));
    }
    let ranges = match settings.scale {
        Scale::Auto => STANDARDS.to_vec(),
        Scale::Explicit {
            numerator,
            denominator,
        } if (1..=1000).contains(&numerator) && (1..=1000).contains(&denominator) => {
            vec![(numerator, denominator)]
        }
        Scale::Explicit { .. } => return Err(invalid("Drawing scale terms must be 1 to 1000")),
    };
    let overrides = settings.title_block.overrides()?;
    let hide = hidden_bodies(source, request.target.as_ref())?;
    let (paper, orientation, size) = settings.paper();
    let mut engine = source.engine.scratch();
    engine.open_drawing = None;
    engine.active_sketch = None;
    let mut scratch = NativeSession {
        engine,
        journal: archive::Journal::new(0),
        source_revision: 0,
        recipe_identity: 0,
        fingerprint: Default::default(),
    };
    let sheet = scratch.apply("drawing.create", &json!({
        "name":"Derived drawing", "template":"iso-a3-part",
        "first_sheet_name":"Projection",
                "first_sheet_paper":{"size":{"standard":paper},"orientation":orientation},
        "units":match settings.units { Units::Mm => "mm", Units::In => "in" },
        "projection":match settings.projection { Projection::FirstAngle => "first", Projection::ThirdAngle => "third" },
    }))?["sheets"][0]["id"].as_str().ok_or_else(|| Error::Engine("Drawing creation returned no sheet".into()))?.to_owned();
    if !overrides.is_empty() {
        scratch.apply(
            "drawing.sheet.set",
            &json!({"sheet":sheet,"title_block_overrides":overrides}),
        )?;
    }

    let mut views = Vec::with_capacity(settings.views.len());
    for &view in &settings.views {
        let reply = scratch.apply(
            "drawing.view.base",
            &json!({
                "sheet":sheet,"view":view.engine_name(),"scale":"1:1",
                "position_mm":[size[0] / 2.0, size[1] / 2.0],
                "source":{"occurrences":[[]]},"hide_bodies":hide,
                "visual_style":if settings.hidden_lines { "visible_hidden" } else { "visible" },
            }),
        )?;
        let view_id = reply["view"]
            .as_str()
            .ok_or_else(|| Error::Engine("Drawing projection returned no view".into()))?;
        let boundary: Bounds = serde_json::from_value(reply["boundary_mm"].clone())
            .map_err(|error| Error::Engine(format!("Drawing view bounds: {error}")))?;
        let extent = std::array::from_fn(|axis| boundary.max[axis] - boundary.min[axis]);
        if !extent
            .into_iter()
            .all(|length| length.is_finite() && length > 0.0)
        {
            return Err(Error::Design(
                "The exact solid has no drawing extent".into(),
            ));
        }
        views.push((view, view_id.to_owned(), extent));
    }

    let layout = layout(
        &views,
        settings.projection,
        settings.dimensions,
        size,
        &ranges,
    );
    let scale = format!("{}:{}", layout.scale.0, layout.scale.1);
    let mut fits = layout.fits;
    for ((_, id, _), at) in views.iter().zip(layout.positions) {
        let placed = scratch.apply(
            "drawing.view.edit",
            &json!({"view":id,"set":{"scale":scale,"place":{"at":at}}}),
        )?;
        fits &= placed["outside"].as_array().is_none_or(Vec::is_empty);
    }
    if settings.dimensions && views.iter().any(|(view, _, _)| *view != View::Isometric) {
        scratch.auto_dimension_sheet(
            &json!({"body":request.target.as_ref().map(|target| &target.body)}),
            Some(&sheet),
        )?;
    }
    let bytes = scratch.export_drawing_bytes(
        request.format,
        (request.format != DrawingFormat::Pdf).then_some(sheet.as_str()),
    )?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(Error::Design(
            "Drawing export exceeds the 6 MiB delivery limit".into(),
        ));
    }
    Ok(PreparedDrawing {
        format: request.format,
        bytes,
        scale: layout.scale,
        fits,
    })
}

fn hidden_bodies(source: &NativeSession, target: Option<&BodyTarget>) -> Result<Vec<Value>, Error> {
    let state = source.engine.model.state();
    let selected = |body: &solidcraft_engine::doc::ModelBody| {
        !body.body.is_mesh()
            && target
                .is_none_or(|target| target.feature == body.feature && target.body == body.name)
    };
    let bodies: Vec<_> = state
        .bodies
        .iter()
        .filter(|body| body.source_name.is_none())
        .collect();
    if !bodies.iter().any(|body| selected(body)) {
        return Err(invalid(
            "No exact terminal solid matches the drawing target",
        ));
    }
    if bodies.len() > 64 {
        return Err(invalid("Derived drawings support up to 64 authored bodies"));
    }
    Ok(bodies
        .into_iter()
        .filter(|body| !selected(body))
        .map(|body| json!({"path":[],"body":body.name}))
        .collect())
}

impl View {
    fn engine_name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Right => "right",
            Self::Left => "left",
            Self::Isometric => "iso",
        }
    }

    fn cell(self, projection: Projection, iso: [i8; 2]) -> [i8; 2] {
        let sign = if projection == Projection::ThirdAngle {
            1
        } else {
            -1
        };
        match self {
            Self::Front => [0, 0],
            Self::Back => [2, 0],
            Self::Top => [0, sign],
            Self::Bottom => [0, -sign],
            Self::Right => [sign, 0],
            Self::Left => [-sign, 0],
            Self::Isometric => iso,
        }
    }
}

impl DrawingSettings {
    fn paper(&self) -> (&'static str, &'static str, [f64; 2]) {
        let (paper, [width, height]) = match self.sheet_size {
            Paper::IsoA4 => ("a4", [297.0, 210.0]),
            Paper::IsoA3 => ("a3", [420.0, 297.0]),
            Paper::IsoA2 => ("a2", [594.0, 420.0]),
            Paper::IsoA1 => ("a1", [841.0, 594.0]),
            Paper::IsoA0 => ("a0", [1189.0, 841.0]),
            Paper::UsLetter => ("letter", [279.4, 215.9]),
            Paper::UsTabloid => ("ansi_b", [431.8, 279.4]),
        };
        match self.orientation {
            Orientation::Landscape => (paper, "landscape", [width, height]),
            Orientation::Portrait => (paper, "portrait", [height, width]),
        }
    }
}

impl TitleBlock {
    fn overrides(&self) -> Result<BTreeMap<&'static str, String>, Error> {
        let fields = [
            (&self.title, 80),
            (&self.drawing_number, 40),
            (&self.author, 60),
            (&self.date, 20),
            (&self.material, 60),
        ];
        let mut result = BTreeMap::new();
        for ((key, _), (text, limit)) in TITLE_BLOCK_FIELDS.into_iter().zip(fields) {
            if text.chars().any(|character| {
                character.is_control() || matches!(character, '\u{fffe}' | '\u{ffff}')
            }) || text.trim().encode_utf16().count() > limit
            {
                return Err(invalid(
                    "Drawing title block text exceeds its field limit or contains control characters",
                ));
            }
            if !text.trim().is_empty() {
                result.insert(key, text.trim().into());
            }
        }
        Ok(result)
    }
}

#[derive(Deserialize)]
struct Bounds {
    min: [f64; 2],
    max: [f64; 2],
}

struct Layout {
    scale: (u16, u16),
    fits: bool,
    positions: Vec<[f64; 2]>,
}

fn layout(
    views: &[(View, String, [f64; 2])],
    projection: Projection,
    dimensions: bool,
    paper: [f64; 2],
    scales: &[(u16, u16)],
) -> Layout {
    let available = [paper[0] - 34.0, paper[1] - 74.0];
    let gap = if dimensions { 32.0 } else { 12.0 };
    let arrangements = [[1, 1], [-1, 1], [1, -1], [-1, -1], [3, 0]];
    let mut last = None;
    for &(numerator, denominator) in scales {
        let factor = f64::from(numerator) / f64::from(denominator);
        for iso in arrangements {
            let cells: Vec<_> = views
                .iter()
                .map(|(view, _, _)| view.cell(projection, iso))
                .collect();
            if cells.iter().collect::<BTreeSet<_>>().len() != cells.len() {
                continue;
            }
            let mut tracks: [BTreeMap<i8, f64>; 2] = Default::default();
            for (cell, (_, _, extent)) in cells.iter().zip(views) {
                for axis in 0..2 {
                    let length = tracks[axis].entry(cell[axis]).or_default();
                    *length = length.max(extent[axis] * factor);
                }
            }
            let mut fits = true;
            let mut centers = [BTreeMap::new(), BTreeMap::new()];
            for axis in 0..2 {
                let span =
                    tracks[axis].values().sum::<f64>() + (tracks[axis].len() - 1) as f64 * gap;
                fits &= span <= available[axis];
                let margin = if axis == 0 { 17.0 } else { 57.0 };
                let mut start = margin + (available[axis] - span) / 2.0;
                for (&index, &length) in &tracks[axis] {
                    centers[axis].insert(index, start + length / 2.0);
                    start += length + gap;
                }
            }
            let layout = Layout {
                scale: (numerator, denominator),
                fits,
                positions: cells
                    .iter()
                    .map(|[x, y]| [centers[0][x], centers[1][y]])
                    .collect(),
            };
            if fits {
                return layout;
            }
            last = Some(layout);
        }
    }
    last.expect("nonempty scale candidates and at least one free pictorial cell")
}
