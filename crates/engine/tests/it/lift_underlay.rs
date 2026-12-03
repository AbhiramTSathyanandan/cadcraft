//! Craneye CAD site plan underlay: `lift.underlay.scale` scales imported objects so that two
//! picked points end up a known real distance apart; a PDF imported into the current drawing is
//! kept in its saved DXF; the lift plan sheet's PDF is the paper's size; the whole sheet survives
//! a DXF round trip. The PDFs here are made by the tests (exportpdf of a drawing they draw).

use cadcraft_engine::cmd::exchange::set_pdf_import;
use cadcraft_engine::cmd::file::{IoHooks, base64_decode, set_io, set_write_as};
use cadcraft_engine::doc::lift::metres_scale;
use cadcraft_engine::doc::{EntityKind, Handle, Space};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

fn real_io() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
    set_pdf_import(|bytes, options| cadcraft_io::pdf_read::read_json(bytes, options).map_err(|e| e.to_string()));
}

/// The one object a drawing command made (`handle`, or the first of `handles`).
fn first(r: Value) -> Value {
    if r["handle"].is_string() { r["handle"].clone() } else { r["handles"][0].clone() }
}

fn handles(r: &Value) -> Vec<Value> {
    r["handles"].as_array().cloned().unwrap_or_default()
}

fn line_ends(s: &Session, h: &Value) -> (Vec2, Vec2) {
    let h = h.as_str().and_then(Handle::parse_hex).unwrap();
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Line(l) => (l.a.xy(), l.b.xy()),
        k => panic!("not a line: {k:?}"),
    }
}

fn units(s: &mut Session, insunits: i64) {
    s.execute("setvar", &json!({"name": "INSUNITS", "value": insunits})).unwrap();
}

#[test]
fn underlay_scale_makes_the_picked_distance_true() {
    for insunits in [4, 6] {
        let mut s = Session::new();
        units(&mut s, insunits);
        let k = metres_scale(insunits);
        let a = first(s.execute("line", &json!({"points": [[10, 10], [110, 10]]})).unwrap());
        let b = first(s.execute("line", &json!({"points": [[10, 10], [10, 60]]})).unwrap());
        let hs = json!([a, b]);
        let r = s.execute("lift.underlay.scale", &json!({"handles": hs, "p1": [10, 10], "p2": [110, 10], "distanceM": 25})).unwrap();
        let f = r["factor"].as_f64().unwrap();
        let (p1, p2) = line_ends(&s, &a);
        assert!((p1 - Vec2::new(10.0, 10.0)).len() < 1e-9, "scaled about the first point");
        assert!(((p2 - p1).len() - 25.0 * k).abs() < 1e-6 * k.max(1.0), "INSUNITS {insunits}: {} is not 25 m", (p2 - p1).len());
        let (_, q) = line_ends(&s, &b);
        assert!(((q - p1).len() - 50.0 * f).abs() < 1e-6 * f.max(1.0), "every object scales by the same factor");
    }
}

#[test]
fn zero_or_negative_distance_is_refused() {
    let mut s = Session::new();
    let a = first(s.execute("line", &json!({"points": [[0, 0], [100, 0]]})).unwrap());
    let before = line_ends(&s, &a);
    for p in [
        json!({"handles": [a], "p1": [0, 0], "p2": [0, 0], "distanceM": 5}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": 0}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": -3}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": 1e300}),
        json!({"handles": [a], "p1": [0, 0], "p2": [1e-300, 0], "distanceM": 5}),
        json!({"handles": [], "p1": [0, 0], "p2": [100, 0], "distanceM": 5}),
    ] {
        assert!(s.execute("lift.underlay.scale", &p).is_err(), "{p} was accepted");
        assert_eq!(line_ends(&s, &a), before, "{p} changed the drawing");
    }
}

#[test]
fn underlay_scale_is_one_undo_step() {
    let mut s = Session::new();
    let a = first(s.execute("line", &json!({"points": [[0, 0], [100, 0]]})).unwrap());
    let b = first(s.execute("circle", &json!({"center": [50, 50], "radius": 10})).unwrap());
    let before = line_ends(&s, &a);
    s.execute("lift.underlay.scale", &json!({"handles": [a, b], "p1": [0, 0], "p2": [100, 0], "distanceM": 3})).unwrap();
    assert_ne!(line_ends(&s, &a), before);
    s.undo().unwrap();
    assert_eq!(line_ends(&s, &a), before, "one undo puts everything back");
}

