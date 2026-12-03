//! The crawler: lattice and telescopic crawler cranes. Ported from `CrawlerBase` and the
//! crawler branch of `Plan` in the ERP's `LiftPlanSheet.tsx`.

use std::f64::consts::{FRAC_PI_2, PI};

use cadcraft_geom::Vec2;

use super::defaults::{self as d, CR};
use super::dims::given;
use super::{AFrame, Frame, counterweight_plan, slabs_elevation, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Sink};

/// How far the machine stands above the ground: the thickness of the mats under its tracks,
/// when it stands on mats.
fn lift(c: &CraneParams) -> f64 {
    if c.outriggers.mats { d::MAT_T } else { 0.0 }
}

/// Superstructure base height: the top of the carbody.
pub(crate) fn house_base(c: &CraneParams) -> f64 {
    lift(c) + CR.track_h + d::CARBODY_H
}

fn house_top(c: &CraneParams) -> f64 {
    house_base(c) + d::CRAWLER_HOUSE_H
}

/// The counterweight's radius behind the slew centre: the engineer's tail swing, or the class's.
pub(crate) fn tail_radius(c: &CraneParams) -> f64 {
    given(c, DimField::TailSwing).unwrap_or(CR.tail)
}

/// The boom foot pin above the ground the tracks stand on: the engineer's, or the class's.
pub(crate) fn pivot(c: &CraneParams) -> Vec2 {
    Vec2::new(given(c, DimField::BoomPivotOffset).unwrap_or(CR.pivot_x), given(c, DimField::BoomPivotHeight).unwrap_or(CR.pivot_h))
}

fn cw_front(c: &CraneParams) -> f64 {
    -tail_radius(c) + d::CRAWLER_CW_DEPTH
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(cw_front(c), d::PLAN_HOUSE_HALF_W, (c.counterweight.slabs > 0).then_some(tail_radius(c)));
    let p = pivot(c);
    Frame {
        pivot: Vec2::new(p.x, p.y + lift(c)),
        boom_depth: CR.boom_depth,
        boom_base: d::AT.boom_base,
        tail,
        aframe: AFrame {
            front_foot: Vec2::new(d::CRAWLER_AFRAME_FOOT, house_top(c)),
            back_foot: Vec2::new(cw_front(c), house_top(c)),
            apex: Vec2::new(-tail_radius(c) * d::AFRAME_BACK, house_base(c) + d::CRAWLER_AFRAME_H),
        },
        hang: super::Hang::JibTip,
    }
}

/// Carbody half length: the ERP's, held inside a short track.
fn carbody_half(c: &CraneParams) -> f64 {
    d::CARBODY_HALF_L.min(c.chassis.length_m / 2.0 - CR.track_h / 2.0).max(0.5)
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let half = c.chassis.length_m / 2.0;
    let h = CR.track_h;
    let r = h / 2.0;
    let y0 = lift(c);
    let (x0, x1) = (-half + r, half - r);
    if c.outriggers.mats {
        // One mat under the near track, longer than it at both ends; the track rests on it.
        s.part(Part::Outrigger).rect(Piece::Mat, -half - d::MAT_OVERHANG, 0.0, half + d::MAT_OVERHANG, d::MAT_T);
    }
    s.part(Part::Chassis)
        .line(Piece::Track, Vec2::new(x0, y0 + h), Vec2::new(x1, y0 + h))
        .line(Piece::Track, Vec2::new(x0, y0), Vec2::new(x1, y0))
        .arc(Piece::Track, Vec2::new(x1, y0 + r), r, -FRAC_PI_2, FRAC_PI_2)
        .arc(Piece::Track, Vec2::new(x0, y0 + r), r, FRAC_PI_2, FRAC_PI_2 + PI);
    for x in [x0, x1] {
        s.circle(Piece::TrackWheel, Vec2::new(x, y0 + r), h * d::TRACK_WHEEL_RATIO);
    }
    let cb = carbody_half(c);
    s.rect(Piece::Carbody, -cb, y0 + h, cb, house_base(c));
    if c.counterweight.carbody {
        // Carbody ballast: a block hung on either end of the carbody (it does not slew).
        let l = d::CARBODY_W_L;
        s.rect(Piece::CarbodyWeight, cb, y0 + h, cb + l, house_base(c)).rect(Piece::CarbodyWeight, -cb - l, y0 + h, -cb, house_base(c));
    }
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let (base, top) = (house_base(c), house_top(c));
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), base, d::CRAWLER_HOUSE_FRONT, top).poly(Piece::CraneCab, cab(base), true);
    slabs_elevation(s, c.counterweight.slabs, d::CRAWLER_CW_SLABS, -tail_radius(c), d::CRAWLER_CW_DEPTH, base, d::CRAWLER_CW_H);
}

/// The operator's cab at the house front, its windscreen raked back.
fn cab(base: f64) -> Vec<Vec2> {
    let (x0, x1) = (d::CRAWLER_HOUSE_FRONT, d::CRAWLER_HOUSE_FRONT + d::CRAWLER_CAB_L);
    let top = base + d::CRAWLER_CAB_H;
    vec![
        Vec2::new(x0, base),
        Vec2::new(x1, base),
        Vec2::new(x1, top - d::CRAWLER_CAB_H * 0.45),
        Vec2::new(x1 - d::CRAWLER_CAB_RAKE, top),
        Vec2::new(x0, top),
    ]
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let half = c.chassis.length_m / 2.0;
    let g = c.chassis.track_gauge_m / 2.0;
    let w = c.chassis.track_shoe_m / 2.0;
    if c.outriggers.mats {
        // A mat under each track, larger than the track all round.
        let o = d::MAT_OVERHANG;
        s.part(Part::Outrigger);
        for y in [g, -g] {
            s.rect(Piece::Mat, -half - o, y - w - o, half + o, y + w + o);
        }
    }
    s.part(Part::Chassis);
    for y in [g, -g] {
        s.rect(Piece::Track, -half, y - w, half, y + w);
    }
    let cb = carbody_half(c);
    s.rect(Piece::Carbody, -cb, -(g - w), cb, g - w);
    if c.counterweight.carbody {
        // Two blocks across the carbody between the tracks, at its ends.
        let (l, y) = (d::CARBODY_W_L, (g - w - d::CARBODY_W_INSET).max(0.0));
        s.rect(Piece::CarbodyWeight, cb, -y, cb + l, y).rect(Piece::CarbodyWeight, -cb - l, -y, -cb, y);
    }
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::PLAN_HOUSE_HALF_W;
    s.part(Part::Superstructure).rect(Piece::House, cw_front(c), -hw, d::PLAN_HOUSE_FRONT, hw).rect(
        Piece::CraneCab,
        d::PLAN_HOUSE_FRONT - d::CRAWLER_CAB_L,
        d::PLAN_CAB_Y0,
        d::PLAN_HOUSE_FRONT + 0.4,
        hw - 0.1,
    );
    if c.counterweight.slabs > 0 {
        counterweight_plan(s, cw_front(c), tail_radius(c), hw);
    }
}
