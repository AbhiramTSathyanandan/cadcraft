//! The mini crawler (spider) crane: a small body on two short rubber tracks, a compact turret on
//! top carrying the boom foot, no cab (it is worked by remote control), four long legs hinged at
//! the body corners and splayed out like a spider's, and a short telescopic boom.
//!
//! `mats` on this type means mats under the leg pads only. On its legs a spider stands with its
//! tracks lifted clear of the ground, so a mat under a track would carry nothing; with the legs
//! folded it is travelling, and nothing goes under it.
//!
//! Proportions from published figures of the Maeda MC285C-3 (`defaults::SPIDER_*`, each marked
//! published or estimated); the drawing is our own.

use std::f64::consts::{FRAC_PI_2, PI};

use cadcraft_geom::Vec2;

use super::defaults::{self as d, SPIDER_LEN};
use super::dims::given;
use super::outriggers::{self, Style};
use super::{AFrame, Frame, Hang, tail_swing};
use crate::params::{CraneParams, DimField};
use crate::prim::{Part, Piece, Sink};

/// Lengths along the body scale with its length.
fn k(c: &CraneParams) -> f64 {
    c.chassis.length_m / SPIDER_LEN
}

/// How far the body stands above its stowed height: the legs lift it when they are down.
fn lift(c: &CraneParams) -> f64 {
    if outriggers::on_outriggers(c) { d::SPIDER_LIFT } else { 0.0 }
}

/// Track centre lines either side, held so both tracks stay inside the body width.
pub(crate) fn track_y(c: &CraneParams) -> f64 {
    let room = (c.chassis.width_m - c.chassis.track_shoe_m).max(0.0);
    c.chassis.track_gauge_m.min(room) / 2.0
}

/// The track length: the engineer's, or the class's share of the body.
pub(crate) fn track_len(c: &CraneParams) -> f64 {
    given(c, DimField::TrackLength).unwrap_or(c.chassis.length_m * d::SPIDER_TRACK_SHARE)
}

fn track_half_len(c: &CraneParams) -> f64 {
    track_len(c) / 2.0
}

/// The turret's rear edge: the class's, or where it gives the engineer's tail swing (the
/// turret's rear corner, `SPIDER_TURRET_HALF_W` either side, is that far from the slew centre).
fn turret_rear(c: &CraneParams) -> f64 {
    let hw = d::SPIDER_TURRET_HALF_W;
    given(c, DimField::TailSwing).map_or(d::SPIDER_TURRET_REAR, |t| -(t * t - hw * hw).max(0.0).sqrt())
}

/// The boom foot pin above the ground, legs folded: the engineer's, or the class's.
pub(crate) fn pivot(c: &CraneParams) -> Vec2 {
    Vec2::new(given(c, DimField::BoomPivotOffset).unwrap_or(d::SPIDER_PIVOT_X), given(c, DimField::BoomPivotHeight).unwrap_or(d::SPIDER_PIVOT_H))
}

/// Four legs hinged at the body corners.
pub(crate) fn style(c: &CraneParams) -> Style {
    let x = (c.chassis.length_m / 2.0 - d::SPIDER_HINGE_IN).max(0.0);
    let y = c.chassis.width_m / 2.0;
    Style::SpiderLegs {
        corners: [Vec2::new(x, y), Vec2::new(x, -y), Vec2::new(-x, y), Vec2::new(-x, -y)],
        splay_deg: given(c, DimField::LegAngle).unwrap_or(d::SPIDER_SPLAY_DEG),
        reach_full: given(c, DimField::LegReach).unwrap_or(d::SPIDER_REACH * k(c)),
    }
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let tail = tail_swing(turret_rear(c), d::SPIDER_TURRET_HALF_W, None);
    let o = Vec2::new(0.0, d::SPIDER_TURRET_TOP + lift(c));
    let p = pivot(c);
    Frame {
        pivot: Vec2::new(p.x, p.y + lift(c)),
        boom_depth: d::SPIDER_BOOM_DEPTH,
        boom_base: d::SPIDER_BOOM_BASE,
        tail,
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::JibTip,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let y0 = lift(c);
    let h = d::SPIDER_TRACK_H;
    let r = h / 2.0;
    let half = track_half_len(c).max(r);
    let (x0, x1) = (-half + r, half - r);
    s.part(Part::Chassis)
        .line(Piece::Track, Vec2::new(x0, y0 + h), Vec2::new(x1, y0 + h))
        .line(Piece::Track, Vec2::new(x0, y0), Vec2::new(x1, y0))
        .arc(Piece::Track, Vec2::new(x1, y0 + r), r, -FRAC_PI_2, FRAC_PI_2)
        .arc(Piece::Track, Vec2::new(x0, y0 + r), r, FRAC_PI_2, FRAC_PI_2 + PI);
    for x in [x0, x1] {
        s.circle(Piece::TrackWheel, Vec2::new(x, y0 + r), h * d::TRACK_WHEEL_RATIO);
    }
    let body = c.chassis.length_m / 2.0;
    s.rect(Piece::Carbody, -body, y0 + h * 0.7, body, y0 + d::SPIDER_DECK);
    outriggers::elevation(c, &style(c), y0 + d::SPIDER_DECK, s);
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let y0 = lift(c);
    s.part(Part::Superstructure).rect(Piece::House, turret_rear(c), y0 + d::SPIDER_DECK, d::SPIDER_TURRET_FRONT, y0 + d::SPIDER_TURRET_TOP);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let half = c.chassis.length_m / 2.0;
    let hw = c.chassis.width_m / 2.0;
    let (ty, w, tl) = (track_y(c), c.chassis.track_shoe_m / 2.0, track_half_len(c));
    s.part(Part::Chassis).rect(Piece::Carbody, -half, -hw, half, hw);
    for y in [ty, -ty] {
        s.rect(Piece::Track, -tl, y - w, tl, y + w);
    }
    outriggers::plan(c, &style(c), hw, s);
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let hw = d::SPIDER_TURRET_HALF_W;
    s.part(Part::Superstructure).rect(Piece::House, turret_rear(c), -hw, d::SPIDER_TURRET_FRONT, hw);
}
