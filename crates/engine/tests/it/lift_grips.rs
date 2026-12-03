//! Craneye CAD lift grips in the engine: `Session::start_lift_grip` (the UI's click on a grip,
//! then a second click or a typed value), its scriptable twin `lift.grip`, and `lift.grips`. One
//! grip edit is one undo step, the grips sit on the drawn crane whatever the reference's
//! position, rotation, mirror and the drawing's units, and nothing hostile panics.

use cadcraft_engine::doc::lift::{CraneParams, GripId, LiftKind};
use cadcraft_engine::doc::{Entity, EntityKind, Handle};
use cadcraft_engine::geom::{Vec2, Vec3};
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn place(s: &mut Session, p: Value) -> Handle {
    let r = s.execute("lift.place", &p).unwrap_or_else(|e| panic!("{p}: {e}"));
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap()
}

fn crane(s: &Session, h: Handle) -> CraneParams {
    match s.doc().unwrap().lift_of(h).map(|p| p.kind.clone()) {
        Some(LiftKind::Crane(c)) => c,
        k => panic!("not a crane: {k:?}"),
    }
}

fn block(s: &Session, h: Handle) -> Vec<Entity> {
    let d = s.doc().unwrap();
    match &d.entity(h).unwrap().kind {
        EntityKind::Insert(i) => d.block(&i.block).unwrap().entities.iter().map(|e| (**e).clone()).collect(),
        k => panic!("{k:?}"),
    }
}

fn pt(v: &Value) -> Vec2 {
    Vec2::new(v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn anchor(s: &mut Session, h: Handle, key: &str) -> Vec2 {
    pt(&s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()["anchors"][key])
}

fn near(a: Vec2, b: Vec2, tol: f64) -> bool {
    (a - b).len() <= tol
}

fn depth(s: &Session) -> usize {
    s.state().unwrap().undo.len()
}

/// A point along the boom from its pivot, `f` times the boom's length.
fn along_boom(s: &mut Session, h: Handle, f: f64) -> Vec2 {
    let (pivot, tip) = (anchor(s, h, "boomPivot"), anchor(s, h, "boomTip"));
    pivot + (tip - pivot) * f
}

#[test]
fn one_undo_per_drag() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let (p0, g0) = (crane(&s, h), block(&s, h));
    let doc0 = s.doc().unwrap().clone();
    let (pa, pb, target) = (along_boom(&mut s, h, 1.1), along_boom(&mut s, h, 0.8), along_boom(&mut s, h, 1.2));
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    assert_eq!(s.running.as_ref().map(|r| r.id.as_str()), Some("lift.grip"));
    // Two previews at different points show different ghosts and change nothing.
    let a = s.preview(pa);
    let b = s.preview(pb);
    assert!(!a.is_empty() && !b.is_empty());
    assert_ne!(format!("{a:?}"), format!("{b:?}"), "the ghost did not follow the cursor");
    assert_eq!(*s.doc().unwrap(), doc0, "a preview changed the drawing");
    s.input(Input::Point(target)).unwrap();
    assert!(s.running.is_none());
    assert_ne!(crane(&s, h), p0, "the grip edit changed nothing");
    s.undo().unwrap();
    assert_eq!((crane(&s, h), block(&s, h)), (p0, g0), "ONE undo did not restore the crane");
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(h).is_none(), "the second undo should remove the crane");
}

#[test]
fn the_tip_lands_on_the_clicked_point() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [5000, 3000], "rotation": 30}));
    let target = along_boom(&mut s, h, 1.15) + Vec2::new(-400.0, 300.0);
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    s.input(Input::Point(target)).unwrap();
    let tip = anchor(&mut s, h, "boomTip");
    assert!(near(tip, target, 1e-6), "{tip:?} vs {target:?}");
}

