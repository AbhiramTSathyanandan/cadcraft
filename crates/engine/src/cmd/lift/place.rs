//! One command per lift tool button: `lift.place.<kind>` places one crane type, load shape,
//! rigging kind or site object. Its JSON form is `lift.place` with `type` (and the preset
//! `params`) filled in; its interactive machine asks for the view, the insertion point and the
//! rotation, with the object previewed under the cursor, and leaves the new object selected.
//!
//! The interactive machine also keeps the object in view: a crane is tens of metres, which is
//! tens of thousands of units in a millimetre drawing, so once the view is chosen the screen
//! zooms out (about its centre) until the ghost fits around the cursor, and once the object is
//! placed the screen zooms out again if any of it is off screen. The JSON forms never move the
//! view: a script or the embedded editor decides what is shown.

use cadcraft_doc::lift::{LiftParams, View, is_placeholder};
use cadcraft_geom::{Bounds2, Vec2, Vec3};
use serde_json::{Map, Value, json};

use super::{CommandSpec, MAX_COORD, PLACE, bad, crane_type, default_of, merged, place, run_place};
use crate::cmd::curves::KW;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step, View as ScreenView};

/// A tool: its command id, its label (the button's tooltip), the `type` it gives `lift.place`
/// and the field of `params` it fixes, if any (`shape` of a load, `kind` of rigging or a site
/// object).
struct Tool {
    id: &'static str,
    label: &'static str,
    ty: &'static str,
    preset: Option<(&'static str, &'static str)>,
}

const fn crane(id: &'static str, label: &'static str, ty: &'static str) -> Tool {
    Tool { id, label, ty, preset: None }
}

const fn object(id: &'static str, label: &'static str, ty: &'static str, key: &'static str, value: &'static str) -> Tool {
    Tool { id, label, ty, preset: Some((key, value)) }
}

const TOOLS: [Tool; 26] = [
    crane("lift.place.all_terrain", "All-terrain crane", "all_terrain"),
    crane("lift.place.rough_terrain", "Rough-terrain crane", "rough_terrain"),
    crane("lift.place.truck_mounted", "Truck-mounted crane", "truck_mounted"),
    crane("lift.place.crawler_lattice", "Crawler crane, lattice boom", "crawler_lattice"),
    crane("lift.place.crawler_telescopic", "Crawler crane, telescopic boom", "crawler_telescopic"),
    crane("lift.place.wheeled_lattice", "Wheeled lattice-boom crane", "wheeled_lattice"),
    crane("lift.place.tower", "Tower crane", "tower"),
    crane("lift.place.mobile_tower", "Mobile tower crane", "mobile_tower"),
    crane("lift.place.mini_spider", "Mini crawler (spider) crane", "mini_spider"),
    crane("lift.place.pick_and_carry", "Pick-and-carry crane", "pick_and_carry"),
    object("lift.place.load.box", "Box load", "load", "shape", "box"),
    object("lift.place.load.vessel_horizontal", "Horizontal vessel", "load", "shape", "vesselHorizontal"),
    object("lift.place.load.vessel_vertical", "Vertical vessel", "load", "shape", "vesselVertical"),
    object("lift.place.load.beam", "Beam", "load", "shape", "beam"),
    object("lift.place.load.module", "Module", "load", "shape", "module"),
    object("lift.place.rigging.sling_2_leg", "Two-leg sling", "rigging", "kind", "sling2Leg"),
    object("lift.place.rigging.sling_4_leg", "Four-leg sling", "rigging", "kind", "sling4Leg"),
    object("lift.place.rigging.shackle", "Shackle", "rigging", "kind", "shackle"),
    object("lift.place.rigging.spreader_beam", "Spreader beam", "rigging", "kind", "spreaderBeam"),
    object("lift.place.rigging.lifting_beam", "Lifting beam", "rigging", "kind", "liftingBeam"),
    object("lift.place.site.building", "Building", "site", "kind", "building"),
    object("lift.place.site.pipe_rack", "Pipe rack", "site", "kind", "pipeRack"),
    object("lift.place.site.tank", "Tank", "site", "kind", "tank"),
    object("lift.place.site.fence", "Fence", "site", "kind", "fence"),
    object("lift.place.site.road", "Road", "site", "kind", "road"),
    object("lift.place.site.ground_line", "Ground line", "site", "kind", "groundLine"),
];

