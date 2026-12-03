//! Craneye CAD swing and exclusion zones (`lift.zone`): a circle on the crane's slew centre in
//! plan, its radius what Phase 4 reports (`rearReachM` for the swing zone, the farthest of hook,
//! boom tip and jib tip for the exclusion zone) plus a margin, labelled, on its own layer; refused
//! in elevation and for a crane that does not slew; re-running replaces it; it does not follow
//! later edits and says so.

use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::lift::metres_scale;
use cadcraft_engine::doc::{Entity, EntityKind, Handle, xdata_of};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn place(s: &mut Session, p: Value) -> Handle {
    let r = s.execute("lift.place", &p).unwrap_or_else(|e| panic!("{p}: {e}"));
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap()
}

fn inspect(s: &mut Session, h: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()
}

fn pt(v: &Value) -> Vec2 {
    Vec2::new(v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn k(s: &Session) -> f64 {
    metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0))
}

/// The zone entities of `crane` of `kind`: those carrying its `LIFTZONE` record.
fn zone_entities(s: &Session, crane: Handle, kind: &str) -> Vec<Entity> {
    let d = s.doc().unwrap();
    d.model
        .iter()
        .filter(|e| {
            xdata_of(&e.common.xdata, "CRANEYE").is_some_and(|g| {
                g.first().is_some_and(|t| t.value == "LIFTZONE")
                    && g.get(1).is_some_and(|t| t.value == crane.hex())
                    && g.get(2).is_some_and(|t| t.value == kind)
            })
        })
        .map(|e| (**e).clone())
        .collect()
}

fn circle(s: &Session, crane: Handle, kind: &str) -> (Vec2, f64) {
    let es = zone_entities(s, crane, kind);
    let cs: Vec<(Vec2, f64)> =
        es.iter().filter_map(|e| if let EntityKind::Circle(c) = &e.kind { Some((c.center.xy(), c.radius)) } else { None }).collect();
    assert_eq!(cs.len(), 1, "{kind}: {} circles", cs.len());
    cs[0]
}

fn zone(s: &mut Session, crane: Handle, kind: &str, margin: f64) -> Value {
    s.execute("lift.zone", &json!({"crane": crane.hex(), "kind": kind, "marginM": margin})).unwrap_or_else(|e| panic!("lift.zone {kind}: {e}"))
}

fn slewing_types() -> Vec<&'static str> {
    vec![
        "all_terrain",
        "wheeled_lattice",
        "crawler_lattice",
        "crawler_telescopic",
        "truck_mounted",
        "rough_terrain",
        "mini_spider",
        "tower",
        "mobile_tower",
    ]
}

#[test]
fn swing_radius_uses_counterweight_tail() {
    for units in [4, 6] {
        for t in slewing_types() {
            let mut s = Session::new();
            s.doc_mut().unwrap().header.set_i64("INSUNITS", units);
            let crane = place(&mut s, json!({"type": t, "view": "plan", "at": [0, 0]}));
            let a = inspect(&mut s, crane)["anchors"].clone();
            let (tail, rear) = (a["tailSwingM"].as_f64().unwrap(), a["rearReachM"].as_f64().unwrap());
            assert!((tail - rear).abs() < 1e-9, "{t}: without a superlift the rear reach is the tail swing");
            let r = zone(&mut s, crane, "swing", 1.5);
            let radius = r["radiusM"].as_f64().unwrap();
            assert!((radius - (tail + 1.5)).abs() < 1e-6, "{t} {units}: {radius} vs tail {tail} + 1.5");
            let (_, cr) = circle(&s, crane, "swing");
            assert!((cr - radius * k(&s)).abs() < 1e-6 * k(&s), "{t} {units}: the circle is {cr}");
        }
    }
}

#[test]
fn swing_radius_includes_the_superlift_tray() {
    let mut s = Session::new();
    let crane =
        place(&mut s, json!({"type": "crawler_lattice", "view": "plan", "at": [0, 0], "params": {"superlift": {"kind": "tray", "radiusM": 15}}}));
    let a = inspect(&mut s, crane)["anchors"].clone();
    let (tail, rear) = (a["tailSwingM"].as_f64().unwrap(), a["rearReachM"].as_f64().unwrap());
    let radius = zone(&mut s, crane, "swing", 1.0)["radiusM"].as_f64().unwrap();
    assert!((radius - (rear + 1.0)).abs() < 1e-6 && radius > tail + 1.0 + 1e-6, "{radius}: rear {rear}, tail {tail}");
}