#[test]
fn grips_follow_reference_transform_and_units() {
    for insunits in [4, 6] {
        for mirrored in [false, true] {
            let mut s = Session::new();
            s.doc_mut().unwrap().header.set_i64("INSUNITS", insunits);
            let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [1234, -567], "rotation": 30}));
            if mirrored {
                s.doc_mut()
                    .unwrap()
                    .modify_entity(h, |e| {
                        if let EntityKind::Insert(i) = &mut e.kind {
                            i.scale = Vec3::new(-1.0, 1.0, 1.0);
                        }
                    })
                    .unwrap();
            }
            let label = format!("INSUNITS {insunits}, mirrored {mirrored}");
            let r = s.execute("lift.grips", &json!({"handle": h.hex()})).unwrap();
            let grips = r["grips"].as_array().cloned().unwrap_or_default();
            assert!(grips.len() >= 3, "{label}: {r}");
            let at = |name: &str| grips.iter().find(|g| g["grip"] == name).map(|g| pt(&g["at"]));
            let (pivot, tip, hook) = (anchor(&mut s, h, "boomPivot"), anchor(&mut s, h, "boomTip"), anchor(&mut s, h, "hook"));
            assert!(near(at("boomLength").unwrap(), tip, 1e-6), "{label}: boom tip grip");
            assert!(near(at("hookDrop").unwrap(), hook, 1e-6), "{label}: hook grip");
            assert!(near(at("boomAngle").unwrap(), pivot.mid(tip), 1e-6), "{label}: boom angle grip");
            // A grip edit to a point puts the tip there.
            let target = pivot + (tip - pivot) * 1.1;
            s.execute("lift.grip", &json!({"handle": h.hex(), "grip": "boomLength", "to": [target.x, target.y]})).unwrap();
            let now = anchor(&mut s, h, "boomTip");
            assert!(near(now, target, 1e-6), "{label}: {now:?} vs {target:?}");
        }
    }
}

#[test]
fn shift_held_during_the_grip_edit_changes_angle_only() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let p0 = crane(&s, h);
    let pivot = anchor(&mut s, h, "boomPivot");
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    s.shift_down = true;
    s.input(Input::Point(pivot + Vec2::new(10_000.0, 30_000.0))).unwrap();
    s.shift_down = false;
    let p1 = crane(&s, h);
    assert_eq!(p1.boom.length_m, p0.boom.length_m, "Shift kept the length");
    assert_ne!(p1.boom.angle_deg, p0.boom.angle_deg);
}

#[test]
fn the_angle_keyword_does_the_same() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let p0 = crane(&s, h);
    let pivot = anchor(&mut s, h, "boomPivot");
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    s.input(Input::Keyword("Angle".into())).unwrap();
    assert!(s.running.is_some(), "the keyword ended the edit");
    s.input(Input::Point(pivot + Vec2::new(10_000.0, 30_000.0))).unwrap();
    let p1 = crane(&s, h);
    assert_eq!(p1.boom.length_m, p0.boom.length_m);
    assert_ne!(p1.boom.angle_deg, p0.boom.angle_deg);
}

#[test]
fn typed_value_at_a_grip_prompt_sets_that_value() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    s.start_lift_grip(h, GripId::HookDrop).unwrap();
    let before = s.log.len();
    s.input(Input::Text("abc".into())).unwrap();
    assert!(s.running.is_some(), "a word ended the edit");
    assert!(s.log[before..].join("\n").contains("Requires a number."), "{:?}", &s.log[before..]);
    s.input(Input::Text("6".into())).unwrap();
    assert!(s.running.is_none());
    assert!((crane(&s, h).hook_drop_m - 6.0).abs() < 1e-9);
}

#[test]
fn cancel_changes_nothing() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let (p0, d0) = (crane(&s, h), depth(&s));
    let at = along_boom(&mut s, h, 1.3);
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    let _ = s.preview(at);
    s.cancel();
    assert!(s.running.is_none());
    assert_eq!((crane(&s, h), depth(&s)), (p0, d0));
}

#[test]
fn a_grip_the_view_does_not_have_is_an_error() {
    let mut s = Session::new();
    let plan = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let e = s.execute("lift.grip", &json!({"handle": plan.hex(), "grip": "hookDrop", "value": 3})).unwrap_err().to_string();
    assert!(e.contains("hookDrop") && e.contains("plan"), "{e}");
    assert!(s.start_lift_grip(plan, GripId::HookDrop).is_err());
    let elev = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let e = s.execute("lift.grip", &json!({"handle": elev.hex(), "grip": "jibOffset", "value": 10})).unwrap_err().to_string();
    assert!(e.contains("jibOffset"), "{e}");
    // Both or neither of `to` and `value`.
    for p in [json!({"handle": elev.hex(), "grip": "hookDrop"}), json!({"handle": elev.hex(), "grip": "hookDrop", "value": 3, "to": [0, 0]})] {
        assert!(s.execute("lift.grip", &p).is_err(), "{p}");
    }
}

