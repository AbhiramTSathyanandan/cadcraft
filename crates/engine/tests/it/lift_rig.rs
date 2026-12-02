//! Craneye CAD rigging between hook and load: `lift.rig` places rigging of a kind on a crane's
//! hook with its picks on a load's lugs and hangs the load from it, in one undo step; the chain
//! crane hook → rigging → load follows the crane through every later command; `lift.attach` hangs
//! a load from rigging's bottom and refuses any other chain.

use cadcraft_engine::doc::lift::{LiftKind, LiftParams, metres_scale, object_points};
use cadcraft_engine::doc::{EntityKind, Handle, RawTag};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn place(s: &mut Session, p: Value) -> Handle {
    let r = s.execute("lift.place", &p).unwrap_or_else(|e| panic!("{p}: {e}"));
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap()
}

fn handle(v: &Value) -> Handle {
    v.as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("not a handle: {v}"))
}

fn params(s: &Session, h: Handle) -> LiftParams {
    s.doc().unwrap().lift_of(h).cloned().unwrap_or_else(|| panic!("{} is not a lift object", h.hex()))
}

fn insert_at(s: &Session, h: Handle) -> Vec2 {
    match &s.doc().unwrap().entity(h).unwrap_or_else(|| panic!("{} is gone", h.hex())).kind {
        EntityKind::Insert(i) => Vec2::new(i.insert.x, i.insert.y),
        k => panic!("{k:?}"),
    }
}

/// A point of `h`'s own metres in the drawing (the references here are unturned and unscaled).
fn world(s: &Session, h: Handle, local: Vec2) -> Vec2 {
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    insert_at(s, h) + local * k
}

fn hook(s: &mut Session, crane: Handle) -> Vec2 {
    let r = s.execute("lift.inspect", &json!({"handle": crane.hex()})).unwrap();
    Vec2::new(r["anchors"]["hook"][0].as_f64().unwrap(), r["anchors"]["hook"][1].as_f64().unwrap())
}

fn attached_to(s: &mut Session, h: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()["attachedTo"].clone()
}

fn points(s: &Session, h: Handle) -> (Vec2, Vec2, Vec<Vec2>) {
    let o = object_points(&params(s, h)).unwrap_or_else(|| panic!("{} has no points", h.hex()));
    (world(s, h, o.top), world(s, h, o.bottom), o.picks.iter().map(|p| world(s, h, *p)).collect())
}

fn centre(ps: &[Vec2]) -> Vec2 {
    ps.iter().fold(Vec2::ZERO, |a, p| a + *p) * (1.0 / ps.len().max(1) as f64)
}

fn near(a: Vec2, b: Vec2, tol: f64) -> bool {
    (a - b).len() <= tol
}

/// The chain holds: the rigging's top on the hook, the load's picks on the rigging's picks.
fn assert_chain(s: &mut Session, crane: Handle, rig: Handle, load: Handle, when: &str) {
    let (top, bottom, rig_picks) = points(s, rig);
    let h = hook(s, crane);
    assert!(near(top, h, 1e-6), "{when}: the rigging's top {top:?} is not on the hook {h:?}");
    let (_, _, load_picks) = points(s, load);
    assert!(near(centre(&load_picks), bottom, 1e-6), "{when}: the load's picks {load_picks:?} are not under the rigging {bottom:?}");
    for p in &rig_picks {
        assert!(load_picks.iter().any(|q| near(*q, *p, 1e-6)), "{when}: no lug of the load at the rigging's pick {p:?}");
    }
    assert_eq!(attached_to(s, rig), json!(crane.hex()), "{when}");
    assert_eq!(attached_to(s, load), json!(rig.hex()), "{when}");
}

