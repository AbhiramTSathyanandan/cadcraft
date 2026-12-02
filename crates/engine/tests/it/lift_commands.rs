//! Craneye CAD lift objects driven through their commands (`lift.place`, `lift.set`,
//! `lift.inspect`), as the command line, scripts, the control channel and the embedded web
//! editor reach them: placing, partial edits, inspection in drawing units, one undo step per
//! command, DXF round trips, and what a DWG save keeps.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, base64_decode, set_io, set_write_as};
use cadcraft_engine::doc::lift::{CraneType, LiftKind, LiftParams, View, anchors, metres_scale};
use cadcraft_engine::doc::{Entity, EntityKind, Handle, Insert};
use serde_json::{Value, json};

fn handle_of(r: &Value) -> Handle {
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("no handle in {r}"))
}

fn insert(s: &Session, h: Handle) -> Insert {
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.clone(),
        k => panic!("not a block reference: {k:?}"),
    }
}

/// The lift block's entities (handles included).
fn geometry(s: &Session, h: Handle) -> Vec<Entity> {
    let i = insert(s, h);
    s.doc().unwrap().block(&i.block).unwrap().entities.iter().map(|e| (**e).clone()).collect()
}

fn kinds(g: &[Entity]) -> Vec<EntityKind> {
    g.iter().map(|e| e.kind.clone()).collect()
}

fn params(s: &Session, h: Handle) -> LiftParams {
    s.doc().unwrap().lift_of(h).cloned().unwrap_or_else(|| panic!("{} is not a lift object", h.hex()))
}

fn place(s: &mut Session, p: Value) -> Handle {
    handle_of(&s.execute("lift.place", &p).unwrap_or_else(|e| panic!("lift.place {p}: {e}")))
}

fn crane(p: &LiftParams) -> &cadcraft_engine::doc::lift::CraneParams {
    match &p.kind {
        LiftKind::Crane(c) => c,
        k => panic!("not a crane: {k:?}"),
    }
}

fn point(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn near(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
}

#[test]
fn place_default_all_terrain() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [120, 45]}));
    assert_eq!(params(&s, h), LiftParams::default_for(CraneType::AllTerrain, View::Elevation));
    let i = insert(&s, h);
    assert!(i.block.starts_with("*U"), "{}", i.block);
    assert!((i.insert.x - 120.0).abs() < 1e-12 && (i.insert.y - 45.0).abs() < 1e-12, "{:?}", i.insert);
    assert!(i.rotation.abs() < 1e-12, "rotation defaults to 0");
    assert!(!geometry(&s, h).is_empty(), "the crane is drawn");
    // The reference is on the current layer, like anything else a command adds.
    s.execute("layer.new", &json!({"name": "Cranes", "current": true})).unwrap();
    let h2 = place(&mut s, json!({"type": "crawlerLattice", "view": "plan", "at": [0, 0], "rotation": 30}));
    assert_eq!(crane(&params(&s, h2)).crane_type, CraneType::CrawlerLattice);
    assert_eq!(params(&s, h2).view, View::Plan);
    assert!((insert(&s, h2).rotation - 30f64.to_radians()).abs() < 1e-12);
    assert_eq!(s.doc().unwrap().entity(h2).unwrap().common.layer, "Cranes");
    // A partial body is merged over the type's defaults, then clamped.
    let h3 = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"boom": {"angleDeg": 400}}}));
    let mut expect = LiftParams::default_for(CraneType::AllTerrain, View::Elevation);
    if let LiftKind::Crane(c) = &mut expect.kind {
        c.boom.angle_deg = 400.0;
    }
    assert_eq!(params(&s, h3), expect.clamped());
    // Each place is one undo step.
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(h3).is_none());
    assert!(s.doc().unwrap().entity(h2).is_some());
}

