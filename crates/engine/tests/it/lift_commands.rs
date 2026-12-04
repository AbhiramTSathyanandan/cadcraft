//! Craneye CAD lift objects driven through their commands (`lift.place`, `lift.set`,
//! `lift.inspect`), as the command line, scripts, the control channel and the embedded web
//! editor reach them: placing, partial edits, inspection in drawing units, one undo step per
//! command, DXF round trips, and what a DWG save keeps.

use cadcraft_engine::cmd::file::{IoHooks, base64_decode, set_io, set_write_as};
use cadcraft_engine::doc::lift::{CraneType, LiftKind, LiftParams, View, anchors, metres_scale};
use cadcraft_engine::doc::{Entity, EntityKind, Handle, Insert};
use cadcraft_engine::{EngineError, Session};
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
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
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

#[test]
fn place_refuses_a_view_in_params_that_contradicts_view() {
    let mut s = Session::new();
    let doc = s.doc().unwrap().clone();
    let e = s.execute("lift.place", &json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"view": "plan"}}));
    let e = e.unwrap_err().to_string();
    assert!(e.contains("params.view"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused placement changed the drawing");
    // Saying the same view twice is no conflict.
    let h = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0], "params": {"view": "plan"}}));
    assert_eq!(params(&s, h).view, View::Plan);
}

#[test]
fn crane_types_are_named_exactly() {
    let mut s = Session::new();
    for name in ["all_terrain", "allTerrain"] {
        let h = place(&mut s, json!({"type": name, "view": "plan", "at": [0, 0]}));
        assert_eq!(crane(&params(&s, h)).crane_type, CraneType::AllTerrain, "{name}");
        s.execute("lift.set", &json!({"handle": h.hex(), "params": {"craneType": name}})).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let h = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0]}));
    let doc = s.doc().unwrap().clone();
    for name in ["All_Terrain", "ALLTERRAIN", "allterrain", "all-terrain", "all terrain", "all_terrain ", "a.l.l_terrain", "Load"] {
        let e = s.execute("lift.place", &json!({"type": name, "view": "plan", "at": [0, 0]})).unwrap_err().to_string();
        assert!(e.contains("unknown type"), "{name}: {e}");
        let e = s.execute("lift.set", &json!({"handle": h.hex(), "params": {"craneType": name}})).unwrap_err().to_string();
        assert!(e.contains("unknown crane type"), "{name}: {e}");
    }
    assert_eq!(*s.doc().unwrap(), doc, "a refused name changed the drawing");
}

#[test]
fn inspect_measures_from_the_block_base_point() {
    let mut s = Session::new();
    let (x0, y0, rot) = (30.0, -12.0, 90.0f64);
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [x0, y0], "rotation": rot}));
    let keys = ["slewCentre", "boomPivot", "boomTip", "jibTip", "hook"];
    let before = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    // A block as a file may give it: the same geometry with a base point that is not the origin.
    let (bx, by) = (4.0, 1.5);
    let name = insert(&s, h).block;
    let d = s.doc_mut().unwrap();
    let mut blk = (**d.block(&name).unwrap()).clone();
    blk.base = cadcraft_engine::geom::Vec3::new(bx, by, 0.0);
    d.blocks.insert(name, std::sync::Arc::new(blk));
    let after = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    // The reference draws every block point moved by minus the base, turned with the reference
    // (90°: block +x is drawing +y, block +y is drawing −x), and the anchors go with it.
    for key in keys {
        let (b, a) = (point(&before["anchors"][key]), point(&after["anchors"][key]));
        assert!(near(a, (b.0 + by, b.1 - bx), 1e-9), "{key}: {b:?} → {a:?}");
    }
    assert_eq!(after["anchors"]["radiusM"], before["anchors"]["radiusM"]);
}

