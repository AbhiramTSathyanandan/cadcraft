//! Craneye CAD's lift tool icons, drawn in code (original work, with the codebase's licence).
//! Compiled as `crate::icons::lift_icons`, a child of `icons.rs`, so it draws with the same
//! private `Pen` on the same 24×24 grid: chassis, tracks and context in the icon colour (`b`),
//! the part that tells the type apart (boom, jib, the object placed) in the accent (`a`). Each
//! crane is a side view facing right with its own silhouette: axles, tracks, lattice or
//! telescopic boom, mast.

use cadcraft_doc::lift::{CraneType, JibKind, LoadShape, RiggingKind, SiteKind, SuperliftKind};
use egui::{Color32, Stroke};

use super::{Icon, Pen};

/// A lift tool's icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiftIcon {
    Crane(CraneType),
    Load(LoadShape),
    Rigging(RiggingKind),
    Site(SiteKind),
    Jib(JibKind),
    JibRemove,
    BoomExtend,
    BoomRetract,
    SlabAdd,
    SlabRemove,
    Carbody,
    Superlift(SuperliftKind),
    SuperliftRemove,
    /// Rig a load: a hook, a two-leg sling and the load it carries.
    Rig,
    /// A swing or exclusion zone around a crane in plan.
    Zone(ZoneKind),
    /// A lift dimension of a crane.
    Dim(DimWhat),
    /// A clearance: an aligned dimension between two points.
    Clearance,
    /// A sheet with its frame and title box at the lower right: A3 (false) or the larger A1.
    TitleBlock(bool),
    /// A sheet with a warning triangle: the Lift plan checks.
    Checks,
    /// A sheet with an arrow coming into it: import a lift-plan file.
    ImportPlan,
    /// A site plan brought in under the drawing: its vectors (`Plan`), an image of it, or a
    /// reference to its drawing file.
    Underlay(UnderlayIcon),
}

/// What a lift dimension tool measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DimWhat {
    Radius,
    BoomLength,
    BoomAngle,
    JibAngle,
    HookHeight,
    TailSwing,
}

/// What a site plan underlay tool brings in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnderlayIcon {
    Plan,
    Image,
    Reference,
}

/// Which zone a zone tool draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneKind {
    Swing,
    Exclusion,
}

/// Paint `icon` when it is a lift icon; anything else is left to the other painters.
pub(super) fn paint(pen: &Pen<'_>, icon: Icon, b: Color32, a: Color32, _dim: bool) {
    let Icon::Lift(icon) = icon else { return };
    match icon {
        LiftIcon::Crane(t) => crane(pen, t, b, a),
        LiftIcon::Load(s) => load(pen, s, b, a),
        LiftIcon::Rigging(k) => rigging(pen, k, b, a),
        LiftIcon::Site(k) => site(pen, k, b, a),
        part => crane_part(pen, part, b, a),
    }
}

/// A line `k` times the pen's width.
fn thick(pen: &Pen<'_>, x1: f32, y1: f32, x2: f32, y2: f32, k: f32, c: Color32) {
    pen.p.line_segment([pen.at(x1, y1), pen.at(x2, y2)], Stroke::new(pen.w * k, c));
}

/// A telescopic boom from its foot to its tip: a heavy base section and a lighter fly section.
fn telescopic(pen: &Pen<'_>, (x0, y0): (f32, f32), (x1, y1): (f32, f32), a: Color32) {
    let (mx, my) = (x0 + (x1 - x0) * 0.55, y0 + (y1 - y0) * 0.55);
    thick(pen, x0, y0, mx, my, 2.4, a);
    thick(pen, mx, my, x1, y1, 1.3, a);
}

/// A lattice boom: two chords with a zigzag web between them.
fn lattice(pen: &Pen<'_>, (x0, y0): (f32, f32), (x1, y1): (f32, f32), half: f32, a: Color32) {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (nx, ny) = (-dy / len * half, dx / len * half);
    pen.poly(&[(x0 + nx, y0 + ny), (x1, y1)], false, a);
    pen.poly(&[(x0 - nx, y0 - ny), (x1, y1)], false, a);
    let n = 6;
    let mut web = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let f = i as f32 / n as f32;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 } * (1.0 - f);
        web.push((x0 + dx * f + nx * side, y0 + dy * f + ny * side));
    }
    pen.poly(&web, false, a);
}

