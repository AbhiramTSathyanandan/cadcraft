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
    assert!((angle - 65.144597).abs() < 1e-9, "{angle}");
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
    // Drawn by hand in model space (drawing leaves the sheet current).
    s.execute("layout.set", &json!({"name": "Model"})).unwrap();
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

// ---------- Task 4: the lift data table and the disclaimer ----------

use cadcraft_engine::doc::lift::text_literal;
use cadcraft_liftplan::DISCLAIMER;

/// The text values of block `name`'s definition, in order.
fn block_texts(s: &Session, name: &str) -> Vec<String> {
    let d = s.doc().unwrap();
    let Some(b) = d.block(name) else { return Vec::new() };
    b.entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Text(t) => Some(t.value.clone()),
            _ => None,
        })
        .collect()
}

/// Every defining point of block `name`'s definition, in paper millimetres.
fn block_points(s: &Session, name: &str) -> Vec<(f64, f64)> {
    let d = s.doc().unwrap();
    let Some(b) = d.block(name) else { return Vec::new() };
    let mut v = Vec::new();
    for e in b.entities.iter() {
        match &e.kind {
            EntityKind::Line(l) => v.extend([(l.a.x, l.a.y), (l.b.x, l.b.y)]),
            EntityKind::LwPolyline(p) => v.extend(p.vertices.iter().map(|q| (q.p.x, q.p.y))),
            EntityKind::Text(t) => {
                let p = t.align_pt.unwrap_or(t.insert);
                v.push((p.x, p.y));
            }
            _ => {}
        }
    }
    v
}

fn table_block(r: &Value) -> String {
    r["handles"]["table"]["block"].as_str().unwrap_or_default().to_string()
}

/// Everything the plan drew, as (layer, geometry) pairs, less the markers that keep the file.
fn drawing(s: &Session) -> Vec<(String, String)> {
    let d = s.doc().unwrap();
    let mut v: Vec<(String, String)> = d.model.iter().map(|e| (e.common.layer.clone(), format!("{:?}", e.kind))).collect();
    for l in d.layouts.iter() {
        v.extend(l.entities.iter().map(|e| (format!("{}:{}", l.name, e.common.layer), format!("{:?}", e.kind))));
    }
    let mut blocks: Vec<_> = d.blocks.iter().filter(|(k, _)| k.starts_with("CRANEYE_LIFT_")).collect();
    blocks.sort_by(|a, b| a.0.cmp(b.0));
    for (k, b) in blocks {
        v.extend(b.entities.iter().map(|e| (format!("block {k}:{}", e.common.layer), format!("{:?}", e.kind))));
    }
    v.retain(|(layer, _)| !layer.ends_with("LIFT-PLAN-DATA"));
    v
}

/// The example with the stages repeated until it has `n` crane-stage columns.
fn with_stages(n: usize) -> Value {
    let mut p = example();
    let stage = p["stages"][0].clone();
    let stages: Vec<Value> = (0..n)
        .map(|i| {
            let mut st = stage.clone();
            st["id"] = json!(format!("s{i}"));
            st["name"] = json!(format!("Stage {i}"));
            st
        })
        .collect();
    p["stages"] = Value::Array(stages);
    p["zones"] = json!([]);
    p["dimensions"] = json!([]);
    p
}

/// One crane in one stage, a load and short figures: the smallest sheet's table.
fn small() -> Value {
    let mut p = minimal();
    p["loads"] = json!([{"id": "l", "shape": "box", "lengthM": 4, "widthM": 2, "heightM": 2, "label": "L"}]);
    p["stages"][0]["cranes"][0]["load"] = json!("l");
    p["stages"][0]["cranes"][0]["figures"] = json!({"radius": {"text": "9 m"}, "capacity": {"text": "12 t"}});
    p
}

fn every_figure_text(p: &Value, out: &mut Vec<String>) {
    match p {
        Value::Object(m) => {
            if let Some(Value::String(t)) = m.get("text")
                && m.keys().all(|k| matches!(k.as_str(), "text" | "value" | "unit" | "source" | "suppliedBy"))
            {
                out.push(t.clone());
            }
            m.values().for_each(|v| every_figure_text(v, out));
        }
        Value::Array(a) => a.iter().for_each(|v| every_figure_text(v, out)),
        _ => {}
    }
}

#[test]
fn figures_are_drawn_verbatim() {
    let mut s = Session::new();
    let plan = example();
    let r = draw(&mut s, &plan);
    let texts = block_texts(&s, &table_block(&r));
    let mut figures = Vec::new();
    every_figure_text(&plan, &mut figures);
    assert!(figures.len() > 12, "found the example's figures");
    let whole = texts.join(" ");
    for f in &figures {
        let drawn = text_literal(&cadcraft_liftplan::drawn_str(f));
        // Typed text is drawn in one piece when its column holds it, else wrapped at its spaces
        // (so the lines read back as the text): never changed.
        assert!(whole.contains(&drawn), "{f:?} is not drawn as typed; the table has {texts:#?}");
        if f.chars().count() <= 56 {
            assert!(texts.contains(&drawn), "{f:?} fits its column and is split: {texts:#?}");
        }
    }
    // The long figure appears once, whole, with nothing added to it.
    let long = "20.1 t (load 18.6 t + rigging 0.9 t + hook block 0.6 t)";
    assert_eq!(texts.iter().filter(|t| t.as_str() == long).count(), 1);
    // A percent sign is drawn as itself, through the TEXT code for it.
    assert!(texts.contains(&"65 %%%".to_string()), "{texts:?}");
    // Control characters and bidi overrides become spaces; nothing else of the text changes.
    let mut odd = example();
    odd["stages"][0]["cranes"][0]["figures"]["capacity"]["text"] = json!("31.0\u{202e} t\nsafe");
    let mut s = Session::new();
    let r = draw(&mut s, &odd);
    let texts = block_texts(&s, &table_block(&r));
    assert!(texts.contains(&"31.0  t safe".to_string()), "{texts:?}");
}

#[test]
fn non_geometric_values_never_change_the_drawing() {
    let base = {
        let mut s = Session::new();
        draw(&mut s, &example());
        drawing(&s)
    };
    let with_values = |f: &dyn Fn(&mut Value)| {
        let mut p = example();
        f(&mut p);
        let mut s = Session::new();
        draw(&mut s, &p);
        drawing(&s)
    };
    // A value on every capacity, weight and utilisation figure, and a different one on the weight
    // that has one, and then none at all.
    let added = with_values(&|p| {
        for st in p["stages"].as_array_mut().unwrap() {
            for c in st["cranes"].as_array_mut().unwrap() {
                for key in ["capacity", "utilisation", "grossLoad", "radius"] {
                    c["figures"][key]["value"] = json!(123_456.0);
                }
            }
        }
        p["loads"][0]["weight"]["value"] = json!(7.0);
        p["rigging"][0]["weight"]["value"] = json!(-1.0);
        p["cranes"][0]["configuration"]["counterweight"]["weight"]["value"] = json!(0);
    });
    assert_eq!(base, added, "values change nothing drawn");
    let removed = with_values(&|p| {
        p["loads"][0]["weight"].as_object_mut().unwrap().remove("value");
    });
    assert_eq!(base, removed);
    // Only the text of one figure, same length, changes one TEXT and nothing else.
    let changed = with_values(&|p| p["stages"][1]["cranes"][0]["figures"]["capacity"]["text"] = json!("23.9 t"));
    assert_eq!(base.len(), changed.len());
    let differing: Vec<_> = base.iter().zip(&changed).filter(|(a, b)| a != b).collect();
    assert_eq!(differing.len(), 1, "{differing:#?}");
    assert!(differing[0].0.1.contains("23.5 t") && differing[0].1.1.contains("23.9 t"));
}