#[test]
fn set_partial_changes_only_given_fields() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let before = params(&s, h);
    let g0 = geometry(&s, h);
    let new_angle = crane(&before).boom.angle_deg - 20.0;
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"boom": {"angleDeg": new_angle}}})).unwrap();
    let after = params(&s, h);
    let mut expect = before.clone();
    if let LiftKind::Crane(c) = &mut expect.kind {
        c.boom.angle_deg = new_angle;
    }
    assert_ne!(after, before, "the angle did not change");
    assert_eq!(after, expect.clamped(), "only the boom angle may change");
    assert_ne!(kinds(&geometry(&s, h)), kinds(&g0), "the crane was not redrawn");
    // Two fields at two depths; everything else stays.
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"slewDeg": 45, "outriggers": {"mats": true}}})).unwrap();
    let after2 = params(&s, h);
    let mut expect2 = after.clone();
    if let LiftKind::Crane(c) = &mut expect2.kind {
        c.slew_deg = 45.0;
        c.outriggers.mats = true;
    }
    assert_eq!(after2, expect2.clamped());
    // The view and the crane type can change too; a new type starts from its own defaults.
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"view": "plan"}})).unwrap();
    assert_eq!(params(&s, h).view, View::Plan);
    assert_eq!(crane(&params(&s, h)).boom, crane(&after2).boom);
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"craneType": "crawler_lattice"}})).unwrap();
    assert_eq!(params(&s, h), LiftParams::default_for(CraneType::CrawlerLattice, View::Plan));
}

#[test]
fn set_on_non_lift_handle_is_a_clear_error() {
    let mut s = Session::new();
    let r = s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    let line = r["handles"][0].as_str().and_then(Handle::parse_hex).unwrap();
    let undo_depth = s.state().unwrap().undo.len();
    let doc = s.doc().unwrap().clone();
    for h in [line.hex(), "FFFFF".to_string()] {
        let e = s.execute("lift.set", &json!({"handle": h, "params": {"slewDeg": 10}})).unwrap_err().to_string();
        assert!(e.contains("not a lift object") && e.contains(&h), "{e}");
        let e = s.execute("lift.inspect", &json!({"handle": h})).unwrap_err().to_string();
        assert!(e.contains("not a lift object") && e.contains(&h), "{e}");
    }
    // No handle, or one that is not a handle: an error that says so.
    for p in [json!({"params": {}}), json!({"handle": "zz", "params": {}}), json!({"handle": [1], "params": {}})] {
        let e = s.execute("lift.set", &p).unwrap_err().to_string();
        assert!(e.contains("handle"), "{p}: {e}");
    }
    assert_eq!(*s.doc().unwrap(), doc, "a refused edit changed the drawing");
    assert_eq!(s.state().unwrap().undo.len(), undo_depth, "a refused edit left an undo step");
}

#[test]
fn set_unknown_field_is_a_clear_error() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let doc = s.doc().unwrap().clone();
    for (p, named) in [
        (json!({"boom": {"lenghtM": 30}}), "boom.lenghtM"),
        (json!({"bom": {"lengthM": 30}}), "bom"),
        (json!({"jib": {"lengthM": 9, "colour": "red"}}), "jib.colour"),
    ] {
        let e = s.execute("lift.set", &json!({"handle": h.hex(), "params": p})).unwrap_err().to_string();
        assert!(e.contains(named) && e.contains("unknown"), "{p}: {e}");
    }
    // Wrong types are errors too, never a silent default.
    let e = s.execute("lift.set", &json!({"handle": h.hex(), "params": {"boom": {"angleDeg": "steep"}}})).unwrap_err().to_string();
    assert!(e.contains("angleDeg") || e.contains("invalid type"), "{e}");
    let e = s.execute("lift.place", &json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"boom": {"x": 1}}}));
    assert!(e.unwrap_err().to_string().contains("boom.x"));
    let e = s.execute("lift.place", &json!({"type": "hovercraft", "view": "elevation", "at": [0, 0]})).unwrap_err().to_string();
    assert!(e.contains("hovercraft"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused command changed the drawing");
}

#[test]
fn undo_restores_previous_params_in_one_step() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let (p0, g0) = (params(&s, h), geometry(&s, h));
    let longer = crane(&p0).boom.length_m + 10.0;
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"boom": {"lengthM": longer}}})).unwrap();
    let (p1, g1) = (params(&s, h), geometry(&s, h));
    assert_ne!(p1, p0, "the edit did not change the parameters");
    assert_ne!(g1, g0, "the edit did not redraw the block");
    // ONE undo gives back both halves together.
    s.undo().unwrap();
    assert_eq!(params(&s, h), p0, "undo did not restore the parameters");
    assert_eq!(geometry(&s, h), g0, "undo did not restore the geometry");
    // …and redo the edited ones.
    s.redo().unwrap();
    assert_eq!((params(&s, h), geometry(&s, h)), (p1, g1));
    // Inspecting adds no undo step.
    let depth = s.state().unwrap().undo.len();
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    assert_eq!(s.state().unwrap().undo.len(), depth);
}