/// The hoist line from a tip down to the hook.
fn hook(pen: &Pen<'_>, x: f32, top: f32, bottom: f32, b: Color32) {
    pen.l(x, top, x, bottom);
    pen.arc(x - 0.9, bottom, 0.9, 180.0, 360.0, b);
}

/// A dimension line between two points with a short tick across each end.
fn dim_line(pen: &Pen<'_>, x1: f32, y1: f32, x2: f32, y2: f32, a: Color32) {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-3);
    let (nx, ny) = (-dy / len * 1.6, dx / len * 1.6);
    pen.poly(&[(x1, y1), (x2, y2)], false, a);
    pen.poly(&[(x1 - nx, y1 - ny), (x1 + nx, y1 + ny)], false, a);
    pen.poly(&[(x2 - nx, y2 - ny), (x2 + nx, y2 + ny)], false, a);
}

/// Crawler tracks: a long rounded loop with its end rollers.
fn track(pen: &Pen<'_>, x: f32, y: f32, w: f32, h: f32, b: Color32) {
    let r = h / 2.0;
    pen.l(x + r, y, x + w - r, y);
    pen.l(x + r, y + h, x + w - r, y + h);
    pen.arc(x + r, y + r, r, 90.0, 270.0, b);
    pen.arc(x + w - r, y + r, r, -90.0, 90.0, b);
    pen.c(x + r, y + r, r * 0.45, b);
    pen.c(x + w - r, y + r, r * 0.45, b);
}

fn wheels(pen: &Pen<'_>, xs: &[f32], y: f32, r: f32, b: Color32) {
    for x in xs {
        pen.c(*x, y, r, b);
    }
}

/// A wheeled carrier with a low cab at the front and `axles` wheels.
fn carrier(pen: &Pen<'_>, axles: &[f32], b: Color32) {
    pen.rect(1.5, 14.0, 19.5, 3.0, b);
    pen.poly(&[(17.5, 14.0), (17.5, 11.5), (20.0, 11.5), (21.5, 14.0)], false, b);
    wheels(pen, axles, 18.6, 1.5, b);
}

