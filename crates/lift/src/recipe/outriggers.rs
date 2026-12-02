//! Outriggers and spider legs, shared by every crane type that stands on them: box beams out of
//! the carrier sides (all-terrain, wheeled lattice; later rough-terrain and the mobile tower), box
//! beams plus a front support jack (truck-mounted), and four legs hinged at the body corners (the
//! mini crawler). Moved here from `carrier.rs`, which draws exactly what it drew before.
//!
//! Positions: Full is the style's full spread; Half the midpoint between Retracted and Full;
//! Retracted brings the beams or legs in and stows the pads above the ground; None draws nothing.
//! A mat is drawn only under a pad that stands on the ground.

use cadcraft_geom::Vec2;

use super::defaults as d;
use crate::params::{CraneParams, OutriggerPosition};
use crate::prim::{Part, Piece, Sink};

/// How a type's outriggers are built.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Style {
    /// Box beams out of the carrier sides at two stations along x (front, rear), jacks and pads
    /// at the beam ends; `full_span` is the pad-to-pad base fully extended.
    Box { stations: [f64; 2], full_span: f64 },
    /// Box beams that swing out diagonally from roots on the carrier sides at `roots` to pads at
    /// `stations`, plus a single front support jack on the centreline at `front_jack_x`, mounted
    /// under the bumper whose underside is `front_jack_top` above the ground (truck-mounted: the
    /// jack stays below the driver cab).
    BoxWithFrontJack { stations: [f64; 2], roots: [f64; 2], full_span: f64, front_jack_x: f64, front_jack_top: f64 },
    /// Four legs hinged at the body corners, splayed `splay_deg` off the body axis in plan, the
    /// pads `reach_full` from the slew centre fully out.
    SpiderLegs { corners: [Vec2; 4], splay_deg: f64, reach_full: f64 },
}

/// Whether the pads stand on the ground.
pub(crate) fn on_outriggers(c: &CraneParams) -> bool {
    matches!(c.outriggers.position, OutriggerPosition::Full | OutriggerPosition::Half)
}

/// Pad centre to pad centre across the machine (box styles), or the pads' distance from the slew
/// centre (legs), at the current position.
pub(crate) fn span(c: &CraneParams, style: &Style) -> f64 {
    match style {
        Style::Box { full_span, .. } | Style::BoxWithFrontJack { full_span, .. } => {
            let w = c.chassis.width_m;
            let full = full_span.max(w);
            match c.outriggers.position {
                OutriggerPosition::Full => full,
                OutriggerPosition::Half => (full + w) / 2.0,
                OutriggerPosition::Retracted | OutriggerPosition::None => w,
            }
        }
        Style::SpiderLegs { corners, reach_full, .. } => {
            let (folded, full) = leg_reaches(corners, *reach_full);
            match c.outriggers.position {
                OutriggerPosition::Full => full,
                OutriggerPosition::Half => (folded + full) / 2.0,
                OutriggerPosition::Retracted | OutriggerPosition::None => folded,
            }
        }
    }
}

/// A leg's reach folded (the pad at its hinge) and fully out (never less than folded).
fn leg_reaches(corners: &[Vec2; 4], reach_full: f64) -> (f64, f64) {
    let folded = corners.iter().map(|c| c.len()).fold(0.0, f64::max);
    (folded, reach_full.max(folded))
}

/// The bottom of a pad: on its mat, on the ground, or stowed above it.
fn pad_bottom(c: &CraneParams) -> f64 {
    if !on_outriggers(c) {
        d::JACK_STOWED_CLEARANCE
    } else if c.outriggers.mats {
        d::MAT_T
    } else {
        0.0
    }
}

/// A mat under a grounded pad centred at `x` (elevation).
fn mat_elevation(c: &CraneParams, x: f64, s: &mut Sink) {
    if on_outriggers(c) && c.outriggers.mats {
        let o = c.outriggers.pad_m / 2.0 + d::MAT_OVERHANG;
        s.rect(Piece::Mat, x - o, 0.0, x + o, d::MAT_T);
    }
}

/// A mat under a grounded pad centred at `at` (plan).
fn mat_plan(c: &CraneParams, at: Vec2, s: &mut Sink) {
    if on_outriggers(c) && c.outriggers.mats {
        let o = c.outriggers.pad_m / 2.0 + d::MAT_OVERHANG;
        s.rect(Piece::Mat, at.x - o, at.y - o, at.x + o, at.y + o);
    }
}

