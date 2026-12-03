//! Loads: a box, a horizontal vessel on saddles, a vertical vessel on its skirt, a beam and a
//! module frame, each with lugs at its pick points and its typed label.
//!
//! `length` runs along x, `width` across, `height` up. Elevation: origin at the bottom centre,
//! the load standing on the ground. Plan: origin at the centre. The label is drawn as typed (see
//! `LoadParams::clamped`); nothing about the drawing depends on it except the text's own height.

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};

use cadcraft_geom::Vec2;

use super::defaults::{
    LABEL_FILL, LABEL_FIT_CHARS, LABEL_MAX_H, LABEL_MIN_H, LOAD_BEAM_PICK, LOAD_FLANGE_T, LOAD_HEAD_DEPTH, LOAD_HEAD_PLAN, LOAD_LUG_INSET,
    LOAD_LUG_R, LOAD_LUG_R_MAX, LOAD_MODULE_BAYS, LOAD_MODULE_PANEL, LOAD_SADDLE_AT, LOAD_SADDLE_H, LOAD_SADDLE_W, LOAD_SKIRT_H,
};
use crate::params::{LoadParams, LoadShape, View};
use crate::prim::{Part, Piece, Prim, Sink, TEXT_CHAR_W};

/// Points along a half ellipse.
const HEAD_STEPS: u32 = 16;

pub(crate) fn build(l: &LoadParams, v: View) -> Vec<Prim> {
    let mut s = Sink::new(Part::Load);
    let (len, w, h) = (l.length_m, l.width_m, l.height_m);
    match (l.shape, v) {
        (LoadShape::Box, View::Elevation) => {
            s.rect(Piece::Outline, -len / 2.0, 0.0, len / 2.0, h);
        }
        (LoadShape::Box | LoadShape::Module, View::Plan) => {
            s.rect(Piece::Outline, -len / 2.0, -w / 2.0, len / 2.0, w / 2.0);
            // A module's frame lines across the width at the bay boundaries, except the middle
            // one: the two middle bays are its label's panel.
            if l.shape == LoadShape::Module {
                let xs = module_columns(len);
                let mid = xs.len() / 2;
                for (i, x) in xs.iter().enumerate().skip(1).take(LOAD_MODULE_BAYS.saturating_sub(1) as usize) {
                    if LOAD_MODULE_BAYS % 2 == 1 || i != mid {
                        s.line(Piece::FrameMember, Vec2::new(*x, -w / 2.0), Vec2::new(*x, w / 2.0));
                    }
                }
            }
        }
        (LoadShape::VesselHorizontal, _) => {
            let c = Cylinder::of(l, v);
            s.line(Piece::Shell, Vec2::new(-c.xs, c.cy + c.r), Vec2::new(c.xs, c.cy + c.r))
                .line(Piece::Shell, Vec2::new(-c.xs, c.cy - c.r), Vec2::new(c.xs, c.cy - c.r))
                .arc(Piece::Head, Vec2::new(c.xs, c.cy), c.r, -FRAC_PI_2, FRAC_PI_2)
                .arc(Piece::Head, Vec2::new(-c.xs, c.cy), c.r, FRAC_PI_2, FRAC_PI_2 + PI);
            if v == View::Elevation {
                let foot = LOAD_SADDLE_W * len / 2.0;
                for x in saddles(len) {
                    let top = c.bottom_y(x);
                    let pts =
                        vec![Vec2::new(x - foot, 0.0), Vec2::new(x + foot, 0.0), Vec2::new(x + 0.7 * foot, top), Vec2::new(x - 0.7 * foot, top)];
                    s.poly(Piece::Saddle, pts, true);
                }
            }
        }
        (LoadShape::VesselVertical, View::Elevation) => {
            let t = Tall::of(l);
            // The shell's sides and its top tangent line; the skirt continues the sides to the
            // ground, so the two read as one body. The bottom head is behind the skirt.
            s.poly(Piece::Shell, vec![Vec2::new(-t.r, t.yb), Vec2::new(-t.r, t.yt), Vec2::new(t.r, t.yt), Vec2::new(t.r, t.yb)], false);
            let dome: Vec<Vec2> = (0..=HEAD_STEPS)
                .map(|i| {
                    let a = PI * f64::from(i) / f64::from(HEAD_STEPS);
                    Vec2::new(t.r * a.cos(), t.yt + t.hd * a.sin())
                })
                .collect();
            s.poly(Piece::Head, dome, false);
            s.poly(Piece::Skirt, vec![Vec2::new(-t.r, t.yb), Vec2::new(-t.r, 0.0), Vec2::new(t.r, 0.0), Vec2::new(t.r, t.yb)], false);
        }
        (LoadShape::VesselVertical, View::Plan) => {
            s.circle(Piece::Shell, Vec2::ZERO, w / 2.0).circle(Piece::Head, Vec2::ZERO, LOAD_HEAD_PLAN * w / 2.0);
        }
        (LoadShape::Beam, View::Elevation) => {
            let t = LOAD_FLANGE_T * h;
            s.rect(Piece::Outline, -len / 2.0, 0.0, len / 2.0, h).line(Piece::Flange, Vec2::new(-len / 2.0, t), Vec2::new(len / 2.0, t)).line(
                Piece::Flange,
                Vec2::new(-len / 2.0, h - t),
                Vec2::new(len / 2.0, h - t),
            );
        }
        (LoadShape::Beam, View::Plan) => {
            s.rect(Piece::Flange, -len / 2.0, -w / 2.0, len / 2.0, w / 2.0).line(Piece::Web, Vec2::new(-len / 2.0, 0.0), Vec2::new(len / 2.0, 0.0));
        }
        (LoadShape::Module, View::Elevation) => {
            // Chords top and bottom, two girts framing the open label panel at mid-height, the end
            // columns full height and the inner ones stopping at the girts; each bay braced below
            // and above the panel, mirrored about the middle. Nothing crosses the panel.
            let xs = module_columns(len);
            let (g0, g1) = module_girts(h);
            for y in [0.0, g0, g1, h] {
                s.line(Piece::FrameMember, Vec2::new(-len / 2.0, y), Vec2::new(len / 2.0, y));
            }
            let last = xs.len().saturating_sub(1);
            for (i, x) in xs.iter().enumerate() {
                if i == 0 || i == last {
                    s.line(Piece::FrameMember, Vec2::new(*x, 0.0), Vec2::new(*x, h));
                } else {
                    s.line(Piece::FrameMember, Vec2::new(*x, 0.0), Vec2::new(*x, g0)).line(Piece::FrameMember, Vec2::new(*x, g1), Vec2::new(*x, h));
                }
            }
            for (i, pair) in xs.windows(2).enumerate() {
                if let [a, b] = pair {
                    let up = i < xs.len() / 2;
                    let (p0, p1) = if up { (0.0, g0) } else { (g0, 0.0) };
                    let (q0, q1) = if up { (g1, h) } else { (h, g1) };
                    s.line(Piece::Brace, Vec2::new(*a, p0), Vec2::new(*b, p1)).line(Piece::Brace, Vec2::new(*a, q0), Vec2::new(*b, q1));
                }
            }
        }
    }
    let r = (LOAD_LUG_R * len.min(w).min(h)).min(LOAD_LUG_R_MAX);
    for p in picks(l, v) {
        match v {
            View::Elevation => s.arc(Piece::Lug, p, r, 0.0, PI),
            View::Plan => s.circle(Piece::Lug, p, r),
        };
    }
    label(&mut s, &l.label, label_face(l, v));
    s.prims
}