#[test]
fn coordinates_out_of_range_are_refused_not_reported_as_null() {
    let mut s = Session::new();
    let doc = s.doc().unwrap().clone();
    for at in [json!([1e308, 0]), json!([0, -1e308]), json!([1e13, 1e13])] {
        let e = s.execute("lift.place", &json!({"type": "all_terrain", "view": "plan", "at": at})).unwrap_err().to_string();
        assert!(e.contains("`at`") && e.contains("range"), "{at}: {e}");
    }
    assert_eq!(*s.doc().unwrap(), doc, "a refused placement changed the drawing");
    // A reference another command has since pushed beyond what a number holds: inspect says so.
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let ok = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    assert!(!ok["anchors"].to_string().contains("null"), "{ok}");
    let mut far = insert(&s, h);
    far.scale = cadcraft_engine::geom::Vec3::new(1e308, 1e308, 1.0);
    s.doc_mut().unwrap().modify_entity(h, |e| e.kind = EntityKind::Insert(far)).unwrap();
    match s.execute("lift.inspect", &json!({"handle": h.hex()})) {
        Ok(v) => panic!("anchors that are not numbers were reported: {v}"),
        Err(e) => assert!(!matches!(e, EngineError::Internal(..)) && e.to_string().contains(&h.hex()), "{e}"),
    }
}

/// Runs `id` and fails when the command panicked. `Session::execute` contains a panic and
/// returns `EngineError::Internal` with the drawing restored, so ignoring the result would let a
/// panic through unseen; an ordinary error is the answer hostile input should get.
fn no_panic(s: &mut Session, id: &str, p: &Value) -> Option<Value> {
    match s.execute(id, p) {
        Ok(v) => Some(v),
        Err(e @ EngineError::Internal(..)) => {
            let shown: String = p.to_string().chars().take(200).collect();
            panic!("{id} panicked: {e}\n  on {shown}")
        }
        Err(_) => None,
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
        json!({"chassis": {"articulationDeg": 1e9}}),
        json!({"chassis": {"articulationDeg": "NaN"}}),
        json!({"chassis": {"articulationDeg": null}, "slewDeg": 123}),
        json!({"jib": {"kind": "rocket", "lengthM": 1e308}}),
        json!({"superlift": {"radiusM": 1e308, "mastM": "x"}}),
        json!({"boom": null, "jib": null, "superlift": []}),
        json!({"dims": []}),
        json!({"dims": "wide"}),
        json!({"dims": {"carrierLenght": 1}}),
        json!({"dims": {"axles": -1}}),
        json!({"dims": {"axles": 1e30}}),
        json!({"dims": {"boomPivotHeightM": "NaN", "tailSwingM": null}}),
        json!({"dims": {"frontBodyM": 1e308, "rearBodyM": -1e308}}),
        json!({"dims": {"carrierLengthM": 1e308, "carrierWidthM": -1e308, "boomPivotHeightM": 1e308, "boomPivotOffsetM": -1e308, "slewCentreFromFrontM": 1e308, "tailSwingM": 1e308, "outriggerSpreadLongM": 1e308, "outriggerSpreadTransM": -1e308, "superliftMastM": 1e308}}),
        json!({"dims": {"carrierLengthM": 0, "carrierWidthM": 0, "boomPivotHeightM": 0, "boomPivotOffsetM": 0, "slewCentreFromFrontM": 0, "tailSwingM": 0, "outriggerSpreadLongM": 0, "outriggerSpreadTransM": 0}}),
        json!({"dims": {"trackGaugeM": 7}}),
        json!({"dims": null, "chassis": {"lengthM": 1e308}}),
        json!({"craneType": long.clone()}),
        json!({"view": 7}),
        json!({"type": "load"}),
        json!({ long.clone(): 1 }),
        deep.clone(),
    ];
    for b in &bodies {
        no_panic(&mut s, "lift.set", &json!({"handle": hx, "params": b}));
        no_panic(&mut s, "lift.place", &json!({"type": "all_terrain", "view": "plan", "at": [0, 0], "params": b}));
        // The same body where each command does not expect it.
        no_panic(&mut s, "lift.inspect", &json!({"handle": hx, "params": b}));
        no_panic(&mut s, "lift.set", &json!({"handle": b, "params": b}));
        no_panic(&mut s, "lift.inspect", &json!({"handle": b}));
        no_panic(&mut s, "lift.place", &json!({"type": b, "view": b, "at": b, "rotation": b, "params": b}));
        let p = params(&s, h);
        assert_eq!(p.clone().clamped(), p, "{b}: the crane holds values out of range");
        // Whatever the edit left, the crane still inspects, with numbers throughout.
        let seen = no_panic(&mut s, "lift.inspect", &json!({"handle": hx})).unwrap_or_else(|| panic!("{b}: the crane no longer inspects"));
        assert!(!seen["anchors"].to_string().contains("null"), "{b}: {}", seen["anchors"]);
    }
    // The same bodies on a pick-and-carry, whose articulation is live and whose slew is fixed.
    let pc = place(&mut s, json!({"type": "pick_and_carry", "view": "plan", "at": [0, 0]}));
    for b in &bodies {
        no_panic(&mut s, "lift.set", &json!({"handle": pc.hex(), "params": b}));
        let p = params(&s, pc);
        assert_eq!(p.clone().clamped(), p, "{b}: pick-and-carry out of range");
        let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
        assert!(c.chassis.articulation_deg.is_finite() && c.chassis.articulation_deg.abs() <= 40.0, "{b}");
        assert_eq!(c.slew_deg, 0.0, "{b}: a pick-and-carry does not slew");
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
        no_panic(&mut s, "lift.place", &p);
    }
    for p in [json!({"handle": hx}), json!({"handle": long.clone()}), json!({"handle": 1e308}), json!({"handle": -1}), json!(null)] {
        no_panic(&mut s, "lift.inspect", &p);
        no_panic(&mut s, "lift.set", &p);
    }
    // Every lift object in the drawing is finite and in range, and inspects to numbers.
    let d = s.doc().unwrap();
    let mut lifts = Vec::new();
    for e in d.model.iter() {
        if let Some(p) = d.lift_of(e.handle) {
            assert_eq!(p.clone().clamped(), *p);
            lifts.push(e.handle);
        }
        if let EntityKind::Insert(i) = &e.kind {
            assert!(i.insert.x.is_finite() && i.insert.y.is_finite() && i.rotation.is_finite());
        }
    }
    assert!(lifts.len() > 1, "no hostile body placed anything, so placement was not swept");
    for l in lifts {
        let seen = no_panic(&mut s, "lift.inspect", &json!({"handle": l.hex()})).unwrap_or_else(|| panic!("{} does not inspect", l.hex()));
        for key in ["slewCentre", "boomPivot", "boomTip", "jibTip", "hook"] {
            let (x, y) = point(&seen["anchors"][key]);
            assert!(x.is_finite() && y.is_finite(), "{}: {key} is {}", l.hex(), seen["anchors"][key]);
        }
    }
}

