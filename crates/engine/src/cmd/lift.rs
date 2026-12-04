//! Craneye CAD lift objects as commands: `lift.place`, `lift.set` and `lift.inspect`, the JSON
//! forms the command line, scripts, the control channel and the embedded web editor all reach.
//! A lift object is a block reference to an anonymous block regenerated from parameters kept on
//! the block (`cadcraft_doc::lift`).
//!
//! `params` is always the body of the object's kind in its saved form (camelCase fields, such as
//! `{"boom": {"angleDeg": 60}}`), plus `view`. It is partial: only the fields given change, the
//! rest keep their values (`lift.set`) or the type's defaults (`lift.place`), and the result is
//! clamped to what the type allows. A field that does not exist is an error naming it. What
//! `lift.inspect` returns as `params` can be sent back to `lift.set` whole or in part.
//!
//! Each tool button has a command of its own (`lift.place.<kind>`, [`place`]): `lift.place` with
//! its type filled in, and an interactive machine that asks for the view, point and rotation.

mod attach;
mod brand_mark;
mod dim;
pub(crate) mod follow;
mod grip;
mod parts;
mod place;
mod plan;

/// Whether `name` is a plain name for `lift.plan.export`'s outputs (what a coding agent is asked
/// about before the engine would refuse it).
pub(crate) fn plan_export_name_ok(name: &str) -> bool {
    plan::export_name_ok(name)
}
mod radius;
mod rig;
mod titleblock;
mod underlay;
mod zone;

pub use grip::lift_grips;

use cadcraft_doc::lift::{
    CraneDims, CraneParams, CraneType, DimField, JibKind, JibParams, LIFT_VERSION, LiftKind, LiftParams, LoadParams, LoadShape, RiggingKind,
    RiggingParams, SiteParams, SuperliftKind, SuperliftParams, View, anchors, clamped_dims, dim_limits, dim_range, dims_not_used, effective_dims,
    metres_scale,
};
use cadcraft_doc::{Drawing, EntityKind, Handle};
use cadcraft_geom::{Vec2, Vec3};
use serde_json::{Map, Value, json};

use super::{CommandSpec, bad, point_req};
use crate::{EngineError, Result, Session};

const PLACE: &str = "lift.place";
const SET: &str = "lift.set";
const INSPECT: &str = "lift.inspect";

/// Kinds that are not cranes, placed by name with `type`.
const OTHER_KINDS: [&str; 3] = ["load", "rigging", "site"];

pub fn specs() -> Vec<CommandSpec> {
    let mut v = vec![
        CommandSpec::new(PLACE, "Place Lift Object", run_place).params(
            "{type: a crane type (all_terrain, rough_terrain, truck_mounted, crawler_lattice, crawler_telescopic, wheeled_lattice, tower, mobile_tower, \
             mini_spider, pick_and_carry) or load|rigging|site, view: elevation|plan, at: [x, y] (drawing units), rotation?: degrees (default 0), \
             params?: the fields to change from the type's defaults, as lift.inspect returns them (lengths in metres, angles in degrees)} → {handle}. \
             A crane type is spelled exactly as listed, or in the camelCase form lift.inspect returns (allTerrain)",
        ),
        CommandSpec::new(SET, "Change Lift Object", run_set).params(
            "{handle, params: only the fields to change, as lift.inspect returns them (lengths in metres, angles in degrees; view and craneType may \
             change too, a new crane type starting from its own defaults; a crane's own dimensions under dims, such as {dims: {boomPivotHeightM: 3.1}}, \
             each one the type uses (lift.inspect's effectiveDims lists them), null to go back to the type's default)} → {handle}",
        ),
        CommandSpec::new(INSPECT, "Inspect Lift Object", run_inspect)
            .params(
                "{handle} → {handle, params (lengths in metres, angles in degrees; craneType in its camelCase form, such as allTerrain), anchors: {slewCentre, boomPivot, boomTip, jibTip, hook: [x, y] \
                 in drawing units and world coordinates (the reference's position, rotation and scale applied), radiusM, tailSwingM, rearReachM (the tail swing, or a superlift tray behind it when farther): metres}, attachedTo: the crane or rigging it hangs from (handle) or null, \
                 effectiveDims (cranes: every dimension the type uses, as drawn, metres), clamped (cranes: the dims given that are drawn at another value)}",
            )
            .noundo(),
    ];
    v.extend(place::specs());
    v.extend(parts::specs());
    v.extend(grip::specs());
    v.extend(radius::specs());
    v.extend(attach::specs());
    v.extend(rig::specs());
    v.extend(zone::specs());
    v.extend(dim::specs());
    v.extend(titleblock::specs());
    v.extend(underlay::specs());
    v.extend(plan::specs());
    v
}

