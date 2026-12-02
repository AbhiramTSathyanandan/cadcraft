//! The hook: hoist falls from the tip, the hook block and the hook itself. Ported from the
//! hoist falls and hook block in `Elevation` of the ERP's `LiftPlanSheet.tsx`. Shared by every
//! crane type.

use std::f64::consts::PI;

use cadcraft_geom::Vec2;

use super::defaults as d;
use crate::prim::{Part, Piece, Sink};

/// Elevation: `hook` is the lowest point of the hook, straight below `tip`. The block is drawn at
/// `scale` times the sheet's size (`defaults::hook_scale`); a drop too short for the full block
/// scales it down further about the hook point.
pub(crate) fn elevation(tip: Vec2, hook: Vec2, scale: f64, s: &mut Sink) {
    let k = ((tip.y - hook.y) / ((d::BLOCK_TOP + d::FALL_DROP) * scale)).clamp(0.0, 1.0) * scale;
    let top = hook.y + d::BLOCK_TOP * k;
    let bottom = top - d::BLOCK_H * k;
    let hw = d::BLOCK_W / 2.0 * k;
    let r = d::HOOK_R * k;
    s.part(Part::Hook);
    for i in 0..d::FALLS {
        let dx = (i as f64 - (d::FALLS as f64 - 1.0) / 2.0) * d::FALL_SPREAD;
        s.line(Piece::HoistLine, Vec2::new(tip.x + dx * 0.5, tip.y - d::FALL_DROP * k), Vec2::new(hook.x + dx * k, top));
    }
    s.rect(Piece::HookBlock, hook.x - hw, bottom, hook.x + hw, top)
        .line(Piece::Hook, Vec2::new(hook.x + r, bottom), Vec2::new(hook.x + r, hook.y + r))
        .arc(Piece::Hook, Vec2::new(hook.x, hook.y + r), r, PI, 2.0 * PI)
        .line(Piece::Hook, Vec2::new(hook.x - r, hook.y + r), Vec2::new(hook.x - r, hook.y + 1.6 * r));
}

/// Plan: the block seen from above, at the hook, `scale` times the sheet's size.
pub(crate) fn plan(hook: Vec2, scale: f64, s: &mut Sink) {
    s.part(Part::Hook).circle(Piece::HookBlock, hook, d::BLOCK_W / 2.0 * scale);
}
