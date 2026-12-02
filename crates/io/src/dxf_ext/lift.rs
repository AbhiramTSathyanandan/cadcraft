//! Craneye CAD lift objects in DXF: a lift block's parameters as CADCraft xdata on its
//! BLOCK_RECORD, `1000 LIFT`, `1002 {`, the JSON text in `1000` strings, `1002 }`, beside the
//! `ARRAY` list an associative array keeps there ([`super::array_xdata`]). Other readers keep or
//! ignore them and see an ordinary block.

use cadcraft_doc::lift::LiftParams;
use craft_dxf::Tag;

use super::{APP, MAX_XDATA_ITEMS, json_chunks, xdata, xdata_list};

/// Label of the lift parameters list in CADCraft's xdata.
const LIST: &str = "LIFT";

/// The parameters as the xdata list's groups (without the `1001` that opens CADCraft's xdata),
/// split like an array's so no string passes the 255-byte limit even when its characters are
/// written as `\U+XXXX` escapes. Written clamped, so every number reads back.
pub(crate) fn lift_xdata(p: &LiftParams) -> Vec<Tag> {
    let Ok(json) = serde_json::to_string(&p.clone().clamped()) else { return Vec::new() };
    let safe = json_chunks(&json).concat();
    let mut v = vec![Tag::s(1000, LIST), Tag::s(1002, "{")];
    let (mut cur, mut cost) = (String::new(), 0usize);
    for c in safe.chars() {
        let n = if c.is_ascii() { 1 } else { 7 * c.len_utf16() };
        if cost + n > 240 {
            v.push(Tag::s(1000, std::mem::take(&mut cur)));
            cost = 0;
        }
        cur.push(c);
        cost += n;
    }
    if !cur.is_empty() {
        v.push(Tag::s(1000, cur));
    }
    v.push(Tag::s(1002, "}"));
    v
}

/// The lift parameters written by [`lift_xdata`] on a BLOCK_RECORD: `None` when the record has
/// none, `Some(Err(why))` when they are there but cannot be read (damaged, or a version this
/// build does not know), else the parameters, clamped.
pub(crate) fn read_lift(tags: &[Tag]) -> Option<Result<LiftParams, String>> {
    let x = xdata(tags, APP);
    // The list is there (its label followed by an opening brace) even when it is empty.
    let at = x.iter().position(|t| t.code == 1000 && t.str().trim().eq_ignore_ascii_case(LIST))?;
    x.get(at + 1).filter(|t| t.code == 1002 && t.str().trim() == "{")?;
    let mut text = String::new();
    for t in xdata_list(x, LIST).iter().take(MAX_XDATA_ITEMS).filter(|t| t.code == 1000) {
        text.push_str(&t.str());
    }
    Some(serde_json::from_str::<LiftParams>(&text).map(LiftParams::clamped).map_err(|e| e.to_string()))
}
