//! The Craneye mark (the hexagon C) as three closed outlines, for the title block.
//!
//! Source: `assets/brand-craneye/craneye-mark.svg` (the designer's own path data; Craneye's
//! trademark). Like that file, this path data is not open source and is not covered by the
//! repository's licence; see `assets/brand-craneye/README.md` and the brand exception in
//! `ATTRIBUTION.md`. Its three paths are straight segments only; their coordinates are copied here in
//! the SVG's own units (y down) and turned into drawing coordinates by [`outlines`].

use cadcraft_geom::Vec2;

/// The flanking left triangle, the C and the flanking right triangle, in SVG units (y down).
const PATHS: [&[(f64, f64)]; 3] = [
    &[(76.9059, 93.9141), (76.9059, 138.033), (38.7454, 115.973)],
    &[
        (239.141, 121.531),
        (239.141, 154.587),
        (172.342, 193.201),
        (105.544, 154.588),
        (105.544, 77.3594),
        (172.343, 38.7451),
        (239.142, 77.3593),
        (210.549, 93.8876),
        (172.343, 71.8019),
        (134.136, 93.8875),
        (134.136, 138.059),
        (172.343, 160.145),
    ],
    &[(267.373, 138.032), (267.373, 93.9133), (305.533, 115.973)],
];

/// The outlines' extent in SVG units: (min x, min y, max x, max y).
fn extent() -> (f64, f64, f64, f64) {
    PATHS
        .iter()
        .flat_map(|p| p.iter())
        .fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)))
}

/// The mark `height` tall with its lower-left corner at `at`, y up: three closed outlines.
pub(super) fn outlines(at: Vec2, height: f64) -> Vec<Vec<Vec2>> {
    let (x0, y0, _, y1) = extent();
    let k = height / (y1 - y0);
    PATHS.iter().map(|p| p.iter().map(|&(x, y)| Vec2::new(at.x + (x - x0) * k, at.y + (y1 - y) * k)).collect()).collect()
}

/// The mark's width when it is `height` tall.
pub(super) fn width(height: f64) -> f64 {
    let (x0, y0, x1, y1) = extent();
    (x1 - x0) * height / (y1 - y0)
}
