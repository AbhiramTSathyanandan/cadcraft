//! Craneye CAD attachment: a load or rigging hangs from a crane's hook (`lift.attach`,
//! `lift.detach`) and follows it through every later command, in the same undo step. A copy is
//! never attached, a load moved on its own leaves the hook, and a crane that goes away leaves its
//! load where it was, detached.

use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::lift::{LiftKind, metres_scale};
use cadcraft_engine::doc::{EntityKind, Handle, RawTag};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn place(s: &mut Session, p: Value) -> Handle {
    let r = s.execute("lift.place", &p).unwrap_or_else(|e| panic!("{p}: {e}"));
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap()
}

fn pt(v: &Value) -> Vec2 {
    Vec2::new(v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn inspect(s: &mut Session, h: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap_or_else(|e| panic!("inspect {}: {e}", h.hex()))
}

fn hook(s: &mut Session, crane: Handle) -> Vec2 {
    pt(&inspect(s, crane)["anchors"]["hook"])
}

fn insert_at(s: &Session, h: Handle) -> Vec2 {
    match &s.doc().unwrap().entity(h).unwrap_or_else(|| panic!("{} is gone", h.hex())).kind {
        EntityKind::Insert(i) => Vec2::new(i.insert.x, i.insert.y),
        k => panic!("{k:?}"),
    }
}

/// The top centre of an unturned, unscaled elevation load: where it hangs from.
fn top_centre(s: &Session, load: Handle) -> Vec2 {
    let d = s.doc().unwrap();
    let k = metres_scale(d.header.i64("INSUNITS", 0));
    let h = match d.lift_of(load).map(|p| &p.kind) {
        Some(LiftKind::Load(l)) => l.height_m,
        k => panic!("not a load: {k:?}"),
    };
    insert_at(s, load) + Vec2::new(0.0, h * k)
}

fn attached_to(s: &mut Session, h: Handle) -> Value {
    inspect(s, h)["attachedTo"].clone()
}

fn near(a: Vec2, b: Vec2, tol: f64) -> bool {
    (a - b).len() <= tol
}

/// An all-terrain crane and a box load beside it, both in elevation, the load attached.
fn crane_and_load(s: &mut Session) -> (Handle, Handle) {
    let crane = place(s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let load = place(s, json!({"type": "load", "view": "elevation", "at": [40_000, 0]}));
    s.execute("lift.attach", &json!({"handle": load.hex(), "to": crane.hex()})).unwrap();
    (crane, load)
}

fn assert_hanging(s: &mut Session, crane: Handle, load: Handle, when: &str) {
    let (top, at) = (top_centre(s, load), hook(s, crane));
    assert!(near(top, at, 1e-6), "{when}: the load's top {top:?} is not on the hook {at:?}");
    assert_eq!(attached_to(s, load), json!(crane.hex()), "{when}");
}

#[test]
fn anchored_load_follows_hook() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    assert_hanging(&mut s, crane, load, "attach");
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert_hanging(&mut s, crane, load, "lift.set");
    s.execute("lift.grip", &json!({"handle": crane.hex(), "grip": "hookDrop", "value": 9})).unwrap();
    assert_hanging(&mut s, crane, load, "lift.grip");
    s.execute("lift.radius", &json!({"handle": crane.hex(), "radiusM": 15})).unwrap();
    assert_hanging(&mut s, crane, load, "lift.radius");
    // The interactive grip edit too.
    let tip = pt(&inspect(&mut s, crane)["anchors"]["boomTip"]);
    let pivot = pt(&inspect(&mut s, crane)["anchors"]["boomPivot"]);
    s.start_lift_grip(crane, cadcraft_engine::doc::lift::GripId::BoomLength).unwrap();
    s.input(Input::Point(pivot + (tip - pivot) * 1.1)).unwrap();
    assert_hanging(&mut s, crane, load, "grip edit");
    s.execute("move", &json!({"handles": [crane.hex()], "delta": [7000, -2000]})).unwrap();
    assert_hanging(&mut s, crane, load, "move");
    s.execute("rotate", &json!({"handles": [crane.hex()], "base": [7000, -2000], "angle": 15})).unwrap();
    assert_hanging(&mut s, crane, load, "rotate");
}

#[test]
fn deleting_the_crane_detaches_not_deletes() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let at = insert_at(&s, load);
    let before = s.log.len();
    s.execute("erase", &json!({"handles": [crane.hex()]})).unwrap();
    assert!(s.doc().unwrap().entity(load).is_some(), "the load was deleted with its crane");
    assert!(near(insert_at(&s, load), at, 1e-9), "the load moved");
    assert_eq!(attached_to(&mut s, load), Value::Null);
    let said = s.log[before..].join("\n");
    assert!(said.contains("Detached") && said.contains(&load.hex()), "{said}");
    // ONE undo brings back the crane and the attachment.
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(crane).is_some());
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()));
}