#[test]
fn the_json_grip_edit_is_one_undo_step() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let (p0, d0) = (crane(&s, h), depth(&s));
    let r = s.execute("lift.grip", &json!({"handle": h.hex(), "grip": "slew", "value": 180})).unwrap();
    assert_eq!(r["params"]["slewDeg"], json!(180.0), "{r}");
    assert_eq!(depth(&s), d0 + 1);
    s.undo().unwrap();
    assert_eq!(crane(&s, h), p0);
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_grip_params_never_panic() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let line = s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap()["handles"][0].clone();
    let hx = h.hex();
    let tower = place(&mut s, json!({"type": "tower", "view": "plan", "at": [0, 0]}));
    let tx = tower.hex();
    for p in [
        json!({"handle": hx, "grip": "boomLength", "to": [f64::NAN, 0]}),
        json!({"handle": hx, "grip": "boomLength", "to": ["x", null]}),
        json!({"handle": hx, "grip": "boomLength", "to": [1e308, -1e308]}),
        json!({"handle": hx, "grip": 7, "value": 1}),
        json!({"handle": hx, "grip": "slew", "value": "1e400"}),
        json!({"handle": hx, "grip": "slew", "value": f64::MAX}),
        json!({"handle": hx, "grip": "hookDrop", "value": -1e308}),
        json!({"handle": tx, "grip": "trolley", "to": ["NaN", 0]}),
        json!({"handle": tx, "grip": "trolley", "to": [f64::NAN, 0]}),
        json!({"handle": tx, "grip": "trolley", "value": "1e400"}),
        json!({"handle": tx, "grip": "trolley", "value": f64::MAX}),
        json!({"handle": tx, "grip": "trolley", "to": [1e308, -1e308]}),
        json!({"handle": hx, "grip": "boomAngle", "to": [0, 0], "angleOnly": "yes"}),
        json!({"grip": "slew", "value": 1}),
        json!({"handle": line, "grip": "slew", "value": 1}),
        json!({"handle": "x".repeat(10_000), "grip": "slew", "value": 1}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, "lift.grip", &p);
    }
    for p in [json!({"handle": hx}), json!({"handle": line}), json!({}), json!(null), json!({"handle": -1})] {
        no_panic(&mut s, "lift.grips", &p);
    }
    let c = crane(&s, h);
    assert!(c.boom.length_m.is_finite() && c.boom.angle_deg.is_finite() && c.hook_drop_m.is_finite() && c.slew_deg.is_finite());
    let tw = s.doc().unwrap().lift_of(tower).cloned().unwrap();
    assert_eq!(tw.clone().clamped(), tw, "the tower holds values out of range");
    // Hostile answers to an interactive edit.
    s.start_lift_grip(h, GripId::BoomLength).unwrap();
    let _ = s.preview(Vec2::new(f64::NAN, f64::INFINITY));
    let _ = s.live_value(Vec2::new(f64::INFINITY, 0.0));
    for i in [Input::Point(Vec2::new(f64::NAN, 0.0)), Input::Text("NaN".into()), Input::Text("1e400".into()), Input::Pick(vec![])] {
        let _ = s.input(i);
    }
    s.cancel();
    let doc = s.doc().unwrap();
    let p = doc.lift_of(h).cloned().unwrap();
    assert_eq!(p.clone().clamped(), p);
}

// ---------- Task 3.3a: lift.radius ----------

fn radius(s: &mut Session, h: Handle) -> f64 {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()["anchors"]["radiusM"].as_f64().unwrap_or(f64::NAN)
}

