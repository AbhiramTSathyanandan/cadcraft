//! Hanging a load or rigging from a crane's hook, and a load from rigging: `lift.attach` and
//! `lift.detach`, and the record that keeps the link.
//!
//! The link lives on the hanging object's own reference as xdata of application `CRANEYE`:
//! `1000 LIFTATTACH`, `1005 <holder handle>`, `1005 <own handle>`, `1000 hook|bottom`,
//! `1010/1020/1030 <offset of the hang point from the holder's point, drawing units, world>`.
//! `hook`: the holder is a crane and the object (a load or rigging) hangs from its hook by its top.
//! `bottom` (Phase 5): the holder is rigging that itself hangs from a crane's hook, and the object
//! is a load hanging by its pick points from the rigging's picks. So a chain is at most crane hook
//! → rigging → load. Phase 3 wrote only `hook` records, which read unchanged. An editor from before
//! Phase 5 cannot read a `bottom` record and strips it without a word on its first command: the
//! load stays where it is, un-hung (accepted). Xdata travels with the object (a copy carries it, a
//! DXF file keeps it), so the record also names the object it was written on: a copy finds another
//! handle there and is not attached (`follow`).

use cadcraft_doc::lift::{LiftKind, LiftParams, View, anchors, object_points};
use cadcraft_doc::{Common, Drawing, Entity, EntityKind, Handle, RawTag, set_xdata_app, xdata_of};
use cadcraft_geom::Vec2;
use serde_json::{Value, json};

use super::{CommandSpec, WorldFrame, bad, lift_handle};
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

pub(crate) const APP: &str = "CRANEYE";
const MARK: &str = "LIFTATTACH";
const ATTACH: &str = "lift.attach";
const DETACH: &str = "lift.detach";

/// What an object hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    /// A crane's hook.
    Hook,
    /// Rigging's bottom: the centre of its picks.
    Bottom,
}

