//! Hanging a load or rigging from a crane's hook: `lift.attach` and `lift.detach`, and the record
//! that keeps the link.
//!
//! The link lives on the hanging object's own reference as xdata of application `CRANEYE`:
//! `1000 LIFTATTACH`, `1005 <crane handle>`, `1005 <own handle>`, `1000 hook`, `1010/1020/1030
//! <offset of the hang point from the hook, drawing units, world>`. Xdata travels with the
//! object (a copy carries it, a DXF file keeps it), so the record also names the object it was
//! written on: a copy finds another handle there and is not attached (`follow`).

use cadcraft_doc::lift::{LiftKind, LiftParams, View, anchors};
use cadcraft_doc::{Common, Drawing, Entity, EntityKind, Handle, RawTag, set_xdata_app, xdata_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, WorldFrame, bad, lift_handle};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub(crate) const APP: &str = "CRANEYE";
const MARK: &str = "LIFTATTACH";
const ATTACH: &str = "lift.attach";
const DETACH: &str = "lift.detach";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Attachment {
    pub crane: Handle,
    pub own: Handle,
    /// The hanging object's hang point minus the hook, drawing units, world (zero as attached).
    /// The hang point, not the insertion point, so a load resized while it hangs stays on the hook.
    pub offset: Vec2,
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(ATTACH, "Attach to Hook", run_attach)
            .params(
                "{handle: a load or rigging lift object, to: a crane in the same space and view, anchor?: \"hook\"} → {handle, to}. Moves \
                 the object so it hangs from the hook (a load by its top centre in elevation, its centre in plan; rigging by its top); \
                 from then on it follows the hook",
            )
            .interactive(|_| Ok(Box::new(AttachM::default()))),
        CommandSpec::new(DETACH, "Detach from Hook", run_detach)
            .params("{handle} → {handle, detached}. The object stays where it is")
            .interactive(|_| Ok(Box::new(DetachM))),
    ]
}

/// Whether `e` carries a `CRANEYE` attachment record, readable or not.
pub(crate) fn has_record(e: &Entity) -> bool {
    xdata_of(&e.common.xdata, APP).is_some_and(|g| g.first().is_some_and(|t| t.code == 1000 && t.value == MARK))
}

/// The attachment `e` records, when its record reads whole.
pub(crate) fn attachment_of(e: &Entity) -> Option<Attachment> {
    let g = xdata_of(&e.common.xdata, APP)?;
    let [mark, crane, own, anchor, x, y, ..] = g else { return None };
    let num = |t: &RawTag| t.value.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    if mark.code != 1000 || mark.value != MARK || anchor.code != 1000 || anchor.value != "hook" || x.code != 1010 || y.code != 1020 {
        return None;
    }
    if crane.code != 1005 || own.code != 1005 {
        return None;
    }
    Some(Attachment { crane: Handle::parse_hex(crane.value.trim())?, own: Handle::parse_hex(own.value.trim())?, offset: Vec2::new(num(x)?, num(y)?) })
}

/// `e`'s properties with its `CRANEYE` record replaced by `a`, or removed (`None`). Other
/// applications' xdata is kept as it was.
pub(crate) fn with_attachment(e: &Entity, a: Option<Attachment>) -> Common {
    let mut common = e.common.clone();
    let groups = a.map(|a| {
        vec![
            RawTag { code: 1000, value: MARK.into() },
            RawTag { code: 1005, value: a.crane.hex() },
            RawTag { code: 1005, value: a.own.hex() },
            RawTag { code: 1000, value: "hook".into() },
            RawTag { code: 1010, value: format!("{}", a.offset.x) },
            RawTag { code: 1020, value: format!("{}", a.offset.y) },
            RawTag { code: 1030, value: "0".into() },
        ]
    });
    set_xdata_app(&mut common.xdata, APP, groups.as_deref());
    common
}

/// Where a lift object hangs from, in its own metres: a load's top centre in elevation and its
/// centre in plan, rigging's top (its origin). Cranes and site objects do not hang.
pub(crate) fn hang_point_local(p: &LiftParams) -> Option<Vec2> {
    match (&p.kind, p.view) {
        (LiftKind::Load(l), View::Elevation) => Some(Vec2::new(0.0, l.height_m)),
        (LiftKind::Load(_), View::Plan) | (LiftKind::Rigging(_), _) => Some(Vec2::ZERO),
        _ => None,
    }
}

