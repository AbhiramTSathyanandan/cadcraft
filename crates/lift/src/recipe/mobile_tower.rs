//! The mobile tower crane: a long multi-axle truck carrier with its own cab and box outriggers, a
//! turntable at the rear third carrying ballast, a vertical lattice mast that folds at a hinge
//! half way up, and a jib from the mast top that works horizontal or luffed (0° to 30°) with a
//! trolley on its bottom chord; the hook hangs below the trolley.
//!
//! `chassis.mast_height_m` is the jib pivot above the ground, `boom.length_m` the jib, and
//! `boom.trolley_m` the trolley's distance along the jib from the mast.
//!
//! Proportions from the Liebherr MK 88 class (`defaults::MT_*`, each marked published or
//! estimated); the drawing is our own.

use cadcraft_geom::Vec2;

use super::defaults::{self as d, MT_LEN};
use super::dims::given;
use super::outriggers::{self, Style};
use super::tower::lattice_mast;
use super::{AFrame, Frame, Hang, slabs_elevation, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Sink};

/// Lengths along the carrier scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / MT_LEN
}

/// Front and rear ends along x (slew centre at 0).
/// The slew centre's distance behind the carrier front: the engineer's, or the class's.
pub(crate) fn slew_from_front(c: &CraneParams) -> f64 {
    given(c, DimField::SlewCentreFromFront).map_or(d::MT_SLEW_FROM_FRONT * k(c), |v| v.min(c.chassis.length_m))
}

/// The turntable's rear edge: the class's, or where its rear corner is the engineer's tail swing
/// from the slew centre.
fn house_rear(c: &CraneParams) -> f64 {
    let hw = d::MT_HOUSE_HALF_W;
    given(c, DimField::TailSwing).map_or(d::MT_HOUSE_REAR, |t| -(t * t - hw * hw).max(0.0).sqrt())
}

fn ends(c: &CraneParams) -> (f64, f64) {
    let front = slew_from_front(c);
    (front, front - c.chassis.length_m)
}

/// Axle positions from the front: a steering pair in front (one with three axles), the rest
/// pitched behind the slew centre's group, closed up on a carrier too short to hold them.
fn axles_from_front(c: &CraneParams) -> Vec<f64> {
    let n = c.chassis.axles.max(1) as usize;
    let k = k(c);
    let front_n = if n >= 4 { 2 } else { 1 };
    let rear_n = n - front_n;
    let mut out: Vec<f64> = (0..front_n).map(|i| (d::MT_AXLE_1 + d::MT_AXLE_FRONT_PITCH * i as f64) * k).collect();
    let start = d::MT_AXLE_REAR_1 * k;
    let room = (c.chassis.length_m - d::AXLE_REAR_MARGIN - start).max(0.0);
    let pitch = if rear_n > 1 { (d::MT_AXLE_REAR_PITCH * k).min(room / (rear_n - 1) as f64) } else { 0.0 };
    out.extend((0..rear_n).map(|i| start + pitch * i as f64));
    out
}

fn tyre_r(c: &CraneParams) -> f64 {
    let a = axles_from_front(c);
    let pitch = a.windows(2).map(|w| w.get(1).copied().unwrap_or(0.0) - w.first().copied().unwrap_or(0.0)).fold(f64::INFINITY, f64::min);
    d::MT_TYRE_R.min(pitch * 0.48)
}

pub(crate) fn style(c: &CraneParams) -> Style {
    let x = given(c, DimField::OutriggerSpreadLong).map_or(d::MT_OR_LONG / 2.0 * k(c), |s| s / 2.0);
    Style::Box { stations: [x, -x], full_span: given(c, DimField::OutriggerSpreadTrans).unwrap_or(d::MT_OR_TRANS) }
}

/// The turntable's top, where the mast stands.
fn turntable_top() -> f64 {
    d::MT_DECK + d::MT_HOUSE_H
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let o = Vec2::new(0.0, turntable_top());
    Frame {
        pivot: Vec2::new(0.0, c.chassis.mast_height_m),
        boom_depth: d::MT_JIB_DEPTH,
        boom_base: 0.0,
        tail: tail_swing(house_rear(c), d::MT_HOUSE_HALF_W, None),
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::Trolley,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let r = tyre_r(c);
    let lift = if outriggers::on_outriggers(c) { d::WHEEL_LIFT } else { 0.0 };
    let top = d::MT_FRAME_TOP;
    let cab = d::MT_CAB_L.min(c.chassis.length_m * 0.2);
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, top - d::MT_FRAME_DEPTH, front, top);
    for a in axles_from_front(c) {
        let centre = Vec2::new(front - a, r + lift);
        s.circle(Piece::Wheel, centre, r).circle(Piece::Hub, centre, r * d::HUB_RATIO);
    }
    s.poly(
        Piece::DriverCab,
        vec![
            Vec2::new(front, top),
            Vec2::new(front, d::MT_CAB_H - 0.15),
            Vec2::new(front - 0.15, d::MT_CAB_H),
            Vec2::new(front - cab, d::MT_CAB_H),
            Vec2::new(front - cab, top),
        ],
        true,
    );
    // The deck behind the cab, carrying the turntable.
    s.rect(Piece::SubFrame, rear, top, front - cab - 0.3, d::MT_DECK);
    outriggers::elevation(c, &style(c), d::MT_DECK, s);
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let base = d::MT_DECK;
    let top = turntable_top();
    s.part(Part::Superstructure).rect(Piece::House, house_rear(c), base, d::MT_HOUSE_FRONT, top);
    // The mast from the turntable to the jib pivot, folding at a hinge half way up.
    // The mast up to the jib root's underside (half the jib's depth below the pivot, square to the
    // luffed jib), capped across: the jib's root corner sits on the cap, at any luff.
    let half = d::MT_JIB_DEPTH / 2.0;
    let head = c.chassis.mast_height_m - half * c.boom.angle_deg.to_radians().cos();
    let m = d::MT_MAST_W / 2.0;
    let h = head - top;
    lattice_mast(Vec2::new(0.0, top), h, d::MT_MAST_W, s);
    s.line(Piece::Mast, Vec2::new(-m, head), Vec2::new(m, head));
    s.circle(Piece::MastHinge, Vec2::new(d::MT_MAST_W / 2.0, top + h / 2.0), d::MT_HINGE_R);
    slabs_elevation(s, c.counterweight.slabs, d::MT_CW_PER_BLOCK, house_rear(c), d::MT_CW_DEPTH, top, d::MT_CW_H);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let hw = c.chassis.width_m / 2.0;
    let r = tyre_r(c);
    let tw = r * d::PLAN_TYRE_W;
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, -hw, front, hw);
    for a in axles_from_front(c) {
        let x = front - a;
        s.rect(Piece::Wheel, x - r, hw - tw, x + r, hw).rect(Piece::Wheel, x - r, -hw, x + r, -hw + tw);
    }
    let cab = d::MT_CAB_L.min(c.chassis.length_m * 0.2);
    s.rect(Piece::DriverCab, front - cab, -hw + 0.1, front - 0.1, hw - 0.1);
    outriggers::plan(c, &style(c), hw, s);
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::MT_HOUSE_HALF_W;
    let m = d::MT_MAST_W / 2.0;
    s.part(Part::Superstructure).rect(Piece::House, house_rear(c), -hw, d::MT_HOUSE_FRONT, hw).rect(Piece::Mast, -m, -m, m, m);
    if c.counterweight.slabs > 0 {
        s.part(Part::Counterweight).rect(Piece::Slab, house_rear(c), -hw + 0.1, house_rear(c) + d::MT_CW_DEPTH, hw - 0.1);
    }
}