/// The farthest of the hook, the boom tip and the jib tip from the slew centre, in metres.
fn reach(s: &mut Session, crane: Handle) -> f64 {
    let a = inspect(s, crane)["anchors"].clone();
    let c = pt(&a["slewCentre"]);
    ["hook", "boomTip", "jibTip"].iter().map(|key| (pt(&a[*key]) - c).len()).fold(0.0, f64::max) / k(s)
}

#[test]
fn exclusion_radius_covers_the_hook_and_the_jib_tip() {
    let mut s = Session::new();
    let crane = place(
        &mut s,
        json!({"type": "all_terrain", "view": "plan", "at": [0, 0], "params": {"jib": {"kind": "luffing", "lengthM": 20, "offsetDeg": 30}}}),
    );
    for angle in [20, 50, 80] {
        s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": angle}}})).unwrap();
        let want = reach(&mut s, crane) + 2.0;
        let r = zone(&mut s, crane, "exclusion", 2.0)["radiusM"].as_f64().unwrap();
        assert!((r - want).abs() < 1e-6, "boom {angle}°: {r} vs {want}");
        let hook = (pt(&inspect(&mut s, crane)["anchors"]["hook"]) - pt(&inspect(&mut s, crane)["anchors"]["slewCentre"])).len() / k(&s);
        assert!(r >= hook + 2.0 - 1e-6, "boom {angle}°: the zone does not cover the hook");
    }
    // A tower: whether the trolley is near the mast or at the tip, the zone covers the jib.
    let mut s = Session::new();
    let tower = place(&mut s, json!({"type": "tower", "view": "plan", "at": [0, 0]}));
    for trolley in [5, 40] {
        s.execute("lift.set", &json!({"handle": tower.hex(), "params": {"boom": {"trolleyM": trolley}}})).unwrap();
        let want = reach(&mut s, tower) + 1.0;
        let r = zone(&mut s, tower, "exclusion", 1.0)["radiusM"].as_f64().unwrap();
        assert!((r - want).abs() < 1e-6, "trolley {trolley}: {r} vs {want}");
    }
}

#[test]
fn zone_in_elevation_view_is_refused() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let doc = s.doc().unwrap().clone();
    for kind in ["swing", "exclusion"] {
        let e = s.execute("lift.zone", &json!({"crane": crane.hex(), "kind": kind})).unwrap_err().to_string();
        assert!(e.contains("plan"), "{kind}: {e}");
    }
    assert_eq!(*s.doc().unwrap(), doc, "a refused zone changed the drawing");
}

#[test]
fn pick_and_carry_has_no_swing_zone() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "pick_and_carry", "view": "plan", "at": [0, 0]}));
    let doc = s.doc().unwrap().clone();
    let e = s.execute("lift.zone", &json!({"crane": crane.hex(), "kind": "swing"})).unwrap_err().to_string();
    assert!(e.contains("does not slew"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc);
    zone(&mut s, crane, "exclusion", 1.0);
}

#[test]
fn zone_is_centred_on_the_slew_centre_of_a_moved_rotated_scaled_crane() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "crawler_lattice", "view": "plan", "at": [5000, -3000], "rotation": 35}));
    s.execute("move", &json!({"handles": [crane.hex()], "delta": [12_000, 7000]})).unwrap();
    s.execute("scale", &json!({"handles": [crane.hex()], "base": [0, 0], "factor": 2})).unwrap();
    let a = inspect(&mut s, crane)["anchors"].clone();
    let r = zone(&mut s, crane, "swing", 1.0);
    let (c, cr) = circle(&s, crane, "swing");
    assert!((c - pt(&a["slewCentre"])).len() < 1e-6, "{c:?} vs {}", a["slewCentre"]);
    let radius = r["radiusM"].as_f64().unwrap();
    assert!((cr - radius * k(&s) * 2.0).abs() < 1e-6 * k(&s), "a scaled crane's zone is {cr}");
    // A stretched reference has no circle for a zone.
    s.doc_mut()
        .unwrap()
        .modify_entity(crane, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.scale.y = 3.0;
            }
        })
        .unwrap();
    let e = s.execute("lift.zone", &json!({"crane": crane.hex(), "kind": "exclusion"})).unwrap_err().to_string();
    assert!(e.contains("scale"), "{e}");
}

