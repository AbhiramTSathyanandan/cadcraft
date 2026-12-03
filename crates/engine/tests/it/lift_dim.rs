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

/// The style a dimension is drawn with: its style with its own overrides applied.
fn effective(s: &Session, d: &Dimension) -> cadcraft_engine::doc::DimStyle {
    s.doc().unwrap().dim_style(&d.style).cloned().unwrap_or_default().with_overrides(&d.overrides)
}

/// The value a dimension shows: its text when it carries one (a number and its unit), else the
/// measurement times the effective DIMLFAC for a length, in degrees for an angle.
fn shown(s: &Session, d: &Dimension) -> f64 {
    if !d.text.is_empty() {
        return d.text.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(f64::NAN);
    }
    let st = effective(s, d);
    match d.kind {
        DimKind::Angular | DimKind::Angular3P => d.measurement.to_degrees(),
        _ => d.measurement * st.linear_factor,
    }
}

/// A length dimension reads in metres with two decimals as drawn: its effective style.
fn reads_metres(s: &Session, d: &Dimension) -> bool {
    let st = effective(s, d);
    !d.text.is_empty() || (st.post.contains("<>") && st.post.ends_with(" m") && st.decimals == 2)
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
        if unit == "m" {
            assert!(reads_metres(&s, &d), "{what}: does not read in metres: {:?}", effective(&s, &d).post);
        }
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
    let said = s.log[log..].join("\n");
    assert!(said.contains("do not follow") && said.contains("Hook height dimension") && said.contains(" m"), "{said}");
    s.start("lift.dim.boom_angle").unwrap();
    s.input(Input::Pick(vec![c])).unwrap();
    let log = s.log.len();
    s.input(Input::Enter).unwrap();
    assert!(s.log[log..].join("\n").contains("52.0°"), "{:?}", &s.log[log..]);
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

fn real_io() {
    use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
}

/// A drawing opened from a file (as the ERP sends one back) carries its dimension variables in its
/// header; a lift dimension still reads in metres, with the right value, as it is drawn.
#[test]
fn a_lift_dimension_in_a_reopened_drawing_reads_metres() {
    for units in [4, 6] {
        let mut s = Session::new();
        s.doc_mut().unwrap().header.set_i64("INSUNITS", units);
        let c = crane(&mut s, "elevation");
        real_io();
        let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
        s.execute("open", &json!({"data": data, "name": "plan.dxf"})).unwrap();
        let want = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
        for what in ["radius", "tailSwing"] {
            let r = dim(&mut s, c, what);
            let d = dimension(&s, &r["handle"]);
            let want = if what == "radius" { want } else { r["value"].as_f64().unwrap() };
            assert!((shown(&s, &d) - want).abs() < 1e-6, "{units} {what}: shows {} for {want}", shown(&s, &d));
            assert!(reads_metres(&s, &d), "{units} {what}: reads {:?}", effective(&s, &d).post);
            // As the dimension writes its value (the Properties palette shows the same text).
            if d.text.is_empty() {
                let st = effective(&s, &d);
                let written = cadcraft_render::format_linear_value(d.measurement, &st);
                assert_eq!(st.post.replace("<>", &written), format!("{want:.2} m"), "{units} {what}: written");
            }
        }
    }
    // A dimension variable the user set in the drawing does not reach a lift dimension.
    let mut s = Session::new();
    s.execute("setvar", &json!({"name": "DIMLFAC", "value": 1})).unwrap();
    s.execute("setvar", &json!({"name": "DIMDEC", "value": 4})).unwrap();
    let c = crane(&mut s, "elevation");
    let want = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
    let r = dim(&mut s, c, "radius");
    let d = dimension(&s, &r["handle"]);
    assert!((shown(&s, &d) - want).abs() < 1e-6 && reads_metres(&s, &d), "after SETVAR: {} {:?}", shown(&s, &d), effective(&s, &d));
}

/// A "Craneye lift" style made for another unit or edited by hand is put right before it is used.
#[test]
fn a_stale_lift_style_is_put_right() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    dim(&mut s, c, "radius");
    if let Some(st) = s.doc_mut().unwrap().dim_styles.iter_mut().find(|st| st.name == "Craneye lift") {
        st.linear_factor = 1.0;
        st.post = String::new();
        st.decimals = 4;
    }
    let want = inspect(&mut s, c)["anchors"]["radiusM"].as_f64().unwrap();
    let r = dim(&mut s, c, "radius");
    let d = dimension(&s, &r["handle"]);
    assert!((shown(&s, &d) - want).abs() < 1e-6 && reads_metres(&s, &d), "{} {:?}", shown(&s, &d), effective(&s, &d));
}

