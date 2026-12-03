//! Craneye CAD loads, rigging and site objects through their commands: objects saved by an
//! earlier build (their outlines drawn by that build's recipe) open exactly as saved and redraw
//! with the current recipe on their first edit, in one undo step; a load's label is drawn as text
//! and travels through DXF; hostile parameters never panic.

use std::sync::Arc;

use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::lift::{LiftKind, LiftParams, View, metres_scale};
use cadcraft_engine::doc::{Block, Drawing, Entity, EntityKind, EntityStore, Handle, Line, LwPolyline};
use cadcraft_engine::geom::{PolyVertex, Vec2, Vec3};
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn handle_of(r: &Value) -> Handle {
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("no handle in {r}"))
}

fn place(s: &mut Session, p: Value) -> Handle {
    handle_of(&s.execute("lift.place", &p).unwrap_or_else(|e| panic!("lift.place {p}: {e}")))
}

fn block_name(d: &Drawing, h: Handle) -> String {
    match &d.entity(h).unwrap_or_else(|| panic!("{} is gone", h.hex())).kind {
        EntityKind::Insert(i) => i.block.clone(),
        k => panic!("not a block reference: {k:?}"),
    }
}

fn kinds(d: &Drawing, h: Handle) -> Vec<EntityKind> {
    d.block(&block_name(d, h)).map(|b| b.entities.iter().map(|e| e.kind.clone()).collect()).unwrap_or_default()
}

fn insert_x(d: &Drawing, h: Handle) -> i64 {
    match &d.entity(h).map(|e| &e.kind) {
        Some(EntityKind::Insert(i)) => i.insert.x.round() as i64,
        _ => i64::MIN,
    }
}

/// The texts as they read on the sheet: each TEXT value with its control codes decoded the way
/// the drawing's text is drawn.
fn texts(k: &[EntityKind]) -> Vec<String> {
    k.iter()
        .filter_map(|e| {
            if let EntityKind::Text(t) = e { Some(cadcraft_fonts::decode_controls(&t.value).into_iter().map(|(c, ..)| c).collect()) } else { None }
        })
        .collect()
}

/// Labels that hold what TEXT reads as control codes; each must read back exactly as typed.
const CODED_LABELS: [&str; 8] = ["%%c 12 t", "100%", "%%%", "%%123", "\\U+0041", "%%u x %%u", "approx 40 t %%d", "%%p5 % \\P"];

#[test]
fn typed_labels_read_back_exactly_as_typed() {
    let mut s = Session::new();
    let mut placed = Vec::new();
    for (i, label) in CODED_LABELS.iter().enumerate() {
        let h = place(&mut s, json!({"type": "load", "view": "elevation", "at": [10_000 * i as i64, 0], "params": {"label": label}}));
        assert_eq!(texts(&kinds(s.doc().unwrap(), h)), vec![label.to_string()], "{label:?} does not read as typed");
        // No underline or overline switched on by what was typed.
        let d = s.doc().unwrap();
        for k in kinds(d, h) {
            if let EntityKind::Text(t) = k {
                assert!(cadcraft_fonts::decode_controls(&t.value).iter().all(|(_, u, o)| !u && !o), "{label:?}");
            }
        }
        placed.push(insert_x(s.doc().unwrap(), h));
    }
    dxf_round_trip(&mut s);
    let d = s.doc().unwrap();
    for (x, label) in placed.iter().zip(CODED_LABELS) {
        let h = d.model.iter().find(|e| d.lift_of(e.handle).is_some() && insert_x(d, e.handle) == *x).map(|e| e.handle).unwrap();
        let LiftKind::Load(l) = &d.lift_of(h).unwrap().kind else { panic!("not a load") };
        assert_eq!(l.label, label, "the stored label changed");
        assert_eq!(texts(&kinds(d, h)), vec![label.to_string()], "{label:?} does not read as typed after a DXF round trip");
    }
}