#[test]
fn typing_radius_sets_angle() {
    for view in ["elevation", "plan"] {
        let mut s = Session::new();
        let h = place(&mut s, json!({"type": "all_terrain", "view": view, "at": [0, 0], "params": {"boom": {"lengthM": 40}}}));
        let p0 = crane(&s, h);
        let d0 = depth(&s);
        let r = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": 20})).unwrap_or_else(|e| panic!("{view}: {e}"));
        assert!((radius(&mut s, h) - 20.0).abs() < 1e-3, "{view}: {r}");
        assert!((r["radiusM"].as_f64().unwrap() - 20.0).abs() < 1e-3, "{view}: {r}");
        let p1 = crane(&s, h);
        assert_eq!(p1.boom.length_m, p0.boom.length_m, "{view}: the boom length changed");
        assert_ne!(p1.boom.angle_deg, p0.boom.angle_deg, "{view}: the angle did not change");
        assert!((r["angleDeg"].as_f64().unwrap() - p1.boom.angle_deg).abs() < 1e-9);
        assert_eq!(depth(&s), d0 + 1, "{view}: one undo step");
        s.undo().unwrap();
        assert_eq!(crane(&s, h), p0);
    }
}

#[test]
fn radius_beyond_boom_length_is_refused_with_a_message() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"boom": {"lengthM": 40}}}));
    let (p0, d0) = (crane(&s, h), depth(&s));
    let asked = p0.boom.length_m + 50.0;
    let reach = cadcraft_engine::doc::lift::grips::angle_for_radius(&p0, asked).unwrap_err();
    let e = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": asked})).unwrap_err().to_string();
    assert!(e.contains("out of reach"), "{e}");
    assert!(e.contains(&format!("{:.2}", reach.min_m)) && e.contains(&format!("{:.2}", reach.max_m)), "{e}");
    assert_eq!((crane(&s, h), depth(&s)), (p0, d0), "a refused radius changed something");
}

#[test]
fn radius_below_the_minimum_is_refused() {
    let mut s = Session::new();
    // An 80 m boom: at the steepest angle (88°) its hook still stands off the slew centre (the
    // default 40 m boom brings it over the centre, so nothing lies below its reach).
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"boom": {"lengthM": 80}}}));
    let p0 = crane(&s, h);
    let reach = cadcraft_engine::doc::lift::grips::angle_for_radius(&p0, 0.001).unwrap_err();
    assert!(reach.min_m > 0.01, "this crane reaches down to {} m", reach.min_m);
    let e = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": reach.min_m / 2.0})).unwrap_err().to_string();
    assert!(e.contains("out of reach"), "{e}");
    for bad in [json!(0), json!(-5), json!("ten"), json!(null)] {
        let e = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": bad})).unwrap_err().to_string();
        assert!(e.contains("radiusM must be a positive number of metres"), "{bad}: {e}");
    }
    assert_eq!(crane(&s, h), p0);
}

#[test]
fn lift_radius_on_a_tower_moves_the_trolley() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "tower", "view": "elevation", "at": [0, 0]}));
    let p0 = crane(&s, h);
    let r = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": 27})).unwrap();
    let c = crane(&s, h);
    assert!((c.boom.trolley_m - 27.0).abs() < 1e-6, "{r}");
    assert_eq!(c.boom.angle_deg, p0.boom.angle_deg, "the jib does not luff");
    assert!((radius(&mut s, h) - 27.0).abs() < 1e-6);
    assert!((r["radiusM"].as_f64().unwrap_or(0.0) - 27.0).abs() < 1e-6, "{r}");
    // Out along the jib beyond its tip: refused with the trolley's reach, nothing changed.
    let e = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": 500})).unwrap_err().to_string();
    assert!(e.contains("out of reach"), "{e}");
    assert!((crane(&s, h).boom.trolley_m - 27.0).abs() < 1e-6);
    // Not a crane at all.
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [0, 0]}));
    let e = s.execute("lift.radius", &json!({"handle": load.hex(), "radiusM": 20})).unwrap_err().to_string();
    assert!(e.contains("not a crane"), "{e}");
}