/// Turned and mirrored references dimension what lift.inspect reports.
#[test]
fn turned_and_mirrored_cranes_dimension_their_own_values() {
    for (rotation, mirror) in [(30.0, false), (0.0, true), (200.0, true)] {
        let mut s = Session::new();
        let c = place(
            &mut s,
            json!({"type": "all_terrain", "view": "elevation", "at": [5000, 2000], "rotation": rotation, "params": {"boom": {"angleDeg": 52}, "jib": {"kind": "fixedFly", "lengthM": 12, "offsetDeg": 15}}}),
        );
        if mirror {
            s.doc_mut()
                .unwrap()
                .modify_entity(c, |e| {
                    if let EntityKind::Insert(i) = &mut e.kind {
                        i.scale.x = -1.0;
                    }
                })
                .unwrap();
        }
        let i = inspect(&mut s, c);
        let k = metres_scale(s.doc().unwrap().header.i64("INSUNITS", 0));
        let a = &i["anchors"];
        let boom_len = (pt(&a["boomTip"]) - pt(&a["boomPivot"])).len() / k;
        for (what, want) in [
            ("radius", a["radiusM"].as_f64().unwrap()),
            ("boomLength", boom_len),
            ("boomAngle", 52.0),
            ("jibAngle", 15.0),
            ("tailSwing", a["tailSwingM"].as_f64().unwrap()),
        ] {
            let r = dim(&mut s, c, what);
            let d = dimension(&s, &r["handle"]);
            assert!((shown(&s, &d) - want).abs() < 1e-6, "rot {rotation} mirror {mirror} {what}: {} vs {want}", shown(&s, &d));
        }
    }
}

#[test]
fn a_stretched_reference_is_refused() {
    let mut s = Session::new();
    let c = crane(&mut s, "elevation");
    s.doc_mut()
        .unwrap()
        .modify_entity(c, |e| {
            if let EntityKind::Insert(i) = &mut e.kind {
                i.scale.y = 3.0;
            }
        })
        .unwrap();
    let e = s.execute("lift.dim", &json!({"crane": c.hex(), "what": "radius"})).unwrap_err().to_string();
    assert!(e.contains("stretched"), "{e}");
}

/// The tool shows where the dimension will go before the point is picked: a ghost whose dimension
/// line passes through the cursor and is as long as what the dimension then measures.
#[test]
fn the_dimension_tool_shows_a_ghost_at_the_cursor() {
    for (what, view, linear) in
        [("radius", "elevation", true), ("boom_length", "elevation", true), ("hook_height", "elevation", true), ("boom_angle", "elevation", false)]
    {
        let mut s = Session::new();
        let c = crane(&mut s, view);
        s.start(&format!("lift.dim.{what}")).unwrap();
        s.input(Input::Pick(vec![c])).unwrap();
        let cursor = Vec2::new(-7_000.0, 31_000.0);
        let ghost = s.running.as_ref().map(|r| r.machine.preview(&s, cursor)).unwrap_or_default();
        assert_eq!(ghost.len(), 3, "{what}: no ghost");
        s.input(Input::Point(cursor)).unwrap();
        let made = s.doc().unwrap().model.iter().find_map(|e| match &e.kind {
            EntityKind::Dimension(d) => Some(d.clone()),
            _ => None,
        });
        let d = made.expect("the dimension");
        match (&ghost[2], linear) {
            (EntityKind::Line(l), true) => {
                let (a, b) = (l.a.xy(), l.b.xy());
                let off = (cursor - a).dot((b - a).normalized().perp()).abs();
                assert!(off < 1e-6, "{what}: the ghost's dimension line is {off} from the cursor");
                assert!(
                    ((b - a).len() - d.measurement).abs() < 1e-6 * d.measurement.max(1.0),
                    "{what}: ghost {} vs measured {}",
                    (b - a).len(),
                    d.measurement
                );
            }
            (EntityKind::Arc(a), false) => {
                assert!((a.center.xy().dist(cursor) - a.radius).abs() < 1e-6, "{what}: the arc misses the cursor");
                let sweep = (a.end - a.start).rem_euclid(std::f64::consts::TAU);
                assert!((sweep - d.measurement).abs() < 1e-6, "{what}: ghost sweep {sweep} vs measured {}", d.measurement);
            }
            (k, _) => panic!("{what}: unexpected ghost {k:?}"),
        }
    }
}
