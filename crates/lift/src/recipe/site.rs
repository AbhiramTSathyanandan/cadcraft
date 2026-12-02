//! Site objects: a building, a pipe rack, a tank, a fence, a road and a ground line.
//!
//! `width` runs along x (a fence's, road's or ground line's length; a tank's diameter), `height`
//! up, `depth` across in plan (`SiteParams::depth`: the height when a drawing from before had no
//! depth). Elevation: origin at the bottom centre, on the ground. Plan: origin at the centre.

use cadcraft_geom::Vec2;

use super::defaults::{
    SITE_BENT_SPACING, SITE_CENTRE_MARK, SITE_DASH, SITE_DASH_GAP, SITE_FLOOR_H, SITE_HATCH_LEN, SITE_HATCH_SPACING, SITE_PARAPET_H,
    SITE_POST_SPACING, SITE_POST_TICK, SITE_RAIL_LOW, SITE_ROAD_T, SITE_ROOF_SLOPE, SITE_TIER_H, SITE_WALL_T,
};
use crate::params::{SiteKind, SiteParams, View};
use crate::prim::{Part, Piece, Prim, Sink};

/// The most bays, ticks or dashes one object draws, whatever its size (a 500 m fence has 200).
const MAX_STEPS: u32 = 1000;

pub(crate) fn build(o: &SiteParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Site);
    let (w, h, d) = (o.width_m, o.height_m, o.depth());
    let (x0, x1) = (-w / 2.0, w / 2.0);
    match (o.kind, v) {
        (SiteKind::Building, View::Elevation) => {
            // The height is the top of the parapet: the roof is that far below it.
            let roof = h - SITE_PARAPET_H.min(h / 2.0);
            s.rect(Piece::Outline, x0, 0.0, x1, h);
            for y in steps(SITE_FLOOR_H, roof) {
                s.line(Piece::Floor, Vec2::new(x0, y), Vec2::new(x1, y));
            }
            s.line(Piece::Roof, Vec2::new(x0, roof), Vec2::new(x1, roof));
        }
        (SiteKind::Building, View::Plan) => {
            s.rect(Piece::Outline, x0, -d / 2.0, x1, d / 2.0);
            let t = SITE_WALL_T.min(w / 4.0).min(d / 4.0);
            s.rect(Piece::Wall, x0 + t, -d / 2.0 + t, x1 - t, d / 2.0 - t);
        }
        (SiteKind::PipeRack, View::Elevation) => {
            for x in bays(w, SITE_BENT_SPACING) {
                s.line(Piece::Bent, Vec2::new(x, 0.0), Vec2::new(x, h));
            }
            for y in steps(SITE_TIER_H, h).into_iter().chain(std::iter::once(h)) {
                s.line(Piece::Tier, Vec2::new(x0, y), Vec2::new(x1, y));
            }
        }
        (SiteKind::PipeRack, View::Plan) => {
            s.line(Piece::Outline, Vec2::new(x0, d / 2.0), Vec2::new(x1, d / 2.0)).line(
                Piece::Outline,
                Vec2::new(x0, -d / 2.0),
                Vec2::new(x1, -d / 2.0),
            );
            for x in bays(w, SITE_BENT_SPACING) {
                s.line(Piece::Bent, Vec2::new(x, -d / 2.0), Vec2::new(x, d / 2.0));
            }
        }
        (SiteKind::Tank, View::Elevation) => {
            s.rect(Piece::Wall, x0, 0.0, x1, h);
            s.poly(Piece::Roof, vec![Vec2::new(x0, h), Vec2::new(0.0, h + SITE_ROOF_SLOPE * w / 2.0), Vec2::new(x1, h)], false);
        }
        (SiteKind::Tank, View::Plan) => {
            let m = SITE_CENTRE_MARK.min(w / 4.0) / 2.0;
            s.circle(Piece::Outline, Vec2::ZERO, w / 2.0).line(Piece::Roof, Vec2::new(-m, 0.0), Vec2::new(m, 0.0)).line(
                Piece::Roof,
                Vec2::new(0.0, -m),
                Vec2::new(0.0, m),
            );
        }
        (SiteKind::Fence, View::Elevation) => {
            for x in bays(w, SITE_POST_SPACING) {
                s.line(Piece::Post, Vec2::new(x, 0.0), Vec2::new(x, h));
            }
            s.line(Piece::Rail, Vec2::new(x0, h), Vec2::new(x1, h)).line(
                Piece::Rail,
                Vec2::new(x0, SITE_RAIL_LOW * h),
                Vec2::new(x1, SITE_RAIL_LOW * h),
            );
        }
        (SiteKind::Fence, View::Plan) => {
            s.line(Piece::Rail, Vec2::new(x0, 0.0), Vec2::new(x1, 0.0));
            let t = SITE_POST_TICK / 2.0;
            for x in bays(w, SITE_POST_SPACING) {
                s.line(Piece::Post, Vec2::new(x, -t), Vec2::new(x, t));
            }
        }
        (SiteKind::Road, View::Elevation) => {
            s.rect(Piece::Outline, x0, 0.0, x1, SITE_ROAD_T);
        }
        (SiteKind::Road, View::Plan) => {
            s.line(Piece::RoadEdge, Vec2::new(x0, d / 2.0), Vec2::new(x1, d / 2.0)).line(
                Piece::RoadEdge,
                Vec2::new(x0, -d / 2.0),
                Vec2::new(x1, -d / 2.0),
            );
            let mut x = x0;
            let mut n = 0;
            while x < x1 && n < MAX_STEPS {
                s.line(Piece::CentreLine, Vec2::new(x, 0.0), Vec2::new((x + SITE_DASH).min(x1), 0.0));
                x += SITE_DASH + SITE_DASH_GAP;
                n += 1;
            }
        }
        (SiteKind::GroundLine, _) => {
            s.line(Piece::Outline, Vec2::new(x0, 0.0), Vec2::new(x1, 0.0));
            let len = SITE_HATCH_LEN.min(w);
            let mut x = x0 + len;
            let mut n = 0;
            while x <= x1 + 1e-9 && n < MAX_STEPS {
                s.line(Piece::GroundHatch, Vec2::new(x, 0.0), Vec2::new(x - len, -len));
                x += SITE_HATCH_SPACING;
                n += 1;
            }
        }
    }
    s.prims
}

/// The heights `every`, 2 × `every`, … strictly below `top`.
fn steps(every: f64, top: f64) -> Vec<f64> {
    (1..MAX_STEPS).map(|k| every * f64::from(k)).take_while(|y| *y < top - 1e-9).collect()
}

/// The x of posts or bents along a run `w` long, centred: one at each end and evenly between,
/// no further apart than `most`.
fn bays(w: f64, most: f64) -> Vec<f64> {
    let n = ((w / most).ceil().max(1.0) as u32).min(MAX_STEPS);
    (0..=n).map(|i| -w / 2.0 + w * f64::from(i) / f64::from(n)).collect()
}