/// An all-terrain crane and a load of `shape` beside it, both in elevation.
fn crane_and(s: &mut Session, shape: &str) -> (Handle, Handle) {
    let crane = place(s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let load = place(s, json!({"type": "load", "view": "elevation", "at": [40_000, 0], "params": {"shape": shape, "label": "12.5 t"}}));
    (crane, load)
}

fn rig(s: &mut Session, crane: Handle, load: Handle, kind: &str) -> Handle {
    let r =
        s.execute("lift.rig", &json!({"crane": crane.hex(), "load": load.hex(), "kind": kind})).unwrap_or_else(|e| panic!("lift.rig {kind}: {e}"));
    assert_eq!(handle(&r["load"]), load);
    handle(&r["rigging"])
}

#[test]
fn rig_hangs_rigging_from_hook_and_load_from_rigging() {
    for kind in ["sling2Leg", "sling4Leg", "spreaderBeam", "liftingBeam"] {
        let mut s = Session::new();
        let (crane, load) = crane_and(&mut s, "module");
        let r = rig(&mut s, crane, load, kind);
        assert!(matches!(params(&s, r).kind, LiftKind::Rigging(_)), "{kind}: not rigging");
        assert_chain(&mut s, crane, r, load, kind);
    }
}

#[test]
fn rigged_load_follows_the_hook_through_the_rigging() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "module");
    let r = rig(&mut s, crane, load, "spreaderBeam");
    let (r0, l0) = (insert_at(&s, r), insert_at(&s, load));
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!(!near(insert_at(&s, r), r0, 1.0) && !near(insert_at(&s, load), l0, 1.0), "nothing followed the boom");
    assert_chain(&mut s, crane, r, load, "lift.set");
    let (r1, l1) = (insert_at(&s, r), insert_at(&s, load));
    s.execute("lift.grip", &json!({"handle": crane.hex(), "grip": "hookDrop", "value": 6})).unwrap();
    assert_chain(&mut s, crane, r, load, "lift.grip");
    // ONE undo puts both back where the boom edit left them.
    s.undo().unwrap();
    assert!(near(insert_at(&s, r), r1, 1e-9) && near(insert_at(&s, load), l1, 1e-9), "one undo did not restore both");
    assert_chain(&mut s, crane, r, load, "undo");
}

#[test]
fn deleting_the_rigging_detaches_the_load() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let at = insert_at(&s, load);
    let log = s.log.len();
    s.execute("erase", &json!({"handles": [r.hex()]})).unwrap();
    assert!(s.doc().unwrap().entity(load).is_some(), "the load was deleted with its rigging");
    assert!(near(insert_at(&s, load), at, 1e-9), "the load moved");
    assert_eq!(attached_to(&mut s, load), Value::Null);
    let said = s.log[log..].join("\n");
    assert!(said.contains("Detached") && said.contains(&load.hex()), "{said}");
    // It stays where it is when the crane moves on.
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!(near(insert_at(&s, load), at, 1e-9));
    // Deleting the crane under rigged load: the rigging and then the load come off where they are.
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let (ra, la) = (insert_at(&s, r), insert_at(&s, load));
    s.execute("erase", &json!({"handles": [crane.hex()]})).unwrap();
    assert_eq!((attached_to(&mut s, r), attached_to(&mut s, load)), (Value::Null, Value::Null));
    assert!(near(insert_at(&s, r), ra, 1e-9) && near(insert_at(&s, load), la, 1e-9));
}

#[test]
fn rig_is_one_undo_step() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "beam");
    let at = insert_at(&s, load);
    let count = s.doc().unwrap().model.len();
    rig(&mut s, crane, load, "liftingBeam");
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().model.len(), count, "the rigging is still there");
    assert!(near(insert_at(&s, load), at, 1e-9), "the load did not go back");
    assert_eq!(attached_to(&mut s, load), Value::Null);
}