#[test]
fn underlay_scale_by_prompts() {
    let mut s = Session::new();
    units(&mut s, 6);
    let a = first(s.execute("line", &json!({"points": [[0, 0], [8, 0]]})).unwrap());
    s.set_selection(vec![a.as_str().and_then(Handle::parse_hex).unwrap()]);
    s.start("lift.underlay.scale").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(Vec2::new(8.0, 0.0))).unwrap();
    // Another unit is not read as metres.
    for typed in ["40000mm", "40 ft", "m"] {
        s.input(Input::Text(typed.into())).unwrap();
        assert!(s.running.is_some(), "{typed} was taken");
        assert_eq!(line_ends(&s, &a), (Vec2::new(0.0, 0.0), Vec2::new(8.0, 0.0)), "{typed} changed the drawing");
    }
    s.input(Input::Text("40 m".into())).unwrap();
    assert!(s.running.is_none(), "still asking");
    let (p, q) = line_ends(&s, &a);
    assert!(((q - p).len() - 40.0).abs() < 1e-9, "the picked distance is now 40 m: {}", (q - p).len());
    s.undo().unwrap();
    assert_eq!(line_ends(&s, &a), (Vec2::new(0.0, 0.0), Vec2::new(8.0, 0.0)), "the typed scale is one undo step");
}

/// A synthetic site plan PDF: a 50 × 30 rectangle and a diagonal, exported by this session.
fn site_plan_pdf() -> String {
    real_io();
    let mut s = Session::new();
    s.execute("rectang", &json!({"p1": [0, 0], "p2": [50, 30]})).unwrap();
    first(s.execute("line", &json!({"points": [[0, 0], [50, 30]]})).unwrap());
    s.execute("exportpdf", &json!({})).unwrap()["data"].as_str().unwrap().to_string()
}

#[test]
fn underlay_on_the_web_is_kept_in_the_saved_dxf() {
    let pdf = site_plan_pdf();
    let mut s = Session::new();
    s.execute("lift.place", &json!({"type": "all_terrain", "view": "plan", "at": [0, 0]})).unwrap();
    let r = s.execute("pdfimport", &json!({"data": pdf, "name": "site.pdf"})).unwrap();
    let imported = handles(&r);
    assert!(imported.len() >= 2, "the plan's lines come in as objects: {r}");
    let model = s.doc().unwrap().model.len();
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "with-underlay.dxf"})).unwrap();
    assert_eq!(s.doc().unwrap().model.len(), model, "the underlay's objects are saved with the drawing");
    for h in &imported {
        let h = h.as_str().and_then(Handle::parse_hex).unwrap();
        assert!(s.doc().unwrap().entity(h).is_some(), "{} was not saved", h.hex());
    }
}

/// The MediaBox of a PDF's first page, in points.
fn media_box(pdf: &[u8]) -> (f64, f64) {
    let text = String::from_utf8_lossy(pdf);
    let at = text.find("/MediaBox").expect("a MediaBox");
    let rest = &text[at..];
    let open = rest.find('[').unwrap();
    let close = rest.find(']').unwrap();
    let n: Vec<f64> = rest[open + 1..close].split_whitespace().filter_map(|v| v.parse().ok()).collect();
    (n[2] - n[0], n[3] - n[1])
}

#[test]
fn exportpdf_of_the_sheet_is_the_paper_size() {
    real_io();
    for (paper, w, h) in [("A3", 1190.55, 841.89), ("A1", 2383.94, 1683.78)] {
        let mut s = Session::new();
        s.execute("lift.place", &json!({"type": "all_terrain", "view": "elevation", "at": [0, 0]})).unwrap();
        let r = s.execute("lift.titleblock", &json!({"paper": paper})).unwrap();
        let layout = r["layout"].as_str().unwrap();
        s.execute("attedit", &json!({"handle": r["handle"], "values": {"PROJECT": "Pier 4"}})).unwrap();
        let out = s.execute("exportpdf", &json!({"layout": layout})).unwrap();
        let bytes = base64_decode(out["data"].as_str().unwrap()).unwrap();
        assert!(bytes.starts_with(b"%PDF-"));
        let (pw, ph) = media_box(&bytes);
        assert!((pw - w).abs() < 0.5 && (ph - h).abs() < 0.5, "{paper}: the page is {pw} x {ph} pt");
    }
}

/// The lift objects of a space with what `lift.inspect` says of them.
fn inspected(s: &mut Session) -> Vec<(String, Value)> {
    let hs: Vec<Handle> = s.doc().unwrap().model.iter().filter(|e| s.doc().unwrap().lift_of(e.handle).is_some()).map(|e| e.handle).collect();
    hs.into_iter().map(|h| (h.hex(), s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()["params"].clone())).collect()
}

