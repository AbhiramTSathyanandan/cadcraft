//! `lift.plan.validate` and `lift.plan.draw`: a whole lift plan drawn from a lift-plan file in one
//! command and one undo step, every part of it, stages, several cranes and tandem lifts, the file
//! kept in the drawing, and a redraw that replaces only what the plan drew.

use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::lift::{LiftKind, View, metres_scale};
use cadcraft_engine::doc::{EntityKind, Handle, xdata_of};
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn example() -> Value {
    serde_json::from_str(cadcraft_liftplan::example_json()).unwrap()
}

fn tandem() -> Value {
    serde_json::from_str(include_str!("../../../liftplan/examples/tandem.json")).unwrap()
}

fn minimal() -> Value {
    serde_json::from_str(include_str!("../../../liftplan/examples/minimal.json")).unwrap()
}

fn draw(s: &mut Session, plan: &Value) -> Value {
    let r = s.execute("lift.plan.draw", &json!({ "plan": plan })).unwrap_or_else(|e| panic!("lift.plan.draw: {e}"));
    assert_eq!(r["ok"], json!(true), "{r:#}");
    r
}

fn h(v: &Value) -> Handle {
    v.as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("not a handle: {v}"))
}

fn inspect(s: &mut Session, handle: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": handle.hex()})).unwrap_or_else(|e| panic!("inspect {}: {e}", handle.hex()))
}

fn layer_of(s: &Session, handle: Handle) -> String {
    s.doc().unwrap().entity(handle).map(|e| e.common.layer.clone()).unwrap_or_default()
}

fn all_handles(s: &Session) -> Vec<Handle> {
    let d = s.doc().unwrap();
    let mut v: Vec<Handle> = d.model.iter().map(|e| e.handle).collect();
    v.extend(d.layouts.iter().flat_map(|l| l.entities.iter().map(|e| e.handle)));
    v.sort();
    v
}

/// The plan's file as kept in the drawing, put together again from its markers.
fn stored(s: &Session, plan_id: &str) -> Option<Value> {
    let d = s.doc().unwrap();
    let mut parts: Vec<(usize, String)> = Vec::new();
    for e in d.model.iter() {
        let Some(g) = xdata_of(&e.common.xdata, "CRANEYE_PLAN") else { continue };
        if g.first().map(|t| t.value.as_str()) != Some("LIFTPLANDATA") || g.get(1).map(|t| t.value.as_str()) != Some(plan_id) {
            continue;
        }
        let i: usize = g.get(2)?.value.parse().ok()?;
        let hex: String = g.iter().filter(|t| t.code == 1004).map(|t| t.value.clone()).collect();
        parts.push((i, hex));
    }
    parts.sort();
    let hex: String = parts.into_iter().map(|p| p.1).collect();
    let bytes: Vec<u8> = (0..hex.len()).step_by(2).filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect();
    serde_json::from_slice(&bytes).ok()
}

fn real_io() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
}

/// Numbers compared as numbers, `null` treated as absent.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Object(x), Value::Object(y)) => {
            let x: Vec<_> = x.iter().filter(|(_, v)| !v.is_null()).collect();
            let y: Vec<_> = y.iter().filter(|(_, v)| !v.is_null()).collect();
            x.len() == y.len() && x.iter().all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && same(v, v2)))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        _ => a == b,
    }
}

fn crane_view(s: &Session, handle: Handle) -> Option<View> {
    s.doc().unwrap().lift_of(handle).filter(|p| matches!(p.kind, LiftKind::Crane(_))).map(|p| p.view)
}