#[test]
fn rig_picks_match_the_load_lugs() {
    for shape in ["box", "vesselHorizontal", "vesselVertical", "beam", "module"] {
        for kind in ["sling2Leg", "spreaderBeam", "liftingBeam"] {
            let mut s = Session::new();
            let (crane, load) = crane_and(&mut s, shape);
            let r = rig(&mut s, crane, load, kind);
            assert_chain(&mut s, crane, r, load, &format!("{shape} {kind}"));
        }
    }
    // A four-leg sling in plan takes the four lugs of a box.
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "plan", "at": [40_000, 0], "params": {"lengthM": 6, "widthM": 3}}));
    let r = rig(&mut s, crane, load, "sling4Leg");
    let (_, _, picks) = points(&s, r);
    assert_eq!(picks.len(), 4);
    assert_chain(&mut s, crane, r, load, "plan four-leg");
}

#[test]
fn rig_refuses_mixed_views() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [40_000, 0]}));
    let doc = s.doc().unwrap().clone();
    let e = s.execute("lift.rig", &json!({"crane": crane.hex(), "load": load.hex()})).unwrap_err().to_string();
    assert!(e.contains("view"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused rig changed the drawing");
    let e = s.execute("lift.rig", &json!({"crane": load.hex(), "load": crane.hex()})).unwrap_err().to_string();
    assert!(e.contains("not a crane"), "{e}");
    let e = s.execute("lift.rig", &json!({"crane": crane.hex(), "load": load.hex(), "kind": "shackle"})).unwrap_err().to_string();
    assert!(e.contains("kind"), "{e}");
}

#[test]
fn attach_refuses_a_cycle_or_a_third_link() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let other = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [90_000, 0]}));
    let free = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [120_000, 0]}));
    let load2 = place(&mut s, json!({"type": "load", "view": "elevation", "at": [70_000, 0]}));
    s.execute("lift.attach", &json!({"handle": other.hex(), "to": crane.hex()})).unwrap();
    let doc = s.doc().unwrap().clone();
    for (obj, to, why) in [
        (other, r, "rigging cannot hang from rigging"),
        (load2, load, "a load cannot carry"),
        (r, r, "itself"),
        (crane, r, "only loads and rigging"),
        (load2, r, "already carries"),
        (load2, free, "hang the rigging from a crane first"),
        (r, load, "a load cannot carry"),
    ] {
        let e = s.execute("lift.attach", &json!({"handle": obj.hex(), "to": to.hex()})).unwrap_err().to_string();
        assert!(e.contains(why), "{} to {}: {e}", obj.hex(), to.hex());
    }
    let e = s.execute("lift.attach", &json!({"handle": load2.hex(), "to": crane.hex(), "anchor": "bottom"})).unwrap_err().to_string();
    assert!(e.contains("hook"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused attach changed the drawing");
    // The free load hangs from the other rigging's bottom.
    s.execute("lift.attach", &json!({"handle": load2.hex(), "to": other.hex(), "anchor": "bottom"})).unwrap();
    assert_eq!(attached_to(&mut s, load2), json!(other.hex()));
}

fn t(code: i32, value: &str) -> RawTag {
    RawTag { code, value: value.into() }
}

#[test]
fn phase_3_hook_records_still_read() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    s.execute("lift.attach", &json!({"handle": load.hex(), "to": crane.hex()})).unwrap();
    // The record exactly as Phase 3 wrote it.
    let record = vec![
        t(1001, "CRANEYE"),
        t(1000, "LIFTATTACH"),
        t(1005, &crane.hex()),
        t(1005, &load.hex()),
        t(1000, "hook"),
        t(1010, "0"),
        t(1020, "0"),
        t(1030, "0"),
    ];
    s.doc_mut().unwrap().modify_entity(load, |e| e.common.xdata = record.clone()).unwrap();
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 35}}})).unwrap();
    let (top, _, _) = points(&s, load);
    assert!(near(top, hook(&mut s, crane), 1e-6), "a Phase 3 record no longer follows its hook");
    assert_eq!(attached_to(&mut s, load), json!(crane.hex()));
}