/// The hook of crane `h`, in drawing coordinates; not finite when the reference is out of range.
/// `None` when `h` is not a crane.
pub(crate) fn hook_world(d: &Drawing, h: Handle) -> Option<Vec2> {
    let p = d.lift_of(h)?;
    if !matches!(p.kind, LiftKind::Crane(_)) {
        return None;
    }
    Some(WorldFrame::of(d, h)?.to_world(anchors(p).hook))
}

/// Where lift object `h` hangs from, in drawing coordinates; not finite when the reference is out
/// of range. `None` when it does not hang (a crane, a site object, not a lift object).
pub(crate) fn hang_world(d: &Drawing, h: Handle) -> Option<Vec2> {
    let local = hang_point_local(d.lift_of(h)?)?;
    Some(WorldFrame::of(d, h)?.to_world(local))
}

fn view_word(v: View) -> &'static str {
    if v == View::Plan { "a plan-view" } else { "an elevation-view" }
}

fn handle_arg(cmd: &str, s: &Session, p: &Value, key: &str) -> Result<Handle> {
    let v = p.get(key).filter(|v| !v.is_null()).ok_or_else(|| bad(cmd, format!("`{key}` is required")))?;
    lift_handle(cmd, s, &json!({ "handle": v }))
}

/// Hang `obj` from crane `crane`'s hook: checks, then the move and the record in one change.
fn attach(s: &mut Session, obj: Handle, crane: Handle) -> Result<()> {
    let d = s.doc()?;
    let op = d.lift_of(obj).cloned().ok_or_else(|| bad(ATTACH, format!("{} is not a lift object", obj.hex())))?;
    let hang = hang_point_local(&op).ok_or_else(|| bad(ATTACH, "only loads and rigging can hang from a hook"))?;
    let cp = d.lift_of(crane).cloned().ok_or_else(|| bad(ATTACH, format!("{} is not a crane", crane.hex())))?;
    if !matches!(cp.kind, LiftKind::Crane(_)) {
        return Err(bad(ATTACH, format!("{} is not a crane", crane.hex())));
    }
    if op.view != cp.view {
        let what = if matches!(op.kind, LiftKind::Load(_)) { "load" } else { "rigging" };
        return Err(bad(ATTACH, format!("{} {what} cannot hang from {} crane", view_word(op.view), view_word(cp.view))));
    }
    if d.space_of(obj) != d.space_of(crane) {
        return Err(bad(ATTACH, "they are in different spaces"));
    }
    let hook = hook_world(d, crane).filter(|v| v.is_finite()).ok_or_else(|| bad(ATTACH, "the crane's hook is not a point in the drawing"))?;
    let at = WorldFrame::of(d, obj)
        .map(|f| f.to_world(hang))
        .filter(|v| v.is_finite())
        .ok_or_else(|| bad(ATTACH, "the object's position is out of range"))?;
    let e = d.entity(obj).cloned().ok_or_else(|| EngineError::Other("the object is gone".into()))?;
    let EntityKind::Insert(ins) = &e.kind else { return Err(bad(ATTACH, "only loads and rigging can hang from a hook")) };
    let insert = Vec2::new(ins.insert.x, ins.insert.y) + (hook - at);
    if !insert.is_finite() {
        return Err(bad(ATTACH, "the object's position is out of range"));
    }
    // Hung with its hang point exactly on the hook.
    let common = with_attachment(&e, Some(Attachment { crane, own: obj, offset: Vec2::ZERO }));
    s.doc_mut()?.modify_entity(obj, |e| {
        e.common = common;
        if let EntityKind::Insert(i) = &mut e.kind {
            i.insert.x = insert.x;
            i.insert.y = insert.y;
        }
    })?;
    Ok(())
}

/// Remove `obj`'s attachment; whether it had one.
fn detach(s: &mut Session, obj: Handle) -> Result<bool> {
    let e = s.doc()?.entity(obj).cloned().ok_or_else(|| EngineError::Other(format!("there is no object {}", obj.hex())))?;
    if !has_record(&e) {
        return Ok(false);
    }
    let common = with_attachment(&e, None);
    s.doc_mut()?.modify_entity(obj, |e| e.common = common)?;
    Ok(true)
}

