//! Authored rectangle extrusions and durable undo/redo history.
//!
//! A `.vshape-rune` file stores an XY rectangle extrusion's authored expressions and variable
//! table at each retained checkpoint, together with the active checkpoint index.
//!
//! Expressions support decimal and scientific literals, `um`, `mm`, `cm`, `m`, `in`, `ft`,
//! `deg` and `rad`, case-sensitive `#name` references, unary signs, arithmetic and parentheses.
//! Lengths and angles evaluate in millimeters and radians. A bare dimension literal uses
//! millimeters, while a bare variable literal is scalar. Each source allows up to 256 UTF-16
//! code units, expressions allow 32 levels of parentheses, and a table can have up to 4,096
//! rows and 256 variables in a dependency chain.
//!
//! The reader accepts Rune v1 numeric checkpoints as explicit millimeter literals. The writer
//! saves v2 authored sources. Both versions restore the saved undo/redo cursor.

pub use native::write_file_atomically;

mod expression;
mod native;
mod parameters;
pub mod units;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use parameters::{Parameters, millimeter_literal};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum complete general-design archive accepted by file open and project storage.
pub const MAX_GENERAL_ARCHIVE_BYTES: usize = (256 + 16) * 1024 * 1024 + 8 + 4 + 32 + 32;

/// The native filename extension, without the leading dot.
pub const FILE_EXTENSION: &str = "vshape-rune";
/// The largest permitted dimension, in millimeters.
pub const MAX_DIMENSION_MM: f64 = 100_000.0;
/// The maximum byte length of a native document file.
///
/// The byte budget accommodates a full variable table even when its sources need JSON escapes.
pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
/// The maximum number of retained checkpoints, including the active checkpoint and redo history.
pub const MAX_HISTORY_CHECKPOINTS: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dimensions {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

impl Dimensions {
    fn values(self) -> [f64; 3] {
        [self.width, self.depth, self.height]
    }

    fn validate(self) -> Result<(), DocumentError> {
        for (name, value) in [
            ("width", self.width),
            ("depth", self.depth),
            ("height", self.height),
        ] {
            if !(value > 0.0 && value <= MAX_DIMENSION_MM) {
                return Err(DocumentError::InvalidDimension { name, value });
            }
        }
        Ok(())
    }
}

/// A case-sensitive name and an authored dimensional expression in table presentation order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub name: String,
    pub expression: String,
}

#[derive(Debug, Error)]
#[non_exhaustive]
pub enum DocumentError {
    #[error(
        "{name} must be finite and greater than zero, up to {MAX_DIMENSION_MM} mm (got {value})"
    )]
    InvalidDimension { name: &'static str, value: f64 },
    #[error("expected a .{FILE_EXTENSION} filename")]
    InvalidExtension,
    #[error("expected a regular document file")]
    NotRegularFile,
    #[error("document exceeds the {MAX_FILE_BYTES}-byte size limit")]
    FileTooLarge,
    #[error("document history exceeds the {MAX_HISTORY_CHECKPOINTS}-checkpoint limit")]
    HistoryLimit,
    #[error("invalid document history: {0}")]
    InvalidHistory(&'static str),
    #[error("document has more than {} variables", parameters::MAX_VARIABLES)]
    VariableLimit,
    #[error(
        "invalid name for variable row {0}; expected 1–64 ASCII letters, digits or underscores, starting with a letter or underscore"
    )]
    InvalidVariableName(usize),
    #[error("duplicate variable #{0}")]
    DuplicateVariable(String),
    #[error("invalid {field} expression at byte {position}: {message}")]
    InvalidExpression {
        field: String,
        position: usize,
        message: String,
    },
    #[error("unsupported document format version {0}")]
    UnsupportedVersion(u64),
    #[error("invalid document JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("document I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

/// An editable rectangle extrusion and its undo/redo history.
///
/// Equality includes all checkpoints and the active cursor for saved-state comparisons.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    history: VecDeque<Arc<Checkpoint>>,
    cursor: usize,
    history_bytes: usize,
}

#[derive(Debug, PartialEq)]
struct Checkpoint {
    parameters: Parameters,
    dimensions: Dimensions,
    bytes: usize,
}

impl Checkpoint {
    fn new(mut parameters: Parameters) -> Result<Self, DocumentError> {
        let dimensions = parameters.resolve()?;
        parameters.variables.shrink_to_fit();
        for variable in &mut parameters.variables {
            variable.name.shrink_to_fit();
        }
        let bytes = native::checkpoint_bytes(&parameters)?;
        if bytes > native::HISTORY_BYTE_BUDGET {
            return Err(DocumentError::FileTooLarge);
        }
        Ok(Self {
            parameters,
            dimensions,
            bytes,
        })
    }

    fn from_dimensions(dimensions: Dimensions) -> Result<Self, DocumentError> {
        dimensions.validate()?;
        Self::new(Parameters::from_dimensions(dimensions))
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Dimensions {
            width: 60.0,
            depth: 40.0,
            height: 20.0,
        })
        .expect("default dimensions are valid")
    }
}

impl Document {
    pub fn new(dimensions: Dimensions) -> Result<Self, DocumentError> {
        let checkpoint = Checkpoint::from_dimensions(dimensions)?;
        Ok(Self {
            history_bytes: checkpoint.bytes,
            history: VecDeque::from([Arc::new(checkpoint)]),
            cursor: 0,
        })
    }

