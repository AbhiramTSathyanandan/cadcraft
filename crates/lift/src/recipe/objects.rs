//! Loads, rigging and site objects. Loads are drawn by `loads.rs`; rigging and site objects are
//! still minimal correct outlines, refined by later tasks. Origins: a load or site object stands
//! on its bottom centre in elevation and is centred in plan; rigging hangs from its top (the
//! hook) in elevation and is centred in plan.

use cadcraft_geom::Vec2;

use super::loads;
use crate::params::{LoadParams, RiggingKind, RiggingParams, SiteKind, SiteParams, View};
use crate::prim::{Part, Piece, Prim, Sink};

pub(crate) fn load(l: &LoadParams, v: View) -> Vec<Prim> {
    loads::build(l, v)
}

/// How far a sling's legs drop below the hook: a leg never shorter than half the spread.
pub(crate) fn sling_drop(r: &RiggingParams) -> f64 {
    let half = r.spread_m / 2.0;
    (r.length_m * r.length_m - half * half).max(0.0).sqrt()
}

/// The radius a shackle is drawn at.
pub(crate) fn shackle_r(r: &RiggingParams) -> f64 {
    (r.length_m / 2.0).min(0.15)
}

pub(crate) fn rigging(r: &RiggingParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Rigging);
    let half = r.spread_m / 2.0;
    let drop = sling_drop(r);
    match (r.kind, v) {
        (RiggingKind::Sling2Leg | RiggingKind::Sling4Leg, View::Elevation) => {
            s.line(Piece::Sling, Vec2::ZERO, Vec2::new(-half, -drop)).line(Piece::Sling, Vec2::ZERO, Vec2::new(half, -drop));
        }
        (RiggingKind::Sling2Leg, View::Plan) => {
            s.line(Piece::Sling, Vec2::new(-half, 0.0), Vec2::new(half, 0.0));
        }
        (RiggingKind::Sling4Leg, View::Plan) => {
            for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                s.line(Piece::Sling, Vec2::ZERO, Vec2::new(x * half, y * half));
            }
        }
        (RiggingKind::Shackle, _) => {
            s.circle(Piece::Shackle, Vec2::ZERO, shackle_r(r));
        }
        (RiggingKind::SpreaderBeam | RiggingKind::LiftingBeam, _) => {
            s.line(Piece::Beam, Vec2::new(-half, 0.0), Vec2::new(half, 0.0));
        }
    }
    s.prims
}

pub(crate) fn site(o: &SiteParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Site);
    let (w, h) = (o.width_m, o.height_m);
    match (o.kind, v) {
        (SiteKind::GroundLine, _) | (SiteKind::Fence, View::Plan) => {
            s.line(Piece::Outline, Vec2::new(-w / 2.0, 0.0), Vec2::new(w / 2.0, 0.0));
        }
        (SiteKind::Tank, View::Plan) => {
            s.circle(Piece::Outline, Vec2::ZERO, w / 2.0);
        }
        (_, View::Elevation) => {
            s.rect(Piece::Outline, -w / 2.0, 0.0, w / 2.0, h);
        }
        (_, View::Plan) => {
            s.rect(Piece::Outline, -w / 2.0, -h / 2.0, w / 2.0, h / 2.0);
        }
    }
    s.prims
}