const PARAMS: &str = "{view?: elevation|plan (default elevation), at: [x, y] (drawing units), rotation?: degrees (default 0), params?: fields to \
     change from the defaults, as lift.inspect returns them (lengths in metres, angles in degrees)} → {handle, note?}. lift.place with the \
     type this tool places; `type` is fixed by the command. `note` says when the object is drawn as a simple outline for now";

/// The JSON run and the interactive factory of tool `N`, as plain function pointers.
fn run_n<const N: usize>(s: &mut Session, p: &Value) -> Result<Value> {
    let t = TOOLS.get(N).ok_or_else(|| EngineError::Other("unknown lift tool".into()))?;
    run_tool(s, p, t)
}

fn start_n<const N: usize>(_s: &Session) -> Result<Box<dyn Interactive>> {
    let t = TOOLS.get(N).ok_or_else(|| EngineError::Other("unknown lift tool".into()))?;
    Ok(Box::new(PlaceLiftM { tool: t, step: Ask::View, view: View::Elevation, at: Vec2::ZERO }))
}

fn spec<const N: usize>() -> Option<CommandSpec> {
    let t = TOOLS.get(N)?;
    Some(CommandSpec::new(t.id, t.label, run_n::<N>).params(PARAMS).interactive(start_n::<N>))
}

macro_rules! specs {
    ($($n:literal)*) => { [$(spec::<$n>()),*].into_iter().flatten().collect() };
}

pub(super) fn specs() -> Vec<CommandSpec> {
    specs!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25)
}

/// What the user is told when a type still has its placeholder drawing (AGENTS.md rule 15).
fn placeholder_note(t: &Tool) -> Option<String> {
    crane_type(t.ty)
        .filter(|ct| is_placeholder(*ct))
        .map(|_| format!("{} is drawn as a simple outline for now; its full drawing comes in a later update.", t.label))
}

fn run_tool(s: &mut Session, p: &Value, t: &Tool) -> Result<Value> {
    let mut req = match p {
        Value::Object(m) => m.clone(),
        Value::Null => Map::new(),
        _ => return Err(bad(t.id, "the request must be an object: {view?, at, rotation?, params?}")),
    };
    if req.contains_key("type") {
        return Err(bad(t.id, "`type` is fixed by this command"));
    }
    req.insert("type".into(), json!(t.ty));
    req.entry("view").or_insert_with(|| json!("elevation"));
    if let Some((key, value)) = t.preset {
        match req.get_mut("params") {
            None | Some(Value::Null) => {
                req.insert("params".into(), json!({ key: value }));
            }
            // The preset goes under the caller's fields.
            Some(Value::Object(m)) => {
                m.entry(key).or_insert_with(|| json!(value));
            }
            Some(_) => return Err(bad(t.id, "`params` must be an object of the fields to change")),
        }
    }
    let mut out = run_place(s, &Value::Object(req)).map_err(|e| retag(e, t.id))?;
    if let (Some(note), Value::Object(o)) = (placeholder_note(t), &mut out) {
        o.insert("note".into(), json!(note));
    }
    Ok(out)
}

/// An error `lift.place` raised, named as the tool's own: the command a parameter error names
/// (`BadParams`, which is what `lift.place` raises for a request) and any mention of `lift.place`
/// in a plain message.
fn retag(e: EngineError, id: &str) -> EngineError {
    match e {
        EngineError::BadParams { cmd, msg } if cmd == PLACE => EngineError::BadParams { cmd: id.to_string(), msg },
        EngineError::Disabled(cmd, why) if cmd == PLACE => EngineError::Disabled(id.to_string(), why),
        EngineError::Other(m) => EngineError::Other(m.replacen(PLACE, id, 1)),
        e => e,
    }
}

