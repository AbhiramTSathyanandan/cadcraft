//! The lift engineer's review sheet: one printable, self-contained HTML document with a page per
//! crane type, each showing the elevation and plan views in the three snapshot poses at one scale,
//! the type's proportion sources, and a box per view to mark whether it reads as the right type.
//! Built from `build()` through the same SVG writer as the snapshots, so the sheet shows exactly
//! what the program draws. Shared by the snapshot tests and `examples/review_sheet.rs`.

use std::fmt::Write;

use cadcraft_geom::Vec2;

use cadcraft_lift::{
    CraneType, JibKind, LiftKind, LiftParams, OutriggerPosition, Part, Piece, Prim, View, build, limits, proportion_source, source_text,
};

use crate::{poses, svg};

/// What each type must show (the master plan's section 4.2), in the order of the pages.
pub const MUST_SHOW: [(CraneType, &str, &str); 10] = [
    (CraneType::AllTerrain, "All-terrain", "Long multi-axle carrier, separate driver and crane cabs, telescopic boom, four outriggers"),
    (CraneType::RoughTerrain, "Rough-terrain", "Short two-axle chassis, large tyres, one cab on the superstructure, boom resting over the front"),
    (CraneType::TruckMounted, "Truck-mounted", "Commercial truck with its own cab, crane on the rear deck, boom lying over the cab"),
    (CraneType::CrawlerLattice, "Crawler, lattice boom", "Two tracks, lattice boom with pendant lines, mast or A-frame, counterweight at the rear"),
    (CraneType::CrawlerTelescopic, "Crawler, telescopic boom", "Two tracks, telescopic boom, no outriggers"),
    (CraneType::WheeledLattice, "Wheeled lattice boom", "Multi-axle carrier with outriggers, lattice boom"),
    (CraneType::Tower, "Tower crane", "Vertical lattice mast, horizontal jib with trolley, counter-jib with ballast, base or cross frame"),
    (CraneType::MobileTower, "Mobile tower crane", "Truck carrier with outriggers, folding vertical mast, luffing or horizontal jib"),
    (CraneType::MiniSpider, "Mini crawler (spider)", "Small tracked body, four long spider legs, short telescopic boom"),
    (CraneType::PickAndCarry, "Pick-and-carry", "Articulated chassis, fixed forward boom over the cab, no outriggers, load carried in front"),
];

/// Questions the drawings cannot settle by themselves, for the lift engineer to answer.
pub const OPEN_QUESTIONS: [&str; 9] = [
    "Pick-and-carry: the boom is drawn on the rear body, so the articulation turns only the front body and cab. Should the boom turn with the \
     articulation instead (the research note mentions an 80° slew arc on one model)?",
    "Class maxima that are not sourced and are kept as provisional upper bounds: spider boom 20 m (the spider page's source is the Maeda MC285C-3; \
     a second model, the Unic URW-295, publishes 8.65 m), \
     pick-and-carry boom 25 m (13.85 m published), tower counter-jib 40 m (17.6 m on a 60 m jib, third-party). Are these bounds sensible, \
     or should they come down to the published figures?",
    "Sources not read: the luffing jib's mast and pendants (suggested source: an LTM 1500-8.1 luffing jib page), the all-terrain boom guying \
     frame (LTM 1750-9.1 superlift page) and the lattice crawler's carbody ballast blocks (LR 1400-2 central ballast page) are drawn from \
     estimates. Do they read right?",
    "Mobile tower: a luffed jib is drawn without its guying or pendants. Is that acceptable on a lift plan, or should the rigging be drawn?",
    "Jib ground rule: when a jib would point below the hook block's height, its offset is reduced and stored. Lowering the boom into that \
     zone and raising it again leaves the jib offset reduced (a ratchet). Keep it, or apply the rule only when drawing?",
    "Hook block and boom-head sheave are drawn smaller on the smaller classes (spider 0.35 of the all-terrain's, pick-and-carry 0.6, …). \
     Are the sizes right for each class?",
    "Five types have no brochure dimension page yet (rough-terrain, tower, mobile tower, spider, pick-and-carry); their proportions come \
     from published web figures and estimates, marked on each page. Which brochure pages should replace them?",
    "Truck-mounted: the outrigger beams are drawn diagonally from roots read off the page, not dimensioned. Do they read right?",
    "Rough-terrain: with the outriggers full the jacks stand only about 0.12 m outside the tyres in plan (the 6.147 m published \
     outrigger base against a 2.48-2.61 m wide carrier with estimated stations). Is that right for the class, or should the beams \
     reach further?",
];

