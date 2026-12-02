//! Craneye CAD lift objects in DXF: a lift block's parameters as CADCraft xdata on its
//! BLOCK_RECORD, `1000 LIFT`, `1002 {`, the JSON text in `1000` strings, `1002 }`, beside the
//! `ARRAY` list an associative array keeps there and in the same encoding
//! ([`super::json_list_xdata`]); then `1000 LIFTGEOM`, `1002 {`, a fingerprint of the block's
//! entities as saved ([`cadcraft_doc::lift::geometry_fingerprint`]), `1002 }`. Other readers
//! keep or ignore them and see an ordinary block.

use cadcraft_doc::Entity;
use cadcraft_doc::lift::{LiftParams, geometry_fingerprint};
use craft_dxf::Tag;

use super::{APP, json_list_text, json_list_xdata, xdata};

/// Label of the lift parameters list in CADCraft's xdata.
const LIST: &str = "LIFT";
/// Label of the saved-geometry fingerprint list.
const GEOM: &str = "LIFTGEOM";

/// What a BLOCK_RECORD's lift xdata reads as: the parameters (clamped) and the saved-geometry
/// fingerprint when the record has one, or why the parameters could not be read.
pub(crate) type ReadLift = Result<(LiftParams, Option<String>), String>;

/// The parameters and the fingerprint of `entities` (the lift block's, as saved) as the xdata
/// lists' groups (without the `1001` that opens CADCraft's xdata). Written clamped, so every
/// number reads back.
pub(crate) fn lift_xdata<'a>(p: &LiftParams, entities: impl Iterator<Item = &'a Entity>) -> Vec<Tag> {
    let Ok(json) = serde_json::to_string(&p.clone().clamped()) else { return Vec::new() };
    let mut v = json_list_xdata(LIST, &json);
    v.extend(json_list_xdata(GEOM, &geometry_fingerprint(entities)));
    v
}

/// The lift xdata written by [`lift_xdata`] on a BLOCK_RECORD: `None` when the record has no
/// parameters, `Some(Err(why))` when they are there but cannot be read (damaged, or a version
/// this build does not know), else the parameters, clamped, and the fingerprint if there is one
/// (a record written before fingerprints, or by a tool that kept only the parameters, has none).
pub(crate) fn read_lift(tags: &[Tag]) -> Option<ReadLift> {
    let x = xdata(tags, APP);
    let text = json_list_text(x, LIST)?;
    let geom = json_list_text(x, GEOM);
    Some(serde_json::from_str::<LiftParams>(&text).map(|p| (p.clamped(), geom)).map_err(|e| e.to_string()))
}
