//! Lift grips: where a crane's grips are in the drawing (`lift.grips`, [`lift_grips`]), the
//! scriptable grip edit (`lift.grip`) and the interactive one the UI starts with a click on a grip
//! ([`Session::start_lift_grip`]): a second click or a typed value ends it. Each edit is one undo
//! step and changes only the fields its grip moves, through [`set`](super::set).
//!
//! The arithmetic (where the grips are, what a drag does) is `cadcraft_lift::grips`, in the
//! object's own metres; this module maps it to and from the drawing with [`WorldFrame`].

use cadcraft_doc::lift::grips::{drag, grips, missing_grip_reason, set_value};
use cadcraft_doc::lift::{DragMods, GripId, GripShape, LiftKind, LiftParams, View, anchors};
use cadcraft_doc::{Drawing, Entity, EntityKind, Handle};
use cadcraft_geom::Vec2;
use serde_json::{Map, Value, json};

use super::{CommandSpec, WorldFrame, bad, lift_handle, params_value, point_req, set};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Running, Session, Step};

const GRIP: &str = "lift.grip";
const GRIPS: &str = "lift.grips";
/// The most entities a grip preview draws.
const MAX_PREVIEW: usize = 5000;

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(GRIP, "Move Lift Grip", run_grip).params(
            "{handle, grip: slew|boomAngle|boomLength|jibOffset|hookDrop|trolley, to?: [x, y] (drawing units, world), value?: number \
             (metres, or degrees for the angles; in plan the boom tip's value is the radius; the trolley's is its distance from the mast), angleOnly?: bool (the boom tip keeps the boom length)} → \
             {handle, params}. Exactly one of `to` and `value`",
        ),
        CommandSpec::new(GRIPS, "List Lift Grips", run_grips)
            .params("{handle} → {grips: [{grip, at: [x, y] (drawing units, world), shape: round|square|arrow|turn}]}")
            .noundo(),
    ]
}

fn grip_name(g: GripId) -> String {
    serde_json::to_value(g).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn shape_name(s: GripShape) -> &'static str {
    match s {
        GripShape::Round => "round",
        GripShape::Square => "square",
        GripShape::Arrow { .. } => "arrow",
        GripShape::Turn => "turn",
    }
}

fn view_name(v: View) -> &'static str {
    if v == View::Plan { "plan" } else { "elevation" }
}

/// The grips of lift object `handle`, in drawing coordinates: what the UI draws and hit-tests.
/// Empty for anything that is not a crane, or a reference whose grips are not finite points.
pub fn lift_grips(d: &Drawing, handle: Handle) -> Vec<(GripId, Vec2, GripShape)> {
    let (Some(p), Some(frame)) = (d.lift_of(handle), WorldFrame::of(d, handle)) else { return Vec::new() };
    // A reference flattened to no size (a zero or non-finite scale) cannot map the cursor back into
    // the crane, so its grips could not be edited: none are offered.
    if frame.to_local(frame.origin).is_none() {
        return Vec::new();
    }
    grips(p).into_iter().map(|g| (g.id, frame.to_world(g.at), g.shape)).filter(|(_, at, _)| at.is_finite()).collect()
}

/// Lift object `h`'s parameters, and an error naming `grip` when the object does not have it in
/// its view.
fn with_grip(cmd: &str, d: &Drawing, h: Handle, grip: GripId) -> Result<LiftParams> {
    let p = d.lift_of(h).cloned().ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    if !matches!(p.kind, LiftKind::Crane(_)) {
        return Err(bad(cmd, format!("{} is not a crane; only cranes have grips", h.hex())));
    }
    if !grips(&p).iter().any(|g| g.id == grip) {
        let why = match (&p.kind, grip, missing_grip_reason(&p, grip)) {
            (_, _, Some(reason)) => format!(" ({reason})"),
            (LiftKind::Crane(c), GripId::JibOffset, None) if c.jib.is_none() => " (the crane has no jib)".to_string(),
            _ => String::new(),
        };
        return Err(bad(cmd, format!("{} is not a grip of this crane in {} view{why}", grip_name(grip), view_name(p.view))));
    }
    Ok(p)
}

/// The fields of `new` that differ from `old` (both the saved form of a lift object's kind):
/// what a grip edit sends to `set`, so its merge keeps everything else.
fn changed_fields(old: &Value, new: &Value) -> Value {
    let (Value::Object(o), Value::Object(n)) = (old, new) else { return new.clone() };
    let mut out = Map::new();
    for (k, nv) in n {
        match o.get(k) {
            Some(ov) if ov == nv => {}
            Some(ov @ Value::Object(_)) if nv.is_object() => {
                out.insert(k.clone(), changed_fields(ov, nv));
            }
            _ => {
                out.insert(k.clone(), nv.clone());
            }
        }
    }
    Value::Object(out)
}