#[test]
fn undo_after_a_grip_edit_puts_the_load_back_too() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let at = insert_at(&s, load);
    s.execute("lift.grip", &json!({"handle": crane.hex(), "grip": "boomAngle", "value": 35})).unwrap();
    assert!(!near(insert_at(&s, load), at, 1e-6), "the load did not follow");
    s.undo().unwrap();
    assert!(near(insert_at(&s, load), at, 1e-9), "one undo did not put the load back");
    assert_hanging(&mut s, crane, load, "after undo");
}

#[test]
fn copied_load_is_detached() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let before: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    let log = s.log.len();
    s.execute("copy", &json!({"handles": [load.hex()], "delta": [0, -20_000]})).unwrap();
    let copy = s.doc().unwrap().model.iter().map(|e| e.handle).find(|h| !before.contains(h)).expect("a copy");
    assert_eq!(attached_to(&mut s, copy), Value::Null, "the copy is attached");
    assert!(s.log[log..].join("\n").contains(&copy.hex()), "no message about the copy: {:?}", &s.log[log..]);
    // The copy stays where it was put; the original still follows.
    let at = insert_at(&s, copy);
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 45}}})).unwrap();
    assert!(near(insert_at(&s, copy), at, 1e-9));
    assert_hanging(&mut s, crane, load, "original");
}

#[test]
fn copying_crane_and_load_together_gives_a_detached_load_copy() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let before: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.execute("copy", &json!({"handles": [crane.hex(), load.hex()], "delta": [100_000, 0]})).unwrap();
    let new: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).filter(|h| !before.contains(h)).collect();
    assert_eq!(new.len(), 2);
    for h in new {
        assert_eq!(attached_to(&mut s, h), Value::Null, "{} is attached", h.hex());
    }
    assert_hanging(&mut s, crane, load, "original");
}

#[test]
fn exploding_the_crane_detaches_its_load() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let at = insert_at(&s, load);
    s.execute("explode", &json!({"handles": [crane.hex()]})).unwrap();
    assert_eq!(attached_to(&mut s, load), Value::Null);
    assert!(near(insert_at(&s, load), at, 1e-9));
}

#[test]
fn moving_an_attached_load_alone_detaches_it() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let log = s.log.len();
    s.execute("move", &json!({"handles": [load.hex()], "delta": [3000, 0]})).unwrap();
    assert_eq!(attached_to(&mut s, load), Value::Null);
    assert!(s.log[log..].join("\n").contains("moved away from the hook"), "{:?}", &s.log[log..]);
    let at = insert_at(&s, load);
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 45}}})).unwrap();
    assert!(near(insert_at(&s, load), at, 1e-9), "a detached load still follows");
}

#[test]
fn moving_crane_and_load_together_keeps_it_attached() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    s.execute("move", &json!({"handles": [crane.hex(), load.hex()], "delta": [3000, 1000]})).unwrap();
    assert_hanging(&mut s, crane, load, "moved together");
}

