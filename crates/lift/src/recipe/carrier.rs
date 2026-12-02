//! The wheeled carrier: all-terrain and wheeled lattice cranes. Ported from `CarrierBase` and
//! the carrier branch of `Plan` in the ERP's `LiftPlanSheet.tsx`.
//!
//! The sheet draws the carrier with its front at −x and the boom over the rear; here the front
//! is +x, so at slew 0 the boom lies over the driver's cab and at slew 180 the drawing is the
//! sheet's.

use cadcraft_geom::Vec2;

use super::defaults::{self as d, AT};
use super::{AFrame, Frame, counterweight_plan, slabs_elevation, tail_swing};
use crate::params::{CraneParams, OutriggerPosition};
use crate::prim::{Part, Piece, Sink};

/// Superstructure base height (the deck) and top.
fn house_base() -> f64 {
    AT.deck_h
}

fn house_top() -> f64 {
    AT.deck_h + d::CARRIER_HOUSE_H
}

/// The front of the counterweight, which is also the back of the house.
fn cw_front() -> f64 {
    -AT.tail + d::CARRIER_CW_DEPTH
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(cw_front(), d::PLAN_HOUSE_HALF_W, (c.counterweight.slabs > 0).then_some(AT.tail));
    Frame {
        pivot: Vec2::new(AT.pivot_x, AT.pivot_h),
        boom_depth: AT.boom_depth,
        tail,
        aframe: AFrame {
            front_foot: Vec2::new(d::CARRIER_AFRAME_FOOT, house_top()),
            back_foot: Vec2::new(cw_front(), house_top()),
            apex: Vec2::new(-AT.tail * d::AFRAME_BACK, house_base() + d::CARRIER_AFRAME_H),
        },
        hang: super::Hang::JibTip,
    }
}

/// Front and rear ends of the carrier along x.
fn ends(c: &CraneParams) -> (f64, f64) {
    let front = c.chassis.length_m * d::SLEW_FROM_FRONT;
    (front, front - c.chassis.length_m)
}

/// Axle positions from the carrier front: the ERP's 2.4 m then 1.8 m pitch, closed up on a
/// carrier too short to hold them.
fn axles_from_front(c: &CraneParams) -> Vec<f64> {
    let n = c.chassis.axles;
    let len = c.chassis.length_m;
    let first = d::AXLE_FIRST.min(len * 0.2);
    let room = (len - d::AXLE_REAR_MARGIN - first).max(0.0);
    let pitch = if n > 1 { d::AXLE_PITCH.min(room / f64::from(n - 1)) } else { 0.0 };
    (0..n).map(|i| first + pitch * f64::from(i)).collect()
}

/// Tyre radius: the ERP's, made smaller when the axles are pitched closer than two tyres.
fn tyre_r(c: &CraneParams) -> f64 {
    let a = axles_from_front(c);
    let pitch = match (a.first(), a.get(1)) {
        (Some(x0), Some(x1)) => x1 - x0,
        _ => f64::INFINITY,
    };
    AT.tyre_r.min(pitch * 0.48)
}

fn on_outriggers(c: &CraneParams) -> bool {
    matches!(c.outriggers.position, OutriggerPosition::Full | OutriggerPosition::Half)
}

/// Outrigger beam positions along x, front then rear: the ERP's, scaled with the carrier
/// length, and moved into the gap between two wheels when a jack would cut through a tyre
/// (the sheet fills its shapes, so the overlap is hidden there; in a line drawing it is not).
fn outrigger_xs(c: &CraneParams) -> [f64; 2] {
    let k = c.chassis.length_m / AT.carrier_l;
    let (front, _) = ends(c);
    let r = tyre_r(c);
    let wheels: Vec<f64> = axles_from_front(c).into_iter().map(|a| front - a).collect();
    let clear = |x: f64| {
        if wheels.iter().all(|w| (x - w).abs() >= r + d::JACK_HALF_W) {
            return x;
        }
        // the gap whose middle is nearest, between neighbouring wheels
        wheels
            .windows(2)
            .filter_map(|p| match p {
                [a, b] => Some((a + b) / 2.0),
                _ => None,
            })
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or(x)
    };
    [clear(AT.or_front * k), clear(-AT.or_rear * k)]
}