#[test]
fn rerunning_a_zone_replaces_it() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    zone(&mut s, crane, "swing", 1.0);
    zone(&mut s, crane, "exclusion", 1.0);
    let before = s.doc().unwrap().model.len();
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"boom": {"angleDeg": 30}}})).unwrap();
    let r = zone(&mut s, crane, "exclusion", 3.0);
    assert_eq!(s.doc().unwrap().model.len(), before, "re-running added a zone instead of replacing it");
    assert_eq!(zone_entities(&s, crane, "exclusion").len(), 2, "a circle and its label");
    assert_eq!(zone_entities(&s, crane, "swing").len(), 2, "the swing zone went with the exclusion zone");
    let (_, cr) = circle(&s, crane, "exclusion");
    assert!((cr - r["radiusM"].as_f64().unwrap() * k(&s)).abs() < 1e-6);
    // Another crane's zone is its own.
    let other = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [90_000, 0]}));
    zone(&mut s, other, "swing", 1.0);
    assert_eq!(zone_entities(&s, crane, "swing").len(), 2);
}

#[test]
fn zone_is_one_undo_step() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    zone(&mut s, crane, "swing", 1.0);
    let first = circle(&s, crane, "swing");
    zone(&mut s, crane, "swing", 4.0);
    s.undo().unwrap();
    assert_eq!(circle(&s, crane, "swing"), first, "one undo did not bring the first zone back");
    s.undo().unwrap();
    assert!(zone_entities(&s, crane, "swing").is_empty());
}

#[test]
fn zone_note_says_it_does_not_follow() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let r = zone(&mut s, crane, "swing", 1.0);
    assert!(r["note"].as_str().unwrap_or_default().contains("do not follow"), "{r}");
    let label = r["label"].as_str().unwrap_or_default();
    assert!(label.starts_with("Swing zone R ") && label.ends_with(" m"), "{label}");
    let texts: Vec<String> = zone_entities(&s, crane, "swing")
        .iter()
        .filter_map(|e| if let EntityKind::Text(t) = &e.kind { Some(t.value.clone()) } else { None })
        .collect();
    assert_eq!(texts, vec![label.to_string()]);
    // The tool asks for the crane and the margin, and says it too.
    let log = s.log.len();
    s.start("lift.zone.exclusion").unwrap();
    s.input(Input::Pick(vec![crane])).unwrap();
    let asked = s.running.as_ref().map(|r| r.machine.prompt(&s).display()).unwrap_or_default();
    assert!(asked.starts_with("Specify margin (m)") && asked.contains("<1.0>"), "{asked}");
    s.input(Input::Text("2.5".into())).unwrap();
    assert!(s.running.is_none(), "still asking");
    assert!(s.log[log..].join("\n").contains("do not follow"), "{:?}", &s.log[log..]);
    assert_eq!(zone_entities(&s, crane, "exclusion").len(), 2);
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
fn zones_survive_dxf_round_trip() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    zone(&mut s, crane, "swing", 1.0);
    let before = circle(&s, crane, "swing");
    real_io();
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "zones.dxf"})).unwrap();
    let es = zone_entities(&s, crane, "swing");
    assert_eq!(es.len(), 2, "the zone's circle and label");
    assert!(es.iter().all(|e| e.common.layer == "LIFT-ZONES"), "not on its layer");
    assert!(s.doc().unwrap().layer("LIFT-ZONES").is_some());
    let after = circle(&s, crane, "swing");
    assert!((after.0 - before.0).len() < 1e-6 && (after.1 - before.1).abs() < 1e-6);
    // Re-running on the reopened drawing still replaces it.
    zone(&mut s, crane, "swing", 2.0);
    assert_eq!(zone_entities(&s, crane, "swing").len(), 2);
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_zone_params_never_panic() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "plan", "at": [40_000, 0]}));
    let c = crane.hex();
    for p in [
        json!({"crane": c, "kind": "swing", "marginM": "NaN"}),
        json!({"crane": c, "kind": "swing", "marginM": -1}),
        json!({"crane": c, "kind": "swing", "marginM": 1e308}),
        json!({"crane": c, "kind": "swing", "marginM": "1"}),
        json!({"crane": c, "kind": "volcano"}),
        json!({"crane": c}),
        json!({"crane": load.hex(), "kind": "swing"}),
        json!({"crane": "zz", "kind": "swing"}),
        json!({"crane": 1e308, "kind": "exclusion"}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, "lift.zone", &p);
    }
    let e = s.execute("lift.zone", &json!({"crane": c, "kind": "swing", "marginM": -1})).unwrap_err().to_string();
    assert!(e.contains("margin"), "{e}");
    let e = s.execute("lift.zone", &json!({"crane": load.hex(), "kind": "swing"})).unwrap_err().to_string();
    assert!(e.contains("not a crane"), "{e}");
    s.start("lift.zone.swing").ok();
    for i in [
        Input::Point(Vec2::new(f64::NAN, 0.0)),
        Input::Pick(vec![Handle(u64::MAX)]),
        Input::Pick(vec![crane]),
        Input::Text("-3".into()),
        Input::Text("x".into()),
        Input::Enter,
    ] {
        let _ = s.input(i);
    }
    s.cancel();
    // Whatever ran, every zone circle is a finite circle.
    for e in s.doc().unwrap().model.iter() {
        if let EntityKind::Circle(ci) = &e.kind {
            assert!(ci.radius.is_finite() && ci.radius > 0.0 && ci.center.x.is_finite());
        }
    }
}

