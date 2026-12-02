//! The tower crane, flat-top: a cross frame on the ground, a vertical square lattice mast, a
//! slewing unit and operator cab at the mast top, a horizontal lattice jib forward with a trolley
//! running on its bottom chord, and a counter-jib behind carrying ballast blocks. The hook hangs
//! straight below the trolley, so the trolley position is the radius.
//!
//! `chassis.mast_height_m` is the jib's bottom chord above the ground (the hang height),
//! `boom.length_m` the jib from the mast centreline to its tip, `boom.trolley_m` the trolley's
//! distance from the mast centreline, `counterweight.counter_jib_m` the counter-jib's reach
//! behind it.
//!
//! Proportions from the Potain MDT 178 class (`defaults::TOWER_*`, each marked published or
//! estimated); the drawing is our own. `lattice_mast` is shared with the mobile tower.

use cadcraft_geom::Vec2;

use super::defaults as d;
use super::{AFrame, Frame, Hang, Member, slabs_elevation, tail_swing};
use crate::params::CraneParams;
use crate::prim::{Part, Piece, Sink};

/// The most lacing panels a mast draws (a 250 m mast of 1.6 m sections has 157).
const MAX_PANELS: f64 = 600.0;

/// A square lattice mast `width` wide standing `height` tall on `foot` (its centre at the
/// bottom): two vertical chords and zig-zag lacing, one panel per mast width.
pub(crate) fn lattice_mast(foot: Vec2, height: f64, width: f64, s: &mut Sink) {
    if !(height > 0.0 && width > 0.0) {
        return;
    }
    let h = width / 2.0;
    let top = foot.y + height;
    s.line(Piece::Mast, Vec2::new(foot.x - h, foot.y), Vec2::new(foot.x - h, top)).line(
        Piece::Mast,
        Vec2::new(foot.x + h, foot.y),
        Vec2::new(foot.x + h, top),
    );
    let n = (height / width).ceil().clamp(1.0, MAX_PANELS);
    let step = height / n;
    let pts = (0..=n as u32)
        .map(|i| {
            let side = if i % 2 == 0 { -h } else { h };
            Vec2::new(foot.x + side, foot.y + step * f64::from(i))
        })
        .collect();
    s.poly(Piece::MastLacing, pts, false);
}

/// A lattice jib of constant depth: two straight chords, zig-zag lacing and closed ends. In plan
/// `m.depth` is the jib's width.
pub(crate) fn jib(m: &Member, s: &mut Sink) {
    s.part(Part::Boom);
    let h = m.depth / 2.0;
    for side in [h, -h] {
        s.line(Piece::Chord, m.at(0.0, side), m.at(m.length, side));
    }
    let pitch = m.depth.max(0.5);
    let n = (m.length / pitch).floor().clamp(1.0, 2000.0) as u32;
    let lace = (0..=n)
        .map(|i| {
            let t = (pitch * f64::from(i)).min(m.length);
            m.at(t, if i % 2 == 0 { h } else { -h })
        })
        .collect();
    s.poly(Piece::Lacing, lace, false);
    for t in [0.0, m.length] {
        s.line(Piece::Lacing, m.at(t, h), m.at(t, -h));
    }
}

/// The trolley under the jib's bottom chord at `hang` (elevation), or over the jib (plan).
pub(crate) fn trolley_elevation(hang: Vec2, s: &mut Sink) {
    let h = d::TROLLEY_L / 2.0;
    s.part(Part::Boom).rect(Piece::Trolley, hang.x - h, hang.y - d::TROLLEY_H, hang.x + h, hang.y);
}

pub(crate) fn trolley_plan(at_x: f64, s: &mut Sink) {
    let (h, w) = (d::TROLLEY_L / 2.0, d::TROLLEY_W / 2.0);
    s.part(Part::Boom).rect(Piece::Trolley, at_x - h, -w, at_x + h, w);
}

/// Jib bottom chord height: the mast height.
fn jib_bottom(c: &CraneParams) -> f64 {
    c.chassis.mast_height_m
}

/// Ballast half width in plan.
fn ballast_half_w() -> f64 {
    d::TOWER_BALLAST_W / 2.0
}

