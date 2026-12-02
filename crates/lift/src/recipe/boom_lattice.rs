//! A lattice boom: two chords with zig-zag lacing, tapered at the butt and the head, held by
//! pendant lines from the mast or A-frame. Ported from `LatticeMember` in the ERP's
//! `LiftPlanSheet.tsx`; the sheet does not draw pendants or a wheeled crane's mast, so those
//! follow the A-frame `CrawlerBase` draws.

use cadcraft_geom::Vec2;

use super::defaults as d;
use super::{AFrame, Member};
use crate::prim::{Part, Piece, Sink};

/// Depth of the member `t` metres along it.
fn taper(m: &Member, t: f64) -> f64 {
    let k = d::LATTICE_TAPER;
    let ramp = |u: f64| m.depth * (d::LATTICE_END_DEPTH + (1.0 - d::LATTICE_END_DEPTH) / k * u);
    if t < k {
        ramp(t)
    } else if t > m.length - k {
        ramp((m.length - t).max(0.0))
    } else {
        m.depth
    }
}

pub(crate) fn draw(m: &Member, s: &mut Sink) {
    s.part(Part::Boom);
    let steps = d::LATTICE_STEPS;
    for side in [1.0, -1.0] {
        let pts = (0..=steps)
            .map(|i| {
                let t = m.length * i as f64 / steps as f64;
                m.at(t, side * taper(m, t) / 2.0)
            })
            .collect();
        s.poly(Piece::Chord, pts, false);
    }
    let pitch = m.depth.max(m.length / d::LATTICE_PITCH_DIV).max(0.1);
    let n = (m.length / pitch).floor().min(1000.0) as u32;
    let lace = (0..=n)
        .map(|i| {
            let t = pitch * f64::from(i);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            m.at(t, side * taper(m, t) / 2.0)
        })
        .collect();
    s.poly(Piece::Lacing, lace, false);
    // end frames: the butt and the head are closed across the chords
    for t in [0.0, m.length] {
        let h = taper(m, t) / 2.0;
        s.line(Piece::Lacing, m.at(t, h), m.at(t, -h));
    }
}

/// The mast the pendants hang from: a front and a back leg meeting at the apex.
pub(crate) fn aframe(a: &AFrame, s: &mut Sink) {
    s.part(Part::Superstructure).line(Piece::AFrame, a.front_foot, a.apex).line(Piece::AFrame, a.back_foot, a.apex);
}

/// The same mast seen from above: a pair of legs either side of the boom, from the feet back
/// to the apex, and the apex cross-member the pendants hang from.
pub(crate) fn aframe_plan(a: &AFrame, s: &mut Sink) {
    let w = d::PLAN_AFRAME_HALF_W;
    s.part(Part::Superstructure);
    for y in [w, -w] {
        s.line(Piece::AFrame, Vec2::new(a.front_foot.x, y), Vec2::new(a.apex.x, y)).line(
            Piece::AFrame,
            Vec2::new(a.back_foot.x, y),
            Vec2::new(a.apex.x, y),
        );
    }
    s.line(Piece::AFrame, Vec2::new(a.apex.x, -w), Vec2::new(a.apex.x, w));
}

/// Pendant line from the mast apex to the boom head, on the boom's upper chord.
pub(crate) fn pendants(apex: Vec2, m: &Member, s: &mut Sink) {
    let head = m.at(m.length, taper(m, m.length) / 2.0);
    s.part(Part::Boom).line(Piece::Pendant, apex, head);
}
