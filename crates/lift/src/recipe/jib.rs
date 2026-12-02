//! Jibs on the boom head: fixed fly, swing-away and luffing.
//!
//! - **Fixed fly:** a lattice jib with a strut at the boom head and a stay from the strut's top to
//!   the jib tip, as the ERP's lift-plan sheet draws it (`LiftPlanSheet.tsx` `BoomMembers`: jib
//!   depth `max(0.6, boom depth × 0.5)`, strut to `(head.x − 1.2·cos(boom angle), head.y + 2.4)`).
//! - **Swing-away:** the fixed fly's construction plus the folding hinge at the boom head; a short
//!   one (under `JIB_SHORT_M`) has no strut.
//! - **Luffing:** a lattice jib with its own mast at the boom head (two struts), a pendant from the
//!   front strut to the jib head and a back stay from the back strut down the boom.
//!
//! Plan: the jib is a band on the boom axis from the boom tip to the projected jib tip. The jib
//! ground rule (the tip never below the hook block's height) lives in [`ground_offset`].

use std::cmp::Ordering;

use cadcraft_geom::Vec2;

use super::defaults as d;
use super::{Member, Pose};
use crate::limits::limits;
use crate::params::{CraneParams, JibKind};
use crate::prim::{Part, Piece, Sink};

/// The jib's depth for a boom `boom_depth` deep: the ERP sheet's rule, its 0.6 m floor at the
/// type's class scale (`hook_scale`: 1.0 on the four ported types, so they draw as the sheet does).
pub(crate) fn depth(boom_depth: f64, scale: f64) -> f64 {
    (d::JIB_MIN_DEPTH * scale).max(boom_depth * d::JIB_DEPTH_SHARE)
}

/// The offset range of `c`'s jib kind: a luffing jib luffs further.
pub(crate) fn offset_range(c: &CraneParams, kind: JibKind) -> crate::limits::Range {
    let l = limits(c.crane_type);
    if kind == JibKind::Luffing { l.jib_offset_luffing } else { l.jib_offset }
}

/// The ground rule: the jib's offset, reduced if need be so the jib tip comes no lower than the
/// boom tip or the hook block's height, whichever is lower; `None` when the offset stands. With
/// no offset that keeps the tip up, the range's minimum.
pub(crate) fn ground_offset(c: &CraneParams) -> Option<f64> {
    let j = c.jib?;
    let pose = Pose::of(c);
    let floor = pose.tip.y.min(d::min_hang_y(c.crane_type));
    // Only a tip below the floor, on a jib with a length (a NaN compares as neither).
    let below = pose.jib_tip.y.partial_cmp(&(floor - 1e-9)) == Some(Ordering::Less);
    if !below || j.length_m.partial_cmp(&0.0) != Some(Ordering::Greater) {
        return None;
    }
    let min = offset_range(c, j.kind).min;
    let v = (floor - pose.tip.y) / j.length_m;
    if !v.is_finite() || v > 1.0 {
        return Some(min);
    }
    // sin(angle − offset) ≥ v  ⇔  offset ≤ angle − asin(v), within ±90° of the boom.
    let most = c.boom.angle_deg - v.max(-1.0).asin().to_degrees();
    Some(most.max(min).min(j.offset_deg))
}

/// A lattice jib: two straight chords, zig-zag lacing and closed ends.
fn lattice(m: &Member, s: &mut Sink) {
    let h = m.depth / 2.0;
    for side in [h, -h] {
        s.line(Piece::JibChord, m.at(0.0, side), m.at(m.length, side));
    }
    let pitch = (m.depth * 1.5).max(0.5);
    let n = (m.length / pitch).floor().clamp(1.0, 500.0) as u32;
    let lace = (0..=n).map(|i| m.at((pitch * f64::from(i)).min(m.length), if i % 2 == 0 { h } else { -h })).collect();
    s.poly(Piece::JibLacing, lace, false);
    for t in [0.0, m.length] {
        s.line(Piece::JibLacing, m.at(t, h), m.at(t, -h));
    }
}

/// The fly jib's strut at the boom head and the stay from its top to the jib tip (the ERP sheet's,
/// at the type's class scale).
fn strut_and_stay(c: &CraneParams, head: Vec2, tip: Vec2, s: &mut Sink) {
    let k = d::hook_scale(c.crane_type);
    let top = Vec2::new(head.x - d::JIB_STRUT_BACK * k * c.boom.angle_deg.to_radians().cos(), head.y + d::JIB_STRUT_UP * k);
    s.line(Piece::JibStrut, head, top).line(Piece::JibStay, top, tip);
}

pub(crate) fn elevation(c: &CraneParams, pose: &Pose, s: &mut Sink) {
    let Some(j) = c.jib else { return };
    let (head, tip) = (pose.tip, pose.jib_tip);
    let axis = (tip - head).normalized();
    let k = d::hook_scale(c.crane_type);
    s.part(Part::Jib);
    lattice(&Member { foot: head, axis, length: j.length_m, depth: depth(pose.frame.boom_depth, k) }, s);
    match j.kind {
        JibKind::FixedFly => strut_and_stay(c, head, tip, s),
        JibKind::SwingAway => {
            s.circle(Piece::JibHinge, head, d::JIB_HINGE_R * k);
            if j.length_m >= d::JIB_SHORT_M {
                strut_and_stay(c, head, tip, s);
            }
        }
        JibKind::Luffing => {
            // The jib mast: two struts standing off the boom head, square to the boom.
            let (b, n) = (pose.dir, pose.dir.perp());
            let front = head + n * (d::JIB_MAST_H * k) + b * (d::JIB_MAST_SPREAD * k);
            let back = head + n * (d::JIB_MAST_H * k) - b * (d::JIB_MAST_SPREAD * k);
            let anchor = pose.frame.pivot + b * (c.boom.length_m * d::JIB_BACKSTAY_AT);
            s.line(Piece::JibStrut, head, front).line(Piece::JibStrut, head, back);
            s.line(Piece::JibPendant, front, tip).line(Piece::JibPendant, back, anchor);
        }
    }
}

pub(crate) fn plan(c: &CraneParams, pose: &Pose, s: &mut Sink) {
    let Some(j) = c.jib else { return };
    let along = pose.jib_tip.x - pose.tip.x;
    s.part(Part::Jib);
    let m = Member {
        foot: Vec2::new(pose.tip.x, 0.0),
        axis: Vec2::new(along / j.length_m.max(1e-9), 0.0),
        length: j.length_m,
        depth: depth(pose.frame.boom_depth, d::hook_scale(c.crane_type)) * d::PLAN_BOOM_W,
    };
    lattice(&m, s);
}