fn crane(pen: &Pen<'_>, t: CraneType, b: Color32, a: Color32) {
    match t {
        CraneType::AllTerrain => {
            carrier(pen, &[4.0, 7.5, 13.5, 17.5], b);
            pen.rect(5.0, 11.5, 6.0, 2.5, b);
            telescopic(pen, (7.0, 12.0), (20.5, 2.0), a);
            hook(pen, 20.5, 2.0, 8.5, b);
        }
        CraneType::RoughTerrain => {
            // Two big tyres, a short body and the cab beside the boom.
            pen.rect(2.5, 13.0, 16.5, 3.5, b);
            wheels(pen, &[6.0, 15.5], 18.4, 2.6, b);
            pen.rect(9.5, 9.5, 3.0, 3.5, b);
            telescopic(pen, (5.0, 12.0), (20.0, 2.5), a);
            hook(pen, 20.0, 2.5, 9.0, b);
        }
        CraneType::TruckMounted => {
            // A road truck: a tall cab with its windscreen, three axles, the boom lower.
            pen.rect(1.5, 15.0, 15.0, 2.0, b);
            pen.poly(&[(16.5, 17.0), (16.5, 10.0), (20.0, 10.0), (22.0, 13.0), (22.0, 17.0)], true, b);
            pen.poly(&[(17.5, 12.8), (17.5, 11.0), (19.5, 11.0), (20.7, 12.8)], true, b);
            wheels(pen, &[4.0, 7.2, 19.0], 18.7, 1.4, b);
            telescopic(pen, (3.0, 14.0), (19.0, 4.5), a);
            hook(pen, 19.0, 4.5, 9.5, b);
        }
        CraneType::CrawlerLattice => {
            track(pen, 1.5, 16.5, 14.5, 4.0, b);
            pen.rect(3.0, 12.0, 9.0, 4.5, b);
            // The mast and the pendant to the tip.
            pen.l(5.0, 12.0, 6.0, 7.5);
            pen.l(6.0, 7.5, 9.5, 12.0);
            pen.l(6.0, 7.5, 21.5, 1.5);
            lattice(pen, (10.0, 13.0), (21.5, 1.5), 1.3, a);
            hook(pen, 21.5, 1.5, 9.0, b);
        }
        CraneType::CrawlerTelescopic => {
            track(pen, 1.5, 16.5, 14.5, 4.0, b);
            pen.rect(3.0, 12.0, 9.0, 4.5, b);
            telescopic(pen, (9.0, 13.0), (21.0, 2.5), a);
            hook(pen, 21.0, 2.5, 9.0, b);
        }
        CraneType::WheeledLattice => {
            carrier(pen, &[4.0, 7.5, 13.5, 17.5], b);
            pen.rect(5.0, 11.5, 6.0, 2.5, b);
            lattice(pen, (8.0, 12.5), (21.0, 1.5), 1.2, a);
            hook(pen, 21.0, 1.5, 8.0, b);
        }
        CraneType::Tower => {
            // A lattice mast on its base, the jib and counter-jib, the apex ties, the trolley hook.
            pen.l(3.5, 21.5, 13.5, 21.5);
            lattice(pen, (8.5, 21.5), (8.5, 6.5), 1.2, b);
            pen.l(7.3, 21.5, 7.3, 6.5);
            pen.l(9.7, 21.5, 9.7, 6.5);
            thick(pen, 2.0, 6.5, 22.5, 6.5, 1.4, a);
            pen.poly(&[(7.3, 6.5), (8.5, 2.0), (9.7, 6.5)], false, b);
            pen.l(8.5, 2.0, 22.5, 6.5);
            pen.l(8.5, 2.0, 2.0, 6.5);
            pen.fill_rect(2.0, 7.0, 3.0, 2.5, b);
            hook(pen, 18.0, 6.5, 13.0, b);
        }
        CraneType::MobileTower => {
            // A tower on a road carrier: the carrier below, a solid mast, a level jib.
            pen.rect(1.5, 17.0, 19.0, 2.2, b);
            pen.poly(&[(16.5, 17.0), (16.5, 14.0), (19.5, 14.0), (21.5, 17.0)], false, b);
            wheels(pen, &[4.0, 7.0, 17.5], 20.6, 1.3, b);
            thick(pen, 6.0, 17.0, 6.0, 5.0, 2.2, a);
            thick(pen, 6.0, 5.0, 22.5, 5.0, 1.3, a);
            pen.l(6.0, 2.0, 22.5, 5.0);
            pen.l(6.0, 2.0, 6.0, 5.0);
            hook(pen, 19.0, 5.0, 11.0, b);
        }
        CraneType::MiniSpider => {
            // A small body on four splayed outrigger legs.
            pen.rect(8.0, 13.0, 8.0, 4.0, b);
            pen.poly(&[(8.5, 14.0), (4.0, 10.5), (1.5, 20.5)], false, b);
            pen.poly(&[(15.5, 14.0), (20.0, 10.5), (22.5, 20.5)], false, b);
            pen.poly(&[(9.0, 17.0), (5.5, 20.5)], false, b);
            pen.poly(&[(15.0, 17.0), (18.5, 20.5)], false, b);
            telescopic(pen, (11.0, 13.0), (18.0, 4.0), a);
            hook(pen, 18.0, 4.0, 9.0, b);
        }
        CraneType::PickAndCarry => {
            // An articulated carrier with the boom low over the cab, carrying its load.
            pen.rect(1.5, 14.0, 16.0, 3.0, b);
            pen.l(9.0, 14.0, 9.0, 17.0);
            wheels(pen, &[4.5, 14.5], 18.6, 2.0, b);
            pen.rect(10.0, 10.5, 4.0, 3.5, b);
            telescopic(pen, (2.5, 12.5), (21.0, 6.5), a);
            pen.l(21.0, 6.5, 21.0, 13.0);
            pen.rect(19.0, 13.0, 4.0, 4.0, a);
        }
    }
}