/// One line describing a pose: what differs from a plain drawing.
fn caption(p: &LiftParams) -> String {
    let p = p.clone().clamped();
    let LiftKind::Crane(c) = &p.kind else { return String::new() };
    // A tower type's boom is its jib.
    let m = limits(c.crane_type).mast_height;
    let boom = if m.min < m.max { "jib" } else { "boom" };
    let mut parts = vec![format!("{boom} {:.0}° at {:.1} m", c.boom.angle_deg, c.boom.length_m)];
    if c.slew_deg != 0.0 {
        parts.push(format!("slew {:.0}°", c.slew_deg));
    }
    let o = match c.outriggers.position {
        OutriggerPosition::Full => Some("outriggers full"),
        OutriggerPosition::Half => Some("outriggers half"),
        OutriggerPosition::Retracted => Some("outriggers retracted"),
        OutriggerPosition::None => None,
    };
    parts.extend(o.map(str::to_string));
    if c.outriggers.mats {
        parts.push("mats".to_string());
    }
    if c.boom.trolley_m > 0.0 {
        parts.push(format!("trolley {:.1} m", c.boom.trolley_m));
    }
    if c.chassis.articulation_deg != 0.0 {
        parts.push(format!("articulation {:.0}°", c.chassis.articulation_deg));
    }
    if let Some(j) = c.jib {
        parts.push(
            format!("{:?} jib {:.1} m at {:.0}°", j.kind, j.length_m, j.offset_deg)
                .to_lowercase()
                .replace("fixedfly", "fixed fly")
                .replace("swingaway", "swing-away"),
        );
    }
    if c.superlift.is_some() {
        parts.push("superlift".to_string());
    }
    if c.counterweight.carbody {
        parts.push("carbody ballast".to_string());
    }
    parts.join(", ")
}

