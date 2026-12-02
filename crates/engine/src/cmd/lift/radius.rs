//! `lift.radius`: set a crane's hook radius: by moving the trolley on a tower or mobile tower,
//! otherwise by solving its boom angle for the boom length, jib and chassis it has. Geometry only:
//! nothing here knows what the crane can lift at that radius.

use cadcraft_doc::lift::grips::set_radius;
use cadcraft_doc::lift::{LiftKind, anchors};
use serde_json::{Value, json};

use super::{CommandSpec, bad, lift_handle, set};
use crate::{EngineError, Result, Session};

const RADIUS: &str = "lift.radius";

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new(RADIUS, "Set Lift Radius", run_radius).params(
        "{handle, radiusM: number (metres, from the slew centre to the hook)} → {handle, angleDeg, trolleyM, radiusM}. Moves the trolley \
         on a tower or mobile tower; otherwise solves the boom angle for the current boom length and jib. Refused with the reachable \
         range when the radius is out of reach",
    )]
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
    let next = set_radius(&lp, radius).map_err(|reach| bad(RADIUS, reach.message(radius, c.boom.length_m)))?;
    let LiftKind::Crane(n) = &next.kind else {
        return Err(bad(RADIUS, format!("{} is not a crane", h.hex())));
    };
    set(s, h, &json!({ "boom": { "angleDeg": n.boom.angle_deg, "trolleyM": n.boom.trolley_m } }))?;
    let now = s.doc()?.lift_of(h).cloned().ok_or_else(|| EngineError::Other(format!("{} is not a lift object", h.hex())))?;
    let (angle, trolley) = match &now.kind {
        LiftKind::Crane(c) => (c.boom.angle_deg, c.boom.trolley_m),
        _ => (n.boom.angle_deg, n.boom.trolley_m),
    };
    Ok(json!({ "handle": h.hex(), "angleDeg": angle, "trolleyM": trolley, "radiusM": anchors(&now).radius_m }))
}
