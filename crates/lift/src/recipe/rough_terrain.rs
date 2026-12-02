//! The rough-terrain crane: a short carrier on two axles near its ends with large tyres, no
//! driver cab, one cab on the superstructure beside the boom, a fixed counterweight at the rear,
//! and a telescopic boom whose foot is behind the slew centre so that, lowered and slewed
//! forward, it rests over the front of the carrier. Outriggers are box beams just outside the
//! axles.
//!
//! Proportions from published figures of the Grove RT540E class (`defaults::RT_*`, each marked
//! published or estimated); the drawing is our own.

use cadcraft_geom::Vec2;

use super::defaults::{self as d, RT_LEN};
use super::outriggers::{self, Style};
use super::{AFrame, Frame, Hang, counterweight_plan, slabs_elevation, tail_swing};
use crate::params::CraneParams;
use crate::prim::{Part, Piece, Sink};

/// Lengths along the carrier scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / RT_LEN
}

/// Front and rear ends along x: the slew centre is in the middle of the carrier.
fn ends(c: &CraneParams) -> (f64, f64) {
    let half = c.chassis.length_m / 2.0;
    (half, -half)
}

/// The two axles, either side of the slew centre.
fn axles(c: &CraneParams) -> [f64; 2] {
    let half = d::RT_WHEELBASE * k(c) / 2.0;
    [half, -half]
}

/// The tyre radius, held so the two tyres never meet on a short carrier.
fn tyre_r(c: &CraneParams) -> f64 {
    d::RT_TYRE_R.min(d::RT_WHEELBASE * k(c) * 0.45)
}

fn cw_front() -> f64 {
    -d::RT_TAIL + d::RT_CW_DEPTH
}

/// Box beams just outside the axles.
pub(crate) fn style(c: &CraneParams) -> Style {
    let x = d::RT_OR_LONG * k(c) / 2.0;
    Style::Box { stations: [x, -x], full_span: d::RT_OR_TRANS }
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(cw_front(), d::RT_HOUSE_HALF_W, (c.counterweight.slabs > 0).then_some(d::RT_TAIL));
    let o = Vec2::new(0.0, d::RT_HOUSE_TOP);
    Frame {
        pivot: Vec2::new(d::RT_PIVOT_X, d::RT_PIVOT_H),
        boom_depth: d::RT_BOOM_DEPTH,
        boom_base: d::RT_BOOM_BASE,
        tail,
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::JibTip,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let r = tyre_r(c);
    let lift = if outriggers::on_outriggers(c) { d::WHEEL_LIFT } else { 0.0 };
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, lift + r * d::BODY_UNDER_TYRE, front, d::RT_DECK);
    for x in axles(c) {
        let centre = Vec2::new(x, r + lift);
        s.circle(Piece::Wheel, centre, r).circle(Piece::Hub, centre, r * d::HUB_RATIO);
    }
    outriggers::elevation(c, &style(c), d::RT_DECK, s);
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let base = d::RT_DECK;
    s.part(Part::Superstructure).rect(Piece::House, cw_front(), base, d::RT_HOUSE_FRONT, d::RT_HOUSE_TOP).rect(
        Piece::CraneCab,
        d::RT_CAB_X0,
        base,
        d::RT_CAB_X1,
        base + d::RT_CAB_H,
    );
    slabs_elevation(s, c.counterweight.slabs, 1, -d::RT_TAIL, d::RT_CW_DEPTH, base, d::RT_CW_H);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let hw = c.chassis.width_m / 2.0;
    let r = tyre_r(c);
    let tw = d::RT_TYRE_W.min(hw);
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, -hw, front, hw);
    for x in axles(c) {
        s.rect(Piece::Wheel, x - r, hw - tw, x + r, hw).rect(Piece::Wheel, x - r, -hw, x + r, -hw + tw);
    }
    outriggers::plan(c, &style(c), hw, s);
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::RT_HOUSE_HALF_W;
    // The cab beside the boom, on the crane's left.
    s.part(Part::Superstructure).rect(Piece::House, cw_front(), -hw, d::RT_HOUSE_FRONT, hw).rect(
        Piece::CraneCab,
        d::RT_CAB_X0,
        d::PLAN_CAB_Y0,
        d::RT_CAB_X1,
        hw - 0.05,
    );
    if c.counterweight.slabs > 0 {
        counterweight_plan(s, cw_front(), d::RT_TAIL, hw);
    }
}