pub(crate) fn frame(c: &CraneParams) -> Frame {
    let cj = c.counterweight.counter_jib_m;
    let half_w = if c.counterweight.slabs > 0 { ballast_half_w().max(d::TOWER_CJ_HALF_W) } else { d::TOWER_CJ_HALF_W };
    let o = Vec2::new(0.0, jib_bottom(c));
    Frame {
        pivot: Vec2::new(0.0, jib_bottom(c) + d::TOWER_JIB_DEPTH / 2.0),
        boom_depth: d::TOWER_JIB_DEPTH,
        boom_base: 0.0,
        tail: tail_swing(-cj, half_w, None),
        aframe: AFrame { front_foot: o, back_foot: o, apex: o },
        hang: Hang::Trolley,
    }
}

pub(crate) fn chassis_elevation(c: &CraneParams, s: &mut Sink) {
    let half = c.chassis.width_m / 2.0;
    let foot = d::TOWER_FOOT / 2.0;
    s.part(Part::Chassis).rect(Piece::CrossFrame, -half, 0.0, half, d::TOWER_FRAME_H);
    for x in [-half, half] {
        s.rect(Piece::CrossFrame, x - foot, 0.0, x + foot, d::TOWER_FOOT_T);
    }
    let mast_top = jib_bottom(c) - d::TOWER_SLEW_H;
    lattice_mast(Vec2::new(0.0, d::TOWER_FRAME_H), mast_top - d::TOWER_FRAME_H, d::TOWER_MAST_W, s);
}

pub(crate) fn upper_elevation(c: &CraneParams, s: &mut Sink) {
    let y = jib_bottom(c);
    let cj = c.counterweight.counter_jib_m;
    s.part(Part::Superstructure)
        .rect(Piece::SlewingUnit, -d::TOWER_SLEW_HALF, y - d::TOWER_SLEW_H, d::TOWER_SLEW_HALF, y)
        .rect(Piece::CraneCab, d::TOWER_SLEW_HALF, y - d::TOWER_CAB_H, d::TOWER_SLEW_HALF + d::TOWER_CAB_L, y)
        .rect(Piece::CounterJib, -cj, y, 0.0, y + d::TOWER_CJ_DEPTH);
    // Ballast blocks standing on the counter-jib's end.
    let depth = d::TOWER_BALLAST_L.min(cj);
    slabs_elevation(s, c.counterweight.slabs, d::TOWER_BALLAST_PER_STACK, -cj, depth, y + d::TOWER_CJ_DEPTH, d::TOWER_BALLAST_H);
}

pub(crate) fn chassis_plan(c: &CraneParams, s: &mut Sink) {
    let half = c.chassis.width_m / 2.0;
    let foot = d::TOWER_FOOT / 2.0;
    s.part(Part::Chassis).line(Piece::CrossFrame, Vec2::new(-half, -half), Vec2::new(half, half)).line(
        Piece::CrossFrame,
        Vec2::new(-half, half),
        Vec2::new(half, -half),
    );
    for (x, y) in [(half, half), (half, -half), (-half, half), (-half, -half)] {
        s.rect(Piece::CrossFrame, x - foot, y - foot, x + foot, y + foot);
    }
    let m = d::TOWER_MAST_W / 2.0;
    s.rect(Piece::Mast, -m, -m, m, m);
}

pub(crate) fn upper_plan(c: &CraneParams, s: &mut Sink) {
    let cj = c.counterweight.counter_jib_m;
    let w = d::TOWER_CJ_HALF_W;
    let h = d::TOWER_SLEW_HALF;
    s.part(Part::Superstructure).rect(Piece::SlewingUnit, -h, -h, h, h).rect(Piece::CraneCab, h, h - d::TOWER_CAB_W, h + d::TOWER_CAB_L, h).rect(
        Piece::CounterJib,
        -cj,
        -w,
        0.0,
        w,
    );
    if c.counterweight.slabs > 0 {
        let b = ballast_half_w();
        s.part(Part::Counterweight).rect(Piece::Slab, -cj, -b, -cj + d::TOWER_BALLAST_L.min(cj), b);
    }
}