/// The pick points (lugs) of a load in view `v`: on the top surface in elevation, inside the
/// footprint in plan.
pub(crate) fn picks(l: &LoadParams, v: View) -> Vec<Vec2> {
    let (len, w, h) = (l.length_m, l.width_m, l.height_m);
    let pair = |x: f64, y: f64| vec![Vec2::new(-x, y), Vec2::new(x, y)];
    let four = |x: f64, y: f64| vec![Vec2::new(x, y), Vec2::new(-x, y), Vec2::new(-x, -y), Vec2::new(x, -y)];
    let inset = len / 2.0 - LOAD_LUG_INSET * len;
    match (l.shape, v) {
        (LoadShape::Box, View::Elevation) => pair(inset, h),
        (LoadShape::Box, View::Plan) => four(inset, w / 2.0 - LOAD_LUG_INSET * w),
        (LoadShape::VesselHorizontal, View::Elevation) => {
            let c = Cylinder::of(l, v);
            saddles(len).into_iter().map(|x| Vec2::new(x, c.top_y(x))).collect()
        }
        (LoadShape::VesselHorizontal, View::Plan) => saddles(len).into_iter().map(|x| Vec2::new(x, 0.0)).collect(),
        (LoadShape::VesselVertical, View::Elevation) => {
            let t = Tall::of(l);
            pair(t.r, t.yt)
        }
        (LoadShape::VesselVertical, View::Plan) => pair(w / 2.0, 0.0),
        (LoadShape::Beam, View::Elevation) => pair(len / 2.0 - LOAD_BEAM_PICK * len, h),
        (LoadShape::Beam, View::Plan) => pair(len / 2.0 - LOAD_BEAM_PICK * len, 0.0),
        (LoadShape::Module, View::Elevation) => pair(inset, h),
        (LoadShape::Module, View::Plan) => four(inset, w / 2.0 - LOAD_LUG_INSET * w),
    }
}

/// A horizontal vessel's shell: radius `r` on the axis at height `cy`, straight from `-xs` to
/// `xs`, a round head beyond each end. In elevation the saddles lift it; in plan it is centred.
struct Cylinder {
    r: f64,
    cy: f64,
    xs: f64,
}

impl Cylinder {
    fn of(l: &LoadParams, v: View) -> Cylinder {
        let (dia, cy) = match v {
            View::Elevation => {
                let d = l.height_m * (1.0 - LOAD_SADDLE_H);
                (d, l.height_m - d / 2.0)
            }
            View::Plan => (l.width_m, 0.0),
        };
        let r = dia / 2.0;
        Cylinder { r, cy, xs: (l.length_m / 2.0 - r).max(0.0) }
    }