/// The width and height an SVG from the writer declares, in its pixels.
fn svg_size(s: &str) -> (f64, f64) {
    let num = |key: &str| s.split(key).nth(1).and_then(|r| r.split('"').nth(1)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    (num(" width="), num(" height="))
}

/// `s` with its size set to `w` × `h` millimetres and no namespace URL (inline SVG in HTML needs
/// none, and the sheet references nothing outside itself).
fn sized(s: &str, w: f64, h: f64) -> String {
    let (pw, ph) = svg_size(s);
    s.replacen(r#" xmlns="http://www.w3.org/2000/svg""#, "", 1).replacen(
        &format!(r#" width="{pw:.2}" height="{ph:.2}""#),
        &format!(r#" width="{w:.1}mm" height="{h:.1}mm""#),
        1,
    )
}

/// A view column's room for drawings on the A3 landscape page, millimetres: the width of a
/// column, and the height its three poses share in proportion to their own heights, leaving the
/// page's 277 mm room for the heading, the sources, the captions, the mark and the notes.
const CELL_W: f64 = 186.0;
const DRAW_H: f64 = 175.0;
/// The SVG writer's pixels per metre.
const PX_PER_M: f64 = 20.0;

/// The PROVENANCE keys of the part families drawn in `prims` (a drawing of crane `p`), in the
/// order PROVENANCE lists them.
fn parts_drawn(p: &LiftParams, prims: &[Prim]) -> Vec<&'static str> {
    let LiftKind::Crane(c) = &p.kind else { return Vec::new() };
    let has = |piece: Piece| prims.iter().any(|x| x.piece() == piece);
    let mut keys = Vec::new();
    if let Some(j) = c.jib.filter(|_| has(Piece::JibChord)) {
        keys.push(match j.kind {
            JibKind::FixedFly => "jib.fixed_fly",
            JibKind::Luffing => "jib.luffing",
            JibKind::SwingAway => "jib.swing_away",
        });
    }
    for (piece, key) in [
        (Piece::SuperliftTray, "superlift.tray"),
        (Piece::SuperliftWagon, "superlift.wagon"),
        (Piece::GuyingFrame, "superlift.guying"),
        (Piece::CarbodyWeight, "counterweight.carbody"),
        (Piece::OutriggerBeam, "outriggers.box"),
        (Piece::FrontJack, "outriggers.front_jack"),
        (Piece::Leg, "outriggers.legs"),
        (Piece::HookBlock, "hook.block_scale"),
    ] {
        if has(piece) {
            keys.push(key);
        }
    }
    if limits(c.crane_type).track_mats && has(Piece::Mat) {
        keys.push("outriggers.track_mats");
    }
    keys
}

/// Below this many millimetres on the page an elevation's chassis is too small to judge, and the
/// view gets a close-up of its machine.
const CLOSE_UP_BELOW: f64 = 40.0;
/// The close-up's largest height on the page, millimetres.
const CLOSE_UP_H: f64 = 80.0;
/// The height the poses give up beside a close-up, for their captions' second lines, millimetres.
const CLOSE_UP_WRAP: f64 = 14.0;

/// The window of a close-up on the machine of `prims` (an elevation), metres: the chassis,
/// outriggers, superstructure and counterweight, cut off above the house so a tower's mast or a
/// boom does not take the window over.
fn machine_window(prims: &[Prim]) -> Option<(Vec2, Vec2)> {
    let machine = |p: &&Prim| matches!(p.part(), Part::Chassis | Part::Outrigger | Part::Superstructure | Part::Counterweight);
    let chassis: Vec<&Prim> = prims.iter().filter(|p| p.part() == Part::Chassis).collect();
    if chassis.is_empty() {
        return None;
    }
    let (clo, chi) = svg::bounds(chassis);
    let top = clo.y + (0.6 * (chi.x - clo.x)).max(11.0);
    let low = |p: &&Prim| svg::extent(p).1.y <= top;
    let (lo, hi) = svg::bounds(prims.iter().filter(machine).filter(low));
    // A base whose superstructure stands at the top of a mast (a tower's cross frame): show the
    // foot of the mast too.
    let house = prims.iter().filter(low).any(|p| p.part() == Part::Superstructure);
    let hi_y = if house { hi.y } else { clo.y + 0.8 * (chi.x - clo.x) };
    Some((lo, Vec2::new(hi.x, hi_y.min(top))))
}

/// The length of the chassis in `prims`, metres.
fn chassis_length(prims: &[Prim]) -> f64 {
    let (lo, hi) = svg::bounds(prims.iter().filter(|p| p.part() == Part::Chassis));
    (hi.x - lo.x).max(0.0)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The sheet, naming the commit and date it was drawn from.
pub fn sheet_for(commit: &str, date: &str) -> String {
    let mut out = String::new();
    out.push_str(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Crane drawings for the lift engineer</title>\n<style>\n\
         @page { size: A3 landscape; margin: 10mm; }\n\
         body { font-family: sans-serif; font-size: 10pt; color: #111; margin: 0; }\n\
         section { page-break-after: always; break-after: page; width: 400mm; }\n\
         h1 { font-size: 18pt; margin: 0 0 4mm; } h2 { font-size: 14pt; margin: 0 0 2mm; }\n\
         .source { font-size: 9pt; color: #333; margin: 0 0 3mm; }\n\
         .views { display: flex; gap: 6mm; }\n\
         .view { flex: 1; border: 0.3mm solid #999; padding: 2mm; }\n\
         .view h3 { font-size: 11pt; margin: 0 0 1mm; }\n\
         .poses { display: flex; flex-direction: column; gap: 1mm; }\n\
         figure.close { float: right; margin: 0 0 1mm 4mm; border: 0.3mm dotted #999; padding: 1mm; }\n\
         figure { margin: 0 0 1mm; } figcaption { font-size: 8pt; color: #333; max-width: 186mm; }\n\
         .mark { margin-top: 2mm; font-size: 11pt; } .box { display: inline-block; width: 5mm; height: 5mm; border: 0.4mm solid #111; vertical-align: middle; margin: 0 1mm 0 3mm; }\n\
         .notes { margin-top: 1mm; height: 14mm; border: 0.3mm dashed #999; font-size: 8pt; color: #777; padding: 1mm; }\n\
         .parts { font-size: 7.5pt; color: #333; margin: 2mm 0 0; padding-left: 4mm; } .parts li { margin: 0; }\n\
         .bar { margin-top: 2mm; font-size: 8pt; } .bar span { display: inline-block; height: 1.5mm; background: #111; vertical-align: middle; margin-right: 2mm; }\n\
         ol li { margin-bottom: 2mm; }\n\
         </style>\n</head>\n<body>\n",
    );
    // The cover: what to do, what each type must show, the open questions.
    let _ = writeln!(out, "<section class=\"cover\">\n<h1>Crane drawings for the lift engineer</h1>");
    let _ = writeln!(
        out,
        "<p>Drawn {} from commit {}. Ten crane types, each in elevation and plan, each in three poses.</p>",
        escape(date),
        escape(commit)
    );
    out.push_str(
        "<p><strong>Mark each of the twenty boxes; a \u{2018}no\u{2019} needs a note saying what reads wrong.</strong> The drawings are \
         proportions only: no capacities, no load charts. A page's source line says where its proportions come from: a brochure page, the \
         ERP's drawing code, or published web figures and estimates (marked provisional). Each view column has its own scale, shown by \
         its 5 m bar under the three poses; where a machine would be too small to judge, a close-up of its default pose sits beside the \
         poses at a larger, different scale with its own bar.</p>\n<h2>What each type must show</h2>\n<ul>\n",
    );
    for (_, name, must) in MUST_SHOW {
        let _ = writeln!(out, "<li><strong>{}</strong>: {}</li>", escape(name), escape(must));
    }
    out.push_str("</ul>\n<h2>Open questions</h2>\n<ol>\n");
    for q in OPEN_QUESTIONS {
        let _ = writeln!(out, "<li>{}</li>", escape(q));
    }
    out.push_str("</ol>\n</section>\n");

    for (t, name, must) in MUST_SHOW {
        // Each view's three poses at one scale: the column's height shared among them in
        // proportion to their own heights, unless the widest pose fills the column's width first.
        let views = [View::Elevation, View::Plan];
        let mut keys: Vec<&'static str> = Vec::new();
        let drawn: Vec<Vec<(String, String)>> = views
            .iter()
            .map(|v| {
                [poses::default_pose(t, *v), poses::second_pose(t, *v), poses::third_pose(t, *v)]
                    .iter()
                    .map(|p| {
                        let prims = build(p);
                        keys.extend(parts_drawn(p, &prims));
                        (svg::render(&prims), caption(p))
                    })
                    .collect()
            })
            .collect();
        let _ = writeln!(out, "<section class=\"page\">\n<h2>{}</h2>", escape(name));
        let _ = writeln!(out, "<p class=\"source\">Must show: {}.<br>Proportions: {}</p>", escape(must), escape(&proportion_source(t)));
        // The sources of every part family drawn on the page, beyond the type's own.
        let parts: Vec<&str> = cadcraft_lift::PROVENANCE.iter().map(|(k, _)| *k).filter(|k| keys.contains(k)).collect();
        let base = build(&poses::default_pose(t, View::Elevation));
        out.push_str("<div class=\"views\">\n");
        for (v, poses) in views.iter().zip(&drawn) {
            let (mw, sh) = poses.iter().map(|(s, _)| svg_size(s)).fold((1.0_f64, 0.0_f64), |(a, b), (w, h)| (a.max(w), b + h));
            let scale = |room_h: f64| (CELL_W / mw).min(room_h / sh.max(1.0));
            // A machine too small to judge at the column's scale gets a close-up beside the poses;
            // the captions beside it wrap, so the poses give up a little height.
            let close_up = *v == View::Elevation && chassis_length(&base) * PX_PER_M * scale(DRAW_H) < CLOSE_UP_BELOW;
            let mm_per_px = scale(if close_up { DRAW_H - CLOSE_UP_WRAP } else { DRAW_H });
            let vname = if *v == View::Elevation { "Elevation" } else { "Plan" };
            let _ = writeln!(out, "<div class=\"view\">\n<h3>{vname}</h3>");
            if close_up && let Some((lo, hi)) = machine_window(&base) {
                let s = svg::render_window(&base, lo, hi);
                let (w, h) = svg_size(&s);
                let room = CELL_W - mw * mm_per_px - 8.0;
                let k = (room / w).min(CLOSE_UP_H / h);
                let (bar_m, bar) = if 5.0 * PX_PER_M * k <= 0.5 * w * k { (5, 5.0 * PX_PER_M * k) } else { (1, PX_PER_M * k) };
                let _ = writeln!(
                    out,
                    "<figure class=\"close\" style=\"width:{:.1}mm\">{}<figcaption>Elevation default, close-up, different scale: the chassis and \
                     superstructure</figcaption><div class=\"bar\"><span style=\"width:{bar:.1}mm\"></span>{bar_m} m (close-up \
                     scale)</div></figure>",
                    (w * k).max(45.0),
                    sized(&s, w * k, h * k)
                );
            }
            out.push_str("<div class=\"poses\">\n");
            for (i, (s, cap)) in poses.iter().enumerate() {
                let (w, h) = svg_size(s);
                let _ = writeln!(
                    out,
                    "<figure>{}<figcaption>{} {}: {}</figcaption></figure>",
                    sized(s, w * mm_per_px, h * mm_per_px),
                    vname,
                    ["default", "pose 2", "pose 3"].get(i).copied().unwrap_or(""),
                    escape(cap)
                );
            }
            let bar = 5.0 * PX_PER_M * mm_per_px;
            let _ = writeln!(out, "</div>\n<div class=\"bar\"><span style=\"width:{bar:.1}mm\"></span>5 m</div>");
            let _ = writeln!(
                out,
                "<div class=\"mark\">Reads as the right type: <span class=\"box\"></span>yes <span class=\"box\"></span>no</div>\n\
                 <div class=\"notes\">Notes</div>\n</div>"
            );
        }
        out.push_str("</div>\n");
        if !parts.is_empty() {
            out.push_str("<ul class=\"parts\">\n");
            for k in parts {
                let _ = writeln!(out, "<li>Part {}: {}</li>", escape(k), escape(&source_text(k)));
            }
            out.push_str("</ul>\n");
        }
        out.push_str("</section>\n");
    }
    out.push_str("</body>\n</html>\n");
    out
}

/// The sheet without a commit or date (the tests' form).
#[cfg_attr(not(test), expect(dead_code, reason = "the example names its commit and date; the tests use this form"))]
pub fn sheet() -> String {
    sheet_for("(not recorded)", "(not recorded)")
}
