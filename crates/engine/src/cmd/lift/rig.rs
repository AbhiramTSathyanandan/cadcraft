//! `lift.rig`: rig a load to a crane in one step. Places rigging of the kind asked on the crane's
//! hook with its picks on the load's lugs (the spread taken from the load's picks; the legs, or a
//! spreader beam's top slings, at the default angle to the horizontal unless a length is given),
//! hangs the rigging from the hook and the load from the rigging: one undo step. Geometry only:
//! nothing about weight, capacity or tension is computed.

use cadcraft_doc::Handle;
use cadcraft_doc::lift::{LIFT_VERSION, LiftKind, LiftParams, RiggingKind, object_points, rigging_for_picks};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::attach::{Anchor, attach, hook_world, picked};
use super::{CommandSpec, WorldFrame, bad, lift_handle, note_short_legs, place};
use crate::{Accept, Input, Interactive, Prompt, Result, Session, Step};

const RIG: &str = "lift.rig";

/// The keywords of the rigging prompt and the kinds they choose, the default first.
const KINDS: [(&str, RiggingKind); 4] = [
    ("Two-leg", RiggingKind::Sling2Leg),
    ("Four-leg", RiggingKind::Sling4Leg),
    ("Spreader", RiggingKind::SpreaderBeam),
    ("Lifting", RiggingKind::LiftingBeam),
];

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(RIG, "Rig a load", run_rig)
            .params(
                "{crane: a crane, load: a load in the crane's view and space, kind?: sling2Leg|sling4Leg|spreaderBeam|liftingBeam \
             (default sling2Leg), legM?: the legs' (a spreader beam's top slings', a lifting beam's link's) length in metres} → \
             {rigging, load}. Places the rigging on the hook with its picks on the load's lugs (legs at 60° to the horizontal \
             unless legM is given), hangs it from the hook and the load from it, in one undo step. Geometry only",
            )
            .interactive(|_| Ok(Box::new(RigM::default()))),
    ]
}

fn handle_arg(s: &Session, p: &Value, key: &str) -> Result<Handle> {
    let v = p.get(key).filter(|v| !v.is_null()).ok_or_else(|| bad(RIG, format!("`{key}` is required")))?;
    lift_handle(RIG, s, &json!({ "handle": v }))
}

fn run_rig(s: &mut Session, p: &Value) -> Result<Value> {
    let crane = handle_arg(s, p, "crane")?;
    let load = handle_arg(s, p, "load")?;
    let kind = match p.get("kind") {
        None | Some(Value::Null) => RiggingKind::Sling2Leg,
        Some(v) => serde_json::from_value::<RiggingKind>(v.clone())
            .ok()
            .filter(|k| *k != RiggingKind::Shackle)
            .ok_or_else(|| bad(RIG, "`kind` must be sling2Leg, sling4Leg, spreaderBeam or liftingBeam"))?,
    };
    let leg = match p.get("legM") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|l| l.is_finite() && *l > 0.0).ok_or_else(|| bad(RIG, "`legM` must be a length in metres above 0"))?),
    };
    let rigging = rig(s, crane, load, kind, leg)?;
    Ok(json!({ "rigging": rigging.hex(), "load": load.hex() }))
}

/// The checks, then the rigging placed and both hung; returns the rigging. All or nothing: on an
/// error the drawing is put back as it was (a command's error is not undone for it).
fn rig(s: &mut Session, crane: Handle, load: Handle, kind: RiggingKind, leg: Option<f64>) -> Result<Handle> {
    let saved = s.state()?.doc.clone();
    let done = rig_steps(s, crane, load, kind, leg);
    match done {
        Ok(h) => {
            note_short_legs(s, h);
            Ok(h)
        }
        Err(e) => {
            s.state_mut()?.doc = saved;
            Err(e)
        }
    }
}

