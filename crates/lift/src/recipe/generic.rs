//! PLACEHOLDER recipe for the six crane types that do not have their own yet (rough-terrain,
//! truck-mounted, tower, mobile tower, mini/spider, pick-and-carry). It draws a chassis box, a
//! superstructure box, a straight boom line from the pivot to the tip and the hook, from the
//! same anchors the real recipes use, so every type is drawable and posable. It is not meant to
//! read as the type; each type gets its own recipe in a later phase.

use cadcraft_geom::Vec2;

use super::{AFrame, Frame};
use crate::params::CraneParams;
use crate::prim::{Part, Piece, Sink};

const BOX_H: f64 = 1.5;
const HOUSE_HALF_L: f64 = 1.5;
/// House half-width in plan.
const HOUSE_HALF_W: f64 = 1.0;
const HOUSE_H: f64 = 1.2;

/// Length and width of the chassis box: what the parameters give, or a nominal size for a type
/// that has none (a tower's base has only a width).
fn size(c: &CraneParams) -> (f64, f64) {
    let ch = &c.chassis;
    let width = if ch.width_m > 0.0 {
        ch.width_m
    } else if ch.track_gauge_m > 0.0 {
        ch.track_gauge_m + ch.track_shoe_m
    } else {
        2.5
    };
    let length = if ch.length_m > 0.0 { ch.length_m } else { width.max(2.0) };
    (length, width)
}

/// The top of the chassis, or of the mast on a tower.
fn base_top(c: &CraneParams) -> f64 {
    BOX_H.max(c.chassis.mast_height_m)
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let top = base_top(c) + HOUSE_H;
    let o = Vec2::new(0.0, top);
    Frame {
        pivot: Vec2::new(0.0, base_top(c) + HOUSE_H / 2.0),
        boom_depth: 0.0,
        boom_base: super::defaults::AT.boom_base,
        tail: super::tail_swing(-HOUSE_HALF_L, HOUSE_HALF_W, None),
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: super::Hang::JibTip,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (l, _) = size(c);
    s.part(Part::Chassis).rect(Piece::Outline, -l / 2.0, 0.0, l / 2.0, BOX_H);
    if c.chassis.mast_height_m > BOX_H {
        s.line(Piece::Mast, Vec2::new(0.0, BOX_H), Vec2::new(0.0, c.chassis.mast_height_m));
    }
}

pub(crate) fn upper_elevation(f: &Frame, s: &mut Sink) {
    let y0 = f.pivot.y - HOUSE_H / 2.0;
    s.part(Part::Superstructure).rect(Piece::House, -HOUSE_HALF_L, y0, HOUSE_HALF_L, y0 + HOUSE_H);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let (l, w) = size(c);
    s.part(Part::Chassis).rect(Piece::Outline, -l / 2.0, -w / 2.0, l / 2.0, w / 2.0);
}

pub(crate) fn upper_plan(s: &mut Sink) {
    s.part(Part::Superstructure).rect(Piece::House, -HOUSE_HALF_L, -HOUSE_HALF_W, HOUSE_HALF_L, HOUSE_HALF_W);
}
