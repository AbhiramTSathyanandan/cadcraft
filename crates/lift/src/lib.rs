//! Craneye CAD lift objects: the parameters of cranes, loads, rigging and site objects.
//!
//! This crate holds only the parameter types, their limits and their serialisation. Turning
//! parameters into drawn geometry is a later layer. All lengths are metres and all angles
//! degrees; the recipe that draws an object scales to drawing units.
//!
//! No crane models, load charts or capacity figures live here: shapes only.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

mod limits;
mod params;

pub use limits::{Limits, MAX_LABEL_CHARS, ObjectLimits, Range, Steps, limits, object_limits};
pub use params::*;

#[cfg(test)]
mod tests;