#[test]
fn inspect_reports_anchor_points() {
    let mut s = Session::new();
    s.doc_mut().unwrap().header.set_i64("INSUNITS", 6);
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let r = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    // Parameters in the form `lift.set` takes: any part of them can be sent back.
    assert_eq!(r["params"]["craneType"], "allTerrain");
    assert_eq!(r["params"]["view"], "elevation");
    let mut echo = r["params"].clone();
    if let Some(o) = echo.as_object_mut() {
        o.remove("type");
    }
    let before = params(&s, h);
    s.execute("lift.set", &json!({"handle": h.hex(), "params": echo})).unwrap();
    assert_eq!(params(&s, h), before, "inspect's params sent back changed the crane");
    // Anchors: in a metre drawing at the origin, the recipe's own points.
    let a = anchors(&before);
    let got = &r["anchors"];
    for (key, want) in [("slewCentre", a.slew_centre), ("boomPivot", a.boom_pivot), ("boomTip", a.boom_tip), ("jibTip", a.jib_tip), ("hook", a.hook)]
    {
        assert!(near(point(&got[key]), (want.x, want.y), 1e-9), "{key}: {} vs {want:?}", got[key]);
    }
    let boom_tip = point(&got["boomTip"]);
    assert!(boom_tip.1 > 0.0, "the boom tip is above the ground");
    assert!(got["radiusM"].as_f64().unwrap() > 0.0 && (got["radiusM"].as_f64().unwrap() - a.radius_m).abs() < 1e-9);
    assert!(got["tailSwingM"].as_f64().unwrap() > 0.0);
    // The hook hangs below the boom tip, out at the radius.
    let hook = point(&got["hook"]);
    assert!(hook.1 < boom_tip.1);
    assert!((hook.0.abs() - got["radiusM"].as_f64().unwrap()).abs() < 1e-9);
}

#[test]
fn inspect_anchors_follow_position_rotation_and_units() {
    for (insunits, label) in [(6, "metres"), (4, "millimetres")] {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", insunits);
        let k = metres_scale(insunits);
        let (x0, y0, rot) = (250.0, -40.0, 90.0f64);
        let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [x0, y0], "rotation": rot}));
        let r = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
        let a = anchors(&params(&s, h));
        let world = |v: cadcraft_engine::geom::Vec2| {
            let (c, sn) = (rot.to_radians().cos(), rot.to_radians().sin());
            (x0 + (v.x * c - v.y * sn) * k, y0 + (v.x * sn + v.y * c) * k)
        };
        for (key, want) in [("slewCentre", a.slew_centre), ("boomTip", a.boom_tip), ("hook", a.hook)] {
            assert!(near(point(&r["anchors"][key]), world(want), 1e-6 * k), "{label} {key}: {} vs {:?}", r["anchors"][key], world(want));
        }
        // Turned 90°: what is up (+y) in the block points to −x in the drawing, and forward (+x) to +y.
        let (tip, centre) = (point(&r["anchors"]["boomTip"]), point(&r["anchors"]["slewCentre"]));
        assert!(tip.0 < centre.0 && tip.1 > centre.1, "{label}: {tip:?} from {centre:?}");
        // Metres stay metres whatever the drawing unit.
        assert!((r["anchors"]["radiusM"].as_f64().unwrap() - a.radius_m).abs() < 1e-9, "{label}");
    }
}

