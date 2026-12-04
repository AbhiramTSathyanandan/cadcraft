//! The truck-mounted crane: a commercial truck chassis with its own cab-over driver cab at the
//! front, the crane on a subframe over the rear axles, a telescopic boom whose foot is behind the
//! slew centre so that, lowered and slewed forward, it lies over the driver cab. Outriggers are
//! box beams behind the cab and behind the rear axles, plus a support jack under the front bumper.
//!
//! Proportions from the Liebherr LTF 1060-4.1 brochure, page 2 (`defaults::TRUCK_*`); the
//! drawing is our own.

use cadcraft_geom::Vec2;

use super::defaults::{self as d, TRUCK_LEN};
use super::dims::given;
use super::outriggers::{self, Style};
use super::{AFrame, Frame, Hang, counterweight_plan, slabs_elevation, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Sink};

/// Lengths along the truck scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / TRUCK_LEN
}

/// The slew centre's distance behind the front bumper: the engineer's, or the brochure's share.
pub(crate) fn slew_from_front(c: &CraneParams) -> f64 {
    given(c, DimField::SlewCentreFromFront).map_or(d::TRUCK_SLEW_FROM_FRONT * k(c), |v| v.min(c.chassis.length_m))
}

/// Front and rear ends of the truck along x (slew centre at 0).
fn ends(c: &CraneParams) -> (f64, f64) {
    let front = slew_from_front(c);
    (front, front - c.chassis.length_m)
}

fn cab_len(c: &CraneParams) -> f64 {
    d::TRUCK_CAB_L.min(c.chassis.length_m * d::TRUCK_CAB_SHARE)
}

/// Axle positions from the front bumper, and how many are in the front (steering) group: two in
/// front when there are three or more, the rest in the rear group under the crane, pitched as on
/// the page and closed up on a truck too short to hold them.
fn axles_from_front(c: &CraneParams) -> (Vec<f64>, usize) {
    let n = c.chassis.axles.max(1) as usize;
    let k = k(c);
    let front_n = if n >= 3 { 2 } else { 1 };
    let rear_n = n - front_n;
    let mut out: Vec<f64> = (0..front_n).map(|i| (d::TRUCK_AXLE_1 + d::TRUCK_AXLE_FRONT_PITCH * i as f64) * k).collect();
    let start = d::TRUCK_AXLE_REAR_1 * k;
    let room = (c.chassis.length_m - d::AXLE_REAR_MARGIN - start).max(0.0);
    let pitch = if rear_n > 1 { (d::TRUCK_AXLE_REAR_PITCH * k).min(room / (rear_n - 1) as f64) } else { 0.0 };
    out.extend((0..rear_n).map(|i| start + pitch * i as f64));
    (out, front_n)
}

fn tyre_r(c: &CraneParams) -> f64 {
    let (a, _) = axles_from_front(c);
    let pitch = a.windows(2).map(|w| w.get(1).copied().unwrap_or(0.0) - w.first().copied().unwrap_or(0.0)).fold(f64::INFINITY, f64::min);
    d::TRUCK_TYRE_R.min(pitch * 0.48)
}

/// The counterweight's radius behind the slew centre: the engineer's tail swing, or the page's.
pub(crate) fn tail_radius(c: &CraneParams) -> f64 {
    given(c, DimField::TailSwing).unwrap_or(d::TRUCK_TAIL)
}

/// The boom foot pin: the engineer's, or the page's.
pub(crate) fn pivot(c: &CraneParams) -> Vec2 {
    Vec2::new(given(c, DimField::BoomPivotOffset).unwrap_or(d::TRUCK_PIVOT_X), given(c, DimField::BoomPivotHeight).unwrap_or(d::TRUCK_PIVOT_H))
}

/// The house's rear edge: the front of the counterweight, whose back is the tail swing behind
/// the slew centre.
fn cw_front(c: &CraneParams) -> f64 {
    -tail_radius(c) + d::TRUCK_CW_DEPTH
}