fn load(pen: &Pen<'_>, s: LoadShape, b: Color32, a: Color32) {
    match s {
        LoadShape::Box => {
            pen.rect(3.0, 9.0, 13.0, 11.0, a);
            pen.poly(&[(3.0, 9.0), (7.5, 4.5), (20.5, 4.5), (16.0, 9.0)], false, a);
            pen.poly(&[(20.5, 4.5), (20.5, 15.5), (16.0, 20.0)], false, a);
            pen.dot(11.75, 6.75);
        }
        LoadShape::VesselHorizontal => {
            pen.arc(7.0, 11.0, 4.0, 90.0, 270.0, a);
            pen.arc(17.0, 11.0, 4.0, -90.0, 90.0, a);
            pen.poly(&[(7.0, 7.0), (17.0, 7.0)], false, a);
            pen.poly(&[(7.0, 15.0), (17.0, 15.0)], false, a);
            // Saddles and a nozzle.
            pen.poly(&[(6.5, 15.0), (5.5, 20.0), (10.0, 20.0), (9.0, 15.0)], false, b);
            pen.poly(&[(15.0, 15.0), (14.0, 20.0), (18.5, 20.0), (17.5, 15.0)], false, b);
            pen.l(12.0, 7.0, 12.0, 4.5);
            pen.l(10.8, 4.5, 13.2, 4.5);
        }
        LoadShape::VesselVertical => {
            pen.poly(&[(8.0, 6.0), (8.0, 17.0)], false, a);
            pen.poly(&[(16.0, 6.0), (16.0, 17.0)], false, a);
            pen.arc(12.0, 6.0, 4.0, 0.0, 180.0, a);
            pen.arc(12.0, 17.0, 4.0, 180.0, 360.0, a);
            pen.l(9.0, 19.5, 8.0, 22.5);
            pen.l(15.0, 19.5, 16.0, 22.5);
            pen.l(16.0, 9.0, 19.0, 9.0);
        }
        LoadShape::Beam => {
            // An I-section, end on.
            pen.poly(
                &[
                    (5.0, 4.0),
                    (19.0, 4.0),
                    (19.0, 7.0),
                    (13.5, 7.0),
                    (13.5, 17.0),
                    (19.0, 17.0),
                    (19.0, 20.0),
                    (5.0, 20.0),
                    (5.0, 17.0),
                    (10.5, 17.0),
                    (10.5, 7.0),
                    (5.0, 7.0),
                ],
                true,
                a,
            );
        }
        LoadShape::Module => {
            // A braced steel frame.
            pen.rect(3.0, 8.5, 13.0, 12.0, a);
            pen.poly(&[(3.0, 8.5), (8.0, 4.0), (21.0, 4.0), (16.0, 8.5)], false, a);
            pen.poly(&[(21.0, 4.0), (21.0, 16.0), (16.0, 20.5)], false, a);
            pen.l(3.0, 8.5, 16.0, 20.5);
            pen.l(16.0, 8.5, 3.0, 20.5);
        }
    }
}