/// The ERP solves booms up to 88° and sends what it solved: the editor keeps such a pose exactly
/// (86.13° on a 126 m crawler lattice boom, as the ERP sent it) and holds anything steeper at 88°.
#[test]
fn a_pose_the_erp_solved_is_kept_exactly() {
    let mut s = Session::new();
    let r = s
        .execute(
            "lift.place",
            &json!({"type": "crawler_lattice", "view": "elevation", "at": [0, 0], "params": {"boom": {"lengthM": 126, "angleDeg": 86.13}}}),
        )
        .unwrap();
    let h = r["handle"].clone();
    let got = s.execute("lift.inspect", &json!({"handle": h})).unwrap();
    assert_eq!(got["params"]["boom"]["angleDeg"], json!(86.13), "{}", got["params"]["boom"]);
    assert_eq!(got["params"]["boom"]["lengthM"], json!(126.0));
    s.execute("lift.set", &json!({"handle": h, "params": {"boom": {"angleDeg": 88.01}}})).unwrap();
    let got = s.execute("lift.inspect", &json!({"handle": h})).unwrap();
    assert_eq!(got["params"]["boom"]["angleDeg"], json!(88.0));
}

// ---------- Agent MCP Task 2: the engineer's own dimensions ----------

fn inspect(s: &mut Session, h: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap_or_else(|e| panic!("inspect: {e}"))
}

