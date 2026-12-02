//! Lift grips on the canvas: the handles of a selected crane (slew, boom angle, boom tip, jib
//! offset, hook), drawn by kind of grip so their shape, not only their colour, tells them apart.
//! A click starts the engine's lift grip edit ([`cadcraft_engine::Session::start_lift_grip`]); the
//! second click, or a typed value, ends it as one undo step. Hovering one shows its name and value.
//!
//! The grips are not in the accessibility tree (no canvas grip is); every value they set can be
//! typed in the Lift section of Properties, which the tooltip names.

use std::sync::Arc;

use cadcraft_engine::doc::lift::{GripId, GripShape, LiftKind, anchors};
use cadcraft_engine::doc::{EntityKind, Handle};
use cadcraft_engine::geom::Vec2;
use egui::{Painter, Pos2, Rect, Shape, Stroke, vec2};

use crate::CadApp;
use crate::canvas::Xf;
use crate::theme::Tokens;

/// Most selected lift objects whose grips are shown.
const MAX_OBJECTS: usize = 20;

type Grips = Arc<Vec<(Handle, GripId, Vec2, GripShape)>>;

/// The lift grips of the selection, worked out once per drawing revision, selection and set of
/// layers frozen in the active viewport.
#[derive(Clone, Default)]
pub struct Cache {
    key: (u64, u64, Vec<Handle>, Vec<String>),
    grips: Grips,
}

/// The selected lift objects' grips (cached): only when 1 to 20 lift objects are selected, and
/// only on those that are shown and not on a locked layer, as upstream offers grips.
pub fn of_selection(app: &mut CadApp) -> Grips {
    let sel = app.session.selection();
    let Ok(st) = app.session.state() else { return Arc::default() };
    let key = (st.uid, st.revision, sel.clone(), st.viewport_frozen().to_vec());
    if app.canvas.lift_grips.key != key {
        let lifts: Vec<Handle> = sel.iter().copied().filter(|h| st.doc.lift_of(*h).is_some()).collect();
        let grips: Vec<(Handle, GripId, Vec2, GripShape)> = if (1..=MAX_OBJECTS).contains(&lifts.len()) {
            lifts
                .iter()
                .filter(|h| {
                    st.doc.entity(**h).is_some_and(|e| {
                        matches!(e.kind, EntityKind::Insert(_)) && st.shows(e) && !st.doc.layer(&e.common.layer).is_some_and(|l| l.locked)
                    })
                })
                .flat_map(|h| cadcraft_engine::lift_grips(&st.doc, *h).into_iter().map(move |(id, at, shape)| (*h, id, at, shape)))
                .collect()
        } else {
            Vec::new()
        };
        app.canvas.lift_grips = Cache { key, grips: Arc::new(grips) };
    }
    app.canvas.lift_grips.grips.clone()
}

/// The screen outline of a grip at `c` (half size `gs`).
fn outline(xf: &Xf, at: Vec2, shape: GripShape, gs: f32) -> Vec<Pos2> {
    let c = xf.to_screen(at);
    match shape {
        GripShape::Square => vec![c + vec2(-gs, -gs), c + vec2(gs, -gs), c + vec2(gs, gs), c + vec2(-gs, gs)],
        GripShape::Round | GripShape::Turn => (0..16)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 16.0;
                c + vec2(a.cos(), a.sin()) * (gs * 1.1)
            })
            .collect(),
        GripShape::Arrow { dir } => {
            let ahead = xf.to_screen(at + dir) - c;
            let u = if ahead.length() > 1e-6 { ahead / ahead.length() } else { vec2(0.0, 1.0) };
            let n = vec2(-u.y, u.x);
            let (len, half) = (gs * 1.6, gs * 1.1);
            vec![c - u * (len * 0.5) + n * half, c + u * (len * 0.8), c - u * (len * 0.5) - n * half]
        }
    }
}

fn hit(xf: &Xf, at: Vec2, shape: GripShape, gs: f32, p: Pos2) -> bool {
    Rect::from_points(&outline(xf, at, shape, gs)).expand(3.0).contains(p)
}

