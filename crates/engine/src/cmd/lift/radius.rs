//! `lift.radius`: set a crane's hook radius by solving its boom angle for the boom length, jib
//! and chassis it has. Geometry only: nothing here knows what the crane can lift at that radius.

use cadcraft_doc::lift::grips::angle_for_radius;
use cadcraft_doc::lift::{CraneType, LiftKind, anchors};
use serde_json::{Value, json};

use super::{CommandSpec, bad, lift_handle, set};
use crate::{EngineError, Result, Session};

const RADIUS: &str = "lift.radius";

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(RADIUS, "Set Lift Radius", run_radius).params(
        "{handle, radiusM: number (metres, from the slew centre to the hook)} → {handle, angleDeg, radiusM}. Solves the boom angle for the \
         current boom length and jib; refused with the reachable range when the radius is out of reach",
    )]
}

/// What sets the radius of a crane whose boom angle cannot change.
fn set_by(t: CraneType) -> &'static str {
    match t {
        CraneType::Tower => "a tower crane is fixed; its radius is set by the trolley position (boom.trolleyM)",
        // No other type has a fixed boom angle today (a mobile tower luffs 0° to 30°, so its radius
        // is solved like any other); a type given one later gets this.
        _ => "this crane is fixed; its radius follows from its boom length and jib",
    }
}

fn run_radius(s: &mut Session, p: &Value) -> Result<Value> {
    let h = lift_handle(RADIUS, s, p)?;
    let radius = p
        .get("radiusM")
        .and_then(Value::as_f64)
        .filter(|r| r.is_finite() && *r > 0.0)
        .ok_or_else(|| bad(RADIUS, "radiusM must be a positive number of metres"))?;
    let lp = s.doc()?.lift_of(h).cloned().ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let LiftKind::Crane(c) = &lp.kind else {
        return Err(bad(RADIUS, format!("{} is not a crane", h.hex())));
    };
    let angle = match angle_for_radius(c, radius) {
        Ok(a) => a,
        Err(reach) if reach.fixed_angle => return Err(bad(RADIUS, format!("The boom angle of {}.", set_by(c.crane_type)))),
        Err(reach) => return Err(bad(RADIUS, reach.message(radius, c.boom.length_m))),
    };
    set(s, h, &json!({ "boom": { "angleDeg": angle } }))?;
    let now = s.doc()?.lift_of(h).cloned().ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let angle_now = match &now.kind {
        LiftKind::Crane(c) => c.boom.angle_deg,
        _ => angle,
    };
    Ok(json!({ "handle": h.hex(), "angleDeg": angle_now, "radiusM": anchors(&now).radius_m }))
}