fn rig_steps(s: &mut Session, crane: Handle, load: Handle, kind: RiggingKind, leg: Option<f64>) -> Result<Handle> {
    let d = s.doc()?;
    let cp = d
        .lift_of(crane)
        .cloned()
        .filter(|p| matches!(p.kind, LiftKind::Crane(_)))
        .ok_or_else(|| bad(RIG, format!("{} is not a crane", crane.hex())))?;
    let lp =
        d.lift_of(load).cloned().filter(|p| matches!(p.kind, LiftKind::Load(_))).ok_or_else(|| bad(RIG, format!("{} is not a load", load.hex())))?;
    if cp.view != lp.view {
        return Err(bad(RIG, "the crane and the load are drawn in different views"));
    }
    if d.space_of(crane) != d.space_of(load) {
        return Err(bad(RIG, "the crane and the load are in different spaces"));
    }
    let hook = hook_world(d, crane).filter(|v| v.is_finite()).ok_or_else(|| bad(RIG, "the crane's hook is not a point in the drawing"))?;
    let frame = WorldFrame::of(d, load).ok_or_else(|| bad(RIG, "the load is not a block reference"))?;
    // The load's picks as the rigging, turned like the load, sees them: in metres, scaled as the
    // reference scales them.
    let picks: Vec<Vec2> =
        object_points(&lp).map(|o| o.picks).unwrap_or_default().into_iter().map(|q| Vec2::new(q.x * frame.scale.x, q.y * frame.scale.y)).collect();
    let r = rigging_for_picks(kind, lp.view, &picks, leg).ok_or_else(|| bad(RIG, "the load has no pick points to rig"))?;
    let params = LiftParams { version: LIFT_VERSION, view: cp.view, kind: LiftKind::Rigging(r) };
    let rotation = frame.rotation.to_degrees();
    if !rotation.is_finite() {
        return Err(bad(RIG, "the load's rotation is not a number"));
    }
    let rigging = place(s, params, hook, rotation)?;
    attach(s, rigging, crane, Some(Anchor::Hook))?;
    attach(s, load, rigging, Some(Anchor::Bottom))?;
    Ok(rigging)
}

fn is_kind(s: &Session, h: Handle, load: bool) -> bool {
    s.doc()
        .ok()
        .and_then(|d| d.lift_of(h))
        .is_some_and(|p| if load { matches!(p.kind, LiftKind::Load(_)) } else { matches!(p.kind, LiftKind::Crane(_)) })
}

#[derive(Default)]
struct RigM {
    crane: Option<Handle>,
    load: Option<Handle>,
}

impl RigM {
    fn finish(&self, s: &mut Session, kind: RiggingKind) -> Result<Step> {
        let (Some(crane), Some(load)) = (self.crane, self.load) else { return Ok(Step::Cancel) };
        match rig(s, crane, load, kind, None) {
            Ok(_) => Ok(Step::Done),
            Err(crate::EngineError::BadParams { msg, .. }) => {
                s.echo(msg);
                Ok(Step::Cancel)
            }
            Err(e) => Err(e),
        }
    }
}

impl Interactive for RigM {
    fn name(&self) -> &'static str {
        "LIFTRIG"
    }
    fn begin(&mut self, _s: &mut Session) -> Result<Step> {
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.crane, self.load) {
            (None, _) => Prompt::new("Select crane", Accept::POINT),
            (Some(_), None) => Prompt::new("Select load", Accept::POINT),
            _ => Prompt::new("Specify rigging", Accept::TEXT).kw(&KINDS.map(|(k, _)| k)).default(KINDS[0].0),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Cancel) {
            return Ok(Step::Cancel);
        }
        match (self.crane, self.load) {
            (None, _) => match picked(s, &i, |s, h| is_kind(s, h, false)) {
                Some(Some(h)) => self.crane = Some(h),
                Some(None) => s.echo("That is not a crane. Select crane"),
                None if matches!(i, Input::Enter) => return Ok(Step::Cancel),
                None => {}
            },
            (Some(_), None) => match picked(s, &i, |s, h| is_kind(s, h, true)) {
                Some(Some(h)) => self.load = Some(h),
                Some(None) => s.echo("That is not a load. Select load"),
                None if matches!(i, Input::Enter) => return Ok(Step::Cancel),
                None => {}
            },
            _ => {
                let chosen = match &i {
                    Input::Enter => Some(KINDS[0].1),
                    Input::Keyword(k) | Input::Text(k) => {
                        let word = self.prompt(s).match_keyword(k);
                        KINDS.iter().find(|(w, _)| word.as_deref() == Some(*w)).map(|(_, kind)| *kind)
                    }
                    _ => None,
                };
                match chosen {
                    Some(kind) => return self.finish(s, kind),
                    None => s.echo("Invalid option keyword."),
                }
            }
        }
        Ok(Step::Continue)
    }
}