#[test]
fn rigging_hangs_by_its_top() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "crawler_lattice", "view": "elevation", "at": [0, 0]}));
    let sling = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [30_000, 0]}));
    s.execute("lift.attach", &json!({"handle": sling.hex(), "to": crane.hex()})).unwrap();
    assert!(near(insert_at(&s, sling), hook(&mut s, crane), 1e-6));
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"slewDeg": 180}})).unwrap();
    assert!(near(insert_at(&s, sling), hook(&mut s, crane), 1e-6), "the sling did not follow a slew");
}

#[test]
fn site_objects_and_cranes_cannot_be_attached() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let other = place(&mut s, json!({"type": "tower", "view": "elevation", "at": [50_000, 0]}));
    let site = place(&mut s, json!({"type": "site", "view": "elevation", "at": [90_000, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [70_000, 0]}));
    let doc = s.doc().unwrap().clone();
    for h in [site, other] {
        let e = s.execute("lift.attach", &json!({"handle": h.hex(), "to": crane.hex()})).unwrap_err().to_string();
        assert!(e.contains("only loads and rigging can hang from a hook"), "{e}");
    }
    let e = s.execute("lift.attach", &json!({"handle": load.hex(), "to": site.hex()})).unwrap_err().to_string();
    assert!(e.contains("is not a crane"), "{e}");
    let e = s.execute("lift.attach", &json!({"handle": load.hex(), "to": crane.hex(), "anchor": "boomTip"})).unwrap_err().to_string();
    assert!(e.contains("`anchor` must be \"hook\" or \"bottom\""), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused attach changed the drawing");
}

#[test]
fn views_must_match() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let plan_load = place(&mut s, json!({"type": "load", "view": "plan", "at": [40_000, 0]}));
    let e = s.execute("lift.attach", &json!({"handle": plan_load.hex(), "to": crane.hex()})).unwrap_err().to_string();
    assert!(e.contains("a plan-view load cannot hang from an elevation-view crane"), "{e}");
    let plan_crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 50_000]}));
    let elev_load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [40_000, 50_000]}));
    let e = s.execute("lift.attach", &json!({"handle": elev_load.hex(), "to": plan_crane.hex()})).unwrap_err().to_string();
    assert!(e.contains("an elevation-view load cannot hang from a plan-view crane"), "{e}");
    // Plan to plan works: the load's centre sits on the hook.
    s.execute("lift.attach", &json!({"handle": plan_load.hex(), "to": plan_crane.hex()})).unwrap();
    assert!(near(insert_at(&s, plan_load), hook(&mut s, plan_crane), 1e-6));
}

#[test]
fn detach_and_the_interactive_forms() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [40_000, 0]}));
    // Pickfirst load, then the crane picked by handle.
    s.set_selection(vec![load]);
    s.start("lift.attach").unwrap();
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(&s).message);
    assert_eq!(prompt.as_deref(), Some("Select the crane"));
    s.input(Input::Pick(vec![crane])).unwrap();
    assert!(s.running.is_none());
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()));
    let r = s.execute("lift.detach", &json!({"handle": load.hex()})).unwrap();
    assert_eq!(r["detached"], json!(true));
    assert_eq!(attached_to(&mut s, load), Value::Null);
    let r = s.execute("lift.detach", &json!({"handle": load.hex()})).unwrap();
    assert_eq!(r["detached"], json!(false));
    // Nothing selected: it asks for the load first.
    s.set_selection(Vec::new());
    s.start("lift.attach").unwrap();
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(&s).message);
    assert_eq!(prompt.as_deref(), Some("Select a load or rigging to attach"));
    s.input(Input::Pick(vec![load])).unwrap();
    s.input(Input::Pick(vec![crane])).unwrap();
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()));
    s.set_selection(vec![load]);
    s.start("lift.detach").unwrap();
    assert!(s.running.is_none());
    assert_eq!(attached_to(&mut s, load), Value::Null);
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

