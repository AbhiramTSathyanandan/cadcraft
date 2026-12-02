//! A dev-only SVG writer for recipe output: y flipped so up is up, 1 m = 20 px, thin black
//! strokes, each run of one part in a `<g data-part="...">`. Numbers are written with two
//! decimals so the output is byte-stable.

use std::fmt::Write;

use cadcraft_geom::Vec2;
use cadcraft_lift::Prim;

const PX: f64 = 20.0;
const MARGIN: f64 = 1.0;

pub fn extent(p: &Prim) -> (Vec2, Vec2) {
    match p {
        Prim::Circle { c, r, .. } | Prim::Arc { c, r, .. } => (*c - Vec2::new(*r, *r), *c + Vec2::new(*r, *r)),
        Prim::Text { at, .. } => p.text_box().unwrap_or((*at, *at)),
        _ => {
            let pts = p.points();
            let lo = pts.iter().fold(Vec2::new(f64::MAX, f64::MAX), |a, q| Vec2::new(a.x.min(q.x), a.y.min(q.y)));
            let hi = pts.iter().fold(Vec2::new(f64::MIN, f64::MIN), |a, q| Vec2::new(a.x.max(q.x), a.y.max(q.y)));
            (lo, hi)
        }
    }
}

fn n(v: f64) -> String {
    // -0.00 and 0.00 must print alike
    let s = format!("{v:.2}");
    if s == "-0.00" { "0.00".to_string() } else { s }
}

/// The box holding every primitive in `prims`, metres.
pub fn bounds<'a>(prims: impl IntoIterator<Item = &'a Prim>) -> (Vec2, Vec2) {
    prims.into_iter().map(extent).fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), (l, h)| {
        (Vec2::new(a.x.min(l.x), a.y.min(l.y)), Vec2::new(b.x.max(h.x), b.y.max(h.y)))
    })
}

pub fn render(prims: &[Prim]) -> String {
    let (lo, hi) = bounds(prims);
    render_window(prims, lo, hi)
}

/// `prims` drawn in the window `lo`..`hi` (metres) plus the margin; what lies outside is cut off
/// by the SVG's own viewport.
pub fn render_window(prims: &[Prim], lo: Vec2, hi: Vec2) -> String {
    let (x0, y1) = (lo.x - MARGIN, hi.y + MARGIN);
    let (w, h) = ((hi.x - lo.x + 2.0 * MARGIN) * PX, (hi.y - lo.y + 2.0 * MARGIN) * PX);
    let px = |v: Vec2| format!("{},{}", n((v.x - x0) * PX), n((y1 - v.y) * PX));
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" fill="none" stroke="black" stroke-width="1">"#,
        w = n(w),
        h = n(h)
    );
    // the ground line / slew centre, for orientation
    let _ = writeln!(out, r##"<line x1="0.00" y1="{y}" x2="{w}" y2="{y}" stroke="#999" stroke-dasharray="4 4"/>"##, y = n(y1 * PX), w = n(w));
    let _ = writeln!(out, r##"<line x1="{x}" y1="0.00" x2="{x}" y2="{h}" stroke="#999" stroke-dasharray="4 4"/>"##, x = n(-x0 * PX), h = n(h));
    let mut open: Option<&str> = None;
    for p in prims {
        let part = p.part().name();
        if open != Some(part) {
            if open.is_some() {
                out.push_str("</g>\n");
            }
            let _ = writeln!(out, r#"<g data-part="{part}">"#);
            open = Some(part);
        }
        let _ = writeln!(out, "{}", element(p, &px, x0, y1));
    }
    if open.is_some() {
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

fn element(p: &Prim, px: &impl Fn(Vec2) -> String, x0: f64, y1: f64) -> String {
    let piece = format!("{:?}", p.piece());
    match p {
        Prim::Line { a, b, .. } => {
            let (a, b) = (px(*a), px(*b));
            let (a, b) = (a.split_once(',').unwrap_or_default(), b.split_once(',').unwrap_or_default());
            format!(r#"<line data-piece="{piece}" x1="{}" y1="{}" x2="{}" y2="{}"/>"#, a.0, a.1, b.0, b.1)
        }
        Prim::Polyline { pts, closed, .. } => {
            let tag = if *closed { "polygon" } else { "polyline" };
            let pts: Vec<String> = pts.iter().map(|v| px(*v)).collect();
            format!(r#"<{tag} data-piece="{piece}" points="{}"/>"#, pts.join(" "))
        }
        Prim::Circle { c, r, .. } => {
            format!(r#"<circle data-piece="{piece}" cx="{}" cy="{}" r="{}"/>"#, n((c.x - x0) * PX), n((y1 - c.y) * PX), n(r * PX))
        }
        Prim::Arc { c, r, start, end, .. } => {
            let a = *c + Vec2::from_angle(*start) * *r;
            let b = *c + Vec2::from_angle(*end) * *r;
            let large = u8::from(end - start > std::f64::consts::PI);
            // counter-clockwise in metres is clockwise on screen once y is flipped: sweep 0
            format!(r#"<path data-piece="{piece}" d="M {} A {} {} 0 {large} 0 {}"/>"#, px(a), n(r * PX), n(r * PX), px(b))
        }
        Prim::Text { at, height, text, .. } => {
            let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            format!(
                r#"<text data-piece="{piece}" x="{}" y="{}" font-size="{}" text-anchor="middle" dominant-baseline="central" fill="black" stroke="none">{text}</text>"#,
                n((at.x - x0) * PX),
                n((y1 - at.y) * PX),
                n(height * PX)
            )
        }
    }
}
