//! Loads, rigging and site objects: minimal correct outlines so every lift object is drawable.
//! A later phase refines them. Origins: a load or site object stands on its bottom centre in
//! elevation and is centred in plan; rigging hangs from its top (the hook) in elevation and is
//! centred in plan.

use std::f64::consts::{FRAC_PI_2, PI};

use cadcraft_geom::Vec2;

use super::defaults::{LABEL_FILL, LABEL_FIT_CHARS, LABEL_MAX_H, LABEL_MIN_H};
use crate::params::{LoadParams, LoadShape, RiggingKind, RiggingParams, SiteKind, SiteParams, View};
use crate::prim::{Part, Piece, Prim, Sink, TEXT_CHAR_W};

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
    label(&mut s, &l.label, label_face(l, v));
    s.prims
}

/// The part of a load's face its label is centred in: centre, width, height (metres).
fn label_face(l: &LoadParams, v: View) -> (Vec2, f64, f64) {
    let (len, w, h) = (l.length_m, l.width_m, l.height_m);
    match (l.shape, v) {
        (LoadShape::VesselVertical, View::Elevation) => (Vec2::new(0.0, h / 2.0), w, h),
        // The square inside the vessel's circle.
        (LoadShape::VesselVertical, View::Plan) => (Vec2::ZERO, w / std::f64::consts::SQRT_2, w / std::f64::consts::SQRT_2),
        (_, View::Elevation) => (Vec2::new(0.0, h / 2.0), len, h),
        (_, View::Plan) => (Vec2::ZERO, len, w),
    }
}

/// `text` (already one clean line, see `LoadParams::clamped`) centred on the face, as tall as
/// fits: up to [`LABEL_FIT_CHARS`] characters it fits inside the face; a longer label shrinks no
/// further than [`LABEL_MIN_H`] (or what the longest fitting label gets, when smaller) and may
/// run past the face. Only the text's own height depends on it; nothing else is computed from it.
pub(crate) fn label(s: &mut Sink, text: &str, (at, face_w, face_h): (Vec2, f64, f64)) {
    let n = text.chars().count();
    if n == 0 {
        return;
    }
    let fit = |chars: usize| (LABEL_FILL * face_w / (TEXT_CHAR_W * chars as f64)).min(LABEL_FILL * face_h);
    let h = if n <= LABEL_FIT_CHARS { fit(n) } else { fit(n).max(fit(LABEL_FIT_CHARS).min(LABEL_MIN_H)) };
    s.part(Part::Load).text(Piece::Label, at, h.min(LABEL_MAX_H), text);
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