#[test]
fn attachment_survives_dxf_round_trip() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    real_io();
    let r = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap();
    let data = r["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap();
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()), "the attachment did not survive the round trip");
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 42}}})).unwrap();
    assert_hanging(&mut s, crane, load, "after reopening");
}

#[test]
fn a_record_naming_a_missing_handle_is_dropped_quietly() {
    let mut s = Session::new();
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [0, 0]}));
    let at = insert_at(&s, load);
    let own = load.hex();
    let records: [Vec<RawTag>; 3] = [
        vec![t(1001, "CRANEYE"), t(1000, "LIFTATTACH"), t(1005, "FFFFFF"), t(1005, &own), t(1000, "hook"), t(1010, "1"), t(1020, "2"), t(1030, "0")],
        vec![t(1001, "CRANEYE"), t(1000, "LIFTATTACH"), t(1005, "zz"), t(1005, &own), t(1000, "hook"), t(1010, "NaN"), t(1020, "1e999")],
        vec![t(1001, "CRANEYE"), t(1000, "LIFTATTACH")],
    ];
    for xdata in records {
        s.doc_mut().unwrap().modify_entity(load, |e| e.common.xdata = xdata.clone()).unwrap();
        let log = s.log.len();
        s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
        assert_eq!(attached_to(&mut s, load), Value::Null, "{xdata:?}");
        let e = s.doc().unwrap().entity(load).unwrap();
        assert!(!e.common.xdata.iter().any(|t| t.value == "LIFTATTACH"), "the record was not stripped: {xdata:?}");
        assert!(near(insert_at(&s, load), at, 1e-9), "the load moved: {xdata:?}");
        assert!(!s.log[log..].iter().any(|l| l.contains("Detached")), "a bogus record was announced: {:?}", &s.log[log..]);
    }
}

fn t(code: i32, value: &str) -> RawTag {
    RawTag { code, value: value.into() }
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_attach_params_never_panic() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    let line = s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap()["handles"][0].clone();
    let (c, l) = (crane.hex(), load.hex());
    for p in [
        json!({"handle": l, "to": l}),
        json!({"handle": c, "to": c}),
        json!({"handle": l, "to": line}),
        json!({"handle": line, "to": c}),
        json!({"handle": l, "to": "zz"}),
        json!({"handle": l, "to": 1e308}),
        json!({"handle": l, "to": c, "anchor": 7}),
        json!({"handle": l}),
        json!({"to": c}),
        json!({"handle": "x".repeat(10_000), "to": c}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, "lift.attach", &p);
    }
    for p in [json!({"handle": l}), json!({"handle": line}), json!({"handle": -1}), json!({}), json!(null)] {
        no_panic(&mut s, "lift.detach", &p);
    }
    s.start("lift.attach").ok();
    for i in [Input::Point(Vec2::new(f64::NAN, 0.0)), Input::Pick(vec![Handle(u64::MAX)]), Input::Text("x".into()), Input::Enter] {
        let _ = s.input(i);
    }
    s.cancel();
}

// ---------- Fix round 1 ----------

/// The world point a lift object hangs from (load: top centre in elevation, centre in plan;
/// rigging: its top), for an unturned, unscaled reference.
fn hang_point(s: &Session, h: Handle) -> Vec2 {
    let d = s.doc().unwrap();
    let k = metres_scale(d.header.i64("INSUNITS", 0));
    let up = match d.lift_of(h).map(|p| (&p.kind, p.view)) {
        Some((LiftKind::Load(l), cadcraft_engine::doc::lift::View::Elevation)) => l.height_m,
        _ => 0.0,
    };
    insert_at(s, h) + Vec2::new(0.0, up * k)
}