#[test]
fn lift_grip_trolley_is_one_undo_step() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "tower", "view": "elevation", "at": [0, 0]}));
    let (p0, d0) = (crane(&s, h), depth(&s));
    let r = s.execute("lift.grip", &json!({"handle": h.hex(), "grip": "trolley", "value": 33})).unwrap();
    assert_eq!(r["params"]["boom"]["trolleyM"], json!(33.0), "{r}");
    assert_eq!(depth(&s), d0 + 1);
    // The interactive edit: a click where the trolley should go.
    s.start_lift_grip(h, GripId::Trolley).unwrap();
    let to = along_boom(&mut s, h, 0.5);
    s.input(Input::Point(to)).unwrap();
    assert_eq!(depth(&s), d0 + 2);
    assert!((crane(&s, h).boom.trolley_m - 33.0).abs() > 0.1, "the click moved the trolley");
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(crane(&s, h), p0);
    // A type without a trolley refuses the grip.
    let at = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    assert!(s.execute("lift.grip", &json!({"handle": at.hex(), "grip": "trolley", "value": 5})).is_err());
}

#[test]
fn hostile_radius_params_never_panic() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let hx = h.hex();
    for p in [
        json!({"handle": hx, "radiusM": f64::MAX}),
        json!({"handle": hx, "radiusM": "1e400"}),
        json!({"handle": hx, "radiusM": f64::MIN_POSITIVE}),
        json!({"handle": hx, "radiusM": [1]}),
        json!({"handle": hx}),
        json!({"radiusM": 10}),
        json!({"handle": "x".repeat(10_000), "radiusM": 10}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, "lift.radius", &p);
    }
    let p = s.doc().unwrap().lift_of(h).cloned().unwrap();
    assert_eq!(p.clone().clamped(), p);
}

#[test]
fn a_reference_that_cannot_be_inverted_offers_no_grip_edit() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    s.doc_mut()
        .unwrap()
        .modify_entity(h, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.scale = Vec3::new(0.0, 1.0, 1.0);
            }
        })
        .unwrap();
    assert!(cadcraft_engine::lift_grips(s.doc().unwrap(), h).is_empty(), "grips offered on a flattened reference");
    let e = s.start_lift_grip(h, GripId::BoomLength).unwrap_err().to_string();
    assert!(e.contains("scale"), "{e}");
    assert!(s.running.is_none());
}

// ---------- Task 4.6: a crane that does not slew ----------

#[test]
fn a_pick_and_carry_has_no_slew_grip_and_says_why() {
    let mut s = Session::new();
    for view in ["elevation", "plan"] {
        let h = place(&mut s, json!({"type": "pick_and_carry", "view": view, "at": [0, 0]}));
        let e = s.execute("lift.grip", &json!({"handle": h.hex(), "grip": "slew", "value": 90})).unwrap_err().to_string();
        assert!(e.contains("pick-and-carry"), "{view}: the error names the type: {e}");
        assert!(s.start_lift_grip(h, GripId::Slew).is_err(), "{view}");
        let grips = s.execute("lift.grips", &json!({"handle": h.hex()})).unwrap();
        assert!(!grips.to_string().contains("\"slew\""), "{view}: {grips}");
    }
}

#[test]
fn plan_boom_tip_drag_on_a_non_slewing_crane_changes_only_the_radius() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "pick_and_carry", "view": "plan", "at": [0, 0]}));
    let before = crane(&s, h);
    let r0 = radius(&mut s, h);
    // Off the boom's bearing, a little further out: the bearing stays, the radius follows. The
    // point is built in the drawing's units from the joint and the hook.
    let (joint, hook) = (anchor(&mut s, h, "slewCentre"), anchor(&mut s, h, "hook"));
    let to = joint + (hook - joint).rotate(0.6) * ((r0 + 0.5) / r0);
    let r = s.execute("lift.grip", &json!({"handle": h.hex(), "grip": "boomLength", "to": [to.x, to.y]})).unwrap();
    let after = crane(&s, h);
    assert_eq!(after.slew_deg, 0.0, "{r}");
    assert_eq!(after.chassis, before.chassis, "the articulation is not touched");
    assert!(after.boom.angle_deg != before.boom.angle_deg, "the boom angle changed");
    assert!((radius(&mut s, h) - (r0 + 0.5)).abs() < 1e-6);
    // The patch carried no slew: undo restores, and a second drag to the same point is a no-op.
    s.undo().unwrap();
    assert_eq!(crane(&s, h), before);
}