/// Pad centre to pad centre across the carrier.
pub(crate) fn outrigger_span(c: &CraneParams) -> f64 {
    let w = c.chassis.width_m;
    match c.outriggers.position {
        OutriggerPosition::Full => AT.or_trans.max(w),
        OutriggerPosition::Half => (AT.or_trans.max(w) + w) / 2.0,
        OutriggerPosition::Retracted | OutriggerPosition::None => w,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let deck = AT.deck_h;
    let r = tyre_r(c);
    let lift = if on_outriggers(c) { d::WHEEL_LIFT } else { 0.0 };
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, lift + r * d::BODY_UNDER_TYRE, front, deck);
    for a in axles_from_front(c) {
        let centre = Vec2::new(front - a, r + lift);
        s.circle(Piece::Wheel, centre, r).circle(Piece::Hub, centre, r * d::HUB_RATIO);
    }
    let cab = vec![
        Vec2::new(front, deck),
        Vec2::new(front, deck + d::DRIVER_CAB_NOSE_H),
        Vec2::new(front - d::DRIVER_CAB_RAKE, deck + d::DRIVER_CAB_H),
        Vec2::new(front - d::DRIVER_CAB_L, deck + d::DRIVER_CAB_H),
        Vec2::new(front - d::DRIVER_CAB_L, deck),
    ];
    s.poly(Piece::DriverCab, cab, true);
    outriggers_elevation(c, s);
}

fn outriggers_elevation(c: &CraneParams, s: &mut Sink) {
    if c.outriggers.position == OutriggerPosition::None {
        return;
    }
    let pad = c.outriggers.pad_m;
    let jack_top = AT.deck_h - 0.2;
    s.part(Part::Outrigger);
    for x in outrigger_xs(c) {
        let pad_y = if on_outriggers(c) {
            if c.outriggers.mats {
                let o = pad / 2.0 + d::MAT_OVERHANG;
                s.rect(Piece::Mat, x - o, 0.0, x + o, d::MAT_T);
                d::MAT_T
            } else {
                0.0
            }
        } else {
            d::JACK_STOWED_CLEARANCE
        };
        s.rect(Piece::OutriggerPad, x - pad / 2.0, pad_y, x + pad / 2.0, pad_y + d::PAD_T);
        s.rect(Piece::OutriggerJack, x - d::JACK_HALF_W, pad_y + d::PAD_T, x + d::JACK_HALF_W, jack_top);
    }
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let (base, top) = (house_base(), house_top());
    s.part(Part::Superstructure).rect(Piece::House, cw_front(), base, d::CARRIER_HOUSE_FRONT, top).rect(
        Piece::CraneCab,
        d::CRANE_CAB_X0,
        top,
        d::CRANE_CAB_X1,
        top + d::CRANE_CAB_H,
    );
    slabs_elevation(s, c.counterweight.slabs, d::CARRIER_CW_SLABS, -AT.tail, d::CARRIER_CW_DEPTH, base, d::CARRIER_CW_H);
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
    s.rect(Piece::DriverCab, front - d::DRIVER_CAB_L, -hw + 0.1, front - 0.1, hw - 0.1);
    outriggers_plan(c, s);
}

fn outriggers_plan(c: &CraneParams, s: &mut Sink) {
    if c.outriggers.position == OutriggerPosition::None {
        return;
    }
    let hw = c.chassis.width_m / 2.0;
    let reach = outrigger_span(c) / 2.0;
    let pad = c.outriggers.pad_m / 2.0;
    let b = d::PLAN_BEAM_HALF_W;
    s.part(Part::Outrigger);
    for x in outrigger_xs(c) {
        for side in [1.0, -1.0] {
            let y = side * reach;
            s.rect(Piece::OutriggerBeam, x - b, side * (hw - 0.3), x + b, side * (reach - pad).max(hw));
            if c.outriggers.mats && on_outriggers(c) {
                let o = pad + d::MAT_OVERHANG;
                s.rect(Piece::Mat, x - o, y - o, x + o, y + o);
            }
            s.rect(Piece::OutriggerPad, x - pad, y - pad, x + pad, y + pad);
        }
    }
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::PLAN_HOUSE_HALF_W;
    s.part(Part::Superstructure).rect(Piece::House, cw_front(), -hw, d::PLAN_HOUSE_FRONT, hw).rect(
        Piece::CraneCab,
        d::CRANE_CAB_X0,
        d::PLAN_CAB_Y0,
        d::CRANE_CAB_X1 + 0.4,
        hw - 0.1,
    );
    if c.counterweight.slabs > 0 {
        counterweight_plan(s, cw_front(), AT.tail, hw);
    }
}