/// The file hooks the desktop and web apps install (`install_io`): the real readers and writers.
/// The hooks are set once per process, and the only other test that sets them sets these same.
fn real_io() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
}

/// Saved through the app's own path (`document.bytes`, at `version` when given), reopened
/// (`open` with the data), and returns the reopened drawing's block references and read notes.
fn round_trip(s: &mut Session, format: &str, version: Option<&str>) -> (Vec<Handle>, Vec<String>) {
    real_io();
    let mut req = json!({"format": format});
    if let Some(v) = version {
        req["version"] = json!(v);
    }
    let r = s.execute("document.bytes", &req).unwrap_or_else(|e| panic!("save {format} {version:?}: {e}"));
    let data = r["data"].as_str().unwrap().to_string();
    if format == "dwg" {
        let bytes = base64_decode(&data).unwrap();
        assert!(bytes.starts_with(b"AC10"), "{version:?}: not a DWG file: {:?}", bytes.get(..6));
    }
    let o = s.execute("open", &json!({"data": data, "name": format!("reopened.{format}")})).unwrap_or_else(|e| panic!("open {format}: {e}"));
    let notes = o["warnings"].as_array().map(|w| w.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default();
    (s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Insert(_))).map(|e| e.handle).collect(), notes)
}

#[test]
fn place_then_set_then_dxf_round_trip_keeps_it_adjustable() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "crawler_lattice", "view": "elevation", "at": [10, 20], "rotation": 15}));
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"boom": {"angleDeg": 55}}})).unwrap();
    let saved = params(&s, h);
    let (refs, _) = round_trip(&mut s, "dxf", None);
    let lifts: Vec<Handle> = refs.into_iter().filter(|h| s.doc().unwrap().lift_of(*h).is_some()).collect();
    assert_eq!(lifts.len(), 1, "the crane did not come back as a lift object");
    let h2 = lifts[0];
    assert_eq!(params(&s, h2), saved);
    // Still adjustable after reopening, through the command.
    s.execute("lift.set", &json!({"handle": h2.hex(), "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!((crane(&params(&s, h2)).boom.angle_deg - 40.0).abs() < 1e-9);
    assert!(s.execute("lift.inspect", &json!({"handle": h2.hex()})).is_ok());
}

/// The DWG question (Task 2.4): a crane saved as DWG through the app's path (`document.bytes`,
/// which the web editor's save uses; SAVEAS goes through the same writer) and reopened. The
/// parameters travel as the CADCRAFT xdata on the block record, which the DWG bridge carries, so
/// the crane comes back adjustable at every DWG version. This pins it, so a change to the DWG
/// bridge that drops them is noticed.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dwg_round_trip_keeps_the_crane_adjustable() {
    // The apps run the DWG converter in a worker process; the conversion is the same in process.
    cadcraft_io::dwg_worker::allow_in_process();
    for version in [None, Some("2000"), Some("2004"), Some("2007"), Some("2010"), Some("2013"), Some("2018")] {
        let mut s = Session::new();
        let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [10, 20], "rotation": 30}));
        s.execute("lift.set", &json!({"handle": h.hex(), "params": {"boom": {"angleDeg": 50}, "slewDeg": 180}})).unwrap();
        let (saved, g) = (params(&s, h), kinds(&geometry(&s, h)));
        let (refs, notes) = round_trip(&mut s, "dwg", version);
        assert_eq!(refs.len(), 1, "{version:?}: the crane's block reference did not come back");
        let h2 = refs[0];
        // The block, its geometry and its placement survive…
        let i = insert(&s, h2);
        assert_eq!(kinds(&geometry(&s, h2)), g, "{version:?}: the crane's geometry did not come back whole");
        assert!((i.insert.x - 10.0).abs() < 1e-9 && (i.insert.y - 20.0).abs() < 1e-9 && (i.rotation - 30f64.to_radians()).abs() < 1e-9);
        // …and so do the parameters, with no lift note: it is still adjustable.
        assert_eq!(s.doc().unwrap().lift_of(h2), Some(&saved), "{version:?}: DWG dropped the lift parameters (risk R4)");
        assert!(!notes.iter().any(|n| n.contains("lift")), "{version:?}: {notes:?}");
        s.execute("lift.set", &json!({"handle": h2.hex(), "params": {"boom": {"angleDeg": 35}}})).unwrap();
        assert!((crane(&params(&s, h2)).boom.angle_deg - 35.0).abs() < 1e-9, "{version:?}");
    }
}