fn rigging(pen: &Pen<'_>, k: RiggingKind, b: Color32, a: Color32) {
    match k {
        RiggingKind::Sling2Leg => {
            pen.c(12.0, 3.5, 1.8, b);
            pen.la(12.0, 5.3, 4.5, 19.0);
            pen.la(12.0, 5.3, 19.5, 19.0);
            pen.c(4.5, 19.8, 1.0, a);
            pen.c(19.5, 19.8, 1.0, a);
        }
        RiggingKind::Sling4Leg => {
            pen.c(12.0, 3.5, 1.8, b);
            for (x, y) in [(2.5, 16.0), (8.0, 20.0), (16.0, 20.0), (21.5, 16.0)] {
                pen.la(12.0, 5.3, x, y);
                pen.c(x, y + 0.8, 0.9, a);
            }
        }
        RiggingKind::Shackle => {
            // The bow, its two eyes and the pin across them.
            pen.poly(&[(7.0, 7.0), (7.0, 13.0)], false, a);
            pen.poly(&[(17.0, 7.0), (17.0, 13.0)], false, a);
            pen.arc(12.0, 13.0, 5.0, 180.0, 360.0, a);
            pen.c(7.0, 5.5, 1.8, a);
            pen.c(17.0, 5.5, 1.8, a);
            thick(pen, 3.0, 5.5, 21.0, 5.5, 1.6, b);
            pen.c(3.0, 5.5, 1.2, b);
        }
        RiggingKind::SpreaderBeam => {
            // Slings up to one link, a tube held in compression, slings down from its ends.
            pen.c(12.0, 3.0, 1.5, b);
            pen.la(12.0, 4.5, 4.0, 10.0);
            pen.la(12.0, 4.5, 20.0, 10.0);
            pen.rect(2.5, 10.0, 19.0, 2.4, b);
            pen.la(4.0, 12.4, 4.0, 19.0);
            pen.la(20.0, 12.4, 20.0, 19.0);
            hook(pen, 4.0, 19.0, 19.5, a);
            hook(pen, 20.0, 19.0, 19.5, a);
        }
        RiggingKind::LiftingBeam => {
            // A beam in bending: one lug on top, hooks below.
            pen.c(12.0, 5.0, 1.8, a);
            pen.l(12.0, 6.8, 12.0, 9.0);
            pen.fill_rect(2.5, 9.0, 19.0, 3.5, b);
            pen.la(5.0, 12.5, 5.0, 17.0);
            pen.la(19.0, 12.5, 19.0, 17.0);
            hook(pen, 5.0, 17.0, 17.5, a);
            hook(pen, 19.0, 17.0, 17.5, a);
        }
    }
}

fn site(pen: &Pen<'_>, k: SiteKind, b: Color32, a: Color32) {
    match k {
        SiteKind::Building => {
            pen.l(2.0, 21.0, 22.0, 21.0);
            pen.rect(5.0, 4.0, 13.0, 17.0, a);
            for row in 0..3 {
                for col in 0..3 {
                    pen.rect(7.0 + col as f32 * 3.5, 6.5 + row as f32 * 4.0, 2.0, 2.0, b);
                }
            }
            pen.rect(10.5, 17.5, 2.0, 3.5, b);
        }
        SiteKind::PipeRack => {
            pen.l(5.0, 6.5, 5.0, 21.0);
            pen.l(19.0, 6.5, 19.0, 21.0);
            pen.l(3.0, 7.0, 21.0, 7.0);
            pen.l(3.0, 13.5, 21.0, 13.5);
            for x in [8.0, 12.0, 16.0] {
                pen.c(x, 5.2, 1.6, a);
            }
            for x in [9.5, 14.5] {
                pen.c(x, 11.7, 1.6, a);
            }
        }
        SiteKind::Tank => {
            // A vertical tank: its shell and the near half of its top and bottom.
            let rim = |y: f32, top: bool| {
                let pts: Vec<(f32, f32)> = (0..=24)
                    .map(|i| {
                        let t = std::f32::consts::PI * i as f32 / 24.0;
                        let s = if top { -t.sin() } else { t.sin() };
                        (12.0 + 7.0 * t.cos(), y + 2.0 * s)
                    })
                    .collect();
                pen.poly(&pts, false, a);
            };
            rim(6.0, true);
            rim(6.0, false);
            rim(19.0, false);
            pen.poly(&[(5.0, 6.0), (5.0, 19.0)], false, a);
            pen.poly(&[(19.0, 6.0), (19.0, 19.0)], false, a);
            pen.l(7.0, 18.0, 15.0, 9.0);
        }
        SiteKind::Fence => {
            pen.l(2.0, 10.0, 22.0, 10.0);
            pen.l(2.0, 16.0, 22.0, 16.0);
            for x in [4.0, 10.0, 16.0, 21.0] {
                thick(pen, x, 7.0, x, 20.0, 1.5, a);
            }
        }
        SiteKind::Road => {
            pen.l(2.0, 21.0, 10.0, 3.0);
            pen.l(22.0, 21.0, 14.0, 3.0);
            for (y0, y1) in [(17.0, 20.5), (11.0, 13.5), (5.5, 7.5)] {
                thick(pen, 12.0, y0, 12.0, y1, 1.4, a);
            }
        }
        SiteKind::GroundLine => {
            thick(pen, 2.0, 11.0, 22.0, 11.0, 1.8, a);
            let mut x = 5.0;
            while x <= 22.0 {
                pen.l(x, 12.0, x - 3.0, 16.0);
                x += 3.0;
            }
        }
    }
}