#[test]
fn a_vertical_vessel_starts_tall() {
    let mut s = Session::new();
    let size = |s: &Session, h: Handle| match &s.doc().unwrap().lift_of(h).unwrap().kind {
        LiftKind::Load(l) => (l.width_m, l.height_m),
        k => panic!("{k:?}"),
    };
    let tool = handle_of(&s.execute("lift.place.load.vessel_vertical", &json!({"at": [0, 0]})).unwrap());
    let place_cmd = place(&mut s, json!({"type": "load", "view": "elevation", "at": [10_000, 0], "params": {"shape": "vesselVertical"}}));
    for h in [tool, place_cmd] {
        let (w, ht) = size(&s, h);
        assert!(ht >= 2.5 * w, "a vertical vessel starts {w} wide and {ht} tall");
    }
    // What the caller gives wins, and other shapes keep the common defaults.
    let low = place(&mut s, json!({"type": "load", "view": "elevation", "at": [20_000, 0], "params": {"shape": "vesselVertical", "heightM": 2}}));
    assert_eq!(size(&s, low).1, 2.0);
    let boxed = place(&mut s, json!({"type": "load", "view": "elevation", "at": [30_000, 0], "params": {"shape": "box"}}));
    let d = cadcraft_engine::doc::lift::LoadParams::default();
    assert_eq!(size(&s, boxed), (d.width_m, d.height_m));
}

/// What the current recipe draws for `p` in a drawing of `insunits`: a fresh placement's block.
fn current_recipe(p: &LiftParams, insunits: i64) -> Vec<EntityKind> {
    let mut d = Drawing::new_metric();
    d.header.set_i64("INSUNITS", insunits);
    let h = d.place_lift(p.clone(), Vec3::ZERO, 0.0);
    kinds(&d, h)
}

// ---- the outlines the Phase 4 build (c797e389, `crates/lift/src/recipe/objects.rs`) drew ----
// Kept here as literal entities, in drawing units (`k` per metre), so this test keeps meaning
// "an object drawn by that build" after the recipes change.

fn line(k: f64, a: (f64, f64), b: (f64, f64)) -> EntityKind {
    EntityKind::Line(Line { a: Vec3::new(a.0 * k, a.1 * k, 0.0), b: Vec3::new(b.0 * k, b.1 * k, 0.0) })
}

fn rect(k: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> EntityKind {
    let v = |x: f64, y: f64| PolyVertex { p: Vec2::new(x * k, y * k), ..PolyVertex::default() };
    EntityKind::LwPolyline(LwPolyline {
        vertices: vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)],
        closed: true,
        const_width: 0.0,
        elevation: 0.0,
        plinegen: false,
    })
}

fn circle(k: f64, c: (f64, f64), r: f64) -> EntityKind {
    EntityKind::Circle(cadcraft_engine::doc::Circle { center: Vec3::new(c.0 * k, c.1 * k, 0.0), radius: r * k })
}

fn arc(k: f64, c: (f64, f64), r: f64, start: f64, end: f64) -> EntityKind {
    EntityKind::Arc(cadcraft_engine::doc::Arc { center: Vec3::new(c.0 * k, c.1 * k, 0.0), radius: r * k, start, end })
}

fn cylinder(k: f64, len: f64, dia: f64, cy: f64) -> Vec<EntityKind> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let r = dia / 2.0;
    let x = (len / 2.0 - r).max(0.0);
    vec![
        line(k, (-x, cy + r), (x, cy + r)),
        line(k, (-x, cy - r), (x, cy - r)),
        arc(k, (x, cy), r, -FRAC_PI_2, FRAC_PI_2),
        arc(k, (-x, cy), r, FRAC_PI_2, FRAC_PI_2 + PI),
    ]
}

