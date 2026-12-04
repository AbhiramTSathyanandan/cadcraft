//! `lift.plan.read`: the plan kept in the drawing, and what the drawing has now.
//!
//! Reading changes nothing: the file kept in the drawing is the engineer's and is never
//! rewritten from the geometry. Where a person has dragged or edited a crane by hand since the
//! draw, the pose numbers the file gives and the drawing now has are set side by side, for the
//! agent (or person) to decide which stands.

use cadcraft_doc::lift::{LiftKind, View, anchors, effective_dims};
use cadcraft_liftplan::checks::{angles_differ, lengths_differ};
use cadcraft_liftplan::{DISCLAIMER, LiftPlan};
use serde_json::{Map, Value, json};

use super::{READ, plan_id_arg, store};
use crate::cmd::bad;
use crate::{Result, Session};

pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let id = plan_id_arg(READ, s, p)?;
    let d = s.doc()?;
    let text =
        store::stored(d, &id, store::DATA).ok_or_else(|| bad(READ, format!("the plan \"{id}\" is not kept in this drawing; draw it again")))?;
    let plan_value: Value = serde_json::from_str(&text).map_err(|e| bad(READ, format!("the kept plan could not be read: {e}")))?;
    let plan: LiftPlan = cadcraft_liftplan::parse(text.as_bytes()).map_err(|_| bad(READ, "the kept plan is not a valid lift plan any more"))?;

    let mut drawn: Map<String, Value> = Map::new();
    let mut changed: Vec<Value> = Vec::new();
    let mut by_hand: Vec<Value> = Vec::new();
    for e in store::entities(d) {
        let Some((plan_id, role, print)) = store::tag_of(e) else { continue };
        if plan_id != id || role == "data" {
            continue;
        }
        let pointer = store::pointer_of(e).unwrap_or_default().to_string();
        let edited = print != store::fingerprint(d, e);
        if edited {
            by_hand.push(json!({ "handle": e.handle.hex(), "role": role, "pointer": pointer }));
        }
        if role != "crane" {
            continue;
        }
        let Some([_, ji, _, mi]) = pointer.strip_prefix('/').map(|r| r.split('/').collect::<Vec<_>>()).and_then(|v| <[&str; 4]>::try_from(v).ok())
        else {
            continue;
        };
        let (Ok(j), Ok(m)) = (ji.parse::<usize>(), mi.parse::<usize>()) else { continue };
        let Some(stage) = plan.stages.get(j) else { continue };
        let Some(sc) = stage.cranes.get(m) else { continue };
        let Some(lp) = d.lift_of(e.handle) else { continue };
        let LiftKind::Crane(c) = &lp.kind else { continue };
        let a = anchors(lp);
        let entry = drawn.entry(sc.crane.clone()).or_insert_with(|| json!({})).as_object_mut();
        let Some(entry) = entry else { continue };
        let stage_entry = entry.entry(stage.id.clone()).or_insert_with(|| json!({})).as_object_mut();
        let Some(stage_entry) = stage_entry else { continue };
        stage_entry
            .insert("effectiveDims".into(), Value::Object(effective_dims(c).into_iter().map(|(f, v)| (f.name().to_string(), json!(v))).collect()));
        let ptr = |field: &str| format!("{pointer}/pose/{field}");
        let mut note = |field: &str, file: Option<f64>, now: f64, differ: fn(f64, f64) -> bool| {
            if edited
                && let Some(f) = file
                && differ(f, now)
            {
                changed.push(json!({ "pointer": ptr(field), "stated": f, "drawing": now }));
            }
        };
        if lp.view == View::Plan {
            stage_entry.insert("slewDeg".into(), json!(c.slew_deg));
            stage_entry.insert("boomAngleDeg".into(), json!(c.boom.angle_deg));
            stage_entry.insert("radiusM".into(), json!(a.radius_m));
            note("slewDeg", sc.pose.slew_deg, c.slew_deg, angles_differ);
            note("boomAngleDeg", sc.pose.boom_angle_deg, c.boom.angle_deg, angles_differ);
            // A radius given with an angle is drawn by the angle (the checks say so): only a
            // radius that was the whole pose is compared.
            if sc.pose.boom_angle_deg.is_none() && sc.pose.trolley_m.is_none() {
                note("radiusM", sc.pose.radius_m, a.radius_m, lengths_differ);
            }
        } else {
            stage_entry.insert("hookHeightM".into(), json!(a.hook.y));
            note("hookHeightM", sc.pose.hook_height_m, a.hook.y, lengths_differ);
        }
    }
    Ok(json!({
        "ok": true,
        "planId": id,
        "plan": plan_value,
        "drawn": Value::Object(drawn),
        "changedSinceDraw": changed,
        "editedByHand": by_hand,
        "disclaimer": DISCLAIMER,
    }))
}