/// At most this many characters of a name from the request are repeated in an error.
const SHOWN: usize = 60;

fn shown(s: &str) -> String {
    let mut out: String = s.chars().take(SHOWN).collect();
    if s.chars().nth(SHOWN).is_some() {
        out.push('…');
    }
    out
}

/// The snake_case name of a crane type (`all_terrain`), from its saved camelCase name.
fn snake_name(t: CraneType) -> String {
    let camel = camel_name(t);
    let mut out = String::with_capacity(camel.len() + 4);
    for c in camel.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// The saved camelCase name of a crane type (`allTerrain`), as `lift.inspect` returns it.
fn camel_name(t: CraneType) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// A crane type from its snake_case (`all_terrain`) or saved camelCase (`allTerrain`) name,
/// spelled exactly: no other spelling is a name.
fn crane_type(name: &str) -> Option<CraneType> {
    CraneType::ALL.into_iter().find(|t| snake_name(*t) == name || camel_name(*t) == name)
}

fn type_list() -> String {
    CraneType::ALL.into_iter().map(snake_name).chain(OTHER_KINDS.iter().map(|s| s.to_string())).collect::<Vec<_>>().join(", ")
}

fn crane_type_value(cmd: &str, v: &Value) -> Result<CraneType> {
    let name = v.as_str().ok_or_else(|| bad(cmd, format!("`craneType` must be a crane type name ({})", type_list())))?;
    crane_type(name).ok_or_else(|| bad(cmd, format!("unknown crane type `{}` (use one of {})", shown(name), type_list())))
}

fn view_value(cmd: &str, v: Option<&Value>) -> Result<View> {
    match v.and_then(Value::as_str) {
        Some(s) if s.eq_ignore_ascii_case("elevation") => Ok(View::Elevation),
        Some(s) if s.eq_ignore_ascii_case("plan") => Ok(View::Plan),
        _ => Err(bad(cmd, "`view` must be elevation or plan")),
    }
}

/// The default object of `type` in `view`. A load starts from the defaults of the shape `patch`
/// names (a vertical vessel starts tall), and rigging from those of its kind (a lifting beam's
/// link starts short), when it names one; the patch is applied after.
fn default_of(t: &str, view: View, patch: Option<&Value>) -> Result<LiftParams> {
    if let Some(ct) = crane_type(t) {
        return Ok(LiftParams::default_for(ct, view));
    }
    let shape = patch.and_then(|p| p.get("shape")).and_then(|v| serde_json::from_value::<LoadShape>(v.clone()).ok());
    let rig = patch.and_then(|p| p.get("kind")).and_then(|v| serde_json::from_value::<RiggingKind>(v.clone()).ok());
    let kind = match t {
        "load" => LiftKind::Load(shape.map_or_else(LoadParams::default, LoadParams::for_shape)),
        "rigging" => LiftKind::Rigging(rig.map_or_else(RiggingParams::default, RiggingParams::for_kind)),
        "site" => LiftKind::Site(SiteParams::default()),
        _ => return Err(bad(PLACE, format!("unknown type `{}` (use one of {})", shown(t), type_list()))),
    };
    Ok(LiftParams { version: LIFT_VERSION, view, kind })
}

/// What an optional field holds when it is set, to check the names of the fields a request
/// gives it while it is still empty.
fn optional_template(key: &str) -> Option<Value> {
    match key {
        "jib" => serde_json::to_value(JibParams { kind: JibKind::default(), length_m: 0.0, offset_deg: 0.0 }).ok(),
        "superlift" => serde_json::to_value(SuperliftParams { kind: SuperliftKind::default(), mast_m: 0.0, radius_m: 0.0 }).ok(),
        "dims" => serde_json::to_value(CraneDims::default()).ok(),
        _ => None,
    }
}

/// Deep-merge `patch` into the object `target`: only the fields given change. A field `target`
/// does not have is an error naming it (`path` is where `target` sits). Recursion follows
/// `target`, which is a few levels deep, so a deeply nested request stops at its first unknown
/// field.
fn merge_into(cmd: &str, target: &mut Map<String, Value>, patch: &Map<String, Value>, path: &str) -> Result<()> {
    for (k, v) in patch {
        let here = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
        let Some(slot) = target.get_mut(k) else {
            return Err(bad(cmd, format!("unknown field `{}` in `params`", shown(&here))));
        };
        match (slot, v) {
            (Value::Object(t), Value::Object(p)) => merge_into(cmd, t, p, &here)?,
            (Value::Object(_), v) if !v.is_null() => return Err(bad(cmd, format!("`{}` takes an object of fields", shown(&here)))),
            (slot @ Value::Null, Value::Object(p)) => {
                let Some(Value::Object(fields)) = optional_template(k) else {
                    return Err(bad(cmd, format!("`{}` takes a single value, not an object", shown(&here))));
                };
                if let Some(unknown) = p.keys().find(|f| !fields.contains_key(*f)) {
                    return Err(bad(cmd, format!("unknown field `{}` in `params`", shown(&format!("{here}.{unknown}")))));
                }
                *slot = Value::Object(p.clone());
            }
            (slot, v) => *slot = v.clone(),
        }
    }
    Ok(())
}

/// `current` with the partial `patch` applied, clamped. `view` sets the view; `craneType`, when
/// it names another type, starts from that type's defaults; the kind (`type`) cannot change.
fn merged(cmd: &str, current: &LiftParams, patch: &Value) -> Result<LiftParams> {
    let Value::Object(patch) = patch else {
        return Err(bad(cmd, "`params` must be an object of the fields to change"));
    };
    let mut patch = patch.clone();
    let view = match patch.remove("view") {
        None => current.view,
        Some(v) => view_value(cmd, Some(&v))?,
    };
    let mut kind = current.kind.clone();
    if let (LiftKind::Crane(c), Some(t)) = (&current.kind, patch.remove("craneType")) {
        let asked = crane_type_value(cmd, &t)?;
        if asked != c.crane_type {
            kind = LiftKind::Crane(CraneParams::default_for(asked));
        }
    }
    let Ok(Value::Object(mut body)) = serde_json::to_value(&kind) else {
        return Err(EngineError::Other("the lift object's parameters could not be read".into()));
    };
    if let Some(t) = patch.remove("type")
        && Some(&t) != body.get("type")
    {
        let now = body.get("type").and_then(Value::as_str).unwrap_or("lift object");
        return Err(bad(cmd, format!("a {now} cannot become another kind of lift object (`type`); place a new one")));
    }
    if let LiftKind::Crane(c) = &kind {
        body.entry("dims").or_insert(Value::Null);
        replaced_dims(c, &mut patch);
    }
    merge_into(cmd, &mut body, &patch, "")?;
    let kind: LiftKind = serde_json::from_value(Value::Object(body)).map_err(|e| bad(cmd, format!("`params`: {e}")))?;
    if let LiftKind::Crane(c) = &kind {
        dims_refusal(cmd, c)?;
    }
    Ok(LiftParams { version: LIFT_VERSION, view, kind }.clamped())
}

/// The fields a crane dimension stands for (`chassis.lengthM` for a carrier length), and the
/// dimensions that stand for each.
const STANDS_FOR: [(&str, &str, &[DimField]); 9] = [
    ("chassis", "lengthM", &[DimField::CarrierLength, DimField::BodyLength, DimField::TrackLength, DimField::FrontBody, DimField::RearBody]),
    ("chassis", "widthM", &[DimField::CarrierWidth]),
    ("chassis", "axles", &[DimField::Axles]),
    ("chassis", "trackGaugeM", &[DimField::TrackGauge]),
    ("chassis", "trackShoeM", &[DimField::TrackShoe]),
    ("chassis", "mastHeightM", &[DimField::MastHeight]),
    ("counterweight", "counterJibM", &[DimField::CounterJib]),
    ("superlift", "radiusM", &[DimField::SuperliftRadius]),
    ("superlift", "mastM", &[DimField::SuperliftMast]),
];

/// A size typed directly (`chassis.lengthM`) replaces the engineer's dimension that stood for it
/// (`dims.carrierLengthM`), unless the same request gives that dimension too: the dimension would
/// otherwise put the size back. A spider's track length is its own size and stays.
fn replaced_dims(c: &CraneParams, patch: &mut Map<String, Value>) {
    let Some(dims) = c.dims.as_deref() else { return };
    let spider = c.crane_type == CraneType::MiniSpider;
    let mut cleared = Vec::new();
    // Taking the superlift off takes its sizes with it.
    if patch.get("superlift").is_some_and(Value::is_null) {
        cleared.extend([DimField::SuperliftRadius, DimField::SuperliftMast].into_iter().filter(|f| dims.get(*f).is_some()).map(DimField::name));
    }
    for (group, key, fields) in STANDS_FOR {
        if patch.get(group).and_then(|g| g.get(key)).is_none() {
            continue;
        }
        for f in fields.iter().filter(|f| dims.get(**f).is_some() && !(spider && **f == DimField::TrackLength)) {
            let named = patch.get("dims").and_then(|d| d.get(f.name())).is_some();
            if !named {
                cleared.push(f.name());
            }
        }
    }
    if cleared.is_empty() {
        return;
    }
    if !patch.get("dims").is_some_and(Value::is_object) {
        patch.insert("dims".into(), Value::Object(Map::new()));
    }
    if let Some(Value::Object(d)) = patch.get_mut("dims") {
        for name in cleared {
            d.insert(name.into(), Value::Null);
        }
    }
}

/// Dimensions the crane cannot take, named: ones its type does not use, a front body without its
/// rear body (together they are the carrier length), a superlift size without a superlift.
fn dims_refusal(cmd: &str, c: &CraneParams) -> Result<()> {
    let Some(dims) = &c.dims else { return Ok(()) };
    let t = camel_name(c.crane_type);
    if let Some(f) = dims_not_used(c.crane_type, dims).first() {
        let uses: Vec<&str> = dim_limits(c.crane_type).iter().map(|(g, _)| g.name()).collect();
        return Err(bad(cmd, format!("`dims.{}` is not used by a {t} crane; it uses {}", f.name(), uses.join(", "))));
    }
    if dims.front_body_m.is_some() != dims.rear_body_m.is_some() {
        return Err(bad(cmd, "`dims.frontBodyM` and `dims.rearBodyM` are given together: together they are the carrier's length"));
    }
    if c.superlift.is_none()
        && let Some(f) = [DimField::SuperliftRadius, DimField::SuperliftMast].into_iter().find(|f| dims.get(*f).is_some())
    {
        return Err(bad(cmd, format!("`dims.{}` needs a superlift on the crane (`superlift`)", f.name())));
    }
    Ok(())
}

/// Say which of crane `h`'s own dimensions are drawn at another value than asked, and why: none
/// is moved silently.
pub(crate) fn note_clamped_dims(s: &mut Session, h: Handle) {
    let Some(LiftKind::Crane(c)) = s.doc().ok().and_then(|d| d.lift_of(h)).map(|p| p.kind.clone()) else { return };
    let t = camel_name(c.crane_type);
    for d in clamped_dims(&c) {
        let unit = match d.field.unit() {
            "" => String::new(),
            "deg" => "°".to_string(),
            u => format!(" {u}"),
        };
        let why = match dim_range(c.crane_type, d.field) {
            Some(r) if !(r.min..=r.max).contains(&d.asked) => {
                format!("outside the drawable range for a {t} crane ({}{unit} to {}{unit})", r.min, r.max)
            }
            _ => "further than the crane's own size allows".to_string(),
        };
        s.echo(format!("{}: `dims.{}` {}{unit} is {why}; drawn at {:.3}{unit}.", h.hex(), d.field.name(), d.asked, d.drawn));
    }
}

/// The lift object `handle` names: an error a user can act on when it is missing, is not a
/// handle, or names something that is not a lift object.
fn lift_handle(cmd: &str, s: &Session, p: &Value) -> Result<Handle> {
    let h = match p.get("handle") {
        None | Some(Value::Null) => return Err(bad(cmd, "`handle` (the lift object's handle, such as \"2A\") is required")),
        Some(Value::String(t)) => Handle::parse_hex(t).ok_or_else(|| bad(cmd, format!("`handle`: \"{}\" is not an object handle", shown(t))))?,
        Some(v) => v.as_u64().map(Handle).ok_or_else(|| bad(cmd, format!("`handle`: {} is not an object handle", shown(&v.to_string()))))?,
    };
    let d = s.doc()?;
    if d.lift_of(h).is_some() {
        return Ok(h);
    }
    let what = match d.entity(h) {
        None => "there is no object with that handle".to_string(),
        Some(e) if matches!(e.kind, EntityKind::Insert(_)) => "it is a block reference without lift parameters".to_string(),
        Some(e) => format!("it is a {}", e.kind.dxf_name()),
    };
    Err(EngineError::Other(format!("{} is not a lift object ({what})", h.hex())))
}

/// The farthest from the origin a lift object may be placed, in drawing units on either axis.
/// Beyond it the anchor points stop being exact and, far enough out, stop being numbers. The
/// same size the engine holds a thickness and a view height to.
const MAX_COORD: f64 = 1e12;

fn run_place(s: &mut Session, p: &Value) -> Result<Value> {
    let t = p.get("type").and_then(Value::as_str).ok_or_else(|| bad(PLACE, format!("`type` is required: one of {}", type_list())))?;
    let view = view_value(PLACE, p.get("view"))?;
    let at = point_req(PLACE, p, "at")?;
    let rotation = match p.get("rotation") {
        None | Some(Value::Null) => 0.0,
        Some(v) => v.as_f64().filter(|r| r.is_finite()).ok_or_else(|| bad(PLACE, "`rotation` must be a number of degrees"))?,
    };
    let base = default_of(t, view, p.get("params"))?;
    let params = match p.get("params") {
        None | Some(Value::Null) => base,
        Some(patch) => {
            if let (LiftKind::Crane(c), Some(ct)) = (&base.kind, patch.get("craneType"))
                && crane_type_value(PLACE, ct)? != c.crane_type
            {
                return Err(bad(PLACE, "`params.craneType` names another type than `type`"));
            }
            if let Some(v) = patch.get("view")
                && view_value(PLACE, Some(v))? != view
            {
                return Err(bad(PLACE, "`params.view` names another view than `view`"));
            }
            merged(PLACE, &base, patch)?
        }
    };
    let h = place(s, params, at, rotation)?;
    note_short_legs(s, h);
    note_clamped_dims(s, h);
    Ok(json!({ "handle": h.hex() }))
}

/// Place lift object `base` (clamped) at `at`, turned `rotation_deg` degrees: a new reference
/// where any other new object goes (the current space, layer and properties). `at` must be within
/// [`MAX_COORD`] of the origin and the rotation a number.
pub(crate) fn place(s: &mut Session, base: LiftParams, at: Vec2, rotation_deg: f64) -> Result<Handle> {
    if !(at.x.is_finite() && at.y.is_finite()) || at.x.abs() > MAX_COORD || at.y.abs() > MAX_COORD {
        return Err(bad(PLACE, "`at` is out of range (each coordinate from -1e12 to 1e12)"));
    }
    if !rotation_deg.is_finite() {
        return Err(bad(PLACE, "`rotation` must be a number of degrees"));
    }
    // The document places the reference in model space on layer 0; it goes where any other new
    // object goes (the current space, layer and properties) as it is added.
    let d = s.doc_mut()?;
    let placed = d.place_lift(base, Vec3::new(at.x, at.y, 0.0), rotation_deg.rem_euclid(360.0).to_radians());
    let reference = d.remove_entity(placed).ok_or_else(|| EngineError::Other("the lift object could not be placed".into()))?;
    s.add_entity(reference.kind.clone())
}

/// How a lift object's own coordinates (metres, from its block's base point) map to the drawing:
/// the reference's position, rotation and scale, and the drawing units per metre.
pub(crate) struct WorldFrame {
    pub origin: Vec2,
    /// Radians.
    pub rotation: f64,
    pub scale: Vec2,
    /// Drawing units per metre ([`metres_scale`] of the drawing's `INSUNITS`).
    pub k: f64,
    /// The block's base point, in drawing units (zero as placed; a file may give another).
    pub base: Vec2,
}

impl WorldFrame {
    /// The frame of lift object `reference`; `None` when it is not a block reference.
    pub(crate) fn of(d: &Drawing, reference: Handle) -> Option<WorldFrame> {
        let EntityKind::Insert(i) = &d.entity(reference)?.kind else { return None };
        let base = d.block(&i.block).map_or(Vec3::ZERO, |b| b.base);
        Some(WorldFrame {
            origin: Vec2::new(i.insert.x, i.insert.y),
            rotation: i.rotation,
            scale: Vec2::new(i.scale.x, i.scale.y),
            k: metres_scale(d.header.i64("INSUNITS", 0)),
            base: Vec2::new(base.x, base.y),
        })
    }

    /// A point in the object's own metres, in drawing coordinates. Not finite when the reference
    /// is moved or scaled beyond what a number holds.
    pub(crate) fn to_world(&self, local_m: Vec2) -> Vec2 {
        let (cos, sin) = (self.rotation.cos(), self.rotation.sin());
        let (x, y) = ((local_m.x * self.k - self.base.x) * self.scale.x, (local_m.y * self.k - self.base.y) * self.scale.y);
        Vec2::new(self.origin.x + x * cos - y * sin, self.origin.y + x * sin + y * cos)
    }

    /// A drawing point in the object's own metres: [`WorldFrame::to_world`] undone. `None` when
    /// a scale factor is 0 or not finite, or the answer is not a finite point.
    pub(crate) fn to_local(&self, world: Vec2) -> Option<Vec2> {
        let ok = |v: f64| v.is_finite() && v != 0.0;
        if !(ok(self.scale.x) && ok(self.scale.y) && ok(self.k)) {
            return None;
        }
        let (cos, sin) = (self.rotation.cos(), self.rotation.sin());
        let (dx, dy) = (world.x - self.origin.x, world.y - self.origin.y);
        let (x, y) = (dx * cos + dy * sin, -dx * sin + dy * cos);
        let local = Vec2::new((x / self.scale.x + self.base.x) / self.k, (y / self.scale.y + self.base.y) / self.k);
        local.is_finite().then_some(local)
    }
}

fn run_set(s: &mut Session, p: &Value) -> Result<Value> {
    let h = lift_handle(SET, s, p)?;
    let patch = p.get("params").filter(|v| !v.is_null()).ok_or_else(|| bad(SET, "`params` (the fields to change) is required"))?;
    set(s, h, patch)?;
    note_short_legs(s, h);
    note_clamped_dims(s, h);
    Ok(json!({ "handle": h.hex() }))
}

/// Say so when rigging `h`'s legs are too short to reach its picks: they are drawn flat, longer
/// than they are, and the user should know the drawing is not what was asked for.
pub(crate) fn note_short_legs(s: &mut Session, h: Handle) {
    let short = s.doc().ok().and_then(|d| d.lift_of(h)).and_then(|p| match &p.kind {
        LiftKind::Rigging(r) => cadcraft_doc::lift::short_legs(r, p.view),
        _ => None,
    });
    if let Some((leg, reach)) = short {
        s.echo(format!(
            "{}: the legs ({leg:.2} m) are shorter than the {reach:.2} m they must reach out to the picks; they are drawn flat. Lengthen them or narrow the spread.",
            h.hex()
        ));
    }
}

/// Apply the partial `patch` (the form `lift.set` takes) to lift object `h`, clamped, and redraw
/// it when anything changed: what `lift.set` does, for the other lift commands. Returns whether
/// the parameters changed (an unchanged object is left alone, so no undo step is recorded).
pub(crate) fn set(s: &mut Session, h: Handle, patch: &Value) -> Result<bool> {
    let current = s.doc()?.lift_of(h).cloned().ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let next = merged(SET, &current, patch)?;
    if next == current {
        return Ok(false);
    }
    let dropped = dropped_dims(&current, &next, patch);
    s.doc_mut()?.set_lift(h, next).map_err(|e| EngineError::Other(e.to_string()))?;
    for (name, why) in dropped {
        s.echo(format!("{}: `dims.{name}` dropped: {why}.", h.hex()));
    }
    Ok(true)
}

/// The engineer's dimensions `before` had and `after` has not, each with the reason, unless the
/// request itself cleared it (`dims.<name>: null`): an edit never drops one without saying so.
fn dropped_dims(before: &LiftParams, after: &LiftParams, patch: &Value) -> Vec<(&'static str, String)> {
    let (LiftKind::Crane(b), LiftKind::Crane(a)) = (&before.kind, &after.kind) else { return Vec::new() };
    let Some(was) = b.dims.as_deref() else { return Vec::new() };
    let now = a.dims.as_deref().copied().unwrap_or_default();
    let asked_null = |name: &str| patch.get("dims").and_then(|d| d.get(name)).is_some_and(Value::is_null);
    let mut out = Vec::new();
    for (f, _) in was.given() {
        if now.get(f).is_some() || asked_null(f.name()) {
            continue;
        }
        let why = if a.crane_type != b.crane_type {
            format!("the crane is now a {} and starts from that type's own shape", camel_name(a.crane_type))
        } else if matches!(f, DimField::SuperliftRadius | DimField::SuperliftMast) && a.superlift.is_none() {
            "taken off with the superlift".to_string()
        } else if let Some((group, key, _)) =
            STANDS_FOR.iter().find(|(g, k, fields)| fields.contains(&f) && patch.get(*g).and_then(|x| x.get(*k)).is_some())
        {
            format!("replaced by `{group}.{key}`")
        } else {
            format!("not used by a {} crane", camel_name(a.crane_type))
        };
        out.push((f.name(), why));
    }
    out
}

/// Why the block of lift object `name` cannot be edited as a block (BEDIT, REFEDIT): it is
/// regenerated from its parameters, so an edit there would be lost.
pub(crate) fn edit_refusal(name: &str) -> String {
    format!(
        "\"{name}\" is a Craneye lift object; change it with its grips, the Lift section of Properties or lift.set. EXPLODE turns it into plain lines you can edit."
    )
}

/// `p` in the form `params` takes: the kind's fields plus `view`.
fn params_value(p: &LiftParams) -> Value {
    let mut body = match serde_json::to_value(&p.kind) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    };
    body.insert("view".into(), json!(if p.view == View::Plan { "plan" } else { "elevation" }));
    Value::Object(body)
}