fn phase4_outline(p: &LiftParams, k: f64) -> Vec<EntityKind> {
    use cadcraft_engine::doc::lift::{LoadShape as L, RiggingKind as R, SiteKind as S};
    let e = p.view == View::Elevation;
    match &p.kind {
        LiftKind::Load(l) => {
            let (len, w, h) = (l.length_m, l.width_m, l.height_m);
            match (l.shape, e) {
                (L::VesselHorizontal, true) => cylinder(k, len, h, h / 2.0),
                (L::VesselHorizontal, false) => cylinder(k, len, w, 0.0),
                (L::VesselVertical, true) => vec![rect(k, -w / 2.0, 0.0, w / 2.0, h)],
                (L::VesselVertical, false) => vec![circle(k, (0.0, 0.0), w / 2.0)],
                (_, true) => vec![rect(k, -len / 2.0, 0.0, len / 2.0, h)],
                (_, false) => vec![rect(k, -len / 2.0, -w / 2.0, len / 2.0, w / 2.0)],
            }
        }
        LiftKind::Rigging(r) => {
            let half = r.spread_m / 2.0;
            let drop = (r.length_m * r.length_m - half * half).max(0.0).sqrt();
            match (r.kind, e) {
                (R::Sling2Leg | R::Sling4Leg, true) => vec![line(k, (0.0, 0.0), (-half, -drop)), line(k, (0.0, 0.0), (half, -drop))],
                (R::Sling2Leg, false) => vec![line(k, (-half, 0.0), (half, 0.0))],
                (R::Sling4Leg, false) => {
                    [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].iter().map(|(x, y)| line(k, (0.0, 0.0), (x * half, y * half))).collect()
                }
                (R::Shackle, _) => vec![circle(k, (0.0, 0.0), (r.length_m / 2.0).min(0.15))],
                (R::SpreaderBeam | R::LiftingBeam, _) => vec![line(k, (-half, 0.0), (half, 0.0))],
            }
        }
        LiftKind::Site(o) => {
            let (w, h) = (o.width_m, o.height_m);
            match (o.kind, e) {
                (S::GroundLine, _) | (S::Fence, false) => vec![line(k, (-w / 2.0, 0.0), (w / 2.0, 0.0))],
                (S::Tank, false) => vec![circle(k, (0.0, 0.0), w / 2.0)],
                (_, true) => vec![rect(k, -w / 2.0, 0.0, w / 2.0, h)],
                (_, false) => vec![rect(k, -w / 2.0, -h / 2.0, w / 2.0, h / 2.0)],
            }
        }
        LiftKind::Crane(_) => Vec::new(),
    }
}

/// Replace `h`'s block entities with `geometry`, as an earlier build would have drawn them.
fn draw_as_phase_4(s: &mut Session, h: Handle, geometry: Vec<EntityKind>) {
    let d = s.doc_mut().unwrap();
    let name = block_name(d, h);
    let old = d.block(&name).cloned().unwrap();
    let common = old.entities.iter().next().map(|e| e.common.clone()).unwrap_or_default();
    let mut blk = Block { entities: EntityStore::new(), ..(*old).clone() };
    for kind in geometry {
        let handle = d.new_handle();
        blk.entities.push(Entity { handle, common: common.clone(), kind });
    }
    d.blocks.insert(name, Arc::new(blk));
}

/// The file hooks the apps install (the same as `lift_commands.rs` sets).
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

