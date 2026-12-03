//! Rigging: two- and four-leg slings, a shackle, a spreader beam and a lifting beam.
//!
//! Origin: the hook, which holds the rigging by its top. Elevation: +y up, legs hang down.
//! Plan: centred on the hook. The rigging ends at its pick points, where a shackle's pin sits:
//! a load hung from the rigging hangs by its own pick points on them (its lugs round the pins).
//! Geometry only: no capacity, working load limit or tension is computed anywhere.

use std::f64::consts::PI;

use cadcraft_geom::Vec2;

use super::defaults::{
    RIG_BEAM_DEPTH, RIG_BEAM_HOOK_R, RIG_BEAM_W, RIG_DEFAULT_LEG_ANGLE_DEG, RIG_LINK_DEF, RIG_LINK_H, RIG_LINK_W, RIG_PICK_SHACKLE_H,
    RIG_SHACKLE_MAX, RIG_SHACKLE_MIN, RIG_SHACKLE_W, RIG_TOP_LUG_R,
};
use crate::params::{RiggingKind, RiggingParams, View};
use crate::prim::{Part, Piece, Prim, Sink};

/// Points round the master link's oval.
const LINK_STEPS: u32 = 16;

/// The primitives of `r` in view `v`, and its pick points.
pub(crate) fn draw(r: &RiggingParams, v: View) -> (Vec<Prim>, Vec<Vec2>) {
    let mut s = Sink::new(Part::Rigging);
    let half = r.spread_m / 2.0;
    let picks = match (r.kind, v) {
        (RiggingKind::Shackle, View::Elevation) => {
            let h = r.length_m.clamp(RIG_SHACKLE_MIN, RIG_SHACKLE_MAX);
            shackle(&mut s, Vec2::ZERO, h);
            vec![Vec2::new(0.0, -h)]
        }
        (RiggingKind::Shackle, View::Plan) => {
            let h = r.length_m.clamp(RIG_SHACKLE_MIN, RIG_SHACKLE_MAX);
            s.circle(Piece::Shackle, Vec2::ZERO, RIG_SHACKLE_W * h / 2.0);
            vec![Vec2::ZERO]
        }
        (RiggingKind::Sling2Leg | RiggingKind::Sling4Leg, View::Elevation) => {
            master_link(&mut s, v);
            let foot = Vec2::new(0.0, -RIG_LINK_H);
            let y = foot.y - leg_drop(r.length_m, half) - RIG_PICK_SHACKLE_H;
            let picks = vec![Vec2::new(-half, y), Vec2::new(half, y)];
            for p in &picks {
                s.line(Piece::Sling, foot, *p + Vec2::new(0.0, RIG_PICK_SHACKLE_H));
                shackle(&mut s, *p + Vec2::new(0.0, RIG_PICK_SHACKLE_H), RIG_PICK_SHACKLE_H);
            }
            picks
        }
        (RiggingKind::Sling2Leg | RiggingKind::Sling4Leg, View::Plan) => {
            master_link(&mut s, v);
            let picks = if r.kind == RiggingKind::Sling2Leg {
                vec![Vec2::new(-half, 0.0), Vec2::new(half, 0.0)]
            } else {
                let w = r.spread_width() / 2.0;
                vec![Vec2::new(half, w), Vec2::new(-half, w), Vec2::new(-half, -w), Vec2::new(half, -w)]
            };
            for p in &picks {
                s.line(Piece::Sling, Vec2::ZERO, *p);
                s.circle(Piece::Shackle, *p, RIG_SHACKLE_W * RIG_PICK_SHACKLE_H / 2.0);
            }
            picks
        }
        (RiggingKind::SpreaderBeam, View::Elevation) => {
            master_link(&mut s, v);
            let foot = Vec2::new(0.0, -RIG_LINK_H);
            let top = foot.y - leg_drop(r.length_m, half);
            let low = top - RIG_BEAM_DEPTH;
            for x in [-half, half] {
                s.line(Piece::Sling, foot, Vec2::new(x, top));
            }
            s.rect(Piece::SpreaderBeam, -half, low, half, top);
            drops(&mut s, half, low, low, r.drop())
        }
        (RiggingKind::LiftingBeam, View::Elevation) => {
            master_link(&mut s, v);
            let foot = Vec2::new(0.0, -RIG_LINK_H);
            let top = foot.y - r.length_m.max(RIG_TOP_LUG_R);
            let low = top - RIG_BEAM_DEPTH;
            s.line(Piece::Sling, foot, Vec2::new(0.0, top + RIG_TOP_LUG_R)).arc(Piece::TopLug, Vec2::new(0.0, top), RIG_TOP_LUG_R, 0.0, PI);
            s.rect(Piece::LiftingBeam, -half, low, half, top);
            for x in [-half, half] {
                // A hook under each end: a cup opening upward, the drop sling's eye in it.
                s.arc(Piece::BeamHook, Vec2::new(x, low - RIG_BEAM_HOOK_R), RIG_BEAM_HOOK_R, PI, 2.0 * PI);
            }
            drops(&mut s, half, low, low - 2.0 * RIG_BEAM_HOOK_R, r.drop())
        }
        (RiggingKind::SpreaderBeam | RiggingKind::LiftingBeam, View::Plan) => {
            master_link(&mut s, v);
            let piece = if r.kind == RiggingKind::SpreaderBeam { Piece::SpreaderBeam } else { Piece::LiftingBeam };
            s.rect(piece, -half, -RIG_BEAM_W / 2.0, half, RIG_BEAM_W / 2.0);
            if r.kind == RiggingKind::SpreaderBeam {
                for x in [-half, half] {
                    s.line(Piece::Sling, Vec2::ZERO, Vec2::new(x, 0.0));
                }
            }
            let picks = vec![Vec2::new(-half, 0.0), Vec2::new(half, 0.0)];
            for p in &picks {
                s.circle(Piece::Shackle, *p, RIG_SHACKLE_W * RIG_PICK_SHACKLE_H / 2.0);
            }
            picks
        }
    };
    (s.prims, picks)
}