#[test]
fn copy_of_a_rigged_load_is_not_attached() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let before: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.execute("copy", &json!({"handles": [load.hex(), r.hex()], "delta": [0, -20_000]})).unwrap();
    let new: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).filter(|h| !before.contains(h)).collect();
    assert_eq!(new.len(), 2);
    for h in new {
        assert_eq!(attached_to(&mut s, h), Value::Null, "{} is attached", h.hex());
    }
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 45}}})).unwrap();
    assert_chain(&mut s, crane, r, load, "original after copy");
}

/// The prompt the running command shows.
fn asked(s: &Session) -> Option<cadcraft_engine::prompt::Prompt> {
    s.running.as_ref().map(|r| r.machine.prompt(s))
}

#[test]
fn rig_prompts_for_crane_load_and_kind() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "module");
    let hook_at = hook(&mut s, crane);
    s.start("lift.rig").unwrap();
    assert!(asked(&s).map(|p| p.display()).unwrap_or_default().starts_with("Select crane"), "{:?}", asked(&s).map(|p| p.display()));
    s.input(Input::Pick(vec![crane])).unwrap();
    assert!(asked(&s).map(|p| p.display()).unwrap_or_default().starts_with("Select load"));
    s.input(Input::Pick(vec![load])).unwrap();
    let shown = asked(&s).map(|p| p.display()).unwrap_or_default();
    assert!(shown.contains("Two-leg") && shown.contains("Spreader") && shown.contains("<Two-leg>"), "{shown}");
    s.input(Input::Text("s".into())).unwrap();
    assert!(asked(&s).is_none(), "still asking: {:?}", asked(&s).map(|p| p.display()));
    let rigs: Vec<Handle> = s
        .doc()
        .unwrap()
        .model
        .iter()
        .map(|e| e.handle)
        .filter(|h| matches!(s.doc().unwrap().lift_of(*h).map(|p| &p.kind), Some(LiftKind::Rigging(_))))
        .collect();
    assert_eq!(rigs.len(), 1);
    assert!(matches!(&params(&s, rigs[0]).kind, LiftKind::Rigging(r) if r.kind == cadcraft_engine::doc::lift::RiggingKind::SpreaderBeam));
    assert!(near(insert_at(&s, rigs[0]), hook_at, 1e-6));
    assert_chain(&mut s, crane, rigs[0], load, "interactive");
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_rig_params_never_panic() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let site = place(&mut s, json!({"type": "site", "view": "elevation", "at": [90_000, 0]}));
    let (c, l, x) = (crane.hex(), load.hex(), site.hex());
    let long = "x".repeat(10_000);
    for p in [
        json!({"crane": c, "load": l, "kind": "rocket"}),
        json!({"crane": c, "load": l, "kind": 7}),
        json!({"crane": c, "load": l, "legM": 1e308}),
        json!({"crane": c, "load": l, "legM": -1}),
        json!({"crane": c, "load": l, "legM": "NaN"}),
        json!({"crane": c, "load": l, "legM": 0}),
        json!({"crane": c, "load": c}),
        json!({"crane": l, "load": l}),
        json!({"crane": c, "load": x}),
        json!({"crane": "zz", "load": l}),
        json!({"crane": c}),
        json!({"crane": long.clone(), "load": long.clone()}),
        json!(null),
        json!([]),
        json!({"crane": c, "load": l, "kind": "sling4Leg", "legM": 0.001}),
    ] {
        no_panic(&mut s, "lift.rig", &p);
    }
    let r = rig(&mut s, crane, load, "sling2Leg");
    for p in [
        json!({"handle": l, "to": r.hex(), "anchor": "bottom"}),
        json!({"handle": l, "to": r.hex(), "anchor": "hook"}),
        json!({"handle": r.hex(), "to": l, "anchor": "bottom"}),
        json!({"handle": l, "to": c, "anchor": "bottom"}),
        json!({"handle": l, "to": r.hex(), "anchor": long.clone()}),
        json!({"handle": l, "to": r.hex(), "anchor": null}),
    ] {
        no_panic(&mut s, "lift.attach", &p);
    }
    // Rigging with hostile sizes still hangs and still carries.
    for b in [
        json!({"spreadM": 1e308}),
        json!({"dropM": -5}),
        json!({"spreadWidthM": "x"}),
        json!({"lengthM": 0}),
        json!({"dropM": null, "spreadWidthM": null}),
    ] {
        no_panic(&mut s, "lift.set", &json!({"handle": r.hex(), "params": b}));
        let p = params(&s, r);
        assert_eq!(p.clone().clamped(), p, "{b}");
        assert!(insert_at(&s, load).is_finite() && insert_at(&s, r).is_finite(), "{b}");
    }
    s.start("lift.rig").ok();
    for i in [Input::Point(Vec2::new(f64::NAN, 0.0)), Input::Pick(vec![Handle(u64::MAX)]), Input::Text("zz".into()), Input::Enter] {
        let _ = s.input(i);
    }
    s.cancel();
}