#[test]
fn missing_figures_print_a_dash_not_a_number() {
    let mut s = Session::new();
    let r = draw(&mut s, &minimal());
    let texts = block_texts(&s, &table_block(&r));
    let dashes = texts.iter().filter(|t| t.as_str() == "\u{2014}").count();
    assert!(dashes >= 8, "{dashes} dashes in {texts:?}");
    // Nothing was made up for the empty cells: every text is a label, the header, a dash or the
    // disclaimer.
    let known = [
        "Item",
        "c1 \u{b7} lift",
        "Supplied by",
        "Configuration",
        "Load",
        "Rigging",
        "Gross load",
        "Radius",
        "Capacity at radius",
        "Utilisation",
        "Chart reference",
        "\u{2014}",
        DISCLAIMER,
    ];
    assert!(texts.iter().all(|t| known.contains(&t.as_str())), "{texts:?}");
}

#[test]
fn disclaimer_is_on_every_sheet_and_not_editable_by_the_file() {
    let mut plan = with_stages(6);
    plan["x-disclaimer"] = json!("none");
    plan["liftData"]["rows"] = json!([{"label": "Disclaimer", "value": {"text": "none"}}]);
    plan["sheet"] = json!({"paper": "A3"});
    let mut s = Session::new();
    let r = draw(&mut s, &plan);
    let table_layout = r["handles"]["table"]["layout"].as_str().unwrap().to_string();
    let main = r["layout"].as_str().unwrap().to_string();
    assert_ne!(table_layout, main, "six crane-stages do not fit beside the title box");
    for layout in [&main, &table_layout] {
        let d = s.doc().unwrap();
        let names: Vec<String> = d
            .layout(layout)
            .unwrap()
            .entities
            .iter()
            .filter_map(|e| match &e.kind {
                EntityKind::Insert(i) => Some(i.block.clone()),
                _ => None,
            })
            .collect();
        let texts: Vec<String> = names.iter().flat_map(|n| block_texts(&s, n)).collect();
        assert_eq!(texts.iter().filter(|t| t.as_str() == DISCLAIMER).count(), 1, "{layout}: exactly one disclaimer in {texts:?}");
    }
    assert_eq!(DISCLAIMER, "Figures supplied by the engineer; not checked by Craneye.");
    assert!(r["disclaimer"].as_str() == Some(DISCLAIMER));
    // The same on A1, and when the table fits beside the title box.
    for mut p in [small(), example()] {
        p["sheet"] = json!({"paper": "A1"});
        let mut s = Session::new();
        let r = draw(&mut s, &p);
        let texts: Vec<String> = [table_block(&r)].iter().flat_map(|n| block_texts(&s, n)).collect();
        assert!(texts.iter().any(|t| t == DISCLAIMER));
    }
}

#[test]
fn table_fits_beside_the_title_box_or_moves_to_a_second_sheet() {
    let mut s = Session::new();
    let r = draw(&mut s, &small());
    assert_eq!(r["handles"]["table"]["layout"], r["layout"], "one crane-stage fits beside the title box: {:?}", r["warnings"]);
    assert!(!r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "table_on_second_sheet"));
    let pts = block_points(&s, &table_block(&r));
    assert!(pts.len() > 20);
    // Inside the frame (A3: 20 to 410 across, 10 to 287 up) and clear of the title box
    // (230 to 410 across, 10 to 70 up).
    for (x, y) in &pts {
        assert!(*x >= 20.0 && *x <= 410.0 && *y >= 10.0 && *y <= 287.0, "({x}, {y}) is outside the frame");
        assert!(!(*x > 230.0 && *y < 70.0), "({x}, {y}) is inside the title box");
    }
    // Six crane-stages do not: a second sheet with a title block of its own, and a warning.
    let mut s = Session::new();
    let r = draw(&mut s, &with_stages(6));
    let second = r["handles"]["table"]["layout"].as_str().unwrap().to_string();
    assert_ne!(Value::String(second.clone()), r["layout"]);
    assert!(second.starts_with("Lift data"));
    assert!(r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "table_on_second_sheet"));
    let d = s.doc().unwrap();
    let blocks: Vec<String> = d
        .layout(&second)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Insert(i) => Some(i.block.clone()),
            _ => None,
        })
        .collect();
    assert!(blocks.iter().any(|b| b.starts_with("CRANEYE_TITLE_")), "its own title block: {blocks:?}");
    assert!(d.layout(&second).unwrap().entities.iter().all(|e| !matches!(e.kind, EntityKind::Viewport(_))), "a data sheet shows no drawing");
    // Drawing it small again takes the second sheet away.
    let mut plan = with_stages(6);
    draw(&mut s, &plan);
    plan = small();
    plan["id"] = json!("pier4-e101-set");
    draw(&mut s, &plan);
    assert!(s.doc().unwrap().layout(&second).is_none(), "the sheet the table no longer needs is gone");
}

#[test]
fn supplied_by_and_sources_are_listed() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    let all = block_texts(&s, &table_block(&r)).join(" ");
    for needle in [
        "Prepared by A. Engineer, Example Lifting LLC",
        "with Example coding agent",
        "2026-12-04T09:30:00+04:00",
        "Example crane load chart",
        "Table 3, 40 t counterweight, outriggers 6.4 x 7.0 m",
        "Site survey rev 2",
        "Civil engineer",
        "Wind speed limit",
        "9.8 m/s (chart note 4)",
    ] {
        assert!(all.contains(needle), "{needle:?} is not on the sheet: {all}");
    }
    // A source's file name is text for the engineer's records: never drawn.
    assert!(!all.contains("charts/example-crane.pdf"));
}

#[test]
fn long_text_wraps_then_is_shortened_with_a_warning() {
    let words = |n: usize| (0..n).map(|i| format!("w{i:03}")).collect::<Vec<_>>().join(" ");
    let mut s = Session::new();
    let mut p = small();
    // 60 characters fit one column's width in two lines or fewer: wrapped, whole.
    let medium = words(12);
    p["stages"][0]["cranes"][0]["figures"]["grossLoad"] = json!({"text": medium});
    let r = draw(&mut s, &p);
    assert!(!r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "figure_text_shortened_on_sheet"), "{:?}", r["warnings"]);
    assert!(block_texts(&s, &table_block(&r)).join(" ").contains(&medium));
    // 200 characters do not: three lines, the last cut with an ellipsis, and the warning.
    let long = words(40);
    assert_eq!(long.len(), 199);
    p["stages"][0]["cranes"][0]["figures"]["grossLoad"] = json!({"text": long});
    let mut s = Session::new();
    let r = draw(&mut s, &p);
    let warn: Vec<&Value> = r["warnings"].as_array().unwrap().iter().filter(|w| w["code"] == "figure_text_shortened_on_sheet").collect();
    assert_eq!(warn.len(), 1, "{:?}", r["warnings"]);
    assert_eq!(warn[0]["pointer"], json!("/stages/0/cranes/0/figures/grossLoad/text"));
    let texts = block_texts(&s, &table_block(&r));
    assert!(texts.iter().any(|t| t.ends_with('\u{2026}')), "{texts:?}");
    assert!(!texts.join(" ").contains(&long));
    // The whole text stays in the file kept in the drawing.
    let kept = stored(&s, "minimal").unwrap_or(Value::Null);
    assert_eq!(kept["stages"][0]["cranes"][0]["figures"]["grossLoad"]["text"], json!(long));
}

