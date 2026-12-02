//! The superlift.
//!
//! - **Lattice crawler and wheeled lattice** (tray or wagon): the ERP sheet's construction
//!   (`LiftPlanSheet.tsx` `CrawlerBase`): a mast whose foot is behind the boom foot at
//!   `(−1.2, house base + 1.6)`, leaning back towards `x = −0.45·radius`, `mast_m` long; a pendant
//!   from its top to the boom head and a tie from its top to the ballast. The **tray** is
//!   3.2 × 1.2 m on the ground centred `radius_m` behind the slew centre; the **wagon** is the tray
//!   on two axles with a guide bar back to the house.
//! - **All-terrain** (Phase 4 ruling 3): boom guying. A frame of two struts stands off the base
//!   section at `GUY_AT_SHARE` of the boom; stays run from the strut tops to the boom head and
//!   back to the boom's foot region. No ground tray: the radius is not used.
//!
//! Drawn with the upper works, so it turns with the slew.

use cadcraft_geom::Vec2;

use super::Pose;
use super::defaults as d;
use crate::params::{CraneParams, CraneType, SuperliftKind, SuperliftParams};
use crate::prim::{Part, Piece, Sink};

/// Whether `t` draws its superlift as boom guying rather than a mast and ballast.
pub(crate) fn is_guying(t: CraneType) -> bool {
    t == CraneType::AllTerrain
}

/// How far behind the slew centre the tray or wagon reaches: its rear edge; `None` without one.
pub(crate) fn rear_edge(c: &CraneParams) -> Option<f64> {
    let s = c.superlift?;
    (!is_guying(c.crane_type)).then(|| s.radius_m + d::SUPERLIFT_TRAY_L / 2.0)
}

/// The mast's foot and top, facing +x.
fn mast(s: &SuperliftParams, house_base: f64) -> (Vec2, Vec2) {
    let foot = Vec2::new(d::SUPERLIFT_MAST_FOOT_X, house_base + d::SUPERLIFT_MAST_FOOT_UP);
    let dx = (-d::SUPERLIFT_MAST_LEAN * s.radius_m - foot.x).max(-s.mast_m);
    let dy = (s.mast_m * s.mast_m - dx * dx).max(0.0).sqrt();
    (foot, foot + Vec2::new(dx, dy))
}

/// The guying frame's struts' foot and tops, facing +x.
fn guying(c: &CraneParams, s: &SuperliftParams, pose: &Pose) -> (Vec2, Vec2, Vec2) {
    let (b, n) = (pose.dir, pose.dir.perp());
    let at = pose.frame.pivot + b * (c.boom.length_m * d::GUY_AT_SHARE);
    let h = s.mast_m;
    (at, at + n * h + b * d::GUY_SPREAD, at + n * h - b * d::GUY_SPREAD)
}

pub(crate) fn elevation(c: &CraneParams, pose: &Pose, house_base: f64, s: &mut Sink) {
    let Some(sl) = c.superlift else { return };
    s.part(Part::Superlift);
    if is_guying(c.crane_type) {
        let (at, front, back) = guying(c, &sl, pose);
        s.line(Piece::GuyingFrame, at, front).line(Piece::GuyingFrame, at, back);
        let foot_region = pose.frame.pivot + pose.dir * d::GUY_FOOT_AT;
        s.line(Piece::SuperliftPendant, front, pose.tip).line(Piece::SuperliftPendant, back, foot_region);
        return;
    }
    let (foot, top) = mast(&sl, house_base);
    let x = -sl.radius_m;
    let half = d::SUPERLIFT_TRAY_L / 2.0;
    s.line(Piece::SuperliftMast, foot, top).line(Piece::SuperliftPendant, top, pose.tip);
    match sl.kind {
        SuperliftKind::Tray => {
            s.rect(Piece::SuperliftTray, x - half, 0.0, x + half, d::SUPERLIFT_TRAY_H);
            s.line(Piece::SuperliftPendant, top, Vec2::new(x, d::SUPERLIFT_TRAY_H));
        }
        SuperliftKind::Wagon => {
            let r = d::WAGON_WHEEL_R;
            let y0 = 2.0 * r;
            s.rect(Piece::SuperliftWagon, x - half, y0, x + half, y0 + d::SUPERLIFT_TRAY_H);
            for dx in [-d::WAGON_AXLE_HALF, d::WAGON_AXLE_HALF] {
                s.circle(Piece::Wheel, Vec2::new(x + dx, r), r);
            }
            s.line(Piece::SuperliftPendant, top, Vec2::new(x, y0 + d::SUPERLIFT_TRAY_H));
            // The guide bar from the wagon's front to the back of the house.
            s.line(Piece::WagonBar, Vec2::new(x + half, y0 + d::SUPERLIFT_TRAY_H / 2.0), Vec2::new(-pose.frame.tail, house_base));
        }
    }
}

pub(crate) fn plan(c: &CraneParams, pose: &Pose, s: &mut Sink) {
    let Some(sl) = c.superlift else { return };
    s.part(Part::Superlift);
    if is_guying(c.crane_type) {
        let (at, _, _) = guying(c, &sl, pose);
        let w = d::GUY_PLAN_HALF_W;
        s.line(Piece::GuyingFrame, Vec2::new(at.x, -w), Vec2::new(at.x, w));
        s.line(Piece::SuperliftPendant, Vec2::new(at.x, 0.0), Vec2::new(pose.tip.x, 0.0));
        return;
    }
    let (foot, top) = mast(&sl, 0.0);
    let x = -sl.radius_m;
    let (half, w) = (d::SUPERLIFT_TRAY_L / 2.0, d::SUPERLIFT_TRAY_W / 2.0);
    s.line(Piece::SuperliftMast, Vec2::new(foot.x, 0.0), Vec2::new(top.x, 0.0));
    let piece = if sl.kind == SuperliftKind::Wagon { Piece::SuperliftWagon } else { Piece::SuperliftTray };
    s.rect(piece, x - half, -w, x + half, w);
    if sl.kind == SuperliftKind::Wagon {
        s.line(Piece::WagonBar, Vec2::new(x + half, 0.0), Vec2::new(-pose.frame.tail, 0.0));
    }
}