fn run_attach(s: &mut Session, p: &Value) -> Result<Value> {
    match p.get("anchor") {
        None | Some(Value::Null) => {}
        Some(Value::String(a)) if a == "hook" => {}
        Some(_) => return Err(bad(ATTACH, "only the hook can be attached to for now")),
    }
    let obj = handle_arg(ATTACH, s, p, "handle")?;
    let to = handle_arg(ATTACH, s, p, "to")?;
    attach(s, obj, to)?;
    Ok(json!({ "handle": obj.hex(), "to": to.hex() }))
}

fn run_detach(s: &mut Session, p: &Value) -> Result<Value> {
    let obj = handle_arg(DETACH, s, p, "handle")?;
    let detached = detach(s, obj)?;
    Ok(json!({ "handle": obj.hex(), "detached": detached }))
}

/// Whether `h` is a load or rigging that can hang.
fn hangs(s: &Session, h: Handle) -> bool {
    s.doc().ok().and_then(|d| d.lift_of(h)).and_then(hang_point_local).is_some()
}

fn is_crane(s: &Session, h: Handle) -> bool {
    s.doc().ok().and_then(|d| d.lift_of(h)).is_some_and(|p| matches!(p.kind, LiftKind::Crane(_)))
}

/// The first of a pick's objects that passes `ok`: a picked point, or picked handles.
fn picked(s: &Session, i: &Input, ok: impl Fn(&Session, Handle) -> bool) -> Option<Option<Handle>> {
    match i {
        Input::Point(p) if p.is_finite() => Some(crate::cmd::curves::pick_at(s, *p).filter(|h| ok(s, *h))),
        Input::Point(_) => Some(None),
        Input::Pick(hs) => Some(hs.iter().copied().find(|h| ok(s, *h))),
        _ => None,
    }
}

/// The one load or rigging selected, if exactly one object is selected and it is one.
fn selected_hanging(s: &Session) -> Option<Handle> {
    match s.selection().as_slice() {
        [h] if hangs(s, *h) => Some(*h),
        _ => None,
    }
}

#[derive(Default)]
struct AttachM {
    object: Option<Handle>,
}

impl Interactive for AttachM {
    fn name(&self) -> &'static str {
        "LIFTATTACH"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        self.object = selected_hanging(s);
        Ok(Step::Continue)
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        match self.object {
            None => Prompt::new("Select a load or rigging to attach", Accept::POINT),
            Some(_) => Prompt::new("Select the crane", Accept::POINT),
        }
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Enter | Input::Cancel) {
            return Ok(Step::Cancel);
        }
        match self.object {
            None => match picked(s, &i, hangs) {
                Some(Some(h)) => self.object = Some(h),
                Some(None) => s.echo("That is not a load or rigging. Select a load or rigging to attach"),
                None => {}
            },
            Some(obj) => match picked(s, &i, is_crane) {
                Some(Some(crane)) => match attach(s, obj, crane) {
                    Ok(()) => return Ok(Step::Done),
                    Err(EngineError::BadParams { msg, .. }) => s.echo(msg),
                    Err(e) => return Err(e),
                },
                Some(None) => s.echo("That is not a crane. Select the crane"),
                None => {}
            },
        }
        Ok(Step::Continue)
    }
}

struct DetachM;

impl Interactive for DetachM {
    fn name(&self) -> &'static str {
        "LIFTDETACH"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        match selected_hanging(s) {
            Some(h) => {
                if !detach(s, h)? {
                    s.echo("It is not attached to a crane.");
                }
                Ok(Step::Done)
            }
            None => Ok(Step::Continue),
        }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        Prompt::new("Select a load or rigging to detach", Accept::POINT)
    }
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        if matches!(i, Input::Enter | Input::Cancel) {
            return Ok(Step::Cancel);
        }
        match picked(s, &i, hangs) {
            Some(Some(h)) => {
                if !detach(s, h)? {
                    s.echo("It is not attached to a crane.");
                }
                Ok(Step::Done)
            }
            Some(None) => {
                s.echo("That is not a load or rigging. Select a load or rigging to detach");
                Ok(Step::Continue)
            }
            None => Ok(Step::Continue),
        }
    }
}