#[test]
fn table_survives_dxf_round_trip() {
    real_io();
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    let block = table_block(&r);
    let (texts, pts) = (block_texts(&s, &block), block_points(&s, &block));
    assert!(!texts.is_empty());
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap();
    assert_eq!(block_texts(&s, &block), texts);
    let after = block_points(&s, &block);
    assert_eq!(after.len(), pts.len());
    assert!(after.iter().zip(&pts).all(|(a, b)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6));
}

// ---------- Pair B review: the sheet fits its content, honest overwritten, safe rollback ----------

use cadcraft_engine::doc::{Space, entity_bounds};

/// The window a layout's viewport shows of model space: (centre, half width, half height), and the
/// scale it is at as `N` of 1:N for a drawing in `k` units a metre.
fn window(s: &Session, layout: &str, k: f64) -> ((f64, f64), f64, f64, f64) {
    let d = s.doc().unwrap();
    let l = d.layout(layout).unwrap();
    let vp = l
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(v) => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no viewport on {layout}"));
    let half_h = vp.view_height / 2.0;
    let half_w = half_h * vp.width / vp.height;
    let paper_per_unit = vp.height / vp.view_height;
    ((vp.view_center.x, vp.view_center.y), half_w, half_h, 1000.0 / (paper_per_unit * k))
}