/// A round badge in the lower right: a plus (adds) or a minus (removes).
fn badge(pen: &Pen<'_>, plus: bool, c: Color32) {
    pen.c(19.0, 19.0, 4.0, c);
    pen.p.line_segment([pen.at(16.8, 19.0), pen.at(21.2, 19.0)], Stroke::new(pen.w * 1.3, c));
    if plus {
        pen.p.line_segment([pen.at(19.0, 16.8), pen.at(19.0, 21.2)], Stroke::new(pen.w * 1.3, c));
    }
}

/// The superlift: a mast behind the boom with a counterweight hung from it, on a tray or on a
/// wagon.
fn superlift(pen: &Pen<'_>, wagon: bool, b: Color32, a: Color32) {
    thick(pen, 12.0, 21.0, 20.0, 3.0, 1.6, b);
    pen.l(12.0, 21.0, 5.5, 6.0);
    pen.l(5.5, 6.0, 20.0, 3.0);
    pen.la(5.5, 6.0, 5.5, 13.5);
    if wagon {
        pen.rect(1.5, 13.5, 8.0, 4.0, a);
        wheels(pen, &[3.5, 7.5], 19.5, 1.4, a);
    } else {
        pen.rect(2.0, 13.5, 7.0, 3.0, a);
    }
}