    fn from_checkpoints(
        checkpoints: impl Iterator<Item = Result<Checkpoint, DocumentError>>,
        cursor: usize,
    ) -> Result<Self, DocumentError> {
        let mut history: VecDeque<Arc<Checkpoint>> = VecDeque::new();
        let mut history_bytes = 0;
        for checkpoint in checkpoints {
            if history.len() == MAX_HISTORY_CHECKPOINTS {
                return Err(DocumentError::HistoryLimit);
            }
            let checkpoint = checkpoint?;
            if history
                .back()
                .is_some_and(|last| last.parameters == checkpoint.parameters)
            {
                return Err(DocumentError::InvalidHistory(
                    "consecutive checkpoints are identical",
                ));
            }
            history_bytes += checkpoint.bytes;
            if history_bytes > native::HISTORY_BYTE_BUDGET {
                return Err(DocumentError::FileTooLarge);
            }
            history.push_back(Arc::new(checkpoint));
        }
        if cursor >= history.len() {
            return Err(DocumentError::InvalidHistory(
                "cursor is outside the checkpoints",
            ));
        }
        Ok(Self {
            history,
            cursor,
            history_bytes,
        })
    }

    pub fn dimensions(&self) -> Dimensions {
        self.history[self.cursor].dimensions
    }

    /// Replaces changed axes with millimeter literals and preserves the remaining authored inputs.
    pub fn set_dimensions(&mut self, dimensions: Dimensions) -> Result<(), DocumentError> {
        dimensions.validate()?;
        let current = self.dimensions();
        if dimensions == current {
            return Ok(());
        }
        let mut expressions = self.dimension_expressions();
        for ((source, next), previous) in expressions
            .iter_mut()
            .zip(dimensions.values())
            .zip(current.values())
        {
            if next != previous {
                *source = millimeter_literal(next);
            }
        }
        self.set_parameters(expressions, self.variables().to_vec())
    }

    /// Returns the authored width, depth and height expressions in that order.
    pub fn dimension_expressions(&self) -> [String; 3] {
        self.history[self.cursor]
            .parameters
            .dimension_expressions
            .clone()
    }

    /// Returns the authored variable table in presentation order.
    pub fn variables(&self) -> &[Variable] {
        &self.history[self.cursor].parameters.variables
    }

    /// Named expressions in dependency order, with the unit of their evaluated value.
    pub fn ordered_variables(&self) -> Result<Vec<(&Variable, &'static str)>, DocumentError> {
        let vars = self.variables();
        let mut ordered = Vec::with_capacity(vars.len());
        parameters::evaluate_variables(vars, |index, dimension| {
            let unit = match dimension {
                expression::Dimension::Scalar => "",
                expression::Dimension::Length => "mm",
                expression::Dimension::Angle => "deg",
            };
            ordered.push((&vars[index], unit));
        })?;
        Ok(ordered)
    }

    /// Validates and commits the dimension sources and variable table as one checkpoint.
    ///
    /// A bare decimal dimension uses millimeters. Computed dimensions must resolve to a length.
    /// Outer expression whitespace is trimmed. Table names are case-sensitive and exact.
    /// To rename a variable, submit the new name and updated references in the same edit.
    /// A successful change discards redo checkpoints and evicts old checkpoints to fit the budget.
    pub fn set_parameters(
        &mut self,
        dimensions: [String; 3],
        variables: Vec<Variable>,
    ) -> Result<(), DocumentError> {
        if variables.len() > parameters::MAX_VARIABLES {
            return Err(DocumentError::VariableLimit);
        }
        let parameters = Parameters {
            display_units: self.display_units(),
            dimension_expressions: dimensions,
            variables,
        };
        self.commit_parameters(parameters)
    }

    pub fn display_units(&self) -> units::DisplayUnits {
        self.history[self.cursor].parameters.display_units
    }

    pub fn set_display_units(&mut self, units: units::DisplayUnits) -> Result<(), DocumentError> {
        self.commit_parameters(Parameters {
            display_units: units,
            dimension_expressions: self.dimension_expressions(),
            variables: self.variables().to_vec(),
        })
    }

    fn commit_parameters(&mut self, mut parameters: Parameters) -> Result<(), DocumentError> {
        parameters.normalize();
        if parameters == self.history[self.cursor].parameters {
            return Ok(());
        }
        let checkpoint = Checkpoint::new(parameters)?;
        for discarded in self.history.drain(self.cursor + 1..) {
            self.history_bytes -= discarded.bytes;
        }
        while self.history.len() == MAX_HISTORY_CHECKPOINTS
            || self.history_bytes + checkpoint.bytes > native::HISTORY_BYTE_BUDGET
        {
            let oldest = self.history.pop_front().expect("checkpoint fits by itself");
            self.history_bytes -= oldest.bytes;
        }
        self.history_bytes += checkpoint.bytes;
        self.history.push_back(Arc::new(checkpoint));
        self.cursor = self.history.len() - 1;
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        if self.can_undo() {
            self.cursor -= 1;
            return true;
        }
        false
    }

    pub fn redo(&mut self) -> bool {
        if self.can_redo() {
            self.cursor += 1;
            return true;
        }
        false
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.history.len()
    }

    /// Reads a bounded native JSON document and restores its saved history and cursor.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DocumentError> {
        native::decode(bytes)
    }

    /// Encodes the native document, including its full checkpoint history, as readable JSON.
    pub fn to_bytes(&self) -> Result<Vec<u8>, DocumentError> {
        native::encode(self)
    }

    /// Opens a native document with its saved history and cursor.
    pub fn open(path: &Path) -> Result<Self, DocumentError> {
        native::open(path)
    }

    /// Writes the full checkpoint history and atomically replaces the destination on success.
    pub fn save(&self, path: &Path) -> Result<(), DocumentError> {
        native::save(path, self)
    }
}