/// Saved as DXF through the app's own path and reopened.
fn dxf_round_trip(s: &mut Session) {
    real_io();
    let r = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap_or_else(|e| panic!("save: {e}"));
    let data = r["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "reopened.dxf"})).unwrap_or_else(|e| panic!("open: {e}"));
}

/// Every load, rigging and site kind in both views, by its `lift.place` body.
fn every_object_body() -> Vec<Value> {
    let mut out = Vec::new();
    for view in ["elevation", "plan"] {
        for shape in ["box", "vesselHorizontal", "vesselVertical", "beam", "module"] {
            out.push(json!({"type": "load", "view": view, "params": {"shape": shape, "label": format!("{shape} 12.5 t")}}));
        }
        for kind in ["sling2Leg", "sling4Leg", "shackle", "spreaderBeam", "liftingBeam"] {
            out.push(json!({"type": "rigging", "view": view, "params": {"kind": kind}}));
        }
        for kind in ["building", "pipeRack", "tank", "fence", "road", "groundLine"] {
            out.push(json!({"type": "site", "view": view, "params": {"kind": kind}}));
        }
    }
    out
}

/// The one field each kind's edit changes.
fn an_edit(p: &LiftParams) -> Value {
    match p.kind {
        LiftKind::Rigging(_) => json!({"lengthM": 6}),
        _ => json!({"widthM": 3}),
    }
}

#[test]
fn outline_objects_saved_before_phase_5_open_as_saved_then_redraw() {
    let mut s = Session::new();
    let units = s.doc().unwrap().header.i64("INSUNITS", 0);
    let k = metres_scale(units);
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let mut objects = Vec::new();
    for (i, mut body) in every_object_body().into_iter().enumerate() {
        body["at"] = json!([100_000 + 50_000 * i as i64, 0]);
        objects.push(place(&mut s, body));
    }
    // The elevation box hangs from the crane's hook.
    let hanging = objects[0];
    s.execute("lift.attach", &json!({"handle": hanging.hex(), "to": crane.hex()})).unwrap();
    // Each object as the Phase 4 build drew it.
    let mut saved = Vec::new();
    for &h in &objects {
        let p = s.doc().unwrap().lift_of(h).cloned().unwrap();
        let old = phase4_outline(&p, k);
        assert!(!old.is_empty());
        draw_as_phase_4(&mut s, h, old.clone());
        saved.push((insert_x(s.doc().unwrap(), h), p, old));
    }

    dxf_round_trip(&mut s);

    let d = s.doc().unwrap();
    let find = |x: i64| d.model.iter().find(|e| d.lift_of(e.handle).is_some() && insert_x(d, e.handle) == x).map(|e| e.handle);
    let reopened: Vec<Handle> =
        saved.iter().map(|(x, p, _)| find(*x).unwrap_or_else(|| panic!("{p:?} did not come back as a lift object"))).collect();
    let crane2 = d.model.iter().find(|e| matches!(d.lift_of(e.handle).map(|p| &p.kind), Some(LiftKind::Crane(_)))).map(|e| e.handle).unwrap();
    for (&h, (_, p, old)) in reopened.iter().zip(&saved) {
        let d = s.doc().unwrap();
        assert_eq!(d.lift_of(h), Some(p), "the parameters (and label) are as saved");
        assert_eq!(&kinds(d, h), old, "{p:?}: not opened as saved");
    }
    let attached = s.execute("lift.inspect", &json!({"handle": reopened[0].hex()})).unwrap();
    assert_eq!(attached["attachedTo"], json!(crane2.hex()), "the hanging load is no longer on the hook");

    // The first edit redraws each with the current recipe, keeping its label; one undo gives the
    // saved geometry back.
    for (&h, (_, p, old)) in reopened.iter().zip(&saved) {
        s.execute("lift.set", &json!({"handle": h.hex(), "params": an_edit(p)})).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        let d = s.doc().unwrap();
        let now = d.lift_of(h).cloned().unwrap();
        assert_eq!(kinds(d, h), current_recipe(&now, units), "{p:?}: not redrawn with the current recipe");
        if let (LiftKind::Load(was), LiftKind::Load(is)) = (&p.kind, &now.kind) {
            assert_eq!(was.label, is.label, "the edit changed the label");
            assert_eq!(texts(&kinds(d, h)), vec![is.label.clone()], "the redrawn load does not show its label");
        }
        s.undo().unwrap();
        let d = s.doc().unwrap();
        assert_eq!((d.lift_of(h), &kinds(d, h)), (Some(p), old), "{p:?}: one undo did not restore what was saved");
    }
    // The hanging load, edited, still hangs.
    s.execute("lift.set", &json!({"handle": reopened[0].hex(), "params": {"heightM": 3}})).unwrap();
    let after = s.execute("lift.inspect", &json!({"handle": reopened[0].hex()})).unwrap();
    assert_eq!(after["attachedTo"], json!(crane2.hex()));
}

#[test]
fn label_survives_dxf_round_trip() {
    let mut s = Session::new();
    let label = "١٢٫٥ ط & <approx. 40 t> 1e400 %%c 100%";
    let h = place(&mut s, json!({"type": "load", "view": "elevation", "at": [5000, 0], "params": {"label": label}}));
    let before = kinds(s.doc().unwrap(), h);
    assert_eq!(texts(&before), vec![label.to_string()]);
    dxf_round_trip(&mut s);
    let d = s.doc().unwrap();
    let h2 = d.model.iter().find(|e| d.lift_of(e.handle).is_some()).map(|e| e.handle).unwrap();
    let LiftKind::Load(l) = &d.lift_of(h2).unwrap().kind else { panic!("not a load") };
    assert_eq!(l.label, label);
    assert_eq!(texts(&kinds(d, h2)), vec![label.to_string()], "the drawn label changed in the file");
}

/// Runs `id` and fails when the command panicked (`Session::execute` turns a panic into
/// `EngineError::Internal`).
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

#[test]
fn hostile_object_params_never_panic() {
    let mut s = Session::new();
    let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
    let line = s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).ok().and_then(|r| r["handle"].as_str().map(str::to_string));
    let long = "x".repeat(10_000);
    let controls: String = (0u8..32).map(char::from).collect();
    let numbers = [json!(1e308), json!(-1e308), json!(-1), json!(0), json!("NaN"), json!("inf"), json!(null), json!([]), json!({})];
    let mut bodies = Vec::new();
    for n in &numbers {
        for field in ["widthM", "heightM", "lengthM", "spreadM", "spreadWidthM", "dropM", "depthM"] {
            bodies.push(json!({ field: n }));
        }
        bodies.push(json!({"label": n}));
        bodies.push(json!({"shape": n, "kind": n}));
    }
    for label in [long.as_str(), controls.as_str(), "١٢٫٥ ط", "🏗️ 12 t", "1e400", "NaN", ""] {
        bodies.push(json!({ "label": label }));
    }
    bodies.push(json!({"shape": "teapot"}));
    bodies.push(json!({"kind": "volcano"}));
    bodies.push(json!({"label": "a", "craneType": "allTerrain"}));
    let mut placed = Vec::new();
    for body in every_object_body() {
        if let Some(r) = no_panic(&mut s, "lift.place", &json!({"type": body["type"], "view": body["view"], "at": [0, 0], "params": body["params"]}))
        {
            placed.push(handle_of(&r));
        }
    }
    for b in &bodies {
        for ty in ["load", "rigging", "site"] {
            for view in ["elevation", "plan"] {
                no_panic(&mut s, "lift.place", &json!({"type": ty, "view": view, "at": [0, 0], "params": b}));
            }
        }
        for &h in &placed {
            no_panic(&mut s, "lift.set", &json!({"handle": h.hex(), "params": b}));
        }
        // A handle of the wrong kind, an unknown one, and none.
        no_panic(&mut s, "lift.set", &json!({"handle": crane.hex(), "params": b}));
        no_panic(&mut s, "lift.set", &json!({"handle": "DEADBEEF", "params": b}));
        if let Some(l) = &line {
            no_panic(&mut s, "lift.set", &json!({"handle": l, "params": b}));
        }
        no_panic(&mut s, "lift.set", &json!({"handle": b, "params": b}));
    }
    // Every object is in range, finite, and any text it draws is one clean line.
    let d = s.doc().unwrap();
    let mut seen = 0;
    for e in d.model.iter() {
        let Some(p) = d.lift_of(e.handle) else { continue };
        seen += 1;
        assert_eq!(p.clone().clamped(), *p);
        for k in kinds(d, e.handle) {
            if let EntityKind::Text(t) = &k {
                assert!(!t.value.is_empty() && !t.value.chars().any(char::is_control), "{:?}", t.value);
                assert!(t.height.is_finite() && t.height > 0.0 && t.insert.x.is_finite() && t.insert.y.is_finite());
            }
        }
    }
    assert!(seen > every_object_body().len(), "the sweep placed nothing");
}

