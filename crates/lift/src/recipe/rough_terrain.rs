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
use super::dims::given;
use super::outriggers::{self, Style};
use super::{AFrame, Frame, Hang, counterweight_plan, slabs_elevation, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Sink};

/// Lengths along the carrier scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / RT_LEN
}

/// The slew centre's distance behind the carrier front: the engineer's, or the middle.
pub(crate) fn slew_from_front(c: &CraneParams) -> f64 {
    given(c, DimField::SlewCentreFromFront).map_or(c.chassis.length_m / 2.0, |v| v.min(c.chassis.length_m))
}

/// Front and rear ends along x: by default the slew centre is in the middle of the carrier.
fn ends(c: &CraneParams) -> (f64, f64) {
    let front = slew_from_front(c);
    (front, front - c.chassis.length_m)
}

/// The middle of the carrier along x (0 when the slew centre is there).
fn middle(c: &CraneParams) -> f64 {
    slew_from_front(c) - c.chassis.length_m / 2.0
}

/// The two axles, either side of the carrier's middle.
fn axles(c: &CraneParams) -> [f64; 2] {
    let half = d::RT_WHEELBASE * k(c) / 2.0;
    let m = middle(c);
    [m + half, m - half]
}

/// The tyre radius, held so the two tyres never meet on a short carrier.
fn tyre_r(c: &CraneParams) -> f64 {
    d::RT_TYRE_R.min(d::RT_WHEELBASE * k(c) * 0.45)
}

/// The counterweight's radius behind the slew centre: the engineer's tail swing, or the class's.
pub(crate) fn tail_radius(c: &CraneParams) -> f64 {
    given(c, DimField::TailSwing).unwrap_or(d::RT_TAIL)
}

/// The boom foot pin: the engineer's, or the class's.
pub(crate) fn pivot(c: &CraneParams) -> Vec2 {
    Vec2::new(given(c, DimField::BoomPivotOffset).unwrap_or(d::RT_PIVOT_X), given(c, DimField::BoomPivotHeight).unwrap_or(d::RT_PIVOT_H))
}

fn cw_front(c: &CraneParams) -> f64 {
    -tail_radius(c) + d::RT_CW_DEPTH
}

/// Box beams just outside the axles, either side of the carrier's middle.
pub(crate) fn style(c: &CraneParams) -> Style {
    let x = given(c, DimField::OutriggerSpreadLong).map_or(d::RT_OR_LONG * k(c) / 2.0, |s| s / 2.0);
    let m = middle(c);
    Style::Box { stations: [m + x, m - x], full_span: given(c, DimField::OutriggerSpreadTrans).unwrap_or(d::RT_OR_TRANS) }
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(cw_front(c), d::RT_HOUSE_HALF_W, (c.counterweight.slabs > 0).then_some(tail_radius(c)));
    let o = Vec2::new(0.0, d::RT_HOUSE_TOP);
    Frame {
        pivot: pivot(c),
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
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), base, d::RT_HOUSE_FRONT, d::RT_HOUSE_TOP).rect(
        Piece::CraneCab,
        d::RT_CAB_X0,
        base,
        d::RT_CAB_X1,
        base + d::RT_CAB_H,
    );
    slabs_elevation(s, c.counterweight.slabs, 1, -tail_radius(c), d::RT_CW_DEPTH, base, d::RT_CW_H);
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
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), -hw, d::RT_HOUSE_FRONT, hw).rect(
        Piece::CraneCab,
        d::RT_CAB_X0,
        d::PLAN_CAB_Y0,
        d::RT_CAB_X1,
        hw - 0.05,
    );
    if c.counterweight.slabs > 0 {
        counterweight_plan(s, cw_front(c), tail_radius(c), hw);
    }
}
