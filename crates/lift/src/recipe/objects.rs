//! Loads, rigging and site objects: minimal correct outlines so every lift object is drawable.
//! A later phase refines them. Origins: a load or site object stands on its bottom centre in
//! elevation and is centred in plan; rigging hangs from its top (the hook) in elevation and is
//! centred in plan.

use std::f64::consts::{FRAC_PI_2, PI};

use cadcraft_geom::Vec2;

use crate::params::{LoadParams, LoadShape, RiggingKind, RiggingParams, SiteKind, SiteParams, View};
use crate::prim::{Part, Piece, Prim, Sink};

pub(crate) fn load(l: &LoadParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Load);
    let (len, w, h) = (l.length_m, l.width_m, l.height_m);
    match (l.shape, v) {
        (LoadShape::VesselHorizontal, View::Elevation) => cylinder(&mut s, len, h, h / 2.0),
        (LoadShape::VesselHorizontal, View::Plan) => cylinder_plan(&mut s, len, w),
        (LoadShape::VesselVertical, View::Elevation) => {
            s.rect(Piece::Outline, -w / 2.0, 0.0, w / 2.0, h);
        }
        (LoadShape::VesselVertical, View::Plan) => {
            s.circle(Piece::Outline, Vec2::ZERO, w / 2.0);
        }
        (_, View::Elevation) => {
            s.rect(Piece::Outline, -len / 2.0, 0.0, len / 2.0, h);
        }
        (_, View::Plan) => {
            s.rect(Piece::Outline, -len / 2.0, -w / 2.0, len / 2.0, w / 2.0);
        }
    }
    s.prims
}

/// A horizontal cylinder of diameter `dia` seen from the side, its centreline at `cy`.
fn cylinder(s: &mut Sink, len: f64, dia: f64, cy: f64) {
    let r = dia / 2.0;
    let x = (len / 2.0 - r).max(0.0);
    s.line(Piece::Outline, Vec2::new(-x, cy + r), Vec2::new(x, cy + r))
        .line(Piece::Outline, Vec2::new(-x, cy - r), Vec2::new(x, cy - r))
        .arc(Piece::Outline, Vec2::new(x, cy), r, -FRAC_PI_2, FRAC_PI_2)
        .arc(Piece::Outline, Vec2::new(-x, cy), r, FRAC_PI_2, FRAC_PI_2 + PI);
}

fn cylinder_plan(s: &mut Sink, len: f64, w: f64) {
    cylinder(s, len, w, 0.0);
}

pub(crate) fn rigging(r: &RiggingParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Rigging);
    let half = r.spread_m / 2.0;
    // Leg drop below the hook: a leg never shorter than half the spread.
    let drop = (r.length_m * r.length_m - half * half).max(0.0).sqrt();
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
            s.circle(Piece::Shackle, Vec2::ZERO, (r.length_m / 2.0).min(0.15));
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