/// Outriggers in elevation, for a body whose deck is `deck_h` above the ground.
pub(crate) fn elevation(c: &CraneParams, style: &Style, deck_h: f64, s: &mut Sink) {
    if c.outriggers.position == OutriggerPosition::None {
        return;
    }
    let pad = c.outriggers.pad_m;
    let jack_top = deck_h - 0.2;
    let pad_y = pad_bottom(c);
    s.part(Part::Outrigger);
    match style {
        Style::Box { stations, .. } | Style::BoxWithFrontJack { stations, .. } => {
            for &x in stations {
                mat_elevation(c, x, s);
                s.rect(Piece::OutriggerPad, x - pad / 2.0, pad_y, x + pad / 2.0, pad_y + d::PAD_T);
                s.rect(Piece::OutriggerJack, x - d::JACK_HALF_W, pad_y + d::PAD_T, x + d::JACK_HALF_W, jack_top);
            }
            if let Style::BoxWithFrontJack { front_jack_x: x, front_jack_top: top, .. } = *style {
                mat_elevation(c, x, s);
                s.rect(Piece::OutriggerPad, x - pad / 2.0, pad_y, x + pad / 2.0, pad_y + d::PAD_T);
                // Never shorter than the pad's thickness, so a stowed jack still draws.
                let top = top.max(pad_y + 2.0 * d::PAD_T);
                s.rect(Piece::FrontJack, x - d::JACK_HALF_W, pad_y + d::PAD_T, x + d::JACK_HALF_W, top);
            }
        }
        Style::SpiderLegs { .. } => {
            // The two near legs (on the +y side), each from its hinge at the deck down to its pad.
            for (corner, at) in leg_pads(c, style).into_iter().filter(|(corner, _)| corner.y >= 0.0) {
                mat_elevation(c, at.x, s);
                s.line(Piece::Leg, Vec2::new(corner.x, deck_h), Vec2::new(at.x, pad_y + d::PAD_T));
                s.rect(Piece::OutriggerPad, at.x - pad / 2.0, pad_y, at.x + pad / 2.0, pad_y + d::PAD_T);
            }
        }
    }
}

/// Each leg's hinge and pad centre in plan, at the current position.
fn leg_pads(c: &CraneParams, style: &Style) -> Vec<(Vec2, Vec2)> {
    let Style::SpiderLegs { corners, splay_deg, .. } = *style else { return Vec::new() };
    let r = span(c, style);
    let (sin, cos) = splay_deg.to_radians().sin_cos();
    corners
        .iter()
        .map(|&corner| {
            let dir = Vec2::new(cos * corner.x.signum(), sin * corner.y.signum());
            // The pad goes out along the leg until it is `r` from the slew centre.
            let b = corner.dot(dir);
            let disc = b * b - (corner.dot(corner) - r * r);
            let t = if disc > 0.0 { (-b + disc.sqrt()).max(0.0) } else { 0.0 };
            (corner, corner + dir * t)
        })
        .collect()
}

/// Outriggers in plan, beside a body `half_w` either side of the centreline.
pub(crate) fn plan(c: &CraneParams, style: &Style, half_w: f64, s: &mut Sink) {
    if c.outriggers.position == OutriggerPosition::None {
        return;
    }
    let pad = c.outriggers.pad_m / 2.0;
    s.part(Part::Outrigger);
    match style {
        Style::Box { stations, .. } | Style::BoxWithFrontJack { stations, .. } => {
            let reach = span(c, style) / 2.0;
            let b = d::PLAN_BEAM_HALF_W;
            // Straight beams have their roots at their stations; diagonal ones their own.
            let roots = if let Style::BoxWithFrontJack { roots, .. } = *style { roots } else { *stations };
            for (&x, &root_x) in stations.iter().zip(roots.iter()) {
                for side in [1.0, -1.0] {
                    let y = side * reach;
                    let root = Vec2::new(root_x, side * (half_w - 0.3));
                    let tip = Vec2::new(x, side * (reach - pad).max(half_w));
                    if (root.x - tip.x).abs() < 1e-9 {
                        s.rect(Piece::OutriggerBeam, x - b, root.y, x + b, tip.y);
                    } else {
                        let n = (tip - root).normalized().perp() * b;
                        s.poly(Piece::OutriggerBeam, vec![root + n, tip + n, tip - n, root - n], true);
                    }
                    mat_plan(c, Vec2::new(x, y), s);
                    s.rect(Piece::OutriggerPad, x - pad, y - pad, x + pad, y + pad);
                }
            }
            if let Style::BoxWithFrontJack { front_jack_x: x, .. } = *style {
                mat_plan(c, Vec2::new(x, 0.0), s);
                s.rect(Piece::OutriggerPad, x - pad, -pad, x + pad, pad);
                s.rect(Piece::FrontJack, x - d::JACK_HALF_W, -d::JACK_HALF_W, x + d::JACK_HALF_W, d::JACK_HALF_W);
            }
        }
        Style::SpiderLegs { .. } => {
            for (corner, at) in leg_pads(c, style) {
                s.line(Piece::Leg, corner, at);
                mat_plan(c, at, s);
                s.rect(Piece::OutriggerPad, at.x - pad, at.y - pad, at.x + pad, at.y + pad);
            }
        }
    }
}