/// Apply `next` (the grip's result) to `h`: only the fields that changed.
fn commit(s: &mut Session, h: Handle, before: &LiftParams, next: &LiftParams) -> Result<()> {
    let (Ok(old), Ok(new)) = (serde_json::to_value(&before.kind), serde_json::to_value(&next.kind)) else {
        return Err(EngineError::Other("the lift object's parameters could not be read".into()));
    };
    let patch = changed_fields(&old, &new);
    if patch.as_object().is_some_and(|m| !m.is_empty()) {
        set(s, h, &patch)?;
    }
    Ok(())
}

fn run_grip(s: &mut Session, p: &Value) -> Result<Value> {
    let h = lift_handle(GRIP, s, p)?;
    let grip: GripId = p
        .get("grip")
        .and_then(|g| serde_json::from_value(g.clone()).ok())
        .ok_or_else(|| bad(GRIP, "`grip` must be one of slew, boomAngle, boomLength, jibOffset, hookDrop, trolley"))?;
    let angle_only = match p.get("angleOnly") {
        None | Some(Value::Null) => false,
        Some(v) => v.as_bool().ok_or_else(|| bad(GRIP, "`angleOnly` must be true or false"))?,
    };
    let d = s.doc()?;
    let current = with_grip(GRIP, d, h, grip)?;
    let frame = WorldFrame::of(d, h).ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let next = match (p.get("to").filter(|v| !v.is_null()), p.get("value").filter(|v| !v.is_null())) {
        (Some(_), None) => {
            let to = point_req(GRIP, p, "to")?;
            let local = frame.to_local(to).ok_or_else(|| bad(GRIP, "`to` is out of range for this object"))?;
            drag(&current, grip, local, DragMods { angle_only })
        }
        (None, Some(v)) => {
            let value = v.as_f64().filter(|v| v.is_finite()).ok_or_else(|| bad(GRIP, "`value` must be a number"))?;
            set_value(&current, grip, value).map_err(|e| bad(GRIP, e))?
        }
        _ => return Err(bad(GRIP, "give exactly one of `to` (a point) and `value` (a number)")),
    };
    commit(s, h, &current, &next)?;
    let now = s.doc()?.lift_of(h).cloned().unwrap_or(next);
    Ok(json!({ "handle": h.hex(), "params": params_value(&now) }))
}

fn run_grips(s: &mut Session, p: &Value) -> Result<Value> {
    let h = lift_handle(GRIPS, s, p)?;
    let list: Vec<Value> = lift_grips(s.doc()?, h)
        .into_iter()
        .map(|(id, at, shape)| json!({ "grip": grip_name(id), "at": [at.x, at.y], "shape": shape_name(shape) }))
        .collect();
    Ok(json!({ "grips": list }))
}

/// The interactive grip edit: the grip follows the cursor until a click or a typed value.
struct LiftGripEdit {
    handle: Handle,
    grip: GripId,
    from: Vec2,
    angle_only: bool,
}

impl LiftGripEdit {
    /// The object as the cursor at `c` would leave it; `None` when the cursor maps to no point.
    fn posed(&self, s: &Session, c: Vec2) -> Option<(LiftParams, LiftParams)> {
        let d = s.doc().ok()?;
        let current = d.lift_of(self.handle)?.clone();
        let local = WorldFrame::of(d, self.handle)?.to_local(c)?;
        let next = drag(&current, self.grip, local, DragMods { angle_only: self.angle_only || s.shift_down });
        Some((current, next))
    }
}

