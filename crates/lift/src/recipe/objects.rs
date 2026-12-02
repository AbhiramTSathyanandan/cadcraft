//! Loads, rigging and site objects. Loads are drawn by `loads.rs`, rigging by `rigging.rs`; site
//! objects are still minimal correct outlines, refined by a later task. Origins: a load or site object stands
//! on its bottom centre in elevation and is centred in plan; rigging hangs from its top (the
//! hook) in elevation and is centred in plan.

use cadcraft_geom::Vec2;

use super::{loads, rigging};
use crate::params::{LoadParams, RiggingParams, SiteKind, SiteParams, View};
use crate::prim::{Part, Piece, Prim, Sink};

pub(crate) fn load(l: &LoadParams, v: View) -> Vec<Prim> {
    loads::build(l, v)
}

pub(crate) fn rigging(r: &RiggingParams, v: View) -> Vec<Prim> {
    rigging::draw(r, v).0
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