/// The ring is amber (swing) or red (exclusion), never the brand's orange; its label is drawn in
/// ink (colour 7: black on a light drawing area or paper, white on a dark one); a dashed swing
/// ring's dashes are a couple of metres long whatever the drawing's units.
#[test]
fn zone_colours_label_ink_and_dashes() {
    use cadcraft_engine::doc::color::Color;
    for units in [4, 6] {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", units);
        s.execute("linetype", &json!({"load": "DASHED"})).unwrap();
        let crane = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
        zone(&mut s, crane, "swing", 1.0);
        zone(&mut s, crane, "exclusion", 1.0);
        for (kind, ring) in [("swing", Color::Index(40)), ("exclusion", Color::Index(1))] {
            for e in zone_entities(&s, crane, kind) {
                match &e.kind {
                    EntityKind::Circle(_) => assert_eq!(e.common.color, ring, "{kind} ring"),
                    EntityKind::Text(_) => assert_eq!(e.common.color, Color::Index(7), "{kind} label is not in ink"),
                    k => panic!("{k:?}"),
                }
            }
        }
        let d = s.doc().unwrap();
        let ring = zone_entities(&s, crane, "swing").into_iter().find(|e| matches!(e.kind, EntityKind::Circle(_))).unwrap();
        assert_eq!(ring.common.linetype, "DASHED");
        let cycle = d.linetype("DASHED").unwrap().pattern_length() * ring.common.ltscale * d.header.f64("LTSCALE", 1.0);
        let metres = cycle / k(&s);
        assert!((0.5..=5.0).contains(&metres), "{units}: a dash cycle is {metres} m");
    }
}

#[test]
fn zones_centre_on_mirrored_and_turned_plan_cranes() {
    for (rotation, mirror) in [(35.0, true), (270.0, false), (270.0, true)] {
        let mut s = Session::new();
        let crane = place(&mut s, json!({"type": "crawler_lattice", "view": "plan", "at": [8000, -2000], "rotation": rotation}));
        if mirror {
            s.doc_mut()
                .unwrap()
                .modify_entity(crane, |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.scale.x = -1.0;
                    }
                })
                .unwrap();
        }
        let a = inspect(&mut s, crane)["anchors"].clone();
        for kind in ["swing", "exclusion"] {
            let r = zone(&mut s, crane, kind, 1.0)["radiusM"].as_f64().unwrap();
            let (c, cr) = circle(&s, crane, kind);
            assert!((c - pt(&a["slewCentre"])).len() < 1e-6, "{rotation} {mirror} {kind}: centre");
            assert!((cr - r * k(&s)).abs() < 1e-6 * k(&s), "{rotation} {mirror} {kind}: radius");
        }
        let want = reach(&mut s, crane) + 1.0;
        assert!((zone(&mut s, crane, "exclusion", 1.0)["radiusM"].as_f64().unwrap() - want).abs() < 1e-6, "{rotation} {mirror}: exclusion reach");
    }
}