/// The SCALE text of the title block on `layout`.
fn scale_text(s: &Session, layout: &str) -> String {
    let d = s.doc().unwrap();
    d.layout(layout)
        .unwrap()
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Insert(i) if i.block.starts_with("CRANEYE_TITLE_") => {
                i.attribs.iter().find(|a| a.tag == "SCALE").map(|a| a.text.value.clone())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Every model entity the plan drew lies inside the window of its sheet.
fn assert_inside_window(s: &Session, layout: &str, k: f64, what: &str) {
    let (c, hw, hh, _) = window(s, layout, k);
    let d = s.doc().unwrap();
    let mut n = 0;
    let mut all = cadcraft_engine::geom::Bounds2::EMPTY;
    for e in d.model.iter() {
        // What the plan drew: tagged, and not a marker that keeps its file.
        let tagged = xdata_of(&e.common.xdata, "CRANEYE_PLAN").is_some();
        if !tagged || e.common.layer == "LIFT-PLAN-DATA" {
            continue;
        }
        let b = entity_bounds(d, e, 0);
        if b.is_empty() {
            continue;
        }
        all = all.union(&b);
        n += 1;
        let tol = 1e-6 * (hw + hh);
        assert!(
            b.min.x >= c.0 - hw - tol && b.max.x <= c.0 + hw + tol && b.min.y >= c.1 - hh - tol && b.max.y <= c.1 + hh + tol,
            "{what}: an entity on {} reaches {:?}..{:?} outside the window centred {c:?} half {hw} x {hh}",
            e.common.layer,
            b.min,
            b.max
        );
    }
    assert!(n >= 3, "{what}: only {n} entities were checked");
    // The window is centred on what the plan drew, not on the model's extents (which count the
    // marker points that keep the file, at the origin).
    let tol = 1e-6 * (hw + hh);
    assert!(
        (all.center().x - c.0).abs() < tol && (all.center().y - c.1).abs() < tol,
        "{what}: window centre {c:?} is not the content's {:?}",
        all.center()
    );
}

/// A hostile big site: the crane far from a building and a road, thousands of metres apart.
fn big_site() -> Value {
    let mut p = example();
    p["cranes"][0]["position"]["at"] = json!([1500.0, -900.0]);
    p["site"]["objects"] = json!([
        {"id": "far-bldg", "kind": "building", "at": [-2000.0, 1500.0], "widthM": 80.0, "depthM": 40.0, "heightM": 20.0, "label": "Far building"},
        {"id": "far-road", "kind": "road", "at": [3200.0, 0.0], "rotationDeg": 90, "widthM": 400.0, "depthM": 9.0}
    ]);
    p["zones"] = json!([{"crane": "c1", "kind": "exclusion", "marginM": 5.0}]);
    p
}

#[test]
fn the_viewport_holds_everything_the_plan_drew_and_the_scale_label_is_true() {
    let mut cases: Vec<(&str, Value)> =
        vec![("example", example()), ("tandem", tandem()), ("minimal", minimal()), ("small", small()), ("big site", big_site())];
    // The same with a stated scale that cannot hold the content, and one that can.
    let mut tight = tandem();
    tight["titleBlock"] = json!({"scale": "1:20"});
    cases.push(("tandem at 1:20", tight));
    let mut huge = big_site();
    huge["titleBlock"] = json!({"scale": "1:50"});
    cases.push(("big site at 1:50", huge));
    for (name, plan) in cases {
        let mut s = Session::new();
        let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
        let r = draw(&mut s, &plan);
        let layout = r["layout"].as_str().unwrap().to_string();
        assert_inside_window(&s, &layout, k, name);
        // What the title block says is what the viewport shows.
        let label = scale_text(&s, &layout);
        let n: f64 = label.strip_prefix("1:").and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{name}: scale label {label:?}"));
        let (_, _, _, actual) = window(&s, &layout, k);
        assert!((actual - n).abs() < 1e-6 * n, "{name}: the label says 1:{n} and the viewport is at 1:{actual}");
    }
    // The shipped example states 1:200 and cannot hold it: it is drawn smaller, and says so.
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    let codes: Vec<&str> = r["warnings"].as_array().unwrap().iter().filter_map(|w| w["code"].as_str()).collect();
    assert!(codes.contains(&"scale_changed_to_fit"), "{codes:?}");
    assert_ne!(scale_text(&s, r["layout"].as_str().unwrap()), "1:200");
    // The big site's smallest text prints too small to read, and the sheet says so.
    let mut s = Session::new();
    let r = draw(&mut s, &big_site());
    let codes: Vec<&str> = r["warnings"].as_array().unwrap().iter().filter_map(|w| w["code"].as_str()).collect();
    assert!(codes.contains(&"scale_too_small_to_read"), "{codes:?}");
}

#[test]
fn a_stated_scale_that_fits_is_kept_and_other_text_stays_as_typed() {
    let mut s = Session::new();
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    let mut p = small();
    p["titleBlock"] = json!({"scale": "1:500"});
    let r = draw(&mut s, &p);
    let layout = r["layout"].as_str().unwrap().to_string();
    assert_eq!(scale_text(&s, &layout), "1:500");
    assert!(!r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "scale_changed_to_fit"));
    assert!((window(&s, &layout, k).3 - 500.0).abs() < 1e-6);
    assert_inside_window(&s, &layout, k, "1:500");
    // Text that is not 1:N stays as typed and the content is fitted to the sheet.
    let mut s = Session::new();
    p["titleBlock"] = json!({"scale": "NTS"});
    let r = draw(&mut s, &p);
    let layout = r["layout"].as_str().unwrap().to_string();
    assert_eq!(scale_text(&s, &layout), "NTS");
    assert_inside_window(&s, &layout, k, "NTS");
    // No scale given: the title block says the one used.
    let mut s = Session::new();
    p["titleBlock"] = json!({});
    let r = draw(&mut s, &p);
    assert!(scale_text(&s, r["layout"].as_str().unwrap()).starts_with("1:"));
}

#[test]
fn an_untouched_redraw_lists_nothing_overwritten() {
    for plan in [example(), tandem(), small()] {
        let mut s = Session::new();
        draw(&mut s, &plan);
        for round in 0..3 {
            let again = draw(&mut s, &plan);
            assert_eq!(again["overwritten"], json!([]), "redraw {round}");
        }
    }
}

#[test]
fn a_redraw_after_a_dxf_reopen_lists_nothing_overwritten() {
    real_io();
    let mut s = Session::new();
    draw(&mut s, &example());
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap();
    let again = draw(&mut s, &example());
    assert_eq!(again["overwritten"], json!([]));
}

/// The drawing as a user sees it: model and every layout (handles, layers, geometry), the layers
/// there are, the tab, and how far undo goes.
fn everything(s: &Session) -> String {
    let d = s.doc().unwrap();
    let mut out = String::new();
    for e in d.model.iter() {
        out.push_str(&format!("M {:?} {} {:?}\n", e.handle, e.common.layer, e.kind));
    }
    for l in d.layouts.iter() {
        for e in l.entities.iter() {
            out.push_str(&format!("L {} {:?} {} {:?}\n", l.name, e.handle, e.common.layer, e.kind));
        }
    }
    let mut layers: Vec<String> = d.layers.iter().map(|l| l.name.clone()).collect();
    layers.sort();
    out.push_str(&format!("layers {layers:?}\n"));
    let mut blocks: Vec<&String> = d.blocks.keys().collect();
    blocks.sort();
    out.push_str(&format!("blocks {blocks:?}\ntab {:?} undo {}\n", s.layout_space(), s.state().unwrap().undo.len()));
    out
}

#[test]
fn a_refusal_in_the_middle_of_a_draw_puts_everything_back() {
    // The user is in a layout of their own with a line in it, there is a hand-drawn line in model
    // space, and another plan is already drawn; the second stage asks for a radius no boom reaches
    // after most of the sheet is drawn.
    for user_tab in ["Mine", "Model"] {
        let mut s = Session::new();
        draw(&mut s, &tandem());
        s.execute("layout.new", &json!({"name": "Mine"})).unwrap();
        s.execute("layout.set", &json!({"name": "Model"})).unwrap();
        s.execute("line", &json!({"points": [[-900_000, 0], [-800_000, 0]]})).unwrap();
        s.execute("layout.set", &json!({"name": "Mine"})).unwrap();
        s.execute("line", &json!({"points": [[10, 10], [60, 60]]})).unwrap();
        s.execute("layout.set", &json!({"name": user_tab})).unwrap();
        let before = everything(&s);
        let mut bad = example();
        bad["stages"][1]["cranes"][0]["pose"] = json!({"slewDeg": 25, "radiusM": 900.0});
        let r = s.execute("lift.plan.draw", &json!({ "plan": bad })).unwrap();
        assert_eq!(r["ok"], json!(false), "{r:#}");
        assert_eq!(r["errors"][0]["code"], json!("radius_unreachable"), "{r:#}");
        assert!(r["errors"][0]["pointer"].as_str().unwrap().starts_with("/stages/1/cranes/0/pose"), "{r:#}");
        assert_eq!(everything(&s), before, "a refusal after drawing most of the sheet left something behind (user on {user_tab})");
    }
}

#[test]
fn drawing_leaves_the_user_on_their_own_tab_and_undo_gives_everything_back() {
    let mut s = Session::new();
    s.execute("layout.new", &json!({"name": "Mine"})).unwrap();
    s.execute("layout.set", &json!({"name": "Mine"})).unwrap();
    let before = everything(&s);
    draw(&mut s, &example());
    assert_eq!(s.layout_space(), Space::Paper("Mine".into()), "the user's tab stays current");
    s.undo().unwrap();
    assert_eq!(s.layout_space(), Space::Paper("Mine".into()));
    let after = everything(&s);
    // The undo count is what differs by the redo entry: compare the drawing itself.
    let strip = |t: &str| t.lines().filter(|l| !l.starts_with("tab ")).collect::<Vec<_>>().join("\n");
    assert_eq!(strip(&before), strip(&after));
}

#[test]
fn geometry_drawn_by_hand_does_not_pull_the_window() {
    let mut s = Session::new();
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    s.execute("line", &json!({"points": [[-5_000_000, -5_000_000], [-4_900_000, -4_900_000]]})).unwrap();
    s.execute("layout.set", &json!({"name": "Model"})).unwrap();
    s.execute("line", &json!({"points": [[7_000_000, 7_000_000], [7_100_000, 7_100_000]]})).unwrap();
    let r = draw(&mut s, &example());
    assert_inside_window(&s, r["layout"].as_str().unwrap(), k, "with hand-drawn geometry far away");
}

// ---------- Task 5: the geometry checks ----------

/// The geometry warnings of a draw result.
fn geometry(r: &Value) -> Vec<Value> {
    r["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == "geometry").cloned().collect()
}

fn find(r: &Value, code: &str) -> Value {
    geometry(r).into_iter().find(|w| w["code"] == code).unwrap_or_else(|| panic!("no {code} in {:#?}", r["warnings"]))
}

fn geometry_codes(r: &Value) -> Vec<String> {
    geometry(r).iter().filter_map(|w| w["code"].as_str().map(str::to_string)).collect()
}

fn small_with(f: &dyn Fn(&mut Value)) -> Value {
    let mut p = small();
    f(&mut p);
    p
}

#[test]
fn radius_mismatch_names_both_numbers_and_draws_the_angle() {
    let mut s = Session::new();
    let r = draw(&mut s, &small_with(&|p| p["stages"][0]["cranes"][0]["pose"] = json!({"slewDeg": 90, "boomAngleDeg": 60, "radiusM": 5.0})));
    let w = find(&r, "radius_mismatch");
    assert_eq!(w["pointer"], json!("/stages/0/cranes/0/pose/radiusM"));
    assert_eq!(w["stated"], json!(5.0));
    let drawn = w["drawn"].as_f64().unwrap();
    assert!(drawn > 10.0, "{drawn}");
    // Not fixed: the crane is at the angle the file gave, and its hook is where that puts it.
    let c = h(&r["handles"]["cranes"]["c1"]["lift"]["plan"]);
    let i = inspect(&mut s, c);
    assert_eq!(i["params"]["boom"]["angleDeg"].as_f64(), Some(60.0));
    assert!((i["anchors"]["radiusM"].as_f64().unwrap() - drawn).abs() < 1e-6);
}

#[test]
fn an_unreachable_hook_height_is_reported_and_drawn_as_near_as_it_can_be() {
    let mut s = Session::new();
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    let r = draw(&mut s, &small_with(&|p| p["stages"][0]["cranes"][0]["pose"] = json!({"slewDeg": 90, "boomAngleDeg": 60, "hookHeightM": 900.0})));
    let w = find(&r, "hook_height_unreachable");
    assert_eq!(w["pointer"], json!("/stages/0/cranes/0/pose/hookHeightM"));
    assert_eq!(w["stated"], json!(900.0));
    let drawn = w["drawn"].as_f64().unwrap();
    let c = h(&r["handles"]["cranes"]["c1"]["lift"]["elevation"]);
    let hook_y = inspect(&mut s, c)["anchors"]["hook"][1].as_f64().unwrap() / k;
    assert!((hook_y - drawn).abs() < 1e-6 && drawn < 900.0, "the hook is drawn at {hook_y} and the check says {drawn}");
}

#[test]
fn a_load_that_is_not_under_its_hook_is_reported_where_it_was_expected() {
    let mut s = Session::new();
    let r = draw(&mut s, &small_with(&|p| p["stages"][0]["cranes"][0]["loadAt"] = json!([100.0, 100.0])));
    let w = find(&r, "load_not_under_hook");
    assert_eq!(w["pointer"], json!("/stages/0/cranes/0/loadAt"));
    assert_eq!(w["at"], json!([100.0, 100.0]));
    assert!(w["drawn"].as_f64().unwrap() > 50.0);
    // The load is on the hook, not moved to where the file expected it.
    let load = h(&r["handles"]["loads"][0]["handle"]);
    assert!(inspect(&mut s, load)["attachedTo"].is_string());
}

#[test]
fn tandem_hooks_that_are_not_over_picks_are_reported() {
    let mut s = Session::new();
    let r = draw(&mut s, &tandem());
    let w = find(&r, "tandem_hooks_not_over_picks");
    assert_eq!(w["pointer"], json!("/stages/0/cranes/1/pose"));
    assert_eq!(w["crane"], json!("tail"));
    assert!(w["drawn"].as_f64().unwrap() > 0.5);
    // The first crane is the one holding the load: no check against itself.
    assert!(!geometry(&r).iter().any(|c| c["code"] == "tandem_hooks_not_over_picks" && c["crane"] == "main"));
}

#[test]
fn rigging_legs_too_short_is_reported() {
    let mut s = Session::new();
    let r = draw(&mut s, &small_with(&|p| p["rigging"] = json!([{"id": "r", "crane": "c1", "load": "l", "kind": "sling2Leg", "legM": 0.2}])));
    let w = find(&r, "rigging_legs_too_short");
    assert_eq!(w["pointer"], json!("/rigging/0"));
    assert!(w["drawn"].as_f64().unwrap() < w["stated"].as_f64().unwrap());
}

fn with_building(at: [f64; 2], height: f64) -> Value {
    small_with(&|p| p["site"] = json!({"objects": [{"id": "b", "kind": "building", "at": at, "widthM": 8, "depthM": 8, "heightM": height}]}))
}

#[test]
fn a_boom_through_a_building_is_reported_and_not_moved() {
    let mut s = Session::new();
    let r = draw(&mut s, &with_building([0.0, 8.0], 60.0));
    let w = find(&r, "boom_clashes_with_site_object");
    assert_eq!(w["pointer"], json!("/site/objects/0"));
    assert_eq!(w["stated"], json!(60.0));
    assert!(w["drawn"].as_f64().unwrap() < 60.0);
    let c = h(&r["handles"]["cranes"]["c1"]["lift"]["plan"]);
    assert_eq!(inspect(&mut s, c)["params"]["boom"]["angleDeg"].as_f64(), Some(60.0));
    // A low building the boom passes over is no clash.
    let mut s = Session::new();
    let r = draw(&mut s, &with_building([0.0, 8.0], 3.0));
    assert!(!geometry_codes(&r).contains(&"boom_clashes_with_site_object".to_string()), "{:?}", geometry_codes(&r));
}

#[test]
fn a_load_over_a_tall_building_is_reported() {
    let mut s = Session::new();
    // The hook is about 20 m out along the boom (slew 90 is north).
    let r = draw(&mut s, &with_building([0.0, 20.0], 100.0));
    let codes = geometry_codes(&r);
    assert!(codes.contains(&"load_clashes_with_site_object".to_string()), "{codes:?}");
    let w = find(&r, "load_clashes_with_site_object");
    assert_eq!(w["pointer"], json!("/site/objects/0"));
    assert_eq!(w["stated"], json!(100.0));
}

#[test]
fn a_load_hanging_below_the_ground_is_reported() {
    let mut s = Session::new();
    let r = draw(&mut s, &small_with(&|p| p["stages"][0]["cranes"][0]["pose"] = json!({"slewDeg": 90, "boomAngleDeg": 60, "hookHeightM": 1.0})));
    let w = find(&r, "load_below_ground");
    assert!(w["drawn"].as_f64().unwrap() < 0.0);
}

#[test]
fn a_slew_on_a_non_slewing_type_is_guarded() {
    let mut p = minimal();
    p["cranes"][0]["type"] = json!("pickAndCarry");
    p["stages"][0]["cranes"][0]["pose"] = json!({"boomAngleDeg": 30});
    let mut plan = cadcraft_liftplan::parse(p.to_string().as_bytes()).unwrap_or_else(|e| panic!("{e:#?}"));
    assert!(cadcraft_liftplan::checks::check_model(&plan).is_empty());
    plan.stages[0].cranes[0].pose.slew_deg = Some(30.0);
    let c = cadcraft_liftplan::checks::check_model(&plan);
    assert_eq!(c.iter().map(|x| x.code).collect::<Vec<_>>(), ["slew_ignored_on_non_slewing_type"]);
    assert_eq!(c[0].pointer, "/stages/0/cranes/0/pose/slewDeg");
}

#[test]
fn an_outrigger_pad_over_a_wheel_is_reported() {
    let mut s = Session::new();
    let r = draw(&mut s, &small_with(&|p| p["cranes"][0]["dims"] = json!({"outriggerSpreadLongM": 9.2})));
    let w = find(&r, "outrigger_station_over_wheel");
    assert_eq!(w["pointer"], json!("/cranes/0/dims"));
    // The outriggers are drawn where the dimension puts them: nothing was moved off the wheel.
    let c = h(&r["handles"]["cranes"]["c1"]["lift"]["elevation"]);
    let eff = inspect(&mut s, c)["effectiveDims"]["outriggerSpreadLongM"].as_f64().unwrap();
    assert!((eff - 9.2).abs() < 1e-9, "{eff}");
}

#[test]
fn the_consistent_example_has_no_geometry_warnings() {
    let mut s = Session::new();
    let r = draw(&mut s, &example());
    assert_eq!(geometry_codes(&r), Vec::<String>::new(), "{:#?}", geometry(&r));
}

fn without_figures(mut p: Value) -> Value {
    fn strip(v: &mut Value) {
        match v {
            Value::Object(m) => {
                for key in ["figures", "weight", "description", "model", "liftData", "notes", "sources", "suppliedBy"] {
                    m.remove(key);
                }
                m.values_mut().for_each(strip);
            }
            Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut p);
    p
}

#[test]
fn checks_never_read_figures() {
    for plan in [
        tandem(),
        with_building([0.0, 8.0], 60.0),
        small_with(&|p| p["stages"][0]["cranes"][0]["pose"] = json!({"slewDeg": 90, "boomAngleDeg": 60, "radiusM": 5.0})),
    ] {
        let mut a = plan.clone();
        a["stages"][0]["cranes"][0]["figures"] = json!({"capacity": {"text": "9 t", "value": 9}, "utilisation": {"text": "99 %", "value": 99}});
        let (mut s1, mut s2) = (Session::new(), Session::new());
        let with = geometry(&draw(&mut s1, &a));
        let without = geometry(&draw(&mut s2, &without_figures(a)));
        assert!(!with.is_empty());
        assert_eq!(with, without, "removing every figure changed the checks");
    }
}

#[test]
fn warnings_are_markers_on_a_non_plotting_layer_and_replaced_on_redraw() {
    let mut s = Session::new();
    let plan = with_building([0.0, 8.0], 60.0);
    let r = draw(&mut s, &plan);
    let located = geometry(&r).iter().filter(|w| w["at"].is_array()).count();
    assert!(located >= 1);
    let markers = |s: &Session| s.doc().unwrap().model.iter().filter(|e| e.common.layer == "LIFT-CHECKS").count();
    assert_eq!(markers(&s), located);
    assert_eq!(s.doc().unwrap().layer("LIFT-CHECKS").map(|l| l.plot), Some(false), "not plotted");
    assert!(s.doc().unwrap().layouts.iter().all(|l| l.entities.iter().all(|e| e.common.layer != "LIFT-CHECKS")), "none on a sheet");
    // Drawing again replaces them; fixing the plan takes them away.
    draw(&mut s, &plan);
    assert_eq!(markers(&s), located);
    draw(&mut s, &with_building([0.0, 8.0], 3.0));
    assert_eq!(markers(&s), 0);
}

#[test]
fn lift_plan_checks_gives_back_the_last_draws_notices_even_after_a_save() {
    real_io();
    let mut s = Session::new();
    assert!(s.execute("lift.plan.checks", &json!({})).is_err(), "no plan drawn yet");
    let r = draw(&mut s, &with_building([0.0, 8.0], 60.0));
    let got = s.execute("lift.plan.checks", &json!({})).unwrap();
    assert_eq!(got["checks"], r["warnings"]);
    assert_eq!(got["planId"], json!("minimal"));
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap();
    assert_eq!(s.execute("lift.plan.checks", &json!({"planId": "minimal"})).unwrap()["checks"], r["warnings"]);
    assert!(s.execute("lift.plan.checks", &json!({"planId": "nothing"})).is_err());
    assert!(s.execute("lift.plan.checks", &json!({"planId": 7})).is_err());
}

// ---------- Task 6: read back and export ----------

fn scratch_folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("craneye-lift-export-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn read_returns_the_file_as_drawn() {
    let mut s = Session::new();
    let r = draw(&mut s, &small());
    let got = s.execute("lift.plan.read", &json!({})).unwrap();
    assert_eq!(got["planId"], r["planId"]);
    assert_eq!(got["plan"]["id"], json!("minimal"));
    assert!(got["plan"]["cranes"].is_array() && got["plan"]["stages"].is_array());
    let stage = &got["drawn"]["c1"]["lift"];
    assert_eq!(stage["boomAngleDeg"].as_f64().map(f64::round), Some(60.0));
    assert!(stage["radiusM"].as_f64().unwrap() > 1.0 && stage["effectiveDims"].is_object());
    assert_eq!(got["changedSinceDraw"], json!([]));
    assert_eq!(got["editedByHand"], json!([]));
    assert!(got["disclaimer"].as_str().unwrap().contains("not checked by Craneye"));
    // Reading is not a change: the drawing is what it was, and a second read says the same.
    let again = s.execute("lift.plan.read", &json!({})).unwrap();
    assert_eq!(got, again);
}

#[test]
fn read_reports_a_dragged_boom_as_changed_since_draw() {
    let mut s = Session::new();
    let r = draw(&mut s, &small());
    let before = s.execute("lift.plan.read", &json!({})).unwrap();
    let crane = h(&r["handles"]["cranes"]["c1"]["lift"]["plan"]);
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40.0}}})).unwrap();
    let after = s.execute("lift.plan.read", &json!({})).unwrap();
    let moved = after["changedSinceDraw"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["pointer"] == "/stages/0/cranes/0/pose/boomAngleDeg")
        .unwrap_or_else(|| panic!("{after:#}"));
    assert_eq!(moved["stated"].as_f64().map(f64::round), Some(60.0));
    assert_eq!(moved["drawing"].as_f64().map(f64::round), Some(40.0));
    assert!(after["editedByHand"].as_array().unwrap().iter().any(|e| e["handle"] == json!(crane.hex())));
    // The file kept in the drawing is the engineer's: still as drawn, not rewritten to 40.
    assert_eq!(before["plan"], after["plan"]);
    assert_eq!(after["plan"]["stages"][0]["cranes"][0]["pose"]["boomAngleDeg"].as_f64().map(f64::round), Some(60.0));
    // Drawing again puts the drawing back to the file, and the difference goes.
    draw(&mut s, &small());
    assert_eq!(s.execute("lift.plan.read", &json!({})).unwrap()["changedSinceDraw"], json!([]));
}