    /// How far the shell's outline is above (and below) its axis at `x`.
    fn half_at(&self, x: f64) -> f64 {
        let beyond = (x.abs() - self.xs).max(0.0);
        (self.r * self.r - beyond * beyond).max(0.0).sqrt()
    }

    fn top_y(&self, x: f64) -> f64 {
        self.cy + self.half_at(x)
    }

    fn bottom_y(&self, x: f64) -> f64 {
        self.cy - self.half_at(x)
    }
}

/// Where a horizontal vessel's saddles stand.
fn saddles(len: f64) -> [f64; 2] {
    let x = len / 2.0 - LOAD_SADDLE_AT * len;
    [-x, x]
}

/// A vertical vessel in elevation: radius `r`, head depth `hd`, the shell from `yb` up to `yt`
/// (its tangent lines), the top head above it to the overall height, the skirt from the bottom
/// tangent line to the ground (the bottom head, behind the skirt, keeps its depth but is not drawn).
struct Tall {
    r: f64,
    hd: f64,
    yb: f64,
    yt: f64,
}

impl Tall {
    fn of(l: &LoadParams) -> Tall {
        let (w, h) = (l.width_m, l.height_m);
        let skirt = LOAD_SKIRT_H * h;
        // Two heads never take more than half of what stands above the skirt.
        let hd = (LOAD_HEAD_DEPTH * w).min((h - skirt) / 4.0);
        Tall { r: w / 2.0, hd, yb: skirt + hd, yt: h - hd }
    }
}

/// The heights of the two girts that frame a module's label panel.
fn module_girts(h: f64) -> (f64, f64) {
    let half = LOAD_MODULE_PANEL * h / 2.0;
    (h / 2.0 - half, h / 2.0 + half)
}

/// The x of a module's columns: both ends and the bay boundaries.
fn module_columns(len: f64) -> Vec<f64> {
    let bays = LOAD_MODULE_BAYS.max(1);
    (0..=bays).map(|i| -len / 2.0 + len * f64::from(i) / f64::from(bays)).collect()
}

/// The part of a load's face its label is centred in: centre, width, height (metres).
pub(crate) fn label_face(l: &LoadParams, v: View) -> (Vec2, f64, f64) {
    let (len, w, h) = (l.length_m, l.width_m, l.height_m);
    match (l.shape, v) {
        // On the shell's axis, over the straight shell and half of each head.
        (LoadShape::VesselHorizontal, _) => {
            let c = Cylinder::of(l, v);
            (Vec2::new(0.0, c.cy), 2.0 * c.xs + c.r, 2.0 * c.r)
        }
        // Between the tangent lines.
        (LoadShape::VesselVertical, View::Elevation) => {
            let t = Tall::of(l);
            (Vec2::new(0.0, (t.yb + t.yt) / 2.0), w, t.yt - t.yb)
        }
        // The square inside the top head's circle.
        (LoadShape::VesselVertical, View::Plan) => {
            let side = LOAD_HEAD_PLAN * w / SQRT_2;
            (Vec2::ZERO, side, side)
        }
        // The open panel between the girts.
        (LoadShape::Module, View::Elevation) => {
            let (g0, g1) = module_girts(h);
            (Vec2::new(0.0, h / 2.0), len, g1 - g0)
        }
        // Between the frame lines either side of the middle.
        (LoadShape::Module, View::Plan) => (Vec2::ZERO, 2.0 * len / f64::from(LOAD_MODULE_BAYS.max(2)), w),
        // Between the flanges.
        (LoadShape::Beam, View::Elevation) => (Vec2::new(0.0, h / 2.0), len, h - 2.0 * LOAD_FLANGE_T * h),
        // Beside the web, so the web line does not run through the text.
        (LoadShape::Beam, View::Plan) => (Vec2::new(0.0, w / 4.0), len, w / 2.0),
        (_, View::Elevation) => (Vec2::new(0.0, h / 2.0), len, h),
        (_, View::Plan) => (Vec2::ZERO, len, w),
    }
}

/// `text` (already one clean line, see `LoadParams::clamped`) centred on the face, as tall as
/// fits: up to [`LABEL_FIT_CHARS`] characters it fits inside the face; a longer label shrinks no
/// further than [`LABEL_MIN_H`] (or what the longest fitting label gets, when smaller) and may
/// run past the face. Only the text's own height depends on it; nothing else is computed from it.
fn label(s: &mut Sink, text: &str, (at, face_w, face_h): (Vec2, f64, f64)) {
    let n = text.chars().count();
    if n == 0 {
        return;
    }
    let fit = |chars: usize| (LABEL_FILL * face_w / (TEXT_CHAR_W * chars as f64)).min(LABEL_FILL * face_h);
    let h = if n <= LABEL_FIT_CHARS { fit(n) } else { fit(n).max(fit(LABEL_FIT_CHARS).min(LABEL_MIN_H)) };
    s.part(Part::Load).text(Piece::Label, at, h.min(LABEL_MAX_H), text);
}