fn pt(v: &Value) -> Vec2 {
    Vec2::new(v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

/// Every load shape, now drawn with lugs above its body, still hangs from the hook by the top
/// centre of its body, before and after it is resized.
#[test]
fn a_load_hangs_by_its_top_centre_still() {
    for shape in ["box", "vesselHorizontal", "vesselVertical", "beam", "module"] {
        let mut s = Session::new();
        let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
        let crane = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]}));
        let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [40_000, 0], "params": {"shape": shape, "label": "12.5 t"}}));
        s.execute("lift.attach", &json!({"handle": load.hex(), "to": crane.hex()})).unwrap();
        for height in [None, Some(5.0)] {
            if let Some(h) = height {
                s.execute("lift.set", &json!({"handle": load.hex(), "params": {"heightM": h}})).unwrap();
            }
            let d = s.doc().unwrap();
            let LiftKind::Load(l) = &d.lift_of(load).unwrap().kind else { panic!("not a load") };
            let at = match &d.entity(load).unwrap().kind {
                EntityKind::Insert(i) => Vec2::new(i.insert.x, i.insert.y),
                k => panic!("{k:?}"),
            };
            let top = at + Vec2::new(0.0, l.height_m * k);
            let hook = pt(&s.execute("lift.inspect", &json!({"handle": crane.hex()})).unwrap()["anchors"]["hook"]);
            assert!((top - hook).len() < 1e-6, "{shape} {height:?}: the top {top:?} is not on the hook {hook:?}");
        }
    }
}