/// How far a leg of `length` drops below its top to reach `half` out: never less than zero.
fn leg_drop(length: f64, half: f64) -> f64 {
    (length * length - half * half).max(0.0).sqrt()
}

/// The oval master link the hook holds: its top on the hook in elevation, round the hook in plan.
fn master_link(s: &mut Sink, v: View) {
    let (a, b) = (RIG_LINK_W / 2.0, RIG_LINK_H / 2.0);
    let c = match v {
        View::Elevation => Vec2::new(0.0, -b),
        View::Plan => Vec2::ZERO,
    };
    let pts = (0..LINK_STEPS)
        .map(|i| {
            let t = 2.0 * PI * f64::from(i) / f64::from(LINK_STEPS);
            // Start at the top, so the first point is where the hook holds it.
            c + Vec2::new(a * t.sin(), b * t.cos())
        })
        .collect();
    s.poly(Piece::MasterLink, pts, true);
}

/// A shackle `h` tall hanging from `top`: its bow from the top down both sides, its pin across
/// the bottom (the pin's centre is `h` below the top).
fn shackle(s: &mut Sink, top: Vec2, h: f64) {
    let w = RIG_SHACKLE_W * h / 2.0;
    let pin = top.y - h;
    let shoulder = top.y - w;
    s.arc(Piece::Shackle, Vec2::new(top.x, shoulder), w, 0.0, PI)
        .line(Piece::Shackle, Vec2::new(top.x - w, shoulder), Vec2::new(top.x - w, pin))
        .line(Piece::Shackle, Vec2::new(top.x + w, shoulder), Vec2::new(top.x + w, pin))
        .line(Piece::ShacklePin, Vec2::new(top.x - 1.3 * w, pin), Vec2::new(top.x + 1.3 * w, pin));
}

/// A beam's two drop slings from `from` (y) at its ends `±half`, `drop` below its underside
/// `low`, each with a shackle; returns the picks.
fn drops(s: &mut Sink, half: f64, low: f64, from: f64, drop: f64) -> Vec<Vec2> {
    let y = low - drop;
    let picks = vec![Vec2::new(-half, y), Vec2::new(half, y)];
    for p in &picks {
        let shackle_top = *p + Vec2::new(0.0, RIG_PICK_SHACKLE_H);
        s.line(Piece::DropSling, Vec2::new(p.x, from), shackle_top);
        shackle(s, shackle_top, RIG_PICK_SHACKLE_H);
    }
    picks
}

/// Rigging of `kind` whose picks, in view `v`, are those of a load at `picks` (its own metres;
/// the outermost along x, and in plan across y, set the spread). The legs (a spreader beam's top
/// slings) take `leg_m`, else the length that holds them at [`RIG_DEFAULT_LEG_ANGLE_DEG`] to the
/// horizontal; a lifting beam's link takes `leg_m`, else its default. `None` when `picks` is
/// empty or not numbers, or `kind` is a shackle.
pub fn rigging_for_picks(kind: RiggingKind, v: View, picks: &[Vec2], leg_m: Option<f64>) -> Option<RiggingParams> {
    if kind == RiggingKind::Shackle || picks.is_empty() || picks.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let (lo, hi) = picks.iter().fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), p| {
        (Vec2::new(a.x.min(p.x), a.y.min(p.y)), Vec2::new(b.x.max(p.x), b.y.max(p.y)))
    });
    let spread = hi.x - lo.x;
    let across = if kind == RiggingKind::Sling4Leg && v == View::Plan { Some(hi.y - lo.y) } else { None };
    // The leg's reach out from under the hook: half the spread, or half the diagonal of a
    // four-leg sling's rectangle in plan.
    let reach = across.map_or(spread / 2.0, |w| (spread / 2.0).hypot(w / 2.0));
    let default = match kind {
        RiggingKind::LiftingBeam => RIG_LINK_DEF,
        _ => reach / RIG_DEFAULT_LEG_ANGLE_DEG.to_radians().cos(),
    };
    let length = leg_m.filter(|l| l.is_finite() && *l > 0.0).unwrap_or(default);
    Some(RiggingParams { kind, length_m: length, spread_m: spread, spread_width_m: across, drop_m: None }.clamped())
}

/// When the legs of `r` (a spreader beam's top slings) are too short to reach its picks in view
/// `v`: (the leg, the reach) in metres. They are then drawn flat, longer than they are. Only an
/// elevation draws a leg's drop; a plan draws each leg from the hook to its pick whatever its
/// length, so it never reports one.
pub fn short_legs(r: &RiggingParams, v: View) -> Option<(f64, f64)> {
    let r = r.clamped();
    if v == View::Plan {
        return None;
    }
    let reach = match r.kind {
        RiggingKind::Sling2Leg | RiggingKind::Sling4Leg | RiggingKind::SpreaderBeam => r.spread_m / 2.0,
        RiggingKind::Shackle | RiggingKind::LiftingBeam => return None,
    };
    (r.length_m < reach - 1e-9).then_some((r.length_m, reach))
}