/// The tool's object in `view`: the type's defaults with the tool's preset field.
fn params_of(t: &Tool, view: View) -> Result<LiftParams> {
    let base = default_of(t.ty, view)?;
    match t.preset {
        None => Ok(base),
        Some((key, value)) => merged(t.id, &base, &json!({ key: value })),
    }
}

/// Room left around an object the view is fitted to.
const FIT_MARGIN: f64 = 1.1;

/// The box of what `kinds` draw.
fn kinds_bounds(d: &cadcraft_doc::Drawing, kinds: Vec<cadcraft_doc::EntityKind>) -> Bounds2 {
    let mut b = Bounds2::EMPTY;
    for kind in kinds {
        let e = cadcraft_doc::Entity { handle: cadcraft_doc::Handle(0), common: cadcraft_doc::Common::default(), kind };
        b = b.union(&cadcraft_doc::entity_bounds(d, &e, 0));
    }
    b
}

/// The screen a placement keeps the object on: its width over its height, the view shown, and
/// whether the placement may zoom it (not inside an unlocked layout viewport, where the zoom is
/// the viewport's plot scale).
struct Screen {
    aspect: f64,
    view: ScreenView,
    adjustable: bool,
}

/// The [`Screen`]; none without a drawing or with a view that is not usable.
fn screen(s: &Session) -> Option<Screen> {
    let (w, h) = s.viewport_px;
    let st = s.state().ok()?;
    let aspect = w / h.max(1.0);
    let aspect = if aspect.is_finite() && aspect > 1e-6 { aspect } else { 1.0 };
    let view = st.view();
    let usable = view.center.is_finite() && view.height.is_finite() && view.height > 0.0 && view.twist.is_finite();
    usable.then_some(Screen { aspect, view, adjustable: st.zoom_viewport().is_none() })
}

