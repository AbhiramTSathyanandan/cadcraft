//! Craneye CAD lift objects: the parameters of cranes, loads, rigging and site objects.
//!
//! This crate holds the parameter types, their limits and their serialisation, and the recipes
//! that turn parameters into drawn primitives (`build`, `anchors`). All lengths are metres and
//! all angles degrees; the document layer scales to drawing units.
//!
//! No crane models, load charts or capacity figures live here: shapes only.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod grips;
mod limits;
mod params;
mod prim;
mod recipe;

pub use grips::{DragMods, GripId, GripShape, LiftGrip, Reach, missing_grip_reason};
pub use limits::{Limits, MAX_LABEL_CHARS, ObjectLimits, Range, Steps, dim_limits, dim_range, limits, object_limits};
pub use params::*;
pub use prim::{Part, Piece, Prim, TEXT_CHAR_W};
pub use recipe::defaults::{PROVENANCE, RIG_DEFAULT_LEG_ANGLE_DEG, Source, proportion_source, source_text};
pub use recipe::dims::{ClampedDim, clamped_dims, dims_not_used, effective_dims};
pub use recipe::rigging::{rigging_for_picks, short_legs};
pub use recipe::{Anchors, ObjectPoints, anchors, build, faces_rear, object_points};

#[cfg(test)]
mod tests;
