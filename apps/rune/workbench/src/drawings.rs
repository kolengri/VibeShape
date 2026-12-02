//! Editable drawings and file-less exchange through SolidCraft's paper pipeline.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_engine::geom::{
    cell::Projection,
    drawing_sheet::{Orientation, SheetSize},
};
use solidcraft_engine::{
    Session, doc, drawing_pictures::SheetPictures, drawing_scene, drawing_view, io,
};

use crate::{Error, NativeSession, policy};

#[path = "drawing_dimensions.rs"]
mod automatic;

pub const TITLE_BLOCK_FIELDS: [(&str, &str); 5] = [
    ("title", "Title"),
    ("identification_number", "Drawing number"),
    ("created_by", "Author"),
    ("date_of_issue", "Date"),
    ("material", "Material"),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrawingFormat {
    Svg,
    Dxf,
    Pdf,
}

impl DrawingFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Dxf => "dxf",
            Self::Pdf => "pdf",
        }
    }

    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Svg => "image/svg+xml",
            Self::Dxf => "application/dxf",
            Self::Pdf => "application/pdf",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingItem {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingView {
    pub item: DrawingItem,
    pub kind: String,
    /// Lower-left and upper-right corners, in paper millimeters.
    pub paper_bounds: Option<[[f64; 2]; 2]>,
    /// Lower-left and upper-right corners in the projection plane, in model millimeters.
    pub model_bounds: Option<[[f64; 2]; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingDimension {
    pub item: DrawingItem,
    pub view: String,
    pub offset_mm: f64,
    pub decimals: u8,
    pub override_text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingSheet {
    pub drawing: DrawingItem,
    pub sheet: DrawingItem,
    pub sheets: Vec<DrawingItem>,
    pub size_mm: [f64; 2],
    pub standard_paper: Option<String>,
    pub portrait: bool,
    pub first_angle: bool,
    pub units: String,
    /// Overrides in TITLE_BLOCK_FIELDS order. A missing entry follows the template value.
    pub title_block: Option<[Option<String>; TITLE_BLOCK_FIELDS.len()]>,
    pub preview_png: Vec<u8>,
    pub views: Vec<DrawingView>,
    pub dimensions: Vec<DrawingDimension>,
    pub body_names: Vec<String>,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingSnapshot {
    pub source_revision: u64,
    pub drawings: Vec<DrawingItem>,
    pub active: Option<DrawingSheet>,
}

impl NativeSession {
    /// Read the open drawing and one sheet. Omitting the sheet selects its first page.
    pub fn drawing_snapshot(&self, sheet: Option<&str>) -> Result<DrawingSnapshot, Error> {
        policy::without_files(|| {
            snapshot(&mut self.engine.scratch(), sheet, self.source_revision())
        })
    }

    /// Apply a drawing command and prepare the resulting paper preview on the same candidate.
    pub fn apply_drawing(
        &mut self,
        command: &str,
        params: &Value,
        sheet: Option<&str>,
    ) -> Result<DrawingSnapshot, Error> {
        if command == "drawing.dimension.auto" {
            return self.auto_dimension_sheet(params, sheet);
        }
        if !command.starts_with("drawing.") && !matches!(command, "edit.undo" | "edit.redo") {
            return Err(Error::CommandNotAllowed(command.into()));
        }
        self.apply_one(command, params, |candidate, reply, revision| {
            let new_sheet = if command == "drawing.sheet.add" {
                reply.get("sheet").and_then(Value::as_str)
            } else {
                None
            };
            let sheet = match command {
                "drawing.create" | "drawing.open" | "drawing.sheet.delete" => None,
                _ => new_sheet.or(sheet),
            };
            let sheet = sheet.filter(|name| {
                candidate.drawing("drawing").ok().is_some_and(|drawing| {
                    drawing_scene::sheet_id(drawing, name, "drawing").is_ok()
                })
            });
            snapshot(&mut candidate.scratch(), sheet, revision)
        })
    }

    /// SVG and DXF export one sheet. PDF exports the entire open drawing in sheet order.
    /// The caller owns delivery of the returned bytes.
    pub fn export_drawing_bytes(
        &self,
        format: DrawingFormat,
        sheet: Option<&str>,
    ) -> Result<Vec<u8>, Error> {
        policy::without_files(|| {
            let mut scratch = self.engine.scratch();
            if format == DrawingFormat::Pdf {
                if sheet.is_some() {
                    return Err(Error::InvalidParams(
                        "PDF exports all drawing sheets".into(),
                    ));
                }
                return Ok(solidcraft_engine::print_pdf(&mut scratch)?.bytes);
            }

            let drawing = scratch.drawing("drawing.export")?;
            let sheet = selected_sheet(drawing, sheet)?;
            // This typed entry point invokes only the path-less built-in exporter.
            scratch.set_command_check(Some(Arc::new(|id, params, _| {
                if id == "drawing.export" && params.get("path").is_none() {
                    Ok(())
                } else {
                    Err("Only in-memory drawing export is available".into())
                }
            })));
            let key = format.extension();
            let reply = scratch.execute("drawing.export", &json!({"sheet":sheet,"format":key}))?;
            reply[key]
                .as_str()
                .map(|contents| contents.as_bytes().to_vec())
                .ok_or_else(|| {
                    Error::Engine(format!("The drawing exporter returned no {key} bytes"))
                })
        })
    }
}

fn selected_sheet(drawing: &doc::drawing::Drawing, sheet: Option<&str>) -> Result<String, Error> {
    let id = match sheet {
        Some(name) => drawing_scene::sheet_id(drawing, name, "drawing")?,
        None => {
            drawing
                .sheets
                .first()
                .ok_or_else(|| Error::Design("The drawing has no sheets".into()))?
                .id
        }
    };
    Ok(doc::ids::encode(id))
}

fn snapshot(
    s: &mut Session,
    sheet: Option<&str>,
    source_revision: u64,
) -> Result<DrawingSnapshot, Error> {
    let drawings = s.doc.drawings.iter().map(|d| item(d.id, &d.name)).collect();
    let active = if let Some(id) = s.open_drawing {
        let drawing = s
            .doc
            .drawings
            .iter()
            .find(|drawing| drawing.id == id)
            .cloned();
        if let Some(drawing) = drawing {
            Some(sheet_snapshot(s, &drawing, sheet)?)
        } else {
            None
        }
    } else {
        None
    };
    Ok(DrawingSnapshot {
        source_revision,
        drawings,
        active,
    })
}

fn sheet_snapshot(
    s: &mut Session,
    drawing: &doc::drawing::Drawing,
    sheet: Option<&str>,
) -> Result<DrawingSheet, Error> {
    let selected = selected_sheet(drawing, sheet)?;
    let id = drawing_scene::sheet_id(drawing, &selected, "drawing")?;
    let sheet = drawing
        .sheets
        .iter()
        .find(|sheet| sheet.id == id)
        .ok_or_else(|| Error::Design("The drawing sheet no longer exists".into()))?;

    let built = drawing_scene::as_shown(s, drawing, id)?;
    let prepared = built
        .scene
        .prepare()
        .map_err(|error| Error::Engine(error.to_string()))?;
    let size = prepared.size_mm();
    let dpi = (1_600.0 * 25.4 / size.x.max(size.y))
        .floor()
        .clamp(25.0, 72.0);
    let mut preview_png = Vec::new();
    let pictures = SheetPictures::new(s, drawing, id).map_err(Error::Engine)?;
    io::paper::paper_png(
        &prepared,
        io::paper::PngOptions {
            dpi,
            colour: io::paper::PngColour::Grey,
        },
        &pictures,
        &mut preview_png,
    )
    .map_err(|error| Error::Engine(error.to_string()))?;

    let mut views = Vec::with_capacity(built.views.len());
    let mut diagnostics = Vec::new();
    for (index, state) in built.views.iter().enumerate() {
        let Some(view) = drawing.view(state.view) else {
            continue;
        };
        let label = drawing
            .label_text(view.id)
            .unwrap_or_else(|| format!("{} {}", view.kind.name(), index + 1));
        if let drawing_scene::Status::Failed(reason) = &state.status {
            diagnostics.push(format!("{label}: {reason}"));
        }
        let placed = drawing_view::on_sheet(s, drawing, view.id, "drawing").ok();
        views.push(DrawingView {
            item: item(view.id, &label),
            kind: view.kind.name().into(),
            paper_bounds: placed.map(|p| {
                [
                    [p.boundary.min.x, p.boundary.min.y],
                    [p.boundary.max.x, p.boundary.max.y],
                ]
            }),
            model_bounds: placed.filter(|p| p.unmeasured.is_none()).map(|p| {
                let b = p.extents.model;
                [[b.min.x, b.min.y], [b.max.x, b.max.y]]
            }),
        });
    }
    for failure in built.dimensions.iter().filter(|dimension| !dimension.drawn) {
        if let Some(reason) = &failure.why {
            diagnostics.push(reason.clone());
        }
    }
    if !built.out_of_date.is_empty() {
        diagnostics.push("Some sheet objects need an update".into());
    }
    let dimensions = built
        .dimensions
        .iter()
        .enumerate()
        .filter_map(|(index, state)| {
            let dimension = drawing
                .dimensions
                .iter()
                .find(|dimension| dimension.id == state.dimension)?;
            Some(DrawingDimension {
                item: item(dimension.id, &format!("Dimension {}", index + 1)),
                view: doc::ids::encode(dimension.view),
                offset_mm: dimension.offset_mm,
                decimals: dimension.decimals,
                override_text: dimension.override_text.clone(),
            })
        })
        .collect();
    let body_names = s
        .world_state()?
        .bodies
        .iter()
        .map(|body| body.name.clone())
        .collect();

    Ok(DrawingSheet {
        drawing: item(drawing.id, &drawing.name),
        sheet: item(sheet.id, &sheet.name),
        sheets: drawing
            .sheets
            .iter()
            .map(|sheet| item(sheet.id, &sheet.name))
            .collect(),
        size_mm: [size.x, size.y],
        standard_paper: match sheet.sheet.size {
            SheetSize::Standard(size) => serde_json::to_value(size)
                .map_err(|error| Error::Engine(error.to_string()))?
                .as_str()
                .map(str::to_owned),
            SheetSize::Custom { .. } => None,
        },
        portrait: sheet.sheet.orientation == Orientation::Portrait,
        first_angle: drawing.projection == Projection::First,
        units: match &drawing.units {
            doc::drawing::Units::FollowModel => "follow_model".into(),
            doc::drawing::Units::Fixed { unit } => unit.clone(),
        },
        title_block: sheet.title_block.as_ref().map(|_| {
            TITLE_BLOCK_FIELDS.map(|(key, _)| sheet.title_block_overrides.get(key).cloned())
        }),
        preview_png,
        views,
        dimensions,
        body_names,
        diagnostics,
    })
}

fn item(id: u64, name: &str) -> DrawingItem {
    DrawingItem {
        id: doc::ids::encode(id),
        name: name.into(),
    }
}

#[cfg(test)]
#[path = "drawing_tests.rs"]
mod tests;