#[test]
fn example_draws_every_part() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    assert_eq!(r["planId"], json!("pier4-e101-set"));
    assert!(r["disclaimer"].as_str().is_some_and(|d| d.contains("not checked by Craneye")));
    // One crane, two stages: an elevation and a plan pose for each.
    for stage in ["pick", "set"] {
        let c = &r["handles"]["cranes"]["c1"][stage];
        assert_eq!(crane_view(&s, h(&c["elevation"])), Some(View::Elevation), "{stage}");
        assert_eq!(crane_view(&s, h(&c["plan"])), Some(View::Plan), "{stage}");
    }
    // In each stage and view a load hangs from rigging that hangs from the hook.
    let loads = r["handles"]["loads"].as_array().cloned().unwrap_or_default();
    assert_eq!(loads.len(), 4, "{loads:?}");
    for l in &loads {
        let load = h(&l["handle"]);
        let rig = h(&inspect(&mut s, load)["attachedTo"]);
        let crane = h(&inspect(&mut s, rig)["attachedTo"]);
        assert_eq!(crane, h(&r["handles"]["cranes"]["c1"][l["stage"].as_str().unwrap()][l["view"].as_str().unwrap()]));
    }
    assert_eq!(r["handles"]["site"].as_object().map(|m| m.len()), Some(3));
    assert_eq!(r["handles"]["zones"].as_array().map(Vec::len), Some(2));
    assert_eq!(r["handles"]["dims"].as_array().map(Vec::len), Some(3));
    // The title block on the sheet, with the file's values.
    assert_eq!(r["layout"], json!("Lift plan A3"));
    let d = s.doc().unwrap();
    let tb = d.entity(h(&r["handles"]["titleBlock"])).cloned().unwrap();
    let EntityKind::Insert(i) = &tb.kind else { panic!("the title block is not a block reference") };
    let value = |tag: &str| i.attribs.iter().find(|a| a.tag == tag).map(|a| a.text.value.clone());
    assert_eq!(value("PROJECT").as_deref(), Some("Pier 4 exchanger replacement"));
    assert_eq!(value("DRAWING_NO").as_deref(), Some("LP-0042"));
    assert!(d.layout("Lift plan A3").is_some_and(|l| l.entities.iter().any(|e| e.handle == tb.handle)));
}

#[test]
fn draw_is_one_undo_step() {
    let mut s = Session::new();
    let before = all_handles(&s);
    let undo0 = s.state().unwrap().undo.len();
    draw(&mut s, &example());
    assert_eq!(s.state().unwrap().undo.len(), undo0 + 1);
    s.undo().unwrap();
    assert_eq!(all_handles(&s), before, "one undo takes the whole plan away");
    assert!(s.doc().unwrap().layout("Lift plan A3").is_none());
}

#[test]
fn invalid_file_changes_nothing() {
    let mut s = Session::new();
    let before = all_handles(&s);
    let undo0 = s.state().unwrap().undo.len();
    let mut bad = example();
    bad["cranes"][0]["type"] = json!("hovercraft");
    bad["loads"][0]["widthM"] = json!(-3);
    let r = s.execute("lift.plan.draw", &json!({ "plan": bad })).unwrap();
    assert_eq!(r["ok"], json!(false));
    let errors = r["errors"].as_array().cloned().unwrap_or_default();
    assert_eq!(errors.len(), 2, "every problem: {errors:?}");
    assert!(errors.iter().all(|e| e["pointer"].as_str().is_some() && e["message"].as_str().is_some()));
    assert_eq!(all_handles(&s), before);
    assert_eq!(s.state().unwrap().undo.len(), undo0);
    // The text form too, and validate says the same without drawing.
    let v = s.execute("lift.plan.validate", &json!({ "text": bad.to_string() })).unwrap();
    assert_eq!(v["ok"], json!(false));
    assert_eq!(v["errors"].as_array().map(Vec::len), Some(2));
    let v = s.execute("lift.plan.validate", &json!({ "text": example().to_string() })).unwrap();
    assert_eq!(v["ok"], json!(true));
    assert_eq!(v["summary"], json!({"cranes": 1, "loads": 1, "stages": 2}));
    assert_eq!(all_handles(&s), before);
}

#[test]
fn pose_by_radius_solves_the_angle() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    for view in ["elevation", "plan"] {
        let c = h(&r["handles"]["cranes"]["c1"]["pick"][view]);
        let got = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
        assert!((got - 9.0).abs() < 1e-6, "{view}: radius {got}");
    }
}

#[test]
fn pose_by_angle_and_radius_draws_the_angle() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    let c = h(&r["handles"]["cranes"]["c1"]["set"]["elevation"]);
    let angle = inspect(&mut s, c)["params"]["boom"]["angleDeg"].as_f64().unwrap();
    assert!((angle - 64.5).abs() < 1e-9, "{angle}");
}