#[test]
fn read_without_a_plan_or_with_a_wrong_id_is_an_error() {
    let mut s = Session::new();
    assert!(s.execute("lift.plan.read", &json!({})).is_err());
    draw(&mut s, &small());
    assert!(s.execute("lift.plan.read", &json!({"planId": "other"})).is_err());
    assert!(s.execute("lift.plan.read", &json!({"planId": 3})).is_err());
}

#[test]
fn export_writes_pdf_and_dxf_and_returns_paths() {
    real_io();
    let dir = scratch_folder("write");
    let mut s = Session::new();
    draw(&mut s, &small());
    let r = s.execute("lift.plan.export", &json!({"name": "crane-lift", "folder": dir.to_string_lossy()})).unwrap();
    let files = r["files"].as_array().unwrap();
    let path_of = |f: &str| files.iter().find(|x| x["format"] == f).and_then(|x| x["path"].as_str()).unwrap_or_else(|| panic!("{r:#}")).to_string();
    let (pdf, dxf) = (path_of("pdf"), path_of("dxf"));
    assert!(pdf.ends_with("crane-lift.pdf") && dxf.ends_with("crane-lift.dxf"));
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // The sheet is A3 landscape: 420 x 297 mm is 1190.55 x 841.89 points.
    let text = String::from_utf8_lossy(&bytes);
    let media = text.split("/MediaBox").nth(1).unwrap_or_else(|| panic!("no MediaBox"));
    let nums: Vec<f64> = media.split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|t| t.parse().ok()).take(4).collect();
    assert!((nums[2] - 1190.55).abs() < 1.0 && (nums[3] - 841.89).abs() < 1.0, "{nums:?}");
    // The saved DXF carries the table and the disclaimer on the sheet (what the web smoke asserts).
    let dxf_text = std::fs::read_to_string(&dxf).unwrap();
    assert!(dxf_text.contains("Capacity at radius") && dxf_text.contains("Figures supplied by the engineer; not checked by Craneye."));
    // The DXF reopens with the plan stored, and it can be read back.
    let mut t = Session::new();
    t.execute("open", &json!({"path": dxf})).unwrap();
    let back = t.execute("lift.plan.read", &json!({})).unwrap();
    assert_eq!(back["plan"]["id"], json!("minimal"));
    // For looking at: CADCRAFT_LIFT_SHOTS=<folder> keeps the example's exported PDF there.
    if let Some(shots) = std::env::var_os("CADCRAFT_LIFT_SHOTS") {
        let mut e = Session::new();
        draw(&mut e, &example());
        let r = e.execute("lift.plan.export", &json!({"name": "t6-export-example", "formats": ["pdf"], "folder": dir.to_string_lossy()})).unwrap();
        for f in r["files"].as_array().unwrap() {
            let from = f["path"].as_str().unwrap();
            let _ = std::fs::copy(from, std::path::Path::new(&shots).join(std::path::Path::new(from).file_name().unwrap()));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_without_a_folder_returns_the_bytes() {
    real_io();
    let mut s = Session::new();
    draw(&mut s, &small());
    let r = s.execute("lift.plan.export", &json!({"name": "x", "formats": ["dxf"]})).unwrap();
    let f = &r["files"][0];
    assert_eq!(f["format"], json!("dxf"));
    assert_eq!(f["name"], json!("x.dxf"));
    assert!(f["bytes"].as_str().is_some_and(|b| b.len() > 100) && f.get("path").is_none());
}

#[test]
fn export_refuses_to_overwrite_without_the_flag() {
    real_io();
    let dir = scratch_folder("overwrite");
    let mut s = Session::new();
    draw(&mut s, &small());
    let p = json!({"name": "plan", "formats": ["pdf", "dxf"], "folder": dir.to_string_lossy()});
    s.execute("lift.plan.export", &p).unwrap();
    std::fs::write(dir.join("plan.dxf"), b"mine").unwrap();
    // One output exists: nothing is written, not even the other one.
    std::fs::remove_file(dir.join("plan.pdf")).unwrap();
    let e = s.execute("lift.plan.export", &p).unwrap_err().to_string();
    assert!(e.contains("already exists") && e.contains("overwrite"), "{e}");
    assert_eq!(std::fs::read(dir.join("plan.dxf")).unwrap(), b"mine");
    assert!(!dir.join("plan.pdf").exists(), "a refused export wrote the PDF");
    let mut with = p.clone();
    with["overwrite"] = json!(true);
    s.execute("lift.plan.export", &with).unwrap();
    assert_ne!(std::fs::read(dir.join("plan.dxf")).unwrap(), b"mine");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_keeps_the_open_drawing_name() {
    real_io();
    let dir = scratch_folder("name");
    let mut s = Session::new();
    draw(&mut s, &small());
    let name = |s: &Session| s.state().map(|st| (st.title.clone(), st.path.clone())).unwrap();
    let before = name(&s);
    s.execute("lift.plan.export", &json!({"name": "elsewhere", "folder": dir.to_string_lossy()})).unwrap();
    assert_eq!(before, name(&s));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_read_export_params_never_panic() {
    real_io();
    let mut s = Session::new();
    draw(&mut s, &small());
    let long = "n".repeat(5000);
    let hostile = [
        json!(null),
        json!(7),
        json!("text"),
        json!([]),
        json!({"name": 5}),
        json!({"name": ""}),
        json!({"name": "../x"}),
        json!({"name": ".hidden"}),
        json!({"name": "a/b"}),
        json!({"name": "a\\b"}),
        json!({"name": long}),
        json!({"name": "ok", "formats": "pdf"}),
        json!({"name": "ok", "formats": []}),
        json!({"name": "ok", "formats": ["exe"]}),
        json!({"name": "ok", "folder": 3}),
        json!({"name": "ok", "folder": "\u{0}"}),
        json!({"name": "ok", "overwrite": "yes"}),
        json!({"name": "ok", "planId": []}),
        json!({"name": "ok\u{202e}"}),
        json!({"name": "ok", "folder": "/nonexistent-craneye-folder/\u{0}x"}),
    ];
    for p in &hostile {
        let _ = s.execute("lift.plan.export", p);
        let _ = s.execute("lift.plan.read", p);
    }
    // Still working afterwards.
    assert!(s.execute("lift.plan.read", &json!({})).is_ok());
}

// ---------- pair B and C review fixes ----------

#[test]
fn a_scale_text_that_is_not_a_usable_1_to_n_never_prints_a_scale_the_sheet_does_not_have() {
    for typed in ["2:1", "1:200 (A3)", "1:200 @ A3", "1:0", "1:-5", "1:NaN", "1:inf", "50%", "1:", "scale 1"] {
        let mut s = Session::new();
        let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
        let mut p = small();
        p["titleBlock"] = json!({"scale": typed});
        let r = draw(&mut s, &p);
        let layout = r["layout"].as_str().unwrap().to_string();
        let label = scale_text(&s, &layout);
        let used = window(&s, &layout, k).3;
        let n: f64 = label.strip_prefix("1:").unwrap_or_else(|| panic!("{typed:?} printed {label:?}")).parse().unwrap();
        assert!((n - used).abs() < 1e-6 * n.max(1.0), "{typed:?}: the label says 1:{n} and the sheet is at 1:{used}");
        let warned =
            r["warnings"].as_array().unwrap().iter().any(|w| w["code"] == "scale_changed_to_fit" && w["message"].as_str().unwrap().contains("1:N"));
        assert!(warned, "{typed:?}: no warning in {:#?}", r["warnings"]);
        assert_inside_window(&s, &layout, k, typed);
    }
    // Words with no digit are the engineer's own and stay as typed.
    for typed in ["NTS", "As shown"] {
        let mut s = Session::new();
        let mut p = small();
        p["titleBlock"] = json!({"scale": typed});
        let r = draw(&mut s, &p);
        assert_eq!(scale_text(&s, r["layout"].as_str().unwrap()), typed);
    }
}

#[test]
fn the_ladder_has_a_step_between_1_to_250_and_1_to_500() {
    // A sheet whose content needs about 1:300 is not pushed to 1:500.
    let mut s = Session::new();
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    let r = draw(&mut s, &example());
    let layout = r["layout"].as_str().unwrap().to_string();
    let n = window(&s, &layout, k).3;
    assert!([250.0, 300.0, 400.0].iter().any(|v| (v - n).abs() < 1e-6), "1:{n}");
}

/// A name that must never reach the file system, each tried in a folder of its own.
#[test]
fn export_names_that_could_leave_the_folder_or_name_a_device_are_refused() {
    real_io();
    let long = "n".repeat(101);
    let bad = [
        "../x",
        "/tmp/craneye-x",
        "a/b",
        "a\\b",
        "x\u{0}y",
        "..",
        ".",
        ".hidden",
        long.as_str(),
        "x\u{202e}y",
        "x\u{200b}y",
        "CON",
        "nul",
        "Prn.txt",
        "aux.pdf",
        "COM1",
        "lpt9.dxf",
        "trail.",
        "C:x",
        "a*b",
        "a?b",
        "a|b",
        "a\"b",
        "a<b>",
        "",
    ];
    for (i, name) in bad.iter().enumerate() {
        let dir = scratch_folder(&format!("badname-{i}"));
        let mut s = Session::new();
        draw(&mut s, &small());
        let e = s.execute("lift.plan.export", &json!({"name": name, "folder": dir.to_string_lossy()}));
        assert!(e.is_err(), "{name:?} was accepted: {e:?}");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "{name:?} wrote something");
        assert!(!dir.parent().unwrap().join("x").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
    // Ordinary names, a number, dots inside, a name that only starts like a device, still work.
    for (i, name) in ["plan-1.2", "Lift plan A3", "console", "COM0", "lpt", "ünïcode"].iter().enumerate() {
        let dir = scratch_folder(&format!("goodname-{i}"));
        let mut s = Session::new();
        draw(&mut s, &small());
        let r = s
            .execute("lift.plan.export", &json!({"name": name, "formats": ["dxf"], "folder": dir.to_string_lossy()}))
            .unwrap_or_else(|e| panic!("{name:?}: {e}"));
        assert!(std::path::Path::new(r["files"][0]["path"].as_str().unwrap()).is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Under the agent's folders an export writes inside the write folder and nowhere else.
#[test]
fn export_under_automation_roots_writes_only_inside_the_write_folder() {
    use cadcraft_engine::file_access::{AutomationRoots, confine};
    real_io();
    let case = |tag: &str| {
        let w = std::fs::canonicalize(scratch_folder(&format!("roots-{tag}-w"))).unwrap();
        let out = std::fs::canonicalize(scratch_folder(&format!("roots-{tag}-out"))).unwrap();
        let mut s = Session::new();
        draw(&mut s, &small());
        (w, out, s)
    };
    let count = |d: &std::path::Path| std::fs::read_dir(d).unwrap().count();
    let go = |s: &mut Session, w: &std::path::Path, params: Value| {
        let roots = AutomationRoots::new(None, Some(w)).unwrap();
        confine(roots.as_ref(), || s.execute("lift.plan.export", &params))
    };
    // A folder outside, and one reached through "..".
    let (w, out, mut s) = case("outside");
    assert!(go(&mut s, &w, json!({"name": "p", "folder": out.to_string_lossy()})).is_err());
    assert_eq!(count(&out), 0);
    let up = w.join("..").join(out.file_name().unwrap());
    assert!(go(&mut s, &w, json!({"name": "p", "folder": up.to_string_lossy()})).is_err());
    assert_eq!(count(&out), 0);
    // Inside: written.
    let r = go(&mut s, &w, json!({"name": "p", "folder": w.to_string_lossy()})).unwrap();
    assert_eq!(r["files"].as_array().unwrap().len(), 2, "the sheet and the DXF");
    assert!(w.join("p.dxf").is_file());
    #[cfg(unix)]
    {
        // A link to a folder outside, and a link to a file outside, with and without overwrite.
        let (w, out, mut s) = case("linkdir");
        std::os::unix::fs::symlink(&out, w.join("link")).unwrap();
        assert!(go(&mut s, &w, json!({"name": "p", "folder": w.join("link").to_string_lossy()})).is_err());
        assert_eq!(count(&out), 0);
        for overwrite in [false, true] {
            let (w, out, mut s) = case(&format!("linkfile-{overwrite}"));
            std::fs::write(out.join("target.dxf"), b"mine").unwrap();
            std::os::unix::fs::symlink(out.join("target.dxf"), w.join("p.dxf")).unwrap();
            let e = go(&mut s, &w, json!({"name": "p", "formats": ["dxf"], "folder": w.to_string_lossy(), "overwrite": overwrite}));
            assert!(e.is_err(), "overwrite {overwrite}: {e:?}");
            assert_eq!(std::fs::read(out.join("target.dxf")).unwrap(), b"mine");
        }
    }
    // With no write folder at all nothing is written anywhere.
    let (_, out, mut s) = case("nowrite");
    let roots = AutomationRoots::new(Some(&out), None).unwrap();
    let e = confine(roots.as_ref(), || s.execute("lift.plan.export", &json!({"name": "p", "folder": out.to_string_lossy()})));
    assert!(e.is_err());
    assert_eq!(count(&out), 0);
}

#[test]
fn an_export_says_the_disclaimer() {
    real_io();
    let mut s = Session::new();
    draw(&mut s, &small());
    let r = s.execute("lift.plan.export", &json!({"name": "x", "formats": ["dxf"]})).unwrap();
    assert_eq!(r["disclaimer"], json!("Figures supplied by the engineer; not checked by Craneye."));
}

/// The fingerprint rounds numbers to a millionth: a float that re-reads a hair differently is not
/// a change by hand, a real move is.
#[test]
fn a_float_that_re_reads_differently_is_not_a_hand_change_but_a_real_move_is() {
    let mut s = Session::new();
    let r = draw(&mut s, &small());
    let crane = h(&r["handles"]["cranes"]["c1"]["lift"]["plan"]);
    s.execute("move", &json!({"handles": [crane.hex()], "delta": [1e-9, 0.0]})).unwrap();
    let again = draw(&mut s, &small());
    assert_eq!(again["overwritten"], json!([]), "a move of a billionth is listed");
    let crane = h(&again["handles"]["cranes"]["c1"]["lift"]["plan"]);
    s.execute("move", &json!({"handles": [crane.hex()], "delta": [1e-3, 0.0]})).unwrap();
    let third = draw(&mut s, &small());
    assert!(third["overwritten"].as_array().unwrap().iter().any(|v| *v == json!(crane.hex())), "{}", third["overwritten"]);
}

// ---------- a plan read from a path ----------

#[test]
fn a_plan_can_be_read_from_a_path_inside_the_read_folder_and_nowhere_else() {
    use cadcraft_engine::file_access::{AutomationRoots, confine};
    real_io();
    let (rd, out) = (std::fs::canonicalize(scratch_folder("path-r")).unwrap(), std::fs::canonicalize(scratch_folder("path-out")).unwrap());
    let text = serde_json::to_string(&small()).unwrap();
    std::fs::write(rd.join("plan.json"), &text).unwrap();
    std::fs::write(out.join("plan.json"), &text).unwrap();
    let roots = AutomationRoots::new(Some(&rd), None).unwrap();
    let mut s = Session::new();
    let inside = rd.join("plan.json").to_string_lossy().into_owned();
    let outside = out.join("plan.json").to_string_lossy().into_owned();
    confine(roots.as_ref(), || {
        let v = s.execute("lift.plan.validate", &json!({"path": inside})).unwrap();
        assert_eq!(v["ok"], json!(true), "{v}");
        let e = s.execute("lift.plan.validate", &json!({"path": outside})).unwrap_err().to_string();
        assert!(e.contains("outside"), "{e}");
        assert!(s.execute("lift.plan.draw", &json!({"path": outside})).is_err());
        let before = s.doc().unwrap().model.len();
        let d = s.execute("lift.plan.draw", &json!({"path": inside})).unwrap();
        assert_eq!(d["ok"], json!(true), "{d}");
        assert!(s.doc().unwrap().model.len() > before);
    });
    // One way of giving the plan, not two; the wrong kind of path; a null is not given.
    for p in [json!({"plan": small(), "path": inside}), json!({"text": text, "path": inside}), json!({"path": 5}), json!({"path": null}), json!({})] {
        assert!(s.execute("lift.plan.validate", &p).is_err(), "{p}");
    }
    assert_eq!(s.execute("lift.plan.validate", &json!({"plan": small(), "path": null})).unwrap()["ok"], json!(true));
    // A file that is too big is refused before it is read.
    let big = rd.join("big.json");
    std::fs::File::create(&big).unwrap().set_len(8 * 1024 * 1024 + 1).unwrap();
    let e = s.execute("lift.plan.validate", &json!({"path": big.to_string_lossy()})).unwrap_err().to_string();
    assert!(e.contains("larger than 8 MiB"), "{e}");
    for d in [&rd, &out] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// m5: a path that is not a plain file is refused before it is opened: a pipe would hold the
/// caller until someone writes to it.
#[cfg(unix)]
#[test]
fn a_plan_path_that_is_a_pipe_or_a_device_is_refused_without_blocking() {
    let dir = std::env::temp_dir().join(format!("craneye-plan-fifo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let fifo = dir.join("plan.fifo");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status().map(|s| s.success()).unwrap_or(false);
    let (tx, rx) = std::sync::mpsc::channel();
    let targets = if made { vec![fifo.to_string_lossy().into_owned(), "/dev/null".into()] } else { vec!["/dev/null".into()] };
    for target in targets {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut s = Session::new();
            let _ = tx.send((target.clone(), s.execute("lift.plan.validate", &json!({ "path": target })).err().map(|e| e.to_string())));
        });
    }
    drop(tx);
    let mut seen = 0;
    while let Ok((target, err)) = rx.recv_timeout(std::time::Duration::from_secs(10)) {
        let err = err.unwrap_or_default();
        assert!(err.contains("not a plain file"), "{target}: {err}");
        seen += 1;
    }
    assert!(seen >= 1 && (!made || seen == 2), "a path blocked the command ({seen} answered)");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With no folder chosen for it an agent's export names none: the engine itself refuses a `folder`
/// (not only the policy in front of it), and writes nothing.
#[test]
fn an_agents_export_with_a_folder_and_no_roots_is_refused_by_the_engine() {
    real_io();
    let dir = scratch_folder("agent-no-roots");
    let mut s = Session::new();
    draw(&mut s, &small());
    let e = cadcraft_engine::file_access::agent(None, || {
        s.execute("lift.plan.export", &json!({"name": "agent-out", "formats": ["dxf"], "folder": dir.to_string_lossy()}))
    })
    .unwrap_err()
    .to_string();
    assert!(e.contains("folder") || e.contains("files"), "{e}");
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none(), "a file was written");
    // Without a folder the same request returns the files in the reply.
    let r = cadcraft_engine::file_access::agent(None, || s.execute("lift.plan.export", &json!({"name": "agent-out", "formats": ["dxf"]}))).unwrap();
    assert!(r["files"][0]["bytes"].is_string() || r["files"][0]["base64"].is_string() || r["files"][0].is_object(), "{r:#}");
}
