use std::fmt;

pub(crate) const MAX_EXPRESSION_LENGTH: usize = 256;
const MAX_PARENTHESES_DEPTH: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dimension {
    Scalar,
    Length,
    Angle,
}

impl fmt::Display for Dimension {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Scalar => "scalar",
            Self::Length => "length",
            Self::Angle => "angle",
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Value {
    pub dimension: Dimension,
    pub number: f64,
}

#[derive(Debug)]
pub(crate) struct Error {
    pub position: usize,
    pub message: String,
}

impl Error {
    pub fn new(position: usize, message: impl Into<String>) -> Self {
        Self {
            position,
            message: message.into(),
        }
    }
}

fn finite(dimension: Dimension, number: f64, position: usize) -> Result<Value, Error> {
    if !number.is_finite() {
        return Err(Error::new(position, "the expression result must be finite"));
    }
    Ok(Value {
        dimension,
        number: if number == 0.0 { 0.0 } else { number },
    })
}

#[derive(Clone, Copy)]
enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operator {
    fn apply(self, left: Value, right: Value, position: usize) -> Result<Value, Error> {
        use Dimension::Scalar;
        let (dimension, number) = match self {
            Self::Add | Self::Subtract if left.dimension != right.dimension => {
                return Err(Error::new(
                    position,
                    format!(
                        "addition and subtraction require matching dimensions, received {} and {}",
                        left.dimension, right.dimension
                    ),
                ));
            }
            Self::Add => (left.dimension, left.number + right.number),
            Self::Subtract => (left.dimension, left.number - right.number),
            Self::Multiply if left.dimension == Scalar => {
                (right.dimension, left.number * right.number)
            }
            Self::Multiply if right.dimension == Scalar => {
                (left.dimension, left.number * right.number)
            }
            Self::Multiply => {
                return Err(Error::new(
                    position,
                    "multiplication requires a scalar operand",
                ));
            }
            Self::Divide if right.number == 0.0 => {
                return Err(Error::new(position, "division by zero"));
            }
            Self::Divide if right.dimension == Scalar => {
                (left.dimension, left.number / right.number)
            }
            Self::Divide if left.dimension == right.dimension => {
                (Scalar, left.number / right.number)
            }
            Self::Divide => {
                return Err(Error::new(
                    position,
                    format!(
                        "division cannot combine {} and {}",
                        left.dimension, right.dimension
                    ),
                ));
            }
        };
        finite(dimension, number, position)
    }
}

// The parser emits postfix operations so dependency traversal never recurses through parsers.
#[derive(Clone, Copy)]
enum Instruction<'a> {
    Literal(Value),
    Reference(&'a str, usize),
    Negate,
    Binary(Operator, usize),
}

pub(crate) struct Expression<'a>(Vec<Instruction<'a>>);

impl<'a> Expression<'a> {
    pub fn parse(source: &'a str) -> Result<Self, Error> {
        if source.is_empty()
            || source
                .encode_utf16()
                .take(MAX_EXPRESSION_LENGTH + 1)
                .count()
                > MAX_EXPRESSION_LENGTH
        {
            return Err(Error::new(
                0,
                format!("expected a source of 1–{MAX_EXPRESSION_LENGTH} UTF-16 code units"),
            ));
        }
        let mut parser = Parser {
            source,
            cursor: 0,
            instructions: Vec::new(),
        };
        parser.sum(0)?;
        if parser.peek().is_some() {
            return Err(Error::new(parser.cursor, "unexpected token"));
        }
        Ok(Self(parser.instructions))
    }