fn crane_part(pen: &Pen<'_>, icon: LiftIcon, b: Color32, a: Color32) {
    match icon {
        LiftIcon::Jib(JibKind::FixedFly) => {
            // The boom, and a jib carried on at a small offset from its tip.
            thick(pen, 2.0, 21.5, 13.0, 9.0, 2.2, b);
            thick(pen, 13.0, 9.0, 22.0, 4.5, 1.3, a);
            pen.l(11.0, 7.0, 22.0, 4.5);
            pen.l(11.0, 7.0, 13.0, 9.0);
            hook(pen, 22.0, 4.5, 11.0, b);
        }
        LiftIcon::Jib(JibKind::Luffing) => {
            // A steep main boom and a jib that luffs out from its head.
            thick(pen, 5.0, 21.5, 8.5, 5.0, 2.2, b);
            thick(pen, 8.5, 5.0, 21.5, 9.0, 1.3, a);
            pen.l(8.5, 5.0, 10.5, 1.5);
            pen.l(10.5, 1.5, 21.5, 9.0);
            hook(pen, 21.5, 9.0, 15.0, b);
        }
        LiftIcon::Jib(JibKind::SwingAway) => {
            // The jib swung out from beside the boom: an arc with its arrow.
            thick(pen, 2.0, 21.5, 13.0, 9.0, 2.2, b);
            thick(pen, 13.0, 9.0, 21.0, 3.0, 1.3, a);
            pen.arc(13.0, 9.0, 6.0, 40.0, 140.0, a);
            pen.arrow_tip(17.3, 5.0, 0.8, 0.6, a);
        }
        LiftIcon::JibRemove => {
            thick(pen, 2.0, 21.5, 11.0, 11.0, 2.2, b);
            for (x0, y0, x1, y1) in [(11.0, 11.0, 13.5, 9.5), (15.0, 8.6, 17.5, 7.1), (19.0, 6.2, 21.5, 4.7)] {
                pen.la(x0, y0, x1, y1);
            }
            badge(pen, false, b);
        }
        LiftIcon::BoomExtend | LiftIcon::BoomRetract => {
            // Nested telescopic sections, and which way they run.
            let out = icon == LiftIcon::BoomExtend;
            pen.rect(1.5, 9.0, 8.0, 6.0, b);
            pen.rect(9.5, 10.0, if out { 6.5 } else { 3.0 }, 4.0, a);
            if out {
                pen.rect(16.0, 10.8, 4.0, 2.4, a);
                pen.la(20.0, 12.0, 22.5, 12.0);
                pen.arrow_tip(23.5, 12.0, 1.0, 0.0, a);
            } else {
                pen.la(20.0, 12.0, 15.5, 12.0);
                pen.arrow_tip(14.5, 12.0, -1.0, 0.0, a);
            }
        }
        LiftIcon::SlabAdd | LiftIcon::SlabRemove => {
            // A stack of counterweight slabs, one more on top or one lifted off.
            pen.rect(3.0, 17.0, 12.0, 3.0, b);
            pen.rect(3.0, 13.5, 12.0, 3.0, b);
            if icon == LiftIcon::SlabAdd {
                pen.rect(3.0, 10.0, 12.0, 3.0, a);
                badge(pen, true, a);
            } else {
                pen.rect(7.0, 5.0, 12.0, 3.0, a);
                pen.la(13.0, 5.0, 13.0, 2.0);
                badge(pen, false, a);
            }
        }
        LiftIcon::Carbody => {
            // Weights set on the carbody, at the ends of the tracks.
            track(pen, 1.5, 15.5, 21.0, 5.0, b);
            pen.rect(7.0, 9.0, 10.0, 6.5, b);
            pen.rect(2.0, 11.5, 4.5, 3.5, a);
            pen.rect(17.5, 11.5, 4.5, 3.5, a);
        }
        LiftIcon::Superlift(SuperliftKind::Tray) => superlift(pen, false, b, a),
        LiftIcon::Superlift(SuperliftKind::Wagon) => superlift(pen, true, b, a),
        LiftIcon::SuperliftRemove => {
            thick(pen, 12.0, 21.0, 20.0, 3.0, 1.6, b);
            pen.l(12.0, 21.0, 5.5, 6.0);
            pen.l(5.5, 6.0, 20.0, 3.0);
            pen.rect(2.0, 11.0, 7.0, 3.0, b);
            badge(pen, false, a);
        }
        LiftIcon::Rig => {
            // The hook holds the sling, whose legs reach the load's two lugs.
            hook(pen, 12.0, 2.0, 5.0, b);
            pen.la(12.0, 6.5, 6.0, 13.5);
            pen.la(12.0, 6.5, 18.0, 13.5);
            pen.rect(3.0, 14.5, 18.0, 7.0, a);
        }
        LiftIcon::Zone(kind) => {
            // A crane seen from above in the middle of its zone: a dashed ring for the swing
            // zone, a solid ring with a bar for the exclusion zone.
            pen.rect(9.5, 10.5, 5.0, 3.0, b);
            pen.l(12.0, 12.0, 19.0, 7.0);
            match kind {
                ZoneKind::Swing => {
                    for k in 0..8 {
                        let a0 = k as f32 * 45.0;
                        pen.arc(12.0, 12.0, 9.5, a0, a0 + 27.0, a);
                    }
                }
                ZoneKind::Exclusion => {
                    pen.arc(12.0, 12.0, 9.5, 0.0, 360.0, a);
                    thick(pen, 5.0, 19.0, 19.0, 5.0, 1.0, a);
                }
            }
        }
        LiftIcon::Dim(what) => {
            // A small crane outline in the icon colour, the measured thing in the accent.
            pen.rect(3.0, 17.0, 7.0, 3.0, b);
            match what {
                DimWhat::Radius => {
                    pen.l(6.5, 17.0, 17.0, 6.0);
                    pen.l(17.0, 6.0, 17.0, 14.0);
                    dim_line(pen, 6.5, 22.0, 17.0, 22.0, a);
                }
                DimWhat::BoomLength => {
                    pen.l(6.5, 17.0, 18.0, 5.0);
                    dim_line(pen, 9.0, 20.0, 20.5, 8.0, a);
                }
                DimWhat::BoomAngle => {
                    pen.l(6.5, 17.0, 20.0, 6.0);
                    pen.l(6.5, 17.0, 21.0, 17.0);
                    pen.arc(6.5, 17.0, 8.0, 320.0, 360.0, a);
                }
                DimWhat::JibAngle => {
                    pen.l(6.5, 17.0, 14.0, 7.0);
                    pen.l(14.0, 7.0, 21.0, 6.0);
                    pen.l(14.0, 7.0, 17.0, 3.0);
                    pen.arc(14.0, 7.0, 5.0, 300.0, 350.0, a);
                }
                DimWhat::HookHeight => {
                    pen.l(6.5, 17.0, 17.0, 4.0);
                    pen.l(17.0, 4.0, 17.0, 12.0);
                    dim_line(pen, 21.0, 12.0, 21.0, 20.0, a);
                }
                DimWhat::TailSwing => {
                    pen.l(6.5, 17.0, 18.0, 6.0);
                    dim_line(pen, 1.5, 22.0, 6.5, 22.0, a);
                }
            }
        }
        LiftIcon::Clearance => {
            // Two objects and the aligned dimension between them.
            pen.rect(2.0, 12.0, 5.0, 9.0, b);
            pen.rect(17.0, 6.0, 5.0, 15.0, b);
            dim_line(pen, 7.0, 9.0, 17.0, 9.0, a);
        }
        LiftIcon::ImportPlan => {
            // A sheet and an arrow into it from the left.
            pen.rect(8.0, 2.0, 13.0, 20.0, b);
            pen.poly(&[(1.5, 12.0), (14.0, 12.0)], false, a);
            pen.poly(&[(10.5, 8.5), (14.5, 12.0), (10.5, 15.5)], false, a);
            pen.poly(&[(11.0, 6.0), (18.0, 6.0)], false, b);
        }
        LiftIcon::Checks => {
            // A sheet and, on it, a warning triangle with its mark.
            pen.rect(3.0, 2.0, 18.0, 20.0, b);
            pen.poly(&[(12.0, 6.0), (18.0, 17.0), (6.0, 17.0)], true, a);
            pen.fill_rect(11.2, 10.0, 1.6, 4.0, a);
            pen.fill_rect(11.2, 15.0, 1.6, 1.4, a);
        }
        LiftIcon::TitleBlock(large) => {
            // The sheet's frame, the title box at its lower right and the box's mark; the A1
            // sheet is drawn larger than the A3 one.
            let (x, y, w, h) = if large { (1.0, 3.0, 22.0, 18.0) } else { (4.0, 7.0, 16.0, 11.0) };
            pen.rect(x, y, w, h, b);
            pen.rect(x + w - 9.0, y + h - 4.5, 9.0, 4.5, b);
            pen.fill_rect(x + w - 8.0, y + h - 3.5, 2.0, 2.0, a);
        }
        LiftIcon::Underlay(kind) => {
            // A plan on a sheet, and the two points it is scaled between; an image shows a hill
            // and a sun, a reference a chain link.
            pen.rect(2.0, 4.0, 20.0, 16.0, b);
            match kind {
                UnderlayIcon::Plan => {
                    pen.l(5.0, 16.0, 11.0, 8.0);
                    pen.l(11.0, 8.0, 19.0, 12.0);
                }
                UnderlayIcon::Image => {
                    pen.l(4.0, 15.0, 10.0, 9.0);
                    pen.l(10.0, 9.0, 14.0, 13.0);
                    pen.c(17.0, 8.5, 1.8, b);
                }
                UnderlayIcon::Reference => {
                    pen.c(9.5, 11.0, 2.8, b);
                    pen.c(14.5, 11.0, 2.8, b);
                }
            }
            dim_line(pen, 5.0, 18.0, 19.0, 18.0, a);
        }
        LiftIcon::Crane(_) | LiftIcon::Load(_) | LiftIcon::Rigging(_) | LiftIcon::Site(_) => {}
    }
}
