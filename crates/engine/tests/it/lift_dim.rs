//! Craneye CAD lift dimensions (`lift.dim`): an ordinary dimension of a crane's radius, boom
//! length, boom angle, jib angle, hook height or tail swing, in metres (or degrees) whatever the
//! drawing's units, on layer LIFT-DIMS in the `Craneye lift` style; refused where the view or the
//! type cannot show it; one undo step; it does not follow later edits and says so.

use cadcraft_engine::doc::lift::metres_scale;
use cadcraft_engine::doc::{DimKind, Dimension, EntityKind, Handle};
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

fn dim(s: &mut Session, crane: Handle, what: &str) -> Value {
    s.execute("lift.dim", &json!({"crane": crane.hex(), "what": what})).unwrap_or_else(|e| panic!("lift.dim {what}: {e}"))
}

fn dimension(s: &Session, h: &Value) -> Dimension {
    let h = h.as_str().and_then(Handle::parse_hex).unwrap();
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Dimension(d) => d.clone(),
        k => panic!("not a dimension: {k:?}"),
    }
}

/// The value a dimension shows, in its style's units: the measurement times DIMLFAC for a length,
/// in degrees for an angle.
fn shown(s: &Session, d: &Dimension) -> f64 {
    let lfac = s.doc().unwrap().dim_style(&d.style).map_or(1.0, |st| st.linear_factor);
    match d.kind {
        DimKind::Angular | DimKind::Angular3P => d.measurement.to_degrees(),
        _ => d.measurement * lfac,
    }
}

fn kind_of(d: &Dimension) -> &'static str {
    match d.kind {
        DimKind::Linear { .. } => "linear",
        DimKind::Aligned => "aligned",
        DimKind::Angular | DimKind::Angular3P => "angular",
        _ => "other",
    }
}

/// An all-terrain with a fixed fly jib, in `view`, in a drawing of `units`.
fn crane(s: &mut Session, view: &str) -> Handle {
    place(
        s,
        json!({"type": "all_terrain", "view": view, "at": [5000, 2000], "params": {"boom": {"angleDeg": 52}, "jib": {"kind": "fixedFly", "lengthM": 12, "offsetDeg": 15}}}),
    )
}

#[test]
fn each_what_gives_its_dimension_and_value() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let i = inspect(&mut s, c);
    let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
    let a = &i["anchors"];
    let boom_len = (pt(&a["boomTip"]) - pt(&a["boomPivot"])).len() / k;
    let hook_h = (pt(&a["hook"]).y - pt(&a["slewCentre"]).y) / k;
    let jib_off = i["params"]["jib"]["offsetDeg"].as_f64().unwrap();
    let boom_angle = i["params"]["boom"]["angleDeg"].as_f64().unwrap();
    for (what, kinds, want, unit) in [
        ("radius", "linear", a["radiusM"].as_f64().unwrap(), "m"),
        ("boomLength", "aligned", boom_len, "m"),
        ("boomAngle", "angular", boom_angle, "°"),
        ("jibAngle", "angular", jib_off, "°"),
        ("hookHeight", "linear", hook_h, "m"),
        ("tailSwing", "linear", a["tailSwingM"].as_f64().unwrap(), "m"),
    ] {
        let r = dim(&mut s, c, what);
        let d = dimension(&s, &r["handle"]);
        assert_eq!(kind_of(&d), kinds, "{what}: a {:?}", d.kind);
        assert!((shown(&s, &d) - want).abs() < 1e-6, "{what}: shows {} for {want}", shown(&s, &d));
        assert!((r["value"].as_f64().unwrap() - want).abs() < 1e-6, "{what}: reports {}", r["value"]);
        assert_eq!(r["unit"], json!(unit), "{what}");
        let e = s.doc().unwrap().entity(r["handle"].as_str().and_then(Handle::parse_hex).unwrap()).unwrap().clone();
        assert_eq!(e.common.layer, "LIFT-DIMS", "{what}");
        assert_eq!(d.style, "Craneye lift", "{what}");
    }
    // In plan: the radius and the tail swing, aligned with the boom.
    let p = crane(&mut s, "plan");
    let i = inspect(&mut s, p);
    for (what, want) in [("radius", i["anchors"]["radiusM"].as_f64().unwrap()), ("tailSwing", i["anchors"]["tailSwingM"].as_f64().unwrap())] {
        let r = dim(&mut s, p, what);
        let d = dimension(&s, &r["handle"]);
        assert_eq!(d.kind, DimKind::Aligned, "plan {what}");
        assert!((shown(&s, &d) - want).abs() < 1e-6, "plan {what}: {} vs {want}", shown(&s, &d));
    }
}

#[test]
fn values_are_metres_in_mm_and_m_drawings() {
    for units in [4, 6] {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", units);
        let c = crane(&mut s, "elevation");
        let want = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
        let r = dim(&mut s, c, "radius");
        let d = dimension(&s, &r["handle"]);
        assert!((shown(&s, &d) - want).abs() < 1e-6, "{units}: {}", shown(&s, &d));
        let st = s.doc().unwrap().dim_style("Craneye lift").cloned().unwrap();
        assert!(st.post.contains("<>") && st.post.contains('m'), "{:?}", st.post);
    }
}