impl Interactive for LiftGripEdit {
    fn name(&self) -> &'static str {
        "LIFTGRIP"
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        let msg = match self.grip {
            GripId::Slew => "Specify slew direction or angle",
            GripId::BoomAngle => "Specify boom direction or angle",
            GripId::BoomLength => "Specify boom tip point or [Angle only]",
            GripId::JibOffset => "Specify jib direction or offset angle",
            GripId::HookDrop => "Specify hook point or drop",
            GripId::Trolley => "Specify trolley position or distance from the mast",
        };
        let p = Prompt::new(msg, Accept::POINT_OR_NUMBER).base(self.from);
        if self.grip == GripId::BoomLength { p.kw(&["Angle"]) } else { p }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        match i {
            Input::Point(c) => {
                let Some((current, next)) = self.posed(s, c) else {
                    s.echo("Point is out of range.");
                    return Ok(Step::Continue);
                };
                commit(s, self.handle, &current, &next)?;
                Ok(Step::Done)
            }
            Input::Keyword(k) if k.eq_ignore_ascii_case("angle") && self.grip == GripId::BoomLength => {
                self.angle_only = !self.angle_only;
                s.echo(if self.angle_only { "Angle only: the boom keeps its length." } else { "Angle only is off." });
                Ok(Step::Continue)
            }
            Input::Text(t) => {
                let Some(value) = t.trim().parse::<f64>().ok().filter(|v| v.is_finite()) else {
                    s.echo("Requires a number.");
                    return Ok(Step::Continue);
                };
                let current = s.doc()?.lift_of(self.handle).cloned().ok_or_else(|| EngineError::Other("the lift object is gone".into()))?;
                match set_value(&current, self.grip, value) {
                    Ok(next) => {
                        commit(s, self.handle, &current, &next)?;
                        Ok(Step::Done)
                    }
                    Err(why) => {
                        s.echo(why);
                        Ok(Step::Continue)
                    }
                }
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }
    /// The rubber band from the grip to the cursor.
    fn preview(&self, _s: &Session, c: Vec2) -> Vec<EntityKind> {
        if !(c.is_finite() && self.from.is_finite()) {
            return Vec::new();
        }
        vec![crate::cmd::helpers::line(self.from, c)]
    }
    /// The object posed at the cursor, drawn with the reference's own properties.
    fn preview_objects(&self, s: &Session, c: Vec2) -> Vec<Entity> {
        let Some((_, next)) = self.posed(s, c) else { return Vec::new() };
        let Ok(d) = s.doc() else { return Vec::new() };
        let mut d = d.clone();
        if d.set_lift(self.handle, next).is_err() {
            return Vec::new();
        }
        let Some(r) = d.entity(self.handle) else { return Vec::new() };
        let EntityKind::Insert(ins) = &r.kind else { return Vec::new() };
        let Some(b) = d.block(&ins.block) else { return Vec::new() };
        let m = ins.transform(b.base.xy());
        b.entities
            .iter()
            .take(MAX_PREVIEW)
            .map(|e| {
                let mut kind = e.kind.clone();
                kind.transform(&m);
                Entity { handle: Handle(0), common: r.common.clone(), kind }
            })
            .collect()
    }
    /// What the grip would set, in the units the panel shows.
    fn live_value(&self, s: &Session, c: Vec2) -> Option<String> {
        let (_, next) = self.posed(s, c)?;
        let LiftKind::Crane(k) = &next.kind else { return None };
        Some(match self.grip {
            GripId::Slew => format!("Slew {:.0}°", k.slew_deg),
            GripId::BoomAngle | GripId::BoomLength => {
                format!("Boom {:.1}°, {:.1} m, radius {:.1} m", k.boom.angle_deg, k.boom.length_m, anchors(&next).radius_m)
            }
            GripId::JibOffset => format!("Jib offset {:.1}°", k.jib.map_or(0.0, |j| j.offset_deg)),
            GripId::HookDrop => format!("Hook drop {:.1} m", k.hook_drop_m),
            GripId::Trolley => format!("Trolley {:.1} m, radius {:.1} m", k.boom.trolley_m, anchors(&next).radius_m),
        })
    }
}

impl Session {
    /// The UI's click on a lift grip: starts the interactive edit (`lift.grip`) of `grip` on lift
    /// object `handle`. A second click, or a typed value, ends it as one undo step; Esc changes
    /// nothing.
    pub fn start_lift_grip(&mut self, handle: Handle, grip: GripId) -> Result<()> {
        if self.running.is_some() {
            self.cancel();
        }
        let d = self.doc()?;
        with_grip(GRIP, d, handle, grip)?;
        if WorldFrame::of(d, handle).and_then(|f| f.to_local(f.origin)).is_none() {
            return Err(EngineError::Other(format!("{} cannot be edited with grips: its reference's scale is zero or not a number", handle.hex())));
        }
        let from = lift_grips(d, handle)
            .into_iter()
            .find(|(id, _, _)| *id == grip)
            .map(|(_, at, _)| at)
            .ok_or_else(|| EngineError::Other(format!("{} has no {} grip to move", handle.hex(), grip_name(grip))))?;
        let edit = LiftGripEdit { handle, grip, from, angle_only: false };
        let machine = crate::guard::Guarded::wrap(Box::new(edit));
        let st = self.state()?;
        let (before, selection_before) = (st.doc.clone(), st.selection.clone());
        self.running = Some(Running { id: GRIP.into(), machine, before, selection_before });
        self.pending_window = None;
        self.point_mods.clear();
        Ok(())
    }
}