fn kinds(s: &Session, space: &Space) -> Vec<String> {
    let mut v: Vec<String> = s.doc().unwrap().space(space).unwrap().iter().map(|e| e.kind.dxf_name().to_string()).collect();
    v.sort();
    v
}

#[test]
fn whole_sheet_round_trips_through_dxf() {
    let pdf = site_plan_pdf();
    let mut s = Session::new();
    units(&mut s, 6);
    let r = s.execute("pdfimport", &json!({"data": pdf, "name": "site.pdf"})).unwrap();
    let f = s.execute("lift.underlay.scale", &json!({"handles": r["handles"], "p1": [0, 0], "p2": [100, 0], "distanceM": 25})).unwrap();
    assert!((f["factor"].as_f64().unwrap() - 0.25).abs() < 1e-12, "a real scale of the underlay");
    let crane = s.execute("lift.place", &json!({"type": "all_terrain", "view": "plan", "at": [0, 0]})).unwrap()["handle"].clone();
    s.execute("lift.zone", &json!({"crane": crane, "kind": "exclusion"})).unwrap();
    s.execute("lift.dim", &json!({"crane": crane, "what": "radius"})).unwrap();
    let ecrane = s.execute("lift.place", &json!({"type": "all_terrain", "view": "elevation", "at": [200, 0]})).unwrap()["handle"].clone();
    let load = s.execute("lift.place", &json!({"type": "load", "view": "elevation", "at": [230, 0], "params": {"label": "Pump skid 40%"}})).unwrap()
        ["handle"]
        .clone();
    assert_eq!(s.execute("lift.inspect", &json!({"handle": load})).unwrap()["params"]["label"], "Pump skid 40%");
    let rig = s.execute("lift.rig", &json!({"crane": ecrane, "load": load})).unwrap();
    let tb = s.execute("lift.titleblock", &json!({"values": {"PROJECT": "Pier 4", "TITLE": "Lift of the pump skid"}})).unwrap();
    let model_kinds = kinds(&s, &Space::Model);
    let sheet = Space::Paper("Lift plan A3".into());
    let paper_kinds = kinds(&s, &sheet);
    let objects = inspected(&mut s);
    let attribs = |s: &Session| match &s.doc().unwrap().entity(Handle::parse_hex(tb["handle"].as_str().unwrap()).unwrap()).unwrap().kind {
        EntityKind::Insert(i) => i.attribs.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let values = attribs(&s);
    let zone_xdata =
        |s: &Session| s.doc().unwrap().model.iter().filter(|e| e.common.layer == "LIFT-ZONES").map(|e| e.common.xdata.clone()).collect::<Vec<_>>();
    let zones = zone_xdata(&s);
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "sheet.dxf"})).unwrap();
    assert_eq!(kinds(&s, &Space::Model), model_kinds, "model space");
    assert_eq!(kinds(&s, &sheet), paper_kinds, "the sheet");
    assert_eq!(inspected(&mut s), objects, "every lift object keeps its parameters");
    assert_eq!(attribs(&s), values, "the title block's fields");
    assert_eq!(zone_xdata(&s), zones, "the zone records");
    // The rigged load still follows the hook.
    let load = rig["load"].as_str().and_then(Handle::parse_hex).unwrap();
    let at = |s: &Session| match &s.doc().unwrap().entity(load).unwrap().kind {
        EntityKind::Insert(i) => i.insert.xy(),
        _ => Vec2::ZERO,
    };
    let before = at(&s);
    s.execute("lift.set", &json!({"handle": ecrane, "params": {"boom": {"angleDeg": 40}}})).unwrap();
    assert!((at(&s) - before).len() > 1.0, "the load did not follow the boom after the reopen");
}

fn no_panic(s: &mut Session, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute("lift.underlay.scale", p) {
        panic!("lift.underlay.scale panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_underlay_params_never_panic() {
    let mut s = Session::new();
    let a = first(s.execute("line", &json!({"points": [[0, 0], [100, 0]]})).unwrap());
    for p in [
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": "NaN"}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": "5"}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0]}),
        json!({"handles": [a], "p1": [0], "p2": [100, 0], "distanceM": 5}),
        json!({"handles": [a], "p1": [1e308, 0], "p2": [-1e308, 0], "distanceM": 5}),
        json!({"handles": ["zz"], "p1": [0, 0], "p2": [100, 0], "distanceM": 5}),
        json!({"handles": "all", "p1": [0, 0], "p2": [100, 0], "distanceM": 5}),
        json!({"handles": [a], "p1": [0, 0], "p2": [100, 0], "distanceM": 1e-300}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, &p);
        assert!(s.execute("lift.underlay.scale", &p).is_err(), "{p} was accepted");
    }
}