// ---------- review r1 ----------

#[test]
fn load_moved_off_its_rigging_is_detached() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let log = s.log.len();
    s.execute("move", &json!({"handles": [load.hex()], "delta": [5000, -2000]})).unwrap();
    let at = insert_at(&s, load);
    assert_eq!(attached_to(&mut s, load), Value::Null, "the moved load still hangs");
    let said = s.log[log..].join("\n");
    assert!(said.contains(&load.hex()) && said.contains("moved away from its rigging"), "{said}");
    assert_eq!(attached_to(&mut s, r), json!(crane.hex()), "the rigging left the hook");
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!(near(insert_at(&s, load), at, 1e-9), "the detached load followed the boom");
}

#[test]
fn rigging_moved_alone_detaches_it_and_its_load_where_they_are() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "spreaderBeam");
    let la = insert_at(&s, load);
    s.execute("move", &json!({"handles": [r.hex()], "delta": [3000, 0]})).unwrap();
    let ra = insert_at(&s, r);
    assert_eq!((attached_to(&mut s, r), attached_to(&mut s, load)), (Value::Null, Value::Null));
    assert!(near(insert_at(&s, load), la, 1e-9), "the load moved");
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!(near(insert_at(&s, r), ra, 1e-9) && near(insert_at(&s, load), la, 1e-9), "a detached object followed the boom");
}

#[test]
fn detaching_the_rigging_detaches_its_load() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let r = rig(&mut s, crane, load, "sling2Leg");
    let la = insert_at(&s, load);
    let log = s.log.len();
    s.execute("lift.detach", &json!({"handle": r.hex()})).unwrap();
    assert_eq!((attached_to(&mut s, r), attached_to(&mut s, load)), (Value::Null, Value::Null));
    assert!(s.log[log..].join("\n").contains(&load.hex()), "no note about the load: {:?}", &s.log[log..]);
    assert!(near(insert_at(&s, load), la, 1e-9));
}

#[test]
fn resizing_the_rigging_keeps_the_load_on_its_bottom() {
    for (kind, patch) in [("spreaderBeam", json!({"dropM": 3.5})), ("spreaderBeam", json!({"spreadM": 3.0})), ("sling2Leg", json!({"lengthM": 7}))] {
        let mut s = Session::new();
        let (crane, load) = crane_and(&mut s, "box");
        let r = rig(&mut s, crane, load, kind);
        let before = insert_at(&s, load);
        s.execute("lift.set", &json!({"handle": r.hex(), "params": patch})).unwrap();
        let (_, bottom, _) = points(&s, r);
        let (_, _, picks) = points(&s, load);
        assert!(near(centre(&picks), bottom, 1e-6), "{kind} {patch}: the load is not on the rigging's new bottom");
        assert!(
            !near(insert_at(&s, load), before, 1e-6) || kind == "spreaderBeam" && patch.get("spreadM").is_some(),
            "{kind} {patch}: the load did not move"
        );
        assert_eq!(attached_to(&mut s, load), json!(r.hex()));
    }
}

