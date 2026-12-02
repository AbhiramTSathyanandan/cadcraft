//! A telescopic boom: nested sections, each slightly slimmer than the one it slides in, the
//! last ending exactly at the boom length. Ported from `telescopeSections` (the ERP's
//! `sheet-geometry.ts`) and the telescopic branch of `BoomMembers` in `LiftPlanSheet.tsx`;
//! the ERP derives the section count from the length, here it is the `sections` parameter.

use super::Member;
use super::defaults as d;
use crate::prim::{Part, Piece, Sink};

/// Each section as `[start, end]` distances along the boom from the foot pin, for a boom whose
/// base section is `base_len` long when retracted.
pub(crate) fn sections(length: f64, n: u32, base_len: f64) -> Vec<(f64, f64)> {
    if n <= 1 {
        return vec![(d::TELE_BUTT, length)];
    }
    let base = base_len.min(length * d::TELE_BASE_SHARE);
    let steps = f64::from(n - 1);
    let mut out = vec![(d::TELE_BUTT, base)];
    for i in 1..n {
        let end = base + (length - base) * f64::from(i) / steps;
        let step = (length - base) / steps;
        // A section is never longer than the one it slides in, unless the boom is longer than its
        // sections can reach (a short-based boom drawn at a long length): then each section is
        // stretched to overlap the next, so the boom is drawn whole rather than in pieces.
        let len = (base * d::TELE_MAX).min(step + base * d::TELE_OVERLAP).max(step + d::TELE_MIN_OVERLAP);
        out.push(((end - len).max(0.5), end));
    }
    out
}

pub(crate) fn draw(m: &Member, n: u32, base_len: f64, s: &mut Sink) {
    s.part(Part::Boom);
    for (i, (t0, t1)) in sections(m.length, n, base_len).into_iter().enumerate() {
        let slim = (1.0 - d::TELE_SLIM * i as f64).max(0.25);
        s.poly(Piece::BoomSection, m.band(t0, t1, m.depth * slim), true);
    }
}