/// The grip's name and value, for the hover tooltip: "Jib tip" on a tower or mobile tower,
/// whose boom is its jib.
pub fn describe(app: &CadApp, h: Handle, id: GripId) -> Option<String> {
    let d = app.session.doc().ok()?;
    let p = d.lift_of(h)?;
    let LiftKind::Crane(c) = &p.kind else { return None };
    let text = match id {
        GripId::Slew => crate::tf!("Slew: {deg}°", deg = format!("{:.0}", c.slew_deg)),
        GripId::BoomAngle => {
            // A mobile tower's boom is its jib.
            let l = cadcraft_engine::doc::lift::limits(c.crane_type);
            let deg = format!("{:.1}", c.boom.angle_deg);
            if l.mast_height.min < l.mast_height.max {
                crate::tf!("Jib angle: {deg}°", deg = deg)
            } else {
                crate::tf!("Boom angle: {deg}°", deg = deg)
            }
        }
        GripId::BoomLength => {
            let l = cadcraft_engine::doc::lift::limits(c.crane_type);
            let (len, r) = (format!("{:.1}", c.boom.length_m), format!("{:.1}", anchors(p).radius_m));
            // A tower's or mobile tower's boom is its jib; a jib that does not luff has no angle.
            match (l.mast_height.min < l.mast_height.max, l.boom_angle.min < l.boom_angle.max) {
                (true, false) => crate::tf!("Jib tip: {len} m, radius {r} m", len = len, r = r),
                (true, true) => crate::tf!(
                    "Jib tip: {deg}°, {len} m, radius {r} m. Shift: angle only",
                    deg = format!("{:.1}", c.boom.angle_deg),
                    len = len,
                    r = r
                ),
                _ => crate::tf!(
                    "Boom tip: {deg}°, {len} m, radius {r} m. Shift: angle only",
                    deg = format!("{:.1}", c.boom.angle_deg),
                    len = len,
                    r = r
                ),
            }
        }
        GripId::JibOffset => crate::tf!("Jib offset: {deg}°", deg = format!("{:.1}", c.jib.map_or(0.0, |j| j.offset_deg))),
        GripId::HookDrop => crate::tf!("Hook drop: {len} m", len = format!("{:.1}", c.hook_drop_m)),
        GripId::Trolley => crate::tf!("Trolley: {len} m", len = format!("{:.1}", c.boom.trolley_m)),
    };
    Some(format!("{text}\n{}", crate::tl!("Exact values: the Lift section of Properties")))
}

/// Draw the selected lift objects' grips; the one under the cursor hot, with its tooltip.
pub(crate) fn draw(app: &mut CadApp, painter: &Painter, xf: &Xf, rect: Rect, hover: Option<Pos2>) {
    let t = Tokens::get();
    let gs = app.session.settings.gripsize as f32;
    let grips = of_selection(app);
    let mut hovered = None;
    for (h, id, at, shape) in grips.iter() {
        if !rect.contains(xf.to_screen(*at)) {
            continue;
        }
        let warm = hover.is_some_and(|p| hit(xf, *at, *shape, gs, p));
        if warm && hovered.is_none() {
            hovered = Some((*h, *id));
        }
        let fill = if warm { t.grip_hot } else { t.grip_dyn };
        let stroke = Stroke::new(1.0, t.border);
        painter.add(Shape::convex_polygon(outline(xf, *at, *shape, gs), fill, stroke));
        // A turning grip carries a ring outside it: shape, not colour, says it turns.
        if *shape == GripShape::Turn {
            painter.circle_stroke(xf.to_screen(*at), gs * 1.8, Stroke::new(1.5, fill));
        }
    }
    if let (Some((h, id)), Some(p)) = (hovered, hover)
        && !app.session.prompting()
        && let Some(text) = describe(app, h, id)
    {
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), t.text);
        let at = p + vec2(16.0, 18.0);
        let bg = Rect::from_min_size(at, galley.size()).expand(5.0);
        painter.rect_filled(bg, 4.0, t.panel);
        painter.rect_stroke(bg, 4.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        painter.galley(at, galley, t.text);
    }
}

/// The lift grip under `hover`, if any: (object, grip).
pub(crate) fn at(app: &mut CadApp, xf: &Xf, hover: Option<Pos2>) -> Option<(Handle, GripId)> {
    let p = hover?;
    let gs = app.session.settings.gripsize as f32;
    of_selection(app).iter().find(|(_, _, at, shape)| hit(xf, *at, *shape, gs, p)).map(|(h, id, _, _)| (*h, *id))
}

/// A click on lift grip `g`: start its grip edit.
pub(crate) fn click(app: &mut CadApp, (h, id): (Handle, GripId)) {
    app.canvas.hot_grips.clear();
    if let Err(e) = app.session.start_lift_grip(h, id) {
        app.session.echo(e.to_string());
    }
}