#[test]
fn hand_written_chains_the_commands_refuse_are_stripped_quietly() {
    let mut s = Session::new();
    let (crane, load) = crane_and(&mut s, "box");
    let a = rig(&mut s, crane, load, "sling2Leg");
    let b = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [90_000, 0]}));
    // Rigging B hanging from rigging A's bottom, and the crane carrying a hook record of its own.
    let records = [
        (
            b,
            vec![
                t(1001, "CRANEYE"),
                t(1000, "LIFTATTACH"),
                t(1005, &a.hex()),
                t(1005, &b.hex()),
                t(1000, "bottom"),
                t(1010, "0"),
                t(1020, "0"),
                t(1030, "0"),
            ],
        ),
        (
            crane,
            vec![
                t(1001, "CRANEYE"),
                t(1000, "LIFTATTACH"),
                t(1005, &a.hex()),
                t(1005, &crane.hex()),
                t(1000, "hook"),
                t(1010, "0"),
                t(1020, "0"),
                t(1030, "0"),
            ],
        ),
    ];
    for (h, xdata) in &records {
        s.doc_mut().unwrap().modify_entity(*h, |e| e.common.xdata = xdata.clone()).unwrap();
    }
    let log = s.log.len();
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    for (h, _) in &records {
        let e = s.doc().unwrap().entity(*h).unwrap();
        assert!(!e.common.xdata.iter().any(|t| t.value == "LIFTATTACH"), "{}: the record was kept", h.hex());
    }
    let said = s.log[log..].join("\n");
    assert!(!said.contains(&b.hex()) && !said.contains(&crane.hex()), "a bogus record was announced: {said}");
    assert_chain(&mut s, crane, a, load, "the real chain");
}

#[test]
fn a_lifting_beam_tool_starts_with_a_short_link() {
    let mut s = Session::new();
    let tool = handle(&s.execute("lift.place.rigging.lifting_beam", &json!({"at": [0, 0]})).unwrap()["handle"]);
    let sling = handle(&s.execute("lift.place.rigging.sling_2_leg", &json!({"at": [10_000, 0]})).unwrap()["handle"]);
    let len = |s: &Session, h: Handle| match params(s, h).kind {
        LiftKind::Rigging(r) => r.length_m,
        k => panic!("{k:?}"),
    };
    assert!(len(&s, tool) < len(&s, sling), "a lifting beam's link starts as long as a sling's legs");
    // Asking for a length still wins.
    let long = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [20_000, 0], "params": {"kind": "liftingBeam", "lengthM": 3}}));
    assert_eq!(len(&s, long), 3.0);
}

#[test]
fn a_leg_too_short_for_its_spread_is_reported() {
    let mut s = Session::new();
    let r = place(&mut s, json!({"type": "rigging", "view": "elevation", "at": [0, 0]}));
    let log = s.log.len();
    s.execute("lift.set", &json!({"handle": r.hex(), "params": {"lengthM": 0.5, "spreadM": 4}})).unwrap();
    assert!(s.log[log..].join("\n").contains("shorter than"), "no note: {:?}", &s.log[log..]);
    let log = s.log.len();
    s.execute("lift.set", &json!({"handle": r.hex(), "params": {"lengthM": 5}})).unwrap();
    assert!(!s.log[log..].join("\n").contains("shorter than"), "a long enough leg was reported");
    // lift.rig with a leg too short says so too.
    let (crane, load) = crane_and(&mut s, "module");
    let log = s.log.len();
    s.execute("lift.rig", &json!({"crane": crane.hex(), "load": load.hex(), "legM": 0.2})).unwrap();
    assert!(s.log[log..].join("\n").contains("shorter than"), "no note from lift.rig");
}