    pub fn references(&self) -> impl Iterator<Item = (&'a str, usize)> + '_ {
        self.0.iter().filter_map(|instruction| match *instruction {
            Instruction::Reference(name, position) => Some((name, position)),
            _ => None,
        })
    }

    pub fn evaluate(
        &self,
        resolve: impl Fn(&str, usize) -> Result<Value, Error>,
    ) -> Result<Value, Error> {
        let mut values = Vec::new();
        for instruction in &self.0 {
            match *instruction {
                Instruction::Literal(value) => values.push(value),
                Instruction::Reference(name, position) => values.push(resolve(name, position)?),
                Instruction::Negate => {
                    let operand = values.last_mut().expect("postfix unary operand");
                    if operand.number != 0.0 {
                        operand.number = -operand.number;
                    }
                }
                Instruction::Binary(operator, position) => {
                    let right = values.pop().expect("postfix right operand");
                    let left = values.last_mut().expect("postfix left operand");
                    *left = operator.apply(*left, right, position)?;
                }
            }
        }
        Ok(values.pop().expect("parsed expression result"))
    }
}

pub(crate) fn whitespace(character: char) -> bool {
    matches!(character,
        '\u{0009}'..='\u{000d}' | ' ' | '\u{00a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
        | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

fn identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn identifier_continue(byte: u8) -> bool {
    identifier_start(byte) || byte.is_ascii_digit()
}

pub(crate) fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= 64 && bytes.next().is_some_and(identifier_start) && bytes.all(identifier_continue)
}

fn digit_count(source: &[u8]) -> usize {
    source
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count()
}

fn decimal_end(source: &[u8]) -> Option<usize> {
    let integer_end = digit_count(source);
    let mut end = integer_end;
    if source.get(end) == Some(&b'.') {
        end += 1 + digit_count(&source[end + 1..]);
    }
    if end == 0 || (integer_end == 0 && end == 1) {
        return None;
    }
    if matches!(source.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(source.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let digits = digit_count(&source[exponent..]);
        if digits > 0 {
            end = exponent + digits;
        }
    }
    Some(end)
}

pub(crate) fn plain_number(source: &str) -> bool {
    let bytes = source.as_bytes();
    let unsigned = match bytes.first() {
        Some(b'+' | b'-') => &bytes[1..],
        _ => bytes,
    };
    decimal_end(unsigned) == Some(unsigned.len())
}

fn literal(number: f64, unit: &str, position: usize) -> Result<Value, Error> {
    if !number.is_finite() {
        return Err(Error::new(position, "numeric literals must be finite"));
    }
    use Dimension::{Angle, Length, Scalar};
    let (dimension, factor) = match unit {
        "" => (Scalar, 1.0),
        "um" => (Length, 0.001),
        "mm" => (Length, 1.0),
        "cm" => (Length, 10.0),
        "m" => (Length, 1000.0),
        "in" => (Length, 25.4),
        "ft" => (Length, 304.8),
        "deg" => (Angle, std::f64::consts::PI / 180.0),
        "rad" => (Angle, 1.0),
        _ => return Err(Error::new(position, format!("unsupported unit {unit}"))),
    };
    finite(dimension, number * factor, position)
}

struct Parser<'a> {
    source: &'a str,
    cursor: usize,
    instructions: Vec<Instruction<'a>>,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        let remaining = &self.source[self.cursor..];
        let trimmed = remaining.trim_start_matches(whitespace);
        self.cursor += remaining.len() - trimmed.len();
        trimmed.as_bytes().first().copied()
    }

    fn sum(&mut self, depth: usize) -> Result<(), Error> {
        self.product(depth)?;
        while let Some(operator @ (b'+' | b'-')) = self.peek() {
            let position = self.cursor;
            self.cursor += 1;
            self.product(depth)?;
            let operator = if operator == b'+' {
                Operator::Add
            } else {
                Operator::Subtract
            };
            self.instructions
                .push(Instruction::Binary(operator, position));
        }
        Ok(())
    }

    fn product(&mut self, depth: usize) -> Result<(), Error> {
        self.unary(depth)?;
        while let Some(operator @ (b'*' | b'/')) = self.peek() {
            let position = self.cursor;
            self.cursor += 1;
            self.unary(depth)?;
            let operator = if operator == b'*' {
                Operator::Multiply
            } else {
                Operator::Divide
            };
            self.instructions
                .push(Instruction::Binary(operator, position));
        }
        Ok(())
    }

    fn unary(&mut self, depth: usize) -> Result<(), Error> {
        let mut negate = false;
        while let Some(operator @ (b'+' | b'-')) = self.peek() {
            negate ^= operator == b'-';
            self.cursor += 1;
        }
        self.primary(depth)?;
        if negate {
            self.instructions.push(Instruction::Negate);
        }
        Ok(())
    }

    fn primary(&mut self, depth: usize) -> Result<(), Error> {
        match self.peek() {
            Some(b'#') => self.reference(),
            Some(b'(') => {
                if depth == MAX_PARENTHESES_DEPTH {
                    return Err(Error::new(
                        self.cursor,
                        "parentheses exceed the depth limit of 32",
                    ));
                }
                self.cursor += 1;
                self.sum(depth + 1)?;
                if self.peek() != Some(b')') {
                    return Err(Error::new(self.cursor, "expected a closing parenthesis"));
                }
                self.cursor += 1;
                Ok(())
            }
            Some(b'0'..=b'9' | b'.') => self.number(),
            _ => Err(Error::new(
                self.cursor,
                "expected a number, #variable, or parenthesized expression",
            )),
        }
    }

    fn reference(&mut self) -> Result<(), Error> {
        let position = self.cursor;
        let start = position + 1;
        let bytes = &self.source.as_bytes()[start..];
        if !bytes.first().copied().is_some_and(identifier_start) {
            return Err(Error::new(position, "expected a variable name after #"));
        }
        self.cursor = start
            + bytes
                .iter()
                .take_while(|&&byte| identifier_continue(byte))
                .count();
        self.instructions.push(Instruction::Reference(
            &self.source[start..self.cursor],
            position,
        ));
        Ok(())
    }

    fn number(&mut self) -> Result<(), Error> {
        let position = self.cursor;
        let remaining = &self.source[position..];
        let length = decimal_end(remaining.as_bytes())
            .ok_or_else(|| Error::new(position, "expected a decimal number"))?;
        let number = remaining[..length]
            .parse::<f64>()
            .map_err(|_| Error::new(position, "invalid decimal number"))?;
        self.cursor += length;
        self.peek();
        let unit_start = self.cursor;
        self.cursor += self.source.as_bytes()[unit_start..]
            .iter()
            .take_while(|byte| byte.is_ascii_alphabetic())
            .count();
        self.instructions.push(Instruction::Literal(literal(
            number,
            &self.source[unit_start..self.cursor],
            position,
        )?));
        Ok(())
    }
}