#[test]
fn stages_are_on_their_own_layers() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    for stage in ["pick", "set"] {
        for view in ["elevation", "plan"] {
            let c = h(&r["handles"]["cranes"]["c1"][stage][view]);
            assert_eq!(layer_of(&s, c), format!("LIFT-STAGE-{stage}"), "{stage} {view}");
        }
    }
    for l in r["handles"]["loads"].as_array().unwrap() {
        assert_eq!(layer_of(&s, h(&l["handle"])), format!("LIFT-STAGE-{}", l["stage"].as_str().unwrap()));
    }
}

#[test]
fn tandem_stage_draws_both_cranes_rigged_to_one_load() {
    let mut s = Session::new();
    let r = draw(&mut s, &tandem());
    let main = h(&r["handles"]["cranes"]["main"]["pick"]["plan"]);
    let tail = h(&r["handles"]["cranes"]["tail"]["pick"]["plan"]);
    let plan_loads: Vec<Handle> =
        r["handles"]["loads"].as_array().unwrap().iter().filter(|l| l["stage"] == "pick" && l["view"] == "plan").map(|l| h(&l["handle"])).collect();
    assert_eq!(plan_loads.len(), 1, "one load in the tandem plan");
    let rigs: Vec<Handle> =
        r["handles"]["rigging"].as_array().unwrap().iter().filter(|l| l["stage"] == "pick" && l["view"] == "plan").map(|l| h(&l["handle"])).collect();
    assert_eq!(rigs.len(), 2, "rigging on both hooks");
    let hung_from: Vec<Handle> = rigs.iter().map(|g| h(&inspect(&mut s, *g)["attachedTo"])).collect();
    assert!(hung_from.contains(&main) && hung_from.contains(&tail), "{hung_from:?}");
    let load_on = h(&inspect(&mut s, plan_loads[0])["attachedTo"]);
    assert!(rigs.contains(&load_on));
    // Each crane's own elevation has the load on its hook.
    for crane in ["main", "tail"] {
        let el = h(&r["handles"]["cranes"][crane]["pick"]["elevation"]);
        let loads =
            r["handles"]["loads"].as_array().unwrap().iter().filter(|l| l["stage"] == "pick" && l["view"] == "elevation" && l["crane"] == crane);
        assert_eq!(loads.count(), 1, "{crane}");
        assert_eq!(crane_view(&s, el), Some(View::Elevation));
    }
}

#[test]
fn multi_crane_plan_positions_follow_site_coordinates() {
    let mut s = Session::new();
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    let r = draw(&mut s, &tandem());
    for (id, at) in [("main", [0.0, 0.0]), ("tail", [30.0, 0.0])] {
        let c = h(&r["handles"]["cranes"][id]["pick"]["plan"]);
        let centre = inspect(&mut s, c)["anchors"]["slewCentre"].clone();
        assert!((centre[0].as_f64().unwrap() - at[0] * k).abs() < 1e-6 && (centre[1].as_f64().unwrap() - at[1] * k).abs() < 1e-6, "{id}: {centre}");
    }
    // The main crane faces north (heading 90) and the tailing crane south (heading 270): their
    // booms, slewed 0, point the way their carriers do.
    let tip_y = |s: &mut Session, id: &str| {
        let c = h(&r["handles"]["cranes"][id]["pick"]["plan"]);
        let i = inspect(s, c);
        i["anchors"]["boomTip"][1].as_f64().unwrap() - i["anchors"]["slewCentre"][1].as_f64().unwrap()
    };
    assert!(tip_y(&mut s, "main") > 0.0 && tip_y(&mut s, "tail") < 0.0, "the heading turns each crane");
}