#[test]
fn dims_not_used_by_a_type_are_refused_by_name() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let before = params(&s, h);
    let e = s.execute("lift.set", &json!({"handle": h.hex(), "params": {"dims": {"trackGaugeM": 7.0}}})).unwrap_err().to_string();
    assert!(e.contains("trackGaugeM") && e.contains("allTerrain"), "{e}");
    assert_eq!(params(&s, h), before, "nothing changed");
    let e = s
        .execute("lift.place", &json!({"type": "tower", "view": "plan", "at": [0, 0], "params": {"dims": {"boomPivotHeightM": 3}}}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("boomPivotHeightM"), "{e}");
    let e = s.execute("lift.set", &json!({"handle": h.hex(), "params": {"dims": {"superliftMastM": 9}}})).unwrap_err().to_string();
    assert!(e.contains("superliftMastM") && e.contains("superlift"), "{e}");
    let pc = place(&mut s, json!({"type": "pick_and_carry", "view": "elevation", "at": [0, 0]}));
    let e = s.execute("lift.set", &json!({"handle": pc.hex(), "params": {"dims": {"frontBodyM": 3}}})).unwrap_err().to_string();
    assert!(e.contains("rearBodyM"), "{e}");
    assert!(s.execute("lift.set", &json!({"handle": pc.hex(), "params": {"dims": {"frontBodyM": 3, "rearBodyM": 4}}})).is_ok());
}

#[test]
fn dims_out_of_range_are_reported_not_silently_clamped() {
    let mut s = Session::new();
    let h = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let range = cadcraft_engine::doc::lift::dim_range(CraneType::AllTerrain, cadcraft_engine::doc::lift::DimField::BoomPivotHeight).unwrap();
    let asked = range.max * 3.0;
    let mark = s.log.len();
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"dims": {"boomPivotHeightM": asked}}})).unwrap();
    let said = s.log[mark..].join("\n");
    assert!(said.contains("boomPivotHeightM") && said.contains(&format!("{}", range.max)), "the echo says so: {said}");
    let i = inspect(&mut s, h);
    assert_eq!(i["clamped"], json!(["boomPivotHeightM"]));
    let drawn = i["effectiveDims"]["boomPivotHeightM"].as_f64().unwrap();
    assert!((drawn - range.max).abs() < 1e-9, "drawn at the limit: {drawn}");
    // What was asked is kept with the crane, so the report outlives this command.
    assert_eq!(i["params"]["dims"]["boomPivotHeightM"].as_f64(), Some(asked));
    // In range: drawn as asked, nothing reported.
    let mark = s.log.len();
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"dims": {"boomPivotHeightM": range.def + 0.5}}})).unwrap();
    assert!(!s.log[mark..].join("\n").contains("boomPivotHeightM"));
    assert_eq!(inspect(&mut s, h)["clamped"], json!([]));
}

#[test]
fn a_size_typed_later_replaces_the_dimension_it_stands_for() {
    let mut s = Session::new();
    let h =
        place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [0, 0], "params": {"dims": {"carrierLengthM": 14.0, "tailSwingM": 5.0}}}));
    assert!((crane(&params(&s, h)).chassis.length_m - 14.0).abs() < 1e-9, "the dimension is the carrier length");
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"chassis": {"lengthM": 11.0}}})).unwrap();
    let p = params(&s, h);
    let c = crane(&p);
    assert!((c.chassis.length_m - 11.0).abs() < 1e-9, "the typed length wins");
    let d = c.dims.clone().unwrap_or_default();
    assert_eq!(d.carrier_length_m, None, "and the dimension it replaced is gone");
    assert_eq!(d.tail_swing_m, Some(5.0), "the others stay");
    // `null` gives a dimension back to the type's default.
    s.execute("lift.set", &json!({"handle": h.hex(), "params": {"dims": {"tailSwingM": null}}})).unwrap();
    assert_eq!(crane(&params(&s, h)).dims, None);
}

#[test]
fn radius_solver_uses_the_given_pivot() {
    for (t, pivot) in [
        ("all_terrain", json!({"boomPivotHeightM": 5.5, "boomPivotOffsetM": 2.0})),
        ("crawler_lattice", json!({"boomPivotHeightM": 1.8, "boomPivotOffsetM": -1.0})),
    ] {
        let mut s = Session::new();
        let h = place(&mut s, json!({"type": t, "view": "elevation", "at": [0, 0], "params": {"dims": pivot}}));
        for r in [12.0, 20.0] {
            s.execute("lift.radius", &json!({"handle": h.hex(), "radiusM": r})).unwrap_or_else(|e| panic!("{t} {r}: {e}"));
            let got = inspect(&mut s, h)["anchors"]["radiusM"].as_f64().unwrap();
            assert!((got - r).abs() < 1e-6, "{t}: asked {r}, drawn {got}");
        }
    }
}

