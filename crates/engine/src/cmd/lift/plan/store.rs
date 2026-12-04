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

use cadcraft_doc::{Drawing, Entity, EntityKind, Handle, RawTag, xdata_of};

/// The xdata application of everything a lift plan draws.
pub(crate) const APP: &str = "CRANEYE_PLAN";
const TAG: &str = "LIFTPLAN";
/// The two kinds of marker points: the plan's file, and the checks of its last draw.
pub(crate) const DATA: &str = "LIFTPLANDATA";
pub(crate) const CHECKS: &str = "LIFTPLANCHECKS";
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
        [mark, plan, ..] if mark.value == DATA || mark.value == CHECKS => Some((plan.value.as_str(), "data", "")),
        _ => None,
    }
}

/// The place in the file `e` was drawn from (an RFC 6901 pointer).
pub(crate) fn pointer_of(e: &Entity) -> Option<&str> {
    match xdata_of(&e.common.xdata, APP)? {
        [mark, _plan, _role, pointer, ..] if mark.value == TAG => Some(pointer.value.as_str()),
        _ => None,
    }
}

/// The name of the layout that holds the entity `plan_id` drew under `role`.
pub(crate) fn layout_of_role(d: &Drawing, plan_id: &str, role: &str) -> Option<String> {
    d.layouts.iter().find(|l| l.entities.iter().any(|e| tag_of(e).is_some_and(|(p, r, _)| p == plan_id && r == role))).map(|l| l.name.clone())
}

/// What an entity looks like, for telling later whether someone changed it: its layer, colour,
/// linetype and geometry, and for a lift object its parameters. Numbers are rounded to a
/// millionth before hashing, so a save and reopen that re-reads a float differently in the last
/// digits changes nothing, and the hash is FNV-1a, which no Rust release changes, so a drawing
/// saved by one build is read the same by another.
pub(crate) fn fingerprint(d: &Drawing, e: &Entity) -> String {
    let raw = format!("{}|{:?}|{:?}|{}|{:?}", e.common.layer, e.common.color, e.common.linetype, shape(&e.kind), d.lift_of(e.handle));
    format!("{:016x}", fnv1a(round_numbers(&raw).as_bytes()))
}

/// What of an entity a person changes by editing it: for most kinds all of it, but a saved and
/// reopened drawing writes a few things down differently (a text's insertion point from its
/// alignment point, a dimension's measurement and text position and its rendered block, a block
/// reference's attribute display properties), and those are left out.
fn shape(k: &EntityKind) -> String {
    match k {
        EntityKind::Text(t) => format!("text {:?} {:?} {:?} {:?}", t.align_pt.unwrap_or(t.insert), t.height, t.rotation, t.value),
        EntityKind::Dimension(m) => {
            format!("dim {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}", m.kind, m.defpt, m.p13, m.p14, m.p15, m.p16, m.text, m.style)
        }
        EntityKind::Insert(i) => format!("insert {:?} {:?} {:?} {:?}", i.block, i.insert, i.rotation, i.scale),
        k => format!("{k:?}"),
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3))
}

/// `s` with every number outside a quoted string written to six decimals (geometry only: quoted
/// text, where a figure's text lives, is kept exactly as it is).
fn round_numbers(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let (mut i, mut quoted) = (0usize, false);
    while let Some(&c) = b.get(i) {
        if quoted {
            out.push(c);
            match (c, b.get(i + 1)) {
                ('\\', Some(&n)) => {
                    out.push(n);
                    i += 1;
                }
                ('"', _) => quoted = false,
                _ => {}
            }
            i += 1;
            continue;
        }
        if c == '"' {
            quoted = true;
            out.push(c);
            i += 1;
            continue;
        }
        let starts = c.is_ascii_digit() || (c == '-' && b.get(i + 1).is_some_and(char::is_ascii_digit));
        let in_word = i > 0 && b.get(i - 1).is_some_and(|p| p.is_alphanumeric() || *p == '_');
        if starts && !in_word {
            let mut j = i + 1;
            while let Some(&n) = b.get(j) {
                let after_e = j > 0 && b.get(j - 1).is_some_and(|p| matches!(p, 'e' | 'E'));
                if n.is_ascii_digit() || matches!(n, '.' | 'e' | 'E') || (matches!(n, '-' | '+') && after_e) {
                    j += 1;
                } else {
                    break;
                }
            }
            let token: String = b.get(i..j).unwrap_or_default().iter().collect();
            match token.parse::<f64>() {
                Ok(v) if v.is_finite() => {
                    let r = format!("{v:.6}");
                    out.push_str(if r == "-0.000000" { "0.000000" } else { &r });
                }
                _ => out.push_str(&token),
            }
            i = j;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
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
pub(crate) fn markers(kind: &str, plan_id: &str, text: &str) -> Vec<Vec<RawTag>> {
    let chunks: Vec<&[u8]> = text.as_bytes().chunks(CHUNK).collect();
    let groups: Vec<&[&[u8]]> = chunks.chunks(PER_MARKER).collect();
    let count = groups.len();
    groups
        .iter()
        .enumerate()
        .map(|(i, part)| {
            let mut tags = vec![
                RawTag { code: 1000, value: kind.into() },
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

fn unhex(s: &str, out: &mut Vec<u8>) -> Option<()> {
    let digit = |c: u8| (c as char).to_digit(16).and_then(|d| u8::try_from(d).ok());
    for pair in s.as_bytes().chunks(2) {
        let [a, b] = pair else { return None };
        out.push(digit(*a)? << 4 | digit(*b)?);
    }
    Some(())
}

/// The text kept in the drawing for plan `plan_id` under marker `kind` ([`DATA`] or [`CHECKS`]),
/// put together from its markers: `None` when there is none, a piece is missing, or the pieces do
/// not make the text they were cut from.
pub(crate) fn stored(d: &Drawing, plan_id: &str, kind: &str) -> Option<String> {
    let mut parts: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    for e in entities(d) {
        let Some([mark, plan, index, count, rest @ ..]) = xdata_of(&e.common.xdata, APP) else { continue };
        if mark.value != kind || plan.value != plan_id {
            continue;
        }
        let (Ok(i), Ok(n)) = (index.value.trim().parse::<usize>(), count.value.trim().parse::<usize>()) else { return None };
        let mut bytes = Vec::new();
        for t in rest.iter().filter(|t| t.code == 1004) {
            unhex(&t.value, &mut bytes)?;
        }
        parts.push((i, n, bytes));
    }
    parts.sort_by_key(|p| p.0);
    let n = parts.first()?.1;
    if parts.len() != n || parts.iter().enumerate().any(|(i, p)| p.0 != i || p.1 != n) {
        return None;
    }
    String::from_utf8(parts.into_iter().flat_map(|p| p.2).collect()).ok()
}

/// The ids of the plans drawn in `d`.
pub(crate) fn plan_ids(d: &Drawing) -> BTreeSet<String> {
    entities(d).filter_map(|e| tag_of(e).map(|(p, _, _)| p.to_string())).collect()
}