fn set_screen(s: &mut Session, v: ScreenView) {
    if v.height.is_finite()
        && let Ok(st) = s.state_mut()
    {
        st.set_view(v);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ask {
    View,
    Point,
    Rotation,
}

struct PlaceLiftM {
    tool: &'static Tool,
    step: Ask,
    view: View,
    at: Vec2,
}

impl PlaceLiftM {
    /// The ghost of the object at `at` turned `rotation` radians.
    fn ghost(&self, s: &Session, at: Vec2, rotation: f64) -> Vec<cadcraft_doc::EntityKind> {
        if !(at.x.is_finite() && at.y.is_finite()) || at.x.abs() > MAX_COORD || at.y.abs() > MAX_COORD {
            return Vec::new();
        }
        match (s.doc(), params_of(self.tool, self.view)) {
            (Ok(d), Ok(p)) => d.lift_preview(&p, Vec3::new(at.x, at.y, 0.0), rotation),
            _ => Vec::new(),
        }
    }

    /// Zoom out about the view centre until the ghost, with the cursor anywhere in the middle
    /// of the screen, fits on it with a margin. Never zooms in. Measured on the screen's own axes,
    /// so a twisted view fits too.
    fn fit_ghost(&self, s: &mut Session) {
        let Ok(d) = s.doc() else { return };
        let ghost = kinds_bounds(d, self.ghost(s, Vec2::ZERO, 0.0));
        let Some(Screen { aspect, view: v, adjustable }) = screen(s) else { return };
        if ghost.is_empty() || !adjustable {
            return;
        }
        // How far the ghost reaches from its insertion point, each way across the screen.
        let on_screen = Bounds2::from_points(ghost.corners().map(|p| p.rotate(v.twist)));
        let reach = Vec2::new(on_screen.min.x.abs().max(on_screen.max.x.abs()), on_screen.min.y.abs().max(on_screen.max.y.abs())) * FIT_MARGIN;
        let height = v.height.max(2.0 * reach.y).max(2.0 * reach.x / aspect);
        if height > v.height {
            set_screen(s, ScreenView { height, ..v });
        }
    }

    /// After placing: when part of object `h` is off screen, zoom out to show it with the part of
    /// the drawing that was on screen. Inside a layout viewport whose zoom is its plot scale the
    /// view is left alone and the command line says so.
    fn show_placed(s: &mut Session, h: cadcraft_doc::Handle) {
        let Ok(d) = s.doc() else { return };
        let Some(e) = d.entity(h) else { return };
        let placed = cadcraft_doc::entity_bounds(d, e, 0);
        let Some(Screen { aspect, view: v, adjustable }) = screen(s) else { return };
        if placed.is_empty() {
            return;
        }
        // Both boxes on the screen's axes (turned by the view twist).
        let turn = |b: Bounds2| Bounds2::from_points(b.corners().map(|p| p.rotate(v.twist)));
        let half = Vec2::new(v.height * aspect / 2.0, v.height / 2.0);
        let centre = v.center.rotate(v.twist);
        let shown = Bounds2::new(centre - half, centre + half);
        let placed = turn(placed);
        if shown.contains(placed.min) && shown.contains(placed.max) {
            return;
        }
        if !adjustable {
            s.echo("Part of the placed object is outside this viewport; zoom out to see all of it.");
            return;
        }
        let both = shown.union(&placed);
        let height = both.height().max(both.width() / aspect) * FIT_MARGIN;
        set_screen(s, ScreenView { center: both.center().rotate(-v.twist), height, twist: v.twist });
    }

    fn finish(&mut self, s: &mut Session, rotation: f64) -> Result<Step> {
        let p = params_of(self.tool, self.view)?;
        let h = place(s, p, self.at, rotation.to_degrees())?;
        Self::show_placed(s, h);
        // Selected at once, so its grips and properties show.
        s.set_selection(vec![h]);
        if let Some(note) = placeholder_note(self.tool) {
            s.echo(note);
        }
        Ok(Step::Done)
    }
}

impl Interactive for PlaceLiftM {
    fn name(&self) -> &'static str {
        self.tool.id
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.step {
            Ask::View => Prompt::new("Specify view", KW).kw(&["Elevation", "Plan"]).default("Elevation"),
            Ask::Point => Prompt::new("Specify insertion point", Accept::POINT),
            Ask::Rotation => Prompt::new("Specify rotation angle", Accept::POINT_OR_NUMBER).default("0").base(self.at),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match self.step {
            Ask::View => {
                // A keyword whole or by its shortcut, as every prompt matches them; anything else,
                // a point included, is not an answer.
                let chosen = match &i {
                    Input::Enter => Some("Elevation".to_string()),
                    Input::Keyword(k) | Input::Text(k) => self.prompt(s).match_keyword(k),
                    Input::Cancel => return Ok(Step::Cancel),
                    _ => None,
                };
                match chosen.as_deref() {
                    Some("Elevation") => self.view = View::Elevation,
                    Some("Plan") => self.view = View::Plan,
                    _ => {
                        s.echo("Invalid option keyword.");
                        return Ok(Step::Continue);
                    }
                }
                self.step = Ask::Point;
                self.fit_ghost(s);
            }
            Ask::Point => {
                if let Input::Point(p) = i {
                    if !(p.x.is_finite() && p.y.is_finite()) || p.x.abs() > MAX_COORD || p.y.abs() > MAX_COORD {
                        s.echo("Point is out of range.");
                        return Ok(Step::Continue);
                    }
                    self.at = p;
                    self.step = Ask::Rotation;
                }
            }
            Ask::Rotation => {
                let r = match &i {
                    Input::Enter => 0.0,
                    Input::Point(p) => self.at.angle_to(*p),
                    Input::Text(t) => s.angle_settings().direction(t).unwrap_or(f64::NAN),
                    _ => return Ok(Step::Continue),
                };
                if !r.is_finite() {
                    s.echo("Requires an angle.");
                    return Ok(Step::Continue);
                }
                return self.finish(s, r);
            }
        }
        Ok(Step::Continue)
    }
    fn preview(&self, s: &Session, cursor: Vec2) -> Vec<cadcraft_doc::EntityKind> {
        match self.step {
            Ask::View => Vec::new(),
            Ask::Point => self.ghost(s, cursor, 0.0),
            Ask::Rotation => {
                let r = if cursor == self.at { 0.0 } else { self.at.angle_to(cursor) };
                self.ghost(s, self.at, if r.is_finite() { r } else { 0.0 })
            }
        }
    }
}