fn run_inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let h = lift_handle(INSPECT, s, p)?;
    let d = s.doc()?;
    let lp = d.lift_of(h).ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let frame = WorldFrame::of(d, h).ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    // A reference moved or scaled beyond what a number holds has no anchor points to report:
    // say so instead of answering with values that are not numbers.
    let world = |v: Vec2| -> Result<Value> {
        let w = frame.to_world(v);
        if w.x.is_finite() && w.y.is_finite() {
            Ok(json!([w.x, w.y]))
        } else {
            Err(EngineError::Other(format!("{} is too far from the origin or too large for its anchor points to be worked out", h.hex())))
        }
    };
    let a = anchors(lp);
    let attached = d.entity(h).and_then(|e| attach::attachment_of(e)).filter(|at| at.own == h).map(|at| at.to.hex());
    let (effective, clamped) = match &lp.kind {
        LiftKind::Crane(c) => (
            Value::Object(effective_dims(c).into_iter().map(|(f, v)| (f.name().to_string(), json!(v))).collect()),
            json!(clamped_dims(c).iter().map(|d| d.field.name()).collect::<Vec<_>>()),
        ),
        _ => (Value::Null, Value::Null),
    };
    Ok(json!({
        "handle": h.hex(),
        "params": params_value(lp),
        "attachedTo": attached,
        "effectiveDims": effective,
        "clamped": clamped,
        "anchors": {
            "slewCentre": world(a.slew_centre)?,
            "boomPivot": world(a.boom_pivot)?,
            "boomTip": world(a.boom_tip)?,
            "jibTip": world(a.jib_tip)?,
            "hook": world(a.hook)?,
            "radiusM": a.radius_m,
            "tailSwingM": a.tail_swing_m,
            "rearReachM": a.rear_reach_m,
        },
    }))
}
