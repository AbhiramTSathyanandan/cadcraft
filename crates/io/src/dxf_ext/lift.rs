//! Craneye CAD lift objects in DXF: a lift block's parameters as CADCraft xdata on its
//! BLOCK_RECORD, `1000 LIFT`, `1002 {`, the JSON text in `1000` strings, `1002 }`, beside the
//! `ARRAY` list an associative array keeps there and in the same encoding
//! ([`super::json_list_xdata`]). Other readers keep or ignore them and see an ordinary block.

use cadcraft_doc::lift::LiftParams;
use craft_dxf::Tag;

use super::{APP, json_list_text, json_list_xdata, xdata};

/// Label of the lift parameters list in CADCraft's xdata.
const LIST: &str = "LIFT";

/// The parameters as the xdata list's groups (without the `1001` that opens CADCraft's xdata).
/// Written clamped, so every number reads back.
pub(crate) fn lift_xdata(p: &LiftParams) -> Vec<Tag> {
    let Ok(json) = serde_json::to_string(&p.clone().clamped()) else { return Vec::new() };
    json_list_xdata(LIST, &json)
}

/// The lift parameters written by [`lift_xdata`] on a BLOCK_RECORD: `None` when the record has
/// none, `Some(Err(why))` when they are there but cannot be read (damaged, or a version this
/// build does not know), else the parameters, clamped.
pub(crate) fn read_lift(tags: &[Tag]) -> Option<Result<LiftParams, String>> {
    let text = json_list_text(xdata(tags, APP), LIST)?;
    Some(serde_json::from_str::<LiftParams>(&text).map(LiftParams::clamped).map_err(|e| e.to_string()))
}