#[test]
fn redraw_of_the_same_id_replaces_only_tagged_entities() {
    let mut s = Session::new();
    let first = draw(&mut s, &example());
    let line = s.execute("line", &json!({"points": [[-500_000, -500_000], [-400_000, -400_000]]})).unwrap()["handles"][0].clone();
    let moved = h(&first["handles"]["cranes"]["c1"]["pick"]["plan"]);
    s.execute("lift.set", &json!({"handle": moved.hex(), "params": {"slewDeg": 123}})).unwrap();
    let n0 = all_handles(&s).len();
    let again = draw(&mut s, &example());
    assert!(s.doc().unwrap().entity(h(&line)).is_some(), "a line drawn by hand stays");
    assert_eq!(all_handles(&s).len(), n0, "the plan replaced itself: nothing doubled, nothing left over");
    let over: Vec<String> = again["overwritten"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    assert!(over.contains(&moved.hex()), "the crane moved by hand is listed: {over:?}");
    for site in first["handles"]["site"].as_object().unwrap().values() {
        assert!(!over.contains(&site.as_str().unwrap().to_string()), "an untouched site object is not listed");
    }
    assert!(s.doc().unwrap().entity(moved).is_none(), "and redrawn");
    // Not replacing an existing plan is refused and changes nothing.
    let r = s.execute("lift.plan.draw", &json!({ "plan": example(), "replace": false })).unwrap();
    assert_eq!(r["ok"], json!(false));
    assert_eq!(all_handles(&s).len(), n0);
}

#[test]
fn stored_plan_survives_dxf_round_trip() {
    real_io();
    let mut s = Session::new();
    let mut plan = example();
    plan["x-extra"] = json!({"kept": [1, 2]});
    plan["cranes"][0]["x-note"] = json!("kept too");
    draw(&mut s, &plan);
    assert!(stored(&s, "pier4-e101-set").is_some_and(|v| same(&v, &plan)), "kept as given");
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap();
    let back = stored(&s, "pier4-e101-set").unwrap_or(Value::Null);
    assert!(same(&back, &plan), "after DXF:\n{back:#}");
    // Still a plan: a redraw finds and replaces it.
    let n0 = all_handles(&s).len();
    draw(&mut s, &plan);
    assert_eq!(all_handles(&s).len(), n0);
}

#[test]
fn two_plans_in_one_drawing_are_independent() {
    let mut s = Session::new();
    let a = draw(&mut s, &example());
    let a_handles = all_handles(&s);
    let b = draw(&mut s, &minimal());
    assert_ne!(a["layout"], b["layout"], "each plan has its own sheet");
    let after_b = all_handles(&s);
    assert!(a_handles.iter().all(|x| after_b.contains(x)), "drawing the second plan kept the first");
    draw(&mut s, &minimal());
    let after = all_handles(&s);
    assert!(a_handles.iter().all(|x| after.contains(x)), "redrawing the second plan kept the first");
}

#[test]
fn mm_and_m_drawings_give_the_same_metres() {
    let mut seen = Vec::new();
    for insunits in [4, 6] {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", insunits);
        let k = metres_scale(insunits);
        let r = draw(&mut s, &tandem());
        let c = h(&r["handles"]["cranes"]["tail"]["pick"]["plan"]);
        let i = inspect(&mut s, c);
        seen.push((i["anchors"]["radiusM"].as_f64().unwrap(), i["anchors"]["slewCentre"][0].as_f64().unwrap() / k));
    }
    assert!((seen[0].0 - seen[1].0).abs() < 1e-9 && (seen[0].1 - seen[1].1).abs() < 1e-9, "{seen:?}");
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        let shown: String = p.to_string().chars().take(200).collect();
        panic!("{id} panicked: {e}\n  on {shown}");
    }
}

#[test]
fn hostile_plan_params_never_panic() {
    let mut s = Session::new();
    let mut deep = json!(1);
    for _ in 0..100 {
        deep = json!([deep]);
    }
    let huge = "x".repeat(2 * 1024 * 1024 + 1);
    let mut wrong = vec![json!(null), json!(7), json!("text"), json!([]), deep, json!({"plan": 7}), json!({"text": 7}), json!({"text": huge})];
    for p in [example(), tandem(), minimal()] {
        wrong.push(json!({ "plan": p.clone(), "replace": "yes" }));
        wrong.push(json!({ "text": "{" }));
        let mut q = p.clone();
        q["stages"][0]["cranes"][0]["pose"] = json!({"slewDeg": 0, "radiusM": 999});
        wrong.push(json!({ "plan": q }));
        let mut q = p.clone();
        q["cranes"][0]["dims"] = json!({"tailSwingM": 1e300});
        wrong.push(json!({ "plan": q }));
    }
    for id in ["lift.plan.draw", "lift.plan.validate"] {
        for w in &wrong {
            no_panic(&mut s, id, w);
            no_panic(&mut s, id, &json!({ "plan": w }));
        }
    }
}