#[test]
fn scaled_reference_gets_text_in_metres() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let want = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
    s.execute("scale", &json!({"handles": [c.hex()], "base": [0, 0], "factor": 2})).unwrap();
    let r = dim(&mut s, c, "radius");
    let d = dimension(&s, &r["handle"]);
    assert_eq!(d.text, format!("{want:.2} m"), "the drawn length is twice the radius, so the text says the radius");
    assert!((r["value"].as_f64().unwrap() - want).abs() < 1e-6);
}

#[test]
fn refusals_say_why_and_change_nothing() {
    let mut s = Session::new();
    let plan = crane(&mut s, "plan");
    let bare = place(&mut s, json!({"type": "all_terrain", "view": "elevation", "at": [90_000, 0]}));
    let tower = place(&mut s, json!({"type": "tower", "view": "elevation", "at": [180_000, 0]}));
    let load = place(&mut s, json!({"type": "load", "view": "elevation", "at": [250_000, 0]}));
    let doc = s.doc().unwrap().clone();
    for (h, what, why) in [
        (plan, "boomLength", "foreshortened in plan"),
        (plan, "boomAngle", "elevation"),
        (plan, "hookHeight", "elevation"),
        (bare, "jibAngle", "no jib"),
        (tower, "boomAngle", "the jib is horizontal"),
        (load, "radius", "not a crane"),
        (bare, "girth", "`what`"),
    ] {
        let e = s.execute("lift.dim", &json!({"crane": h.hex(), "what": what})).unwrap_err().to_string();
        assert!(e.contains(why), "{what}: {e}");
    }
    assert_eq!(*s.doc().unwrap(), doc, "a refused dimension changed the drawing");
}

#[test]
fn lift_dim_is_one_undo_step() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let before = s.doc().unwrap().clone();
    dim(&mut s, c, "radius");
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().model.len(), before.model.len());
    assert!(s.doc().unwrap().dim_style("Craneye lift").is_none(), "the style stayed after the undo");
}

#[test]
fn the_lift_dim_style_is_made_once() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let current = s.doc().unwrap().header.str("DIMSTYLE", "Standard");
    dim(&mut s, c, "radius");
    dim(&mut s, c, "tailSwing");
    let n = s.doc().unwrap().dim_styles.iter().filter(|st| st.name.eq_ignore_ascii_case("Craneye lift")).count();
    assert_eq!(n, 1);
    assert_eq!(s.doc().unwrap().header.str("DIMSTYLE", "Standard"), current, "the drawing's current dimension style changed");
}

#[test]
fn dim_note_says_it_does_not_follow() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let r = dim(&mut s, c, "radius");
    assert!(r["note"].as_str().unwrap_or_default().contains("do not follow"), "{r}");
    // The tool asks for the crane, then where the dimension line goes, and says it too.
    let log = s.log.len();
    s.start("lift.dim.hook_height").unwrap();
    s.input(Input::Pick(vec![c])).unwrap();
    let asked = s.running.as_ref().map(|r| r.machine.prompt(&s).message).unwrap_or_default();
    assert_eq!(asked, "Specify dimension line location");
    s.input(Input::Point(Vec2::new(-20_000.0, 10_000.0))).unwrap();
    assert!(s.running.is_none());
    assert!(s.log[log..].join("\n").contains("do not follow"), "{:?}", &s.log[log..]);
}

fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_dim_params_never_panic() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation").hex();
    for p in [
        json!({"crane": c, "what": "radius", "at": [f64::MAX, 1e308]}),
        json!({"crane": c, "what": "radius", "at": "here"}),
        json!({"crane": c, "what": "radius", "at": [1]}),
        json!({"crane": c, "what": 7}),
        json!({"crane": c}),
        json!({"crane": "zz", "what": "radius"}),
        json!({"crane": 1e308, "what": "tailSwing"}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, "lift.dim", &p);
    }
    s.start("lift.dim.radius").ok();
    for i in [
        Input::Point(Vec2::new(f64::NAN, 0.0)),
        Input::Pick(vec![Handle(u64::MAX)]),
        Input::Text("x".into()),
        Input::Point(Vec2::new(1e300, 1e300)),
        Input::Enter,
    ] {
        let _ = s.input(i);
    }
    s.cancel();
}

#[test]
fn a_lift_dimension_stays_put_when_the_crane_changes() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    let r = dim(&mut s, c, "radius");
    let before = dimension(&s, &r["handle"]);
    s.execute("lift.set", &json!({"handle": c.hex(), "params": {"boom": {"angleDeg": 30}}})).unwrap();
    s.execute("move", &json!({"handles": [c.hex()], "delta": [4000, 0]})).unwrap();
    let after = dimension(&s, &r["handle"]);
    assert_eq!((after.p13, after.p14, after.measurement), (before.p13, before.p14, before.measurement), "the dimension followed the crane");
}