/// Hostile JSON aimed at the lift commands' own fields, on a drawing that holds a lift object:
/// every one is an ordinary error or a clamped result, never a panic or a non-finite crane.
#[test]
fn hostile_lift_params_never_panic() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let hx = h.hex();
    let long = "x".repeat(100_000);
    let mut deep = json!(1);
    for _ in 0..2000 {
        deep = json!({ "boom": deep });
    }
    let bodies = [
        json!(null),
        json!([]),
        json!("boom"),
        json!({"boom": {"lengthM": 1e308, "angleDeg": -1e308, "sections": 4_294_967_295u64, "trolleyM": 1e308}}),
        json!({"boom": {"sections": 1e18}}),
        json!({"boom": {"sections": -1}}),
        json!({"chassis": {"axles": 99_999_999_999u64}}),
        json!({"slewDeg": 1e308, "hookDropM": -1e308}),
        json!({"jib": {"kind": "rocket", "lengthM": 1e308}}),
        json!({"superlift": {"radiusM": 1e308, "mastM": "x"}}),
        json!({"boom": null, "jib": null, "superlift": []}),
        json!({"craneType": long.clone()}),
        json!({"view": 7}),
        json!({"type": "load"}),
        json!({ long.clone(): 1 }),
        deep.clone(),
    ];
    for b in &bodies {
        let _ = s.execute("lift.set", &json!({"handle": hx, "params": b}));
        let _ = s.execute("lift.place", &json!({"type": "all_terrain", "view": "plan", "at": [0, 0], "params": b}));
        let p = params(&s, h);
        assert_eq!(p.clone().clamped(), p, "{b}: the crane holds values out of range");
    }
    for p in [
        json!({"type": long.clone(), "view": "plan", "at": [0, 0]}),
        json!({"type": "all_terrain", "view": long.clone(), "at": [0, 0]}),
        json!({"type": "all_terrain", "view": "plan", "at": [1e308, -1e308], "rotation": 1e308}),
        json!({"type": "all_terrain", "view": "plan", "at": ["a", "b"]}),
        json!({"type": 5, "view": [], "at": {}}),
        json!({"type": "load", "view": "plan", "at": [0, 0], "params": {"label": long.clone(), "widthM": 1e308}}),
        json!({"type": "site", "view": "elevation", "at": [0, 0], "params": {"kind": "volcano"}}),
    ] {
        let _ = s.execute("lift.place", &p);
    }
    for p in [json!({"handle": hx}), json!({"handle": long.clone()}), json!({"handle": 1e308}), json!({"handle": -1}), json!(null)] {
        let _ = s.execute("lift.inspect", &p);
        let _ = s.execute("lift.set", &p);
    }
    // Every lift object in the drawing is finite and in range.
    let d = s.doc().unwrap();
    for e in d.model.iter() {
        if let Some(p) = d.lift_of(e.handle) {
            assert_eq!(p.clone().clamped(), *p);
        }
        if let EntityKind::Insert(i) = &e.kind {
            assert!(i.insert.x.is_finite() && i.insert.y.is_finite() && i.rotation.is_finite());
        }
    }
}
