//! Craneye CAD lift-plan files: the published, versioned JSON format an engineer (or the
//! engineer's coding agent) writes and Craneye CAD draws.
//!
//! [`parse`] reads a file and either returns the typed [`LiftPlan`] or every problem it found,
//! each with the RFC 6901 pointer of the place in the file. The JSON Schema
//! ([`schema_json`]) describes the same format; a test keeps the two in step.
//!
//! The engineer owns the figures. A [`Figure`] is drawn as its `text`, exactly as typed; this
//! crate never turns a figure's text into a number and never reads a figure's `value`. Only
//! geometric numbers (lengths, angles, positions) are typed numbers, checked against the
//! drawable ranges of `cadcraft-lift`, and reported when outside them, never moved into range.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod checks;
mod model;
mod pointer;
mod schema;
pub mod validate;

pub use model::*;
pub use schema::{example_json, schema_json};
pub use validate::{MAX_DEPTH, MAX_FILE_BYTES, MAX_OBJECTS, MAX_PROBLEMS, Problem};

/// The `format` every lift-plan file names.
pub const FORMAT: &str = "craneye-lift-plan";
/// The only version this build reads.
pub const VERSION: u32 = 1;
/// The fixed note on every sheet drawn from a lift-plan file. A file cannot change or remove it.
pub const DISCLAIMER: &str = "Figures supplied by the engineer; not checked by Craneye.";

/// Reads a lift-plan file. On failure, every problem found (at most [`MAX_PROBLEMS`]), sorted
/// by pointer so they read in file order.
pub fn parse(bytes: &[u8]) -> Result<LiftPlan, Vec<Problem>> {
    let value = validate::check(bytes)?;
    serde_json::from_value(value).map_err(|e| vec![Problem::new("unreadable", "", format!("the file passed its checks but could not be read: {e}"))])
}
