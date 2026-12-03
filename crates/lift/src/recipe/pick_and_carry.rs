//! The pick-and-carry crane: an articulated chassis, a front body (front axle, driver cab) and a
//! rear body (engine, rear axle, counterweight block) joined at an articulation joint, a fixed
//! forward boom whose foot is on the rear body and which at angle 0 lies over the cab, and no
//! outriggers: the load is carried in front.
//!
//! The joint is the object's origin, the point its radius is measured from (Open question 9's
//! default). The type does not slew. In plan the articulation turns the front body and cab about
//! the joint; the boom stays on the rear body's axis. In elevation the articulation is not shown.
//!
//! Proportions from published figures of the Terex Franna AT-15 (`defaults::PNC_*`, each marked
//! published or estimated); the drawing is our own.

use cadcraft_geom::Vec2;

use super::defaults::{self as d, PNC_LEN};
use super::dims::given;
use super::{AFrame, Frame, Hang, slabs_elevation, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Prim, Sink};

/// Lengths along the carrier scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / PNC_LEN
}

/// The joint to the front end: the engineer's front body (given with the rear body, which
/// together make the carrier length), or the class's share.
pub(crate) fn front_body(c: &CraneParams) -> f64 {
    given(c, DimField::FrontBody).map_or(d::PNC_JOINT_TO_FRONT * k(c), |v| v.min(c.chassis.length_m))
}

/// The boom foot pin on the rear body, from the joint: the engineer's, or the class's.
pub(crate) fn pivot(c: &CraneParams) -> Vec2 {
    Vec2::new(given(c, DimField::BoomPivotOffset).unwrap_or(d::PNC_PIVOT_X * k(c)), given(c, DimField::BoomPivotHeight).unwrap_or(d::PNC_PIVOT_H))
}

/// Front and rear ends along x, the joint at 0.
fn ends(c: &CraneParams) -> (f64, f64) {
    let front = front_body(c);
    (front, front - c.chassis.length_m)
}

/// The front and rear axles, either side of the joint.
fn axles(c: &CraneParams) -> (f64, f64) {
    let half = d::PNC_WHEELBASE * k(c) / 2.0;
    (half, -half)
}

fn tyre_r(c: &CraneParams) -> f64 {
    d::PNC_TYRE_R.min(d::PNC_WHEELBASE * k(c) * 0.45)
}

/// The counterweight block's half width in plan.
fn cw_half_w(c: &CraneParams) -> f64 {
    (c.chassis.width_m / 2.0 - d::PNC_CW_INSET).max(0.0)
}

fn cab_len(c: &CraneParams) -> f64 {
    let (front, _) = ends(c);
    d::PNC_CAB_L.min(front - d::PNC_JOINT_GAP).max(0.0)
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let (_, rear) = ends(c);
    let o = Vec2::new(0.0, d::PNC_REAR_DECK);
    Frame {
        pivot: pivot(c),
        boom_depth: d::PNC_BOOM_DEPTH,
        boom_base: d::PNC_BOOM_BASE,
        // It does not slew: the tail is the counterweight block's far corner from the joint.
        tail: tail_swing(rear, cw_half_w(c), None),
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::JibTip,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let (fa, ra) = axles(c);
    let r = tyre_r(c);
    let g = d::PNC_JOINT_GAP;
    s.part(Part::Chassis)
        .rect(Piece::RearBody, rear, d::PNC_BODY_Y0, -g, d::PNC_REAR_DECK)
        .rect(Piece::FrontBody, g, d::PNC_BODY_Y0, front, d::PNC_FRONT_DECK)
        .circle(Piece::Articulation, Vec2::new(0.0, d::PNC_JOINT_H), d::PNC_JOINT_R);
    for x in [fa, ra] {
        let centre = Vec2::new(x, r);
        s.circle(Piece::Wheel, centre, r).circle(Piece::Hub, centre, r * d::HUB_RATIO);
    }
    // The driver cab on the front body, a flat front.
    let cab = cab_len(c);
    s.poly(
        Piece::DriverCab,
        vec![
            Vec2::new(front, d::PNC_FRONT_DECK),
            Vec2::new(front, d::PNC_CAB_TOP - 0.15),
            Vec2::new(front - 0.15, d::PNC_CAB_TOP),
            Vec2::new(front - cab, d::PNC_CAB_TOP),
            Vec2::new(front - cab, d::PNC_FRONT_DECK),
        ],
        true,
    );
    slabs_elevation(s, c.counterweight.slabs, 1, rear, d::PNC_CW_DEPTH, d::PNC_REAR_DECK, d::PNC_CW_H);
}

/// The boom post on the rear body, carrying the boom foot.
pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let p = pivot(c);
    s.part(Part::Superstructure).rect(Piece::House, p.x - d::PNC_POST_HALF, d::PNC_REAR_DECK, p.x + d::PNC_POST_HALF, p.y);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let (fa, ra) = axles(c);
    let hw = c.chassis.width_m / 2.0;
    let r = tyre_r(c);
    let tw = r * d::PLAN_TYRE_W;
    let g = d::PNC_JOINT_GAP;
    // The rear body, its wheels and counterweight block: fixed.
    s.part(Part::Chassis).rect(Piece::RearBody, rear, -hw, -g, hw);
    s.rect(Piece::Wheel, ra - r, hw - tw, ra + r, hw).rect(Piece::Wheel, ra - r, -hw, ra + r, -hw + tw);
    s.circle(Piece::Articulation, Vec2::ZERO, d::PNC_JOINT_R);
    if c.counterweight.slabs > 0 {
        let w = cw_half_w(c);
        s.part(Part::Counterweight).rect(Piece::Slab, rear, -w, rear + d::PNC_CW_DEPTH, w);
    }
    // The front body, its wheels and the cab, turned about the joint by the articulation.
    let mut front_body = Sink::new(Part::Chassis);
    front_body.rect(Piece::FrontBody, g, -hw, front, hw);
    front_body.rect(Piece::Wheel, fa - r, hw - tw, fa + r, hw).rect(Piece::Wheel, fa - r, -hw, fa + r, -hw + tw);
    front_body.rect(Piece::DriverCab, front - cab_len(c), -hw + 0.1, front - 0.1, hw - 0.1);
    let a = c.chassis.articulation_deg.to_radians();
    s.prims.extend(front_body.prims.into_iter().map(|p: Prim| p.rotated(a)));
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let x = pivot(c).x;
    let h = d::PNC_POST_HALF;
    s.part(Part::Superstructure).rect(Piece::House, x - h, -h, x + h, h);
}
