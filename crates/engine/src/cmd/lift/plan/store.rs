//! What a drawn lift plan leaves in the drawing besides its geometry: the tag every drawn entity
//! carries, and the lift-plan file itself.
//!
//! Every entity `lift.plan.draw` makes carries xdata of application `CRANEYE_PLAN`:
//! `1000 LIFTPLAN, 1000 <planId>, 1000 <role>, 1000 <source pointer>, 1000 <fingerprint>`. A
//! redraw of the same plan removes exactly those entities; the fingerprint, the entity as drawn,
//! tells which of them the user changed since. It is not the `CRANEYE` application, which zones
//! and hook attachments keep as one record each.
//!
//! The file (the plan as read, `x-` keys included) is kept on marker points on layer
//! `LIFT-PLAN-DATA`, which does not plot: `1000 LIFTPLANDATA, 1000 <planId>, 1071 <index>, 1071
//! <count>`, then the file's bytes as `1004` chunks (task-3-findings.md: the drawing model has no
//! named dictionary of its own to keep it in, and xdata already survives DXF saves).

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};

use cadcraft_doc::{Drawing, Entity, Handle, RawTag, xdata_of};

/// The xdata application of everything a lift plan draws.
pub(crate) const APP: &str = "CRANEYE_PLAN";
const TAG: &str = "LIFTPLAN";
const DATA: &str = "LIFTPLANDATA";
/// The layer of the markers that keep the file.
pub(crate) const DATA_LAYER: &str = "LIFT-PLAN-DATA";
/// Bytes per `1004` group, and groups per marker (well inside an entity's 16 KB of xdata).
const CHUNK: usize = 127;
const PER_MARKER: usize = 96;

/// The tag of a drawn entity: the plan, its role, the file pointer it was drawn from, and what it
/// looked like when drawn.
pub(crate) fn tag(plan_id: &str, role: &str, pointer: &str, fingerprint: &str) -> Vec<RawTag> {
    [TAG, plan_id, role, pointer, fingerprint].iter().map(|v| RawTag { code: 1000, value: (*v).to_string() }).collect()
}

/// The plan id, role and fingerprint `e` was tagged with.
pub(crate) fn tag_of(e: &Entity) -> Option<(&str, &str, &str)> {
    match xdata_of(&e.common.xdata, APP)? {
        [mark, plan, role, _pointer, print, ..] if mark.value == TAG => Some((plan.value.as_str(), role.value.as_str(), print.value.as_str())),
        [mark, plan, ..] if mark.value == DATA => Some((plan.value.as_str(), "data", "")),
        _ => None,
    }
}

/// What an entity looks like, for telling later whether someone changed it: its layer, colour,
/// linetype and geometry, and for a lift object its parameters.
pub(crate) fn fingerprint(d: &Drawing, e: &Entity) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    e.common.layer.hash(&mut h);
    format!("{:?}{:?}{:?}{:?}", e.common.color, e.common.linetype, e.kind, d.lift_of(e.handle)).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Every entity in model space and on the layouts.
pub(crate) fn entities(d: &Drawing) -> impl Iterator<Item = &std::sync::Arc<Entity>> {
    std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities)).flat_map(|s| s.iter())
}

/// Every handle in model space and on the layouts.
pub(crate) fn handles(d: &Drawing) -> BTreeSet<Handle> {
    entities(d).map(|e| e.handle).collect()
}

/// The xdata groups of the markers that keep `text` for plan `plan_id`.
pub(crate) fn markers(plan_id: &str, text: &str) -> Vec<Vec<RawTag>> {
    let chunks: Vec<&[u8]> = text.as_bytes().chunks(CHUNK).collect();
    let groups: Vec<&[&[u8]]> = chunks.chunks(PER_MARKER).collect();
    let count = groups.len();
    groups
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let mut tags = vec![
                RawTag { code: 1000, value: DATA.into() },
                RawTag { code: 1000, value: plan_id.into() },
                RawTag { code: 1071, value: i.to_string() },
                RawTag { code: 1071, value: count.to_string() },
            ];
            tags.extend(part.iter().map(|c| RawTag { code: 1004, value: hex(c) }));
            tags
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(DIGITS.get(usize::from(b >> 4)).copied().unwrap_or(b'0')));
        s.push(char::from(DIGITS.get(usize::from(b & 15)).copied().unwrap_or(b'0')));
    }
    s
}