impl Anchor {
    fn word(self) -> &'static str {
        match self {
            Anchor::Hook => "hook",
            Anchor::Bottom => "bottom",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Attachment {
    /// The crane (hook) or the rigging (bottom) it hangs from.
    pub to: Handle,
    pub own: Handle,
    pub anchor: Anchor,
    /// The hanging object's hang point minus the holder's point, drawing units, world (zero as
    /// attached). The hang point, not the insertion point, so a load resized while it hangs stays
    /// on the hook.
    pub offset: Vec2,
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(ATTACH, "Attach to Hook", run_attach)
            .params(
                "{handle: a load or rigging lift object, to: a crane, or rigging that hangs from a crane, in the same space and view, \
                 anchor?: \"hook\" (to a crane) | \"bottom\" (to rigging; only a load)} → {handle, to}. Moves the object so it hangs \
                 from the hook (a load by its top centre in elevation, its centre in plan; rigging by its top), or a load from the \
                 rigging's bottom by its pick points; from then on it follows. Refused: rigging under rigging, anything under a load, \
                 a second load on one rigging, rigging not on a hook",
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
    let [mark, to, own, anchor, x, y, ..] = g else { return None };
    let num = |t: &RawTag| t.value.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    let anchor = match (anchor.code, anchor.value.as_str()) {
        (1000, "hook") => Anchor::Hook,
        (1000, "bottom") => Anchor::Bottom,
        _ => return None,
    };
    if mark.code != 1000 || mark.value != MARK || x.code != 1010 || y.code != 1020 {
        return None;
    }
    if to.code != 1005 || own.code != 1005 {
        return None;
    }
    Some(Attachment {
        to: Handle::parse_hex(to.value.trim())?,
        own: Handle::parse_hex(own.value.trim())?,
        anchor,
        offset: Vec2::new(num(x)?, num(y)?),
    })
}

/// `e`'s properties with its `CRANEYE` record replaced by `a`, or removed (`None`). Other
/// applications' xdata is kept as it was.
pub(crate) fn with_attachment(e: &Entity, a: Option<Attachment>) -> Common {
    let mut common = e.common.clone();
    let groups = a.map(|a| {
        vec![
            RawTag { code: 1000, value: MARK.into() },
            RawTag { code: 1005, value: a.to.hex() },
            RawTag { code: 1005, value: a.own.hex() },
            RawTag { code: 1000, value: a.anchor.word().into() },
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
    object_points(p).map(|o| o.top)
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

/// Where a lift object hangs by from `anchor`, in its own metres: from a hook, as
/// [`hang_point_local`]; from rigging's bottom, a load's picks' centre (its top when it has none).
pub(crate) fn hang_point_for(p: &LiftParams, anchor: Anchor) -> Option<Vec2> {
    let o = object_points(p)?;
    match anchor {
        Anchor::Hook => Some(o.top),
        Anchor::Bottom if o.picks.is_empty() => Some(o.top),
        Anchor::Bottom => Some(o.picks.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / o.picks.len() as f64)),
    }
}

/// Where lift object `h` hangs by from `anchor`, in drawing coordinates; not finite when the
/// reference is out of range. `None` when it does not hang (a crane, a site object, not a lift
/// object).
pub(crate) fn hang_world(d: &Drawing, h: Handle, anchor: Anchor) -> Option<Vec2> {
    let local = hang_point_for(d.lift_of(h)?, anchor)?;
    Some(WorldFrame::of(d, h)?.to_world(local))
}

/// The bottom of rigging `h` (the centre of its picks), in drawing coordinates; `None` when `h`
/// is not rigging.
pub(crate) fn rigging_bottom_world(d: &Drawing, h: Handle) -> Option<Vec2> {
    let p = d.lift_of(h)?;
    if !matches!(p.kind, LiftKind::Rigging(_)) {
        return None;
    }
    Some(WorldFrame::of(d, h)?.to_world(object_points(p)?.bottom))
}

/// The crane rigging `h` hangs from by a readable record of its own, when the crane is there.
pub(crate) fn rigging_crane(d: &Drawing, h: Handle) -> Option<Handle> {
    let a = attachment_of(d.entity(h)?).filter(|a| a.own == h && a.anchor == Anchor::Hook)?;
    d.lift_of(a.to).is_some_and(|p| matches!(p.kind, LiftKind::Crane(_))).then_some(a.to)
}

/// The objects hanging from rigging `h` by records of their own (in model space and the layouts).
fn carried_by(d: &Drawing, h: Handle) -> Vec<Handle> {
    let stores = std::iter::once(&d.model).chain(d.layouts.iter().map(|l| &l.entities));
    stores
        .flat_map(|s| s.iter())
        .filter_map(|e| attachment_of(e).filter(|a| a.own == e.handle && a.to == h && a.anchor == Anchor::Bottom).map(|_| e.handle))
        .collect()
}

fn view_word(v: View) -> &'static str {
    if v == View::Plan { "a plan-view" } else { "an elevation-view" }
}

fn handle_arg(cmd: &str, s: &Session, p: &Value, key: &str) -> Result<Handle> {
    let v = p.get(key).filter(|v| !v.is_null()).ok_or_else(|| bad(cmd, format!("`{key}` is required")))?;
    lift_handle(cmd, s, &json!({ "handle": v }))
}

/// What kind of lift object `p` is, in words.
fn what(p: &LiftParams) -> &'static str {
    match p.kind {
        LiftKind::Load(_) => "load",
        LiftKind::Rigging(_) => "rigging",
        LiftKind::Crane(_) => "crane",
        LiftKind::Site(_) => "site object",
    }
}

/// Hang `obj` from `to`: a crane's hook, or the bottom of rigging on a hook (only a load). `asked`
/// is the anchor the request named, if any. Checks, then the move and the record in one change.
pub(crate) fn attach(s: &mut Session, obj: Handle, to: Handle, asked: Option<Anchor>) -> Result<()> {
    let d = s.doc()?;
    let op = d.lift_of(obj).cloned().ok_or_else(|| bad(ATTACH, format!("{} is not a lift object", obj.hex())))?;
    if hang_point_local(&op).is_none() {
        return Err(bad(ATTACH, "only loads and rigging can hang from a hook"));
    }
    if obj == to {
        return Err(bad(ATTACH, "an object cannot hang from itself"));
    }
    let tp = d.lift_of(to).cloned().ok_or_else(|| bad(ATTACH, format!("{} is not a crane or rigging", to.hex())))?;
    let anchor = match (&tp.kind, &op.kind) {
        (LiftKind::Crane(_), _) => Anchor::Hook,
        (LiftKind::Rigging(_), LiftKind::Rigging(_)) => return Err(bad(ATTACH, "rigging cannot hang from rigging")),
        (LiftKind::Rigging(_), _) => Anchor::Bottom,
        (LiftKind::Load(_), _) => return Err(bad(ATTACH, "a load cannot carry anything; hang it from rigging or a hook")),
        (LiftKind::Site(_), _) => return Err(bad(ATTACH, format!("{} is not a crane or rigging", to.hex()))),
    };
    match (asked, anchor) {
        (Some(Anchor::Bottom), Anchor::Hook) => return Err(bad(ATTACH, "a crane holds by its hook (`anchor: \"hook\"`)")),
        (Some(Anchor::Hook), Anchor::Bottom) => return Err(bad(ATTACH, "rigging holds a load by its bottom (`anchor: \"bottom\"`)")),
        _ => {}
    }
    if op.view != tp.view {
        return Err(bad(ATTACH, format!("{} {} cannot hang from {} {}", view_word(op.view), what(&op), view_word(tp.view), what(&tp))));
    }
    if d.space_of(obj) != d.space_of(to) {
        return Err(bad(ATTACH, "they are in different spaces"));
    }
    let held = match anchor {
        Anchor::Hook => hook_world(d, to),
        Anchor::Bottom => {
            if rigging_crane(d, to).is_none() {
                return Err(bad(ATTACH, "hang the rigging from a crane first"));
            }
            if let Some(other) = carried_by(d, to).into_iter().find(|h| *h != obj) {
                return Err(bad(ATTACH, format!("the rigging already carries {}", other.hex())));
            }
            rigging_bottom_world(d, to)
        }
    };
    let held = held.filter(|v| v.is_finite()).ok_or_else(|| bad(ATTACH, "the point it would hang from is not a point in the drawing"))?;
    let at = hang_world(d, obj, anchor).filter(|v| v.is_finite()).ok_or_else(|| bad(ATTACH, "the object's position is out of range"))?;
    let e = d.entity(obj).cloned().ok_or_else(|| EngineError::Other("the object is gone".into()))?;
    let EntityKind::Insert(ins) = &e.kind else { return Err(bad(ATTACH, "only loads and rigging can hang from a hook")) };
    let insert = Vec2::new(ins.insert.x, ins.insert.y) + (held - at);
    if !insert.is_finite() {
        return Err(bad(ATTACH, "the object's position is out of range"));
    }
    // Hung with its hang point exactly on the holder's point.
    let common = with_attachment(&e, Some(Attachment { to, own: obj, anchor, offset: Vec2::ZERO }));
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
    let asked = match p.get("anchor") {
        None | Some(Value::Null) => None,
        Some(Value::String(a)) if a == "hook" => Some(Anchor::Hook),
        Some(Value::String(a)) if a == "bottom" => Some(Anchor::Bottom),
        Some(_) => return Err(bad(ATTACH, "`anchor` must be \"hook\" or \"bottom\"")),
    };
    let obj = handle_arg(ATTACH, s, p, "handle")?;
    let to = handle_arg(ATTACH, s, p, "to")?;
    attach(s, obj, to, asked)?;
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
pub(crate) fn picked(s: &Session, i: &Input, ok: impl Fn(&Session, Handle) -> bool) -> Option<Option<Handle>> {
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
                Some(Some(crane)) => match attach(s, obj, crane, Some(Anchor::Hook)) {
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