#[test]
fn an_attachment_past_a_hundred_thousand_objects_still_follows() {
    let mut s = Session::new();
    {
        let d = s.doc_mut().unwrap();
        for i in 0..120_000u32 {
            let h = d.new_handle();
            let y = f64::from(i);
            d.model.push(cadcraft_engine::doc::Entity {
                handle: h,
                common: Default::default(),
                kind: EntityKind::Line(cadcraft_engine::doc::Line {
                    a: cadcraft_engine::geom::Vec3::new(-1e6, y, 0.0),
                    b: cadcraft_engine::geom::Vec3::new(-1e6 + 1.0, y, 0.0),
                }),
            });
        }
    }
    let (crane, load) = crane_and_load(&mut s);
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert_hanging(&mut s, crane, load, "past the old scan cap");
    // And a copy that far down is still found and detached.
    s.execute("copy", &json!({"handles": [load.hex()], "delta": [0, -20_000]})).unwrap();
    let copy = s.doc().unwrap().model.iter().last().map(|e| e.handle).unwrap();
    assert_eq!(attached_to(&mut s, copy), Value::Null);
}

#[test]
fn a_hanging_object_resized_stays_on_the_hook() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    s.execute("lift.set", &json!({"handle": load.hex(), "params": {"heightM": 9}})).unwrap();
    assert!((hang_point(&s, load) - hook(&mut s, crane)).len() < 1e-6, "the resized load left the hook");
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()));
    // Rigging likewise (its hang point does not move with its size, but it must stay put).
    let sling = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [60_000, 0]}));
    let c2 = place(&mut s, json!({"type": "crawler_lattice", "view": "elevation", "at": [90_000, 0]}));
    s.execute("lift.attach", &json!({"handle": sling.hex(), "to": c2.hex()})).unwrap();
    s.execute("lift.set", &json!({"handle": sling.hex(), "params": {"lengthM": 12, "spreadM": 6}})).unwrap();
    assert!((hang_point(&s, sling) - hook(&mut s, c2)).len() < 1e-6);
    // And the crane moving afterwards still carries the resized load on its hook.
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 50}}})).unwrap();
    assert!((hang_point(&s, load) - hook(&mut s, crane)).len() < 1e-6);
}

#[test]
fn a_hanging_object_whose_position_cannot_be_computed_is_detached() {
    let mut s = Session::new();
    let (crane, load) = crane_and_load(&mut s);
    // A crane pushed beyond what a number holds: its hook is not a point.
    s.doc_mut()
        .unwrap()
        .modify_entity(crane, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.scale = cadcraft_engine::geom::Vec3::new(f64::MAX, f64::MAX, 1.0);
            }
        })
        .unwrap();
    let log = s.log.len();
    s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap();
    assert_eq!(attached_to(&mut s, load), Value::Null);
    assert!(s.log[log..].join("\n").contains("its position could not be computed"), "{:?}", &s.log[log..]);
}

#[test]
fn arraying_a_hanging_load_detaches_it_with_a_message() {
    let mut s = Session::new();
    let (_crane, load) = crane_and_load(&mut s);
    let log = s.log.len();
    s.execute("arrayrect", &json!({"handles": [load.hex()], "rows": 1, "cols": 3, "rowSpacing": 10_000, "colSpacing": 10_000, "associative": true}))
        .unwrap();
    let said = s.log[log..].join("\n");
    assert!(said.contains(&load.hex()) && said.contains("not attached"), "{said}");
    let d = s.doc().unwrap();
    let stale = d.blocks.values().flat_map(|b| b.entities.iter()).any(|e| e.common.xdata.iter().any(|t| t.value == "LIFTATTACH"));
    assert!(!stale, "an array block still holds an attachment record");
}

#[test]
fn a_mobile_tower_radius_is_solved_not_refused() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "mobile_tower", "view": "elevation", "at": [0, 0]}));
    let r = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()["anchors"]["radiusM"].as_f64().unwrap();
    let r2 = s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": r * 0.97}));
    assert!(r2.is_ok(), "{r2:?}");
}
