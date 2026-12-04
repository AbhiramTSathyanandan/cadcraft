//! Where things go on a lift plan's sheet, in site metres: the plan stands at the site's own
//! coordinates, and the elevations stand in a row to the left of it, one per crane per stage, each
//! with its own ground line and caption. Everything here is placement arithmetic on geometry the
//! engineer typed; no figure is read.

use cadcraft_doc::lift::{LiftParams, View, build};
use cadcraft_geom::Vec2;

/// Clear space between the plan and the elevations, and between elevations, metres.
pub(super) const GAP_M: f64 = 10.0;
/// Clear space either side of an elevation inside its own slot, metres.
pub(super) const MARGIN_M: f64 = 2.0;
/// A caption stands this far above the top of what it names, metres.
pub(super) const CAPTION_LIFT_M: f64 = 1.5;
/// A caption's text height, metres (drawn at the sheet's scale like a zone label).
pub(super) const CAPTION_H_M: f64 = 0.8;

/// The horizontal extent and top of a crane drawn in elevation, in its own metres (slew centre at
/// 0, ground at 0): what an elevation slot has to hold.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bounds {
    pub min_x: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// The bounds of crane `p` drawn in elevation, with room for a load hanging `load_half_m` either
/// side of the hook when there is one. `None` when it draws nothing.
pub(super) fn elevation_bounds(p: &LiftParams, load_half_m: f64) -> Option<Bounds> {
    let mut e = p.clone();
    e.view = View::Elevation;
    let pts: Vec<Vec2> = build(&e).iter().flat_map(|q| q.points()).filter(|v| v.is_finite()).collect();
    if pts.is_empty() {
        return None;
    }
    let min_x = pts.iter().map(|v| v.x).fold(f64::INFINITY, f64::min);
    let max_x = pts.iter().map(|v| v.x).fold(f64::NEG_INFINITY, f64::max);
    let max_y = pts.iter().map(|v| v.y).fold(f64::NEG_INFINITY, f64::max);
    let hook = cadcraft_doc::lift::anchors(&e).hook;
    let (lo, hi) = if load_half_m > 0.0 { (hook.x - load_half_m, hook.x + load_half_m) } else { (min_x, max_x) };
    Some(Bounds { min_x: min_x.min(lo), max_x: max_x.max(hi), max_y })
}

/// How far from the slew centre crane `p` reaches in plan: the farthest defining point of its
/// plan drawing.
pub(super) fn plan_reach(p: &LiftParams) -> f64 {
    let mut q = p.clone();
    q.view = View::Plan;
    build(&q).iter().flat_map(|x| x.points()).filter(|v| v.is_finite()).map(|v| v.len()).fold(0.0, f64::max)
}

/// Where each elevation's slot starts along x: laid left to right, `widths` apart by [`GAP_M`],
/// ending [`GAP_M`] left of `plan_min_x`.
pub(super) fn slots(widths: &[f64], plan_min_x: f64) -> Vec<f64> {
    let total: f64 = widths.iter().sum::<f64>() + GAP_M * widths.len().saturating_sub(1) as f64;
    let mut x = plan_min_x - GAP_M - total;
    widths
        .iter()
        .map(|w| {
            let start = x;
            x += w + GAP_M;
            start
        })
        .collect()
}

/// The standard scales 1:N a sheet may carry, largest first. A plan is drawn at the largest one
/// at which everything it drew fits the drawing area.
pub(super) const LADDER: [f64; 23] = [
    1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 20_000.0,
    50_000.0, 100_000.0,
];

/// Clear paper around the drawn content inside the drawing area, mm.
pub(super) const FIT_MARGIN_MM: f64 = 5.0;
/// The smallest text the sheet draws (a zone label), metres in the model: below
/// [`MIN_PRINTED_MM`] printed it cannot be read.
pub(super) const SMALLEST_TEXT_M: f64 = 0.5;
pub(super) const MIN_PRINTED_MM: f64 = 1.8;

/// Paper millimetres per drawing unit at scale 1:`n` in a drawing of `per_metre` units a metre.
pub(super) fn paper_per_unit(n: f64, per_metre: f64) -> f64 {
    1000.0 / (n * per_metre)
}

/// `1:N` from a title block's scale text: `N`, or `None` when the text says anything else (NTS,
/// a ratio other than 1:N).
pub(super) fn one_to_n(text: &str) -> Option<f64> {
    let (a, n) = text.split_once(':')?;
    let (a, n) = (a.trim().parse::<f64>().ok()?, n.trim().parse::<f64>().ok()?);
    (a == 1.0 && n > 0.0 && n.is_finite()).then_some(n)
}

/// Whether content `w` by `h` drawing units fits the drawing area (`area_w` by `area_h` mm) at
/// paper-per-unit `s`, with the margin.
pub(super) fn fits(w: f64, h: f64, s: f64, area_w: f64, area_h: f64) -> bool {
    w * s <= area_w - 2.0 * FIT_MARGIN_MM + 1e-9 && h * s <= area_h - 2.0 * FIT_MARGIN_MM + 1e-9
}

/// The largest standard scale (its `N`) at which the content fits; the smallest on the ladder
/// when none does.
pub(super) fn largest_fitting(w: f64, h: f64, per_metre: f64, area_w: f64, area_h: f64) -> f64 {
    LADDER.iter().copied().find(|n| fits(w, h, paper_per_unit(*n, per_metre), area_w, area_h)).unwrap_or(LADDER[LADDER.len() - 1])
}