/// Box beams behind the cab and behind the rear axles, plus the front jack under the bumper.
pub(crate) fn style(c: &CraneParams) -> Style {
    let k = k(c);
    let (front, _) = ends(c);
    let stations = match given(c, DimField::OutriggerSpreadLong) {
        None => [d::TRUCK_OR_FRONT * k, -d::TRUCK_OR_REAR * k],
        // The engineer's spread, shared front and rear as the page shares it.
        Some(s) => {
            let front = s * d::TRUCK_OR_FRONT / (d::TRUCK_OR_FRONT + d::TRUCK_OR_REAR);
            [front, front - s]
        }
    };
    Style::BoxWithFrontJack {
        stations,
        roots: [d::TRUCK_OR_ROOT_FRONT * k, -d::TRUCK_OR_ROOT_REAR * k],
        full_span: given(c, DimField::OutriggerSpreadTrans).unwrap_or(d::TRUCK_OR_TRANS),
        front_jack_x: front - d::TRUCK_FRONT_JACK,
        front_jack_top: d::TRUCK_BUMPER_Y0,
    }
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(cw_front(c), d::TRUCK_HOUSE_HALF_W, (c.counterweight.slabs > 0).then_some(tail_radius(c)));
    let o = Vec2::new(0.0, d::TRUCK_HOUSE_TOP);
    Frame {
        pivot: pivot(c),
        boom_depth: d::TRUCK_BOOM_DEPTH,
        boom_base: d::TRUCK_BOOM_BASE,
        tail,
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::JibTip,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let r = tyre_r(c);
    let lift = if outriggers::on_outriggers(c) { d::WHEEL_LIFT } else { 0.0 };
    let top = d::TRUCK_FRAME_TOP;
    let cab = cab_len(c);
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, top - d::TRUCK_FRAME_DEPTH, front, top);
    s.rect(Piece::CarrierBody, front - d::TRUCK_BUMPER_L, d::TRUCK_BUMPER_Y0, front, top - d::TRUCK_FRAME_DEPTH);
    let (axles, _) = axles_from_front(c);
    for a in axles {
        let centre = Vec2::new(front - a, r + lift);
        s.circle(Piece::Wheel, centre, r).circle(Piece::Hub, centre, r * d::HUB_RATIO);
    }
    // The cab-over driver cab: a flat front, its floor above the front tyres.
    let floor = top;
    let h = d::TRUCK_CAB_H;
    s.poly(
        Piece::DriverCab,
        vec![
            Vec2::new(front, floor),
            Vec2::new(front, h - 0.15),
            Vec2::new(front - 0.15, h),
            Vec2::new(front - cab, h),
            Vec2::new(front - cab, floor),
        ],
        true,
    );
    // The crane's subframe on the rear deck, from the back of the cab to the rear end.
    s.rect(Piece::SubFrame, rear, top, front - cab - 0.3, d::TRUCK_DECK);
    outriggers::elevation(c, &style(c), d::TRUCK_DECK, s);
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let base = d::TRUCK_DECK;
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), base, d::TRUCK_HOUSE_FRONT, d::TRUCK_HOUSE_TOP).rect(
        Piece::CraneCab,
        d::TRUCK_CRANE_CAB_X0,
        base,
        d::TRUCK_CRANE_CAB_X1,
        base + d::TRUCK_CRANE_CAB_H,
    );
    slabs_elevation(s, c.counterweight.slabs, d::TRUCK_CW_SLABS, -tail_radius(c), d::TRUCK_CW_DEPTH, base, d::TRUCK_CW_H);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let (front, rear) = ends(c);
    let hw = c.chassis.width_m / 2.0;
    let r = tyre_r(c);
    let tw = r * d::PLAN_TYRE_W;
    s.part(Part::Chassis).rect(Piece::CarrierBody, rear, -hw, front, hw);
    let (axles, front_n) = axles_from_front(c);
    for (i, a) in axles.into_iter().enumerate() {
        let x = front - a;
        // The rear group runs on twin tyres: a wider tyre band.
        let w = if i >= front_n { tw * 1.6 } else { tw };
        s.rect(Piece::Wheel, x - r, hw - w, x + r, hw).rect(Piece::Wheel, x - r, -hw, x + r, -hw + w);
    }
    s.rect(Piece::DriverCab, front - cab_len(c), -hw + 0.1, front - 0.1, hw - 0.1);
    outriggers::plan(c, &style(c), hw, s);
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::TRUCK_HOUSE_HALF_W;
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), -hw, d::TRUCK_HOUSE_FRONT, hw).rect(
        Piece::CraneCab,
        d::TRUCK_CRANE_CAB_X0,
        d::PLAN_CAB_Y0,
        d::TRUCK_CRANE_CAB_X1,
        hw - 0.05,
    );
    if c.counterweight.slabs > 0 {
        counterweight_plan(s, cw_front(c), tail_radius(c), hw);
    }
}