#[test]
fn effective_dims_round_trip_through_dxf() {
    let mut s = Session::new();
    let dims = json!({"carrierLengthM": 13.5, "boomPivotHeightM": 3.1, "boomPivotOffsetM": -1.3, "tailSwingM": 4.4, "outriggerSpreadLongM": 7.0, "outriggerSpreadTransM": 7.5});
    let h = place(&mut s, json!({"type": "all_terrain", "view": "plan", "at": [5, 5], "params": {"dims": dims}}));
    let before = inspect(&mut s, h);
    let (refs, _) = round_trip(&mut s, "dxf", None);
    let lifts: Vec<Handle> = refs.into_iter().filter(|h| s.doc().unwrap().lift_of(*h).is_some()).collect();
    assert_eq!(lifts.len(), 1);
    let after = inspect(&mut s, lifts[0]);
    assert_eq!(after["effectiveDims"], before["effectiveDims"]);
    assert_eq!(after["params"]["dims"], before["params"]["dims"]);
    for (k, v) in dims.as_object().unwrap() {
        assert_eq!(after["effectiveDims"][k].as_f64(), v.as_f64(), "{k}");
    }

    // A clamped dimension keeps what was asked, and its report, through the DXF too.
    let mut s = Session::new();
    let h = place(
        &mut s,
        json!({"type": "all_terrain", "view": "elevation", "at": [0, 0], "params": {"dims": {"boomPivotHeightM": 50, "tailSwingM": 4.4}}}),
    );
    let before = inspect(&mut s, h);
    assert_eq!(before["clamped"], json!(["boomPivotHeightM"]));
    let (refs, _) = round_trip(&mut s, "dxf", None);
    let lifts: Vec<Handle> = refs.into_iter().filter(|h| s.doc().unwrap().lift_of(*h).is_some()).collect();
    let after = inspect(&mut s, lifts[0]);
    assert_eq!(after["clamped"], before["clamped"]);
    assert_eq!(after["params"]["dims"], before["params"]["dims"]);
    assert_eq!(after["effectiveDims"], before["effectiveDims"]);
}

#[test]
fn a_dropped_dimension_is_said() {
    let mut s = Session::new();
    let h =
        place(&mut s, json!({"type": "crawler_lattice", "view": "plan", "at": [0, 0], "params": {"dims": {"trackLengthM": 9.5, "tailSwingM": 7.5}}}));
    let said = |s: &mut Session, p: Value| {
        let mark = s.log.len();
        s.execute("lift.set", &json!({"handle": h.hex(), "params": p})).unwrap();
        s.log[mark..].join("\n")
    };
    let t = said(&mut s, json!({"chassis": {"lengthM": 8.0}}));
    assert!(t.contains("dims.trackLengthM") && t.contains("chassis.lengthM"), "{t}");
    let t = said(&mut s, json!({"superlift": {"kind": "tray"}, "dims": {"superliftRadiusM": 12}}));
    assert!(!t.contains("dropped"), "{t}");
    let t = said(&mut s, json!({"superlift": null}));
    assert!(t.contains("dims.superliftRadiusM") && t.contains("superlift"), "{t}");
    // Cleared on purpose: nothing to say.
    let t = said(&mut s, json!({"dims": {"tailSwingM": 8.0}}));
    assert!(!t.contains("dropped"), "{t}");
    let t = said(&mut s, json!({"dims": {"tailSwingM": null}}));
    assert!(!t.contains("dropped"), "{t}");
    let t = said(&mut s, json!({"dims": {"tailSwingM": 8.0}}));
    assert!(!t.contains("dropped"), "{t}");
    let t = said(&mut s, json!({"craneType": "all_terrain"}));
    assert!(t.contains("dims.tailSwingM") && t.contains("allTerrain"), "{t}");
}