/// A label drawn as the drawing's text style draws it (the real font's advance widths, not the
/// recipe's estimate) stays inside the load, for wide glyphs too. Deploy A drew "18 t approx.
/// 100%" on a 4 m module wider than the module.
#[test]
fn labels_rendered_in_the_real_font_stay_inside_the_load() {
    let labels = ["18 t approx. 100%", "WWWWWWWWWWWW", "MMMM %%% WWW", "12.5 t", "%", "W", "approx. 40 t incl. rigging", "١٢٫٥ ط"];
    let mut s = Session::new();
    let mut at = 0i64;
    for shape in ["box", "vesselHorizontal", "vesselVertical", "beam", "module"] {
        for view in ["elevation", "plan"] {
            for label in labels {
                at += 50_000;
                let h = place(
                    &mut s,
                    json!({"type": "load", "view": view, "at": [at, 0], "params": {"shape": shape, "lengthM": 4, "widthM": 2, "heightM": 2, "label": label}}),
                );
                let d = s.doc().unwrap();
                let block = d.block(&block_name(d, h)).unwrap();
                let mut body = cadcraft_engine::geom::Bounds2::EMPTY;
                let mut text = None;
                for e in block.entities.iter() {
                    match &e.kind {
                        EntityKind::Text(t) => text = Some(t.clone()),
                        _ => body = body.union(&cadcraft_engine::doc::entity_bounds(d, e, 0)),
                    }
                }
                let t = text.unwrap_or_else(|| panic!("{shape} {view} {label:?}: no text"));
                let font = cadcraft_fonts::TextFont::resolve(&d.text_style(&t.style).cloned().unwrap_or_default().font);
                let w = cadcraft_fonts::text_width(&font, &t.value, t.height, t.width_factor);
                let c = t.justify_point();
                let (lo, hi) = (c.x - w / 2.0, c.x + w / 2.0);
                assert!(
                    w > 0.0 && lo >= body.min.x - 1e-6 && hi <= body.max.x + 1e-6,
                    "{shape} {view} {label:?}: the text runs {lo:.0}..{hi:.0}, the load {:.0}..{:.0}",
                    body.min.x,
                    body.max.x
                );
                assert!(
                    c.y - t.height / 2.0 >= body.min.y - 1e-6 && c.y + t.height / 2.0 <= body.max.y + 1e-6,
                    "{shape} {view} {label:?}: the text is taller than the load"
                );
            }
        }
    }
}

/// The recipe's per-character width estimate is never below the stroke font's widest advance.
#[test]
fn the_label_width_estimate_covers_the_widest_stroke_glyph() {
    let widest = (' '..='~').map(cadcraft_fonts::char_advance).fold(0.0, f64::max);
    assert!(
        cadcraft_engine::doc::lift::TEXT_CHAR_W >= widest,
        "TEXT_CHAR_W {} is below the widest glyph's {widest}",
        cadcraft_engine::doc::lift::TEXT_CHAR_W
    );
}
