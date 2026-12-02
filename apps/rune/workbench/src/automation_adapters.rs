//! Typed CAD operations shared by automation hosts. The host owns draft identity,
//! review and publication. Mutations act on the candidate supplied by that host.

pub mod drawing;
pub mod fabrication;
pub mod inspection;
pub mod modeling;
pub mod texture;

#[cfg(test)]
mod tests;

use crate::Error;

fn invalid(message: &str) -> Error {
    Error::InvalidParams(message.into())
}
