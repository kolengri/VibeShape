use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::expression::{
    Dimension, Error, Expression, MAX_EXPRESSION_LENGTH, Value, plain_number, valid_name,
    whitespace,
};
use crate::{Dimensions, DocumentError, Variable};

pub(crate) const MAX_VARIABLES: usize = 4096;
const MAX_DEPENDENCY_DEPTH: usize = 256;

pub(crate) const DIMENSION_NAMES: [&str; 3] = ["width", "depth", "height"];

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Parameters {
    #[serde(
        default,
        skip_serializing_if = "crate::units::DisplayUnits::is_default"
    )]
    pub display_units: crate::units::DisplayUnits,
    pub dimension_expressions: [String; 3],
    #[serde(deserialize_with = "crate::native::deserialize_variables")]
    pub variables: Vec<Variable>,
}

impl Parameters {
    pub fn from_dimensions(dimensions: Dimensions) -> Self {
        Self {
            display_units: Default::default(),
            dimension_expressions: dimensions.values().map(millimeter_literal),
            variables: Vec::new(),
        }
    }

    pub fn normalize(&mut self) {
        const MAX_SOURCE_BYTES: usize = 3 * MAX_EXPRESSION_LENGTH;
        for source in self.dimension_expressions.iter_mut().chain(
            self.variables
                .iter_mut()
                .map(|variable| &mut variable.expression),
        ) {
            let trimmed = source.trim_matches(whitespace);
            if trimmed.len() <= MAX_SOURCE_BYTES
                && (trimmed.len() != source.len() || source.capacity() > MAX_SOURCE_BYTES)
            {
                *source = trimmed.to_owned();
            }
        }
    }

    pub fn resolve(&self) -> Result<Dimensions, DocumentError> {
        let values = evaluate_variables(&self.variables, |_, _| {})?;
        let mut lengths = [0.0; 3];
        for ((length, source), field) in lengths
            .iter_mut()
            .zip(&self.dimension_expressions)
            .zip(DIMENSION_NAMES)
        {
            let value = parse(source)
                .and_then(|expression| {
                    expression.evaluate(|name, position| {
                        values
                            .get(name)
                            .copied()
                            .ok_or_else(|| unknown(name, position))
                    })
                })
                .map_err(|error| invalid_expression(field.to_owned(), error))?;
            if value.dimension != Dimension::Length && !plain_number(source) {
                return Err(invalid_expression(
                    field.to_owned(),
                    Error::new(
                        0,
                        format!("expected a length, received {}", value.dimension),
                    ),
                ));
            }
            *length = value.number;
        }
        let [width, depth, height] = lengths;
        let dimensions = Dimensions {
            width,
            depth,
            height,
        };
        dimensions.validate()?;
        Ok(dimensions)
    }
}

pub(crate) fn millimeter_literal(value: f64) -> String {
    if value < 0.000_001 {
        format!("{value:e} mm")
    } else {
        format!("{value} mm")
    }
}

fn parse(source: &str) -> Result<Expression<'_>, Error> {
    if source.trim_matches(whitespace) != source {
        return Err(Error::new(
            0,
            "expression source has leading or trailing whitespace",
        ));
    }
    Expression::parse(source)
}

fn unknown(name: &str, position: usize) -> Error {
    Error::new(position, format!("variable #{name} does not exist"))
}

fn invalid_expression(field: String, error: Error) -> DocumentError {
    DocumentError::InvalidExpression {
        field,
        position: error.position,
        message: error.message,
    }
}

fn variable_error(name: &str, error: Error) -> DocumentError {
    invalid_expression(format!("variable #{name}"), error)
}

pub(crate) fn evaluate_variables(
    variables: &[Variable],
    mut visit: impl FnMut(usize, Dimension),
) -> Result<HashMap<&str, Value>, DocumentError> {
    if variables.len() > MAX_VARIABLES {
        return Err(DocumentError::VariableLimit);
    }
    let mut names = HashMap::with_capacity(variables.len());
    for (index, variable) in variables.iter().enumerate() {
        if !valid_name(&variable.name) {
            return Err(DocumentError::InvalidVariableName(index + 1));
        }
        if names.insert(variable.name.as_str(), index).is_some() {
            return Err(DocumentError::DuplicateVariable(variable.name.clone()));
        }
    }

    let mut pending = vec![0; variables.len()];
    let mut dependents = vec![Vec::new(); variables.len()];
    let mut expressions = Vec::with_capacity(variables.len());
    let mut ready = VecDeque::new();
    for (index, variable) in variables.iter().enumerate() {
        let expression =
            parse(&variable.expression).map_err(|error| variable_error(&variable.name, error))?;
        for (reference, position) in expression.references() {
            let target = names
                .get(reference)
                .copied()
                .ok_or_else(|| variable_error(&variable.name, unknown(reference, position)))?;
            dependents[target].push(index);
            pending[index] += 1;
        }
        if pending[index] == 0 {
            ready.push_back(index);
        }
        expressions.push(expression);
    }

    let mut depth = vec![1; variables.len()];
    let mut values = HashMap::with_capacity(variables.len());
    while let Some(index) = ready.pop_front() {
        let name = &variables[index].name;
        if depth[index] > MAX_DEPENDENCY_DEPTH {
            return Err(variable_error(
                name,
                Error::new(
                    0,
                    format!("variable dependency depth exceeds {MAX_DEPENDENCY_DEPTH}"),
                ),
            ));
        }
        let value = expressions[index]
            .evaluate(|name, position| {
                values
                    .get(name)
                    .copied()
                    .ok_or_else(|| unknown(name, position))
            })
            .map_err(|error| variable_error(name, error))?;
        visit(index, value.dimension);
        values.insert(name.as_str(), value);
        for &dependent in &dependents[index] {
            depth[dependent] = depth[dependent].max(depth[index] + 1);
            pending[dependent] -= 1;
            if pending[dependent] == 0 {
                ready.push_back(dependent);
            }
        }
    }

    if let Some(index) = pending.iter().position(|&count| count != 0) {
        return Err(variable_error(
            &variables[index].name,
            Error::new(0, "cannot resolve a cyclic variable dependency"),
        ));
    }
    Ok(values)
}
