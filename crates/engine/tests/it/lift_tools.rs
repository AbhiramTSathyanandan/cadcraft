//! Craneye CAD placement tools: one command per tool button (`lift.place.<kind>`), each with a
//! JSON form that is `lift.place` with its type filled in and an interactive machine that asks
//! for the view, the insertion point and the rotation, with the object previewed under the
//! cursor.

use cadcraft_engine::doc::lift::{CraneType, LiftKind, LoadShape, RiggingKind, SiteKind, View};
use cadcraft_engine::doc::{EntityKind, Handle, entity_bounds};
use cadcraft_engine::geom::{Bounds2, Vec2};
use cadcraft_engine::prompt::Input;
use cadcraft_engine::{EngineError, Session};
use serde_json::{Value, json};

/// What each tool places, as the tool table promises it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Placed {
    Crane(CraneType),
    Load(LoadShape),
    Rigging(RiggingKind),
    Site(SiteKind),
}

const TOOLS: [(&str, Placed); 26] = [
    ("lift.place.all_terrain", Placed::Crane(CraneType::AllTerrain)),
    ("lift.place.rough_terrain", Placed::Crane(CraneType::RoughTerrain)),
    ("lift.place.truck_mounted", Placed::Crane(CraneType::TruckMounted)),
    ("lift.place.crawler_lattice", Placed::Crane(CraneType::CrawlerLattice)),
    ("lift.place.crawler_telescopic", Placed::Crane(CraneType::CrawlerTelescopic)),
    ("lift.place.wheeled_lattice", Placed::Crane(CraneType::WheeledLattice)),
    ("lift.place.tower", Placed::Crane(CraneType::Tower)),
    ("lift.place.mobile_tower", Placed::Crane(CraneType::MobileTower)),
    ("lift.place.mini_spider", Placed::Crane(CraneType::MiniSpider)),
    ("lift.place.pick_and_carry", Placed::Crane(CraneType::PickAndCarry)),
    ("lift.place.load.box", Placed::Load(LoadShape::Box)),
    ("lift.place.load.vessel_horizontal", Placed::Load(LoadShape::VesselHorizontal)),
    ("lift.place.load.vessel_vertical", Placed::Load(LoadShape::VesselVertical)),
    ("lift.place.load.beam", Placed::Load(LoadShape::Beam)),
    ("lift.place.load.module", Placed::Load(LoadShape::Module)),
    ("lift.place.rigging.sling_2_leg", Placed::Rigging(RiggingKind::Sling2Leg)),
    ("lift.place.rigging.sling_4_leg", Placed::Rigging(RiggingKind::Sling4Leg)),
    ("lift.place.rigging.shackle", Placed::Rigging(RiggingKind::Shackle)),
    ("lift.place.rigging.spreader_beam", Placed::Rigging(RiggingKind::SpreaderBeam)),
    ("lift.place.rigging.lifting_beam", Placed::Rigging(RiggingKind::LiftingBeam)),
    ("lift.place.site.building", Placed::Site(SiteKind::Building)),
    ("lift.place.site.pipe_rack", Placed::Site(SiteKind::PipeRack)),
    ("lift.place.site.tank", Placed::Site(SiteKind::Tank)),
    ("lift.place.site.fence", Placed::Site(SiteKind::Fence)),
    ("lift.place.site.road", Placed::Site(SiteKind::Road)),
    ("lift.place.site.ground_line", Placed::Site(SiteKind::GroundLine)),
];

fn handle_of(r: &Value) -> Handle {
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("no handle in {r}"))
}

fn placed(s: &Session, h: Handle) -> Placed {
    match &s.doc().unwrap().lift_of(h).unwrap_or_else(|| panic!("{} is not a lift object", h.hex())).kind {
        LiftKind::Crane(c) => Placed::Crane(c.crane_type),
        LiftKind::Load(l) => Placed::Load(l.shape),
        LiftKind::Rigging(r) => Placed::Rigging(r.kind),
        LiftKind::Site(x) => Placed::Site(x.kind),
    }
}

fn point(v: &Value) -> (f64, f64) {
    (v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN))
}

fn lift_objects(s: &Session) -> Vec<Handle> {
    let d = s.doc().unwrap();
    d.model.iter().map(|e| e.handle).filter(|h| d.lift_of(*h).is_some()).collect()
}

fn inspect(s: &mut Session, h: Handle) -> Value {
    s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap()
}

fn running_id(s: &Session) -> Option<String> {
    s.running.as_ref().map(|r| r.id.clone())
}

fn preview_bounds(s: &Session, at: Vec2) -> Bounds2 {
    let d = s.doc().unwrap();
    let mut b = Bounds2::EMPTY;
    for e in s.preview(at) {
        b = b.union(&entity_bounds(d, &e, 0));
    }
    b
}

#[test]
fn every_place_id_places_its_kind() {
    let mut s = Session::new();
    for (id, want) in TOOLS {
        let r = s.execute(id, &json!({"at": [1000, 2000]})).unwrap_or_else(|e| panic!("{id}: {e}"));
        let h = handle_of(&r);
        assert_eq!(placed(&s, h), want, "{id}");
        assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(View::Elevation), "{id}: elevation is the default view");
        let seen = inspect(&mut s, h);
        assert_eq!(point(&seen["anchors"]["slewCentre"]), (1000.0, 2000.0), "{id}");
    }
    // The caller's partial params go over the tool's preset; the view and rotation pass through.
    let r = s.execute("lift.place.load.beam", &json!({"at": [0, 0], "view": "plan", "rotation": 90, "params": {"label": "Beam B1"}})).unwrap();
    let h = handle_of(&r);
    let p = s.doc().unwrap().lift_of(h).cloned().unwrap();
    assert_eq!(p.view, View::Plan);
    assert!(matches!(&p.kind, LiftKind::Load(l) if l.shape == LoadShape::Beam && l.label == "Beam B1"), "{p:?}");
}

#[test]
fn interactive_placement_asks_view_then_point_then_rotation() {
    let mut s = Session::new();
    let before = lift_objects(&s);
    s.start("lift.place.crawler_lattice").unwrap();
    assert_eq!(running_id(&s).as_deref(), Some("lift.place.crawler_lattice"));
    s.input(Input::Keyword("Plan".into())).unwrap();
    s.input(Input::Point(Vec2::new(10.0, 20.0))).unwrap();
    assert!(lift_objects(&s).len() == before.len(), "placed before the rotation was given");
    s.input(Input::Text("30".into())).unwrap();
    assert!(s.running.is_none(), "the command did not finish");
    let now = lift_objects(&s);
    assert_eq!(now.len(), before.len() + 1, "one new lift object");
    let h = *now.last().unwrap();
    assert_eq!(placed(&s, h), Placed::Crane(CraneType::CrawlerLattice));
    assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(View::Plan));
    // Selected at once, so its grips and panel show.
    assert_eq!(s.selection(), vec![h]);
    // It sits where the same crane placed by its JSON form at 30° sits: its anchors match.
    let typed = inspect(&mut s, h);
    let json_form = handle_of(&s.execute("lift.place.crawler_lattice", &json!({"view": "plan", "at": [10, 20], "rotation": 30})).unwrap());
    let reference = inspect(&mut s, json_form);
    for key in ["slewCentre", "boomPivot", "boomTip", "hook"] {
        let (a, b) = (point(&typed["anchors"][key]), point(&reference["anchors"][key]));
        assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6, "{key}: {a:?} vs {b:?}");
    }
    // …which is turned: the boom pivot is not where the unturned crane has it.
    let flat = handle_of(&s.execute("lift.place.crawler_lattice", &json!({"view": "plan", "at": [10, 20]})).unwrap());
    let unturned = inspect(&mut s, flat);
    let (a, b) = (point(&typed["anchors"]["boomTip"]), point(&unturned["anchors"]["boomTip"]));
    assert!((a.0 - b.0).abs() > 1e-3 || (a.1 - b.1).abs() > 1e-3, "the rotation was not applied");
    // One undo each takes the two JSON placements and then the typed one away.
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(h).is_some());
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(h).is_none(), "one undo did not remove the placed crane");
    assert_eq!(lift_objects(&s), before);
}

#[test]
fn placement_preview_is_the_crane_at_the_cursor() {
    let mut s = Session::new();
    s.start("lift.place.all_terrain").unwrap();
    s.input(Input::Keyword("Elevation".into())).unwrap();
    let (v1, v2) = (Vec2::new(100.0, 50.0), Vec2::new(90_000.0, -40_000.0));
    let (b1, b2) = (preview_bounds(&s, v1), preview_bounds(&s, v2));
    assert!(!b1.is_empty() && !b2.is_empty(), "nothing is previewed");
    assert!(b1.contains(v1), "{b1:?} does not hold the cursor {v1:?}");
    assert!(b2.contains(v2), "{b2:?} does not hold the cursor {v2:?}");
    // The same crane, moved with the cursor.
    let (d1, d2) = (b1.min - v1, b2.min - v2);
    assert!((d1.x - d2.x).abs() < 1e-6 && (d1.y - d2.y).abs() < 1e-6, "{d1:?} vs {d2:?}");
    assert!(b1.width() > 0.0 && (b1.width() - b2.width()).abs() < 1e-6);
    // At the rotation prompt the ghost turns with the cursor's angle.
    s.input(Input::Point(v1)).unwrap();
    let up = preview_bounds(&s, v1 + Vec2::new(0.0, 1000.0));
    assert!(!up.is_empty());
    assert!((up.width() - b1.width()).abs() > 1e-6 || (up.height() - b1.height()).abs() > 1e-6, "the ghost did not turn");
    s.cancel();
}

#[test]
fn pressing_enter_takes_elevation_and_no_rotation() {
    let mut s = Session::new();
    s.start("lift.place.all_terrain").unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Point(Vec2::new(5.0, 6.0))).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    let h = *lift_objects(&s).last().unwrap();
    assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(View::Elevation));
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Insert(i) => assert!(i.rotation.abs() < 1e-12 && (i.insert.x - 5.0).abs() < 1e-12),
        k => panic!("{k:?}"),
    }
    // Text that is not an angle is refused and the prompt stays.
    s.start("lift.place.site.tank").unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    let n = lift_objects(&s).len();
    s.input(Input::Text("steep".into())).unwrap();
    assert!(s.running.is_some() && lift_objects(&s).len() == n, "a non-angle placed the object");
    s.cancel();
    assert_eq!(lift_objects(&s).len(), n, "cancel left an object");
}

#[test]
fn placeholder_types_say_so_when_placed() {
    let mut s = Session::new();
    let tower = s.execute("lift.place.tower", &json!({"at": [0, 0]})).unwrap();
    let note = tower["note"].as_str().unwrap_or_default();
    assert!(note.contains("Tower crane") && note.contains("simple outline"), "{tower}");
    let at = s.execute("lift.place.all_terrain", &json!({"at": [0, 0]})).unwrap();
    assert!(at.get("note").is_none(), "{at}");
    // The interactive form says it on the command line.
    s.start("lift.place.mini_spider").unwrap();
    for i in [Input::Enter, Input::Point(Vec2::new(0.0, 0.0)), Input::Enter] {
        s.input(i).unwrap();
    }
    let said = s.log.join("\n");
    assert!(said.contains("simple outline"), "{said}");
}

#[test]
fn caller_cannot_override_the_fixed_type() {
    let mut s = Session::new();
    let doc = s.doc().unwrap().clone();
    for p in [
        json!({"at": [0, 0], "type": "tower"}),
        json!({"at": [0, 0], "type": "all_terrain"}),
        json!({"at": [0, 0], "params": {"craneType": "tower"}}),
    ] {
        let e = s.execute("lift.place.all_terrain", &p).unwrap_err().to_string();
        assert!(e.contains("type"), "{p}: {e}");
    }
    let e = s.execute("lift.place.load.box", &json!({"at": [0, 0], "params": {"type": "site"}})).unwrap_err().to_string();
    assert!(e.contains("type"), "{e}");
    assert_eq!(*s.doc().unwrap(), doc, "a refused placement changed the drawing");
}

/// Runs `id` and fails when the command panicked (`Session::execute` turns a panic into
/// `EngineError::Internal`); an ordinary error is what hostile input should get.
fn no_panic(s: &mut Session, id: &str, p: &Value) {
    if let Err(e @ EngineError::Internal(..)) = s.execute(id, p) {
        panic!("{id} panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_place_tool_params_never_panic() {
    let mut s = Session::new();
    let long = "x".repeat(100_000);
    let bodies = [
        json!({"at": ["x", null]}),
        // 1e400 does not fit a JSON number here; it reaches a command as text or as infinity (null).
        json!({"at": ["1e400", 0]}),
        json!({"at": [f64::INFINITY, f64::MAX]}),
        json!({"at": [0, 0], "view": 7}),
        json!({"at": [0, 0], "params": {"shape": "nope"}}),
        json!({"at": [0, 0], "params": {"kind": "nope"}}),
        json!({"at": [0, 0], "params": []}),
        json!({"at": [0, 0], "rotation": "x"}),
        json!({"at": [0, 0], "rotation": 1e308, "view": long.clone()}),
        json!({"at": [1e308, -1e308]}),
        json!({"at": {}}),
        json!({}),
        json!(null),
        json!([]),
        json!({"at": [0, 0], "type": long.clone()}),
    ];
    for (id, _) in TOOLS {
        for b in &bodies {
            no_panic(&mut s, id, b);
        }
    }
    // Hostile answers to the prompts.
    for (id, _) in TOOLS.iter().step_by(5) {
        s.start(id).unwrap();
        for i in [
            Input::Text(long.clone()),
            Input::Keyword("Sideways".into()),
            Input::Point(Vec2::new(f64::NAN, 1.0)),
            Input::Point(Vec2::new(1e300, -1e300)),
            Input::Pick(vec![]),
            Input::Point(Vec2::new(1.0, 1.0)),
            Input::Text("1e400".into()),
            Input::Text("NaN".into()),
            Input::Point(Vec2::new(f64::INFINITY, 0.0)),
        ] {
            let _ = s.input(i);
        }
        let _ = s.preview(Vec2::new(f64::NAN, f64::INFINITY));
        s.cancel();
    }
    let d = s.doc().unwrap();
    for e in d.model.iter() {
        if let EntityKind::Insert(i) = &e.kind {
            assert!(i.insert.x.is_finite() && i.insert.y.is_finite() && i.rotation.is_finite());
        }
    }
}

#[test]
fn errors_name_the_tool_not_lift_place() {
    let mut s = Session::new();
    for id in ["lift.place.all_terrain", "lift.place.site.tank"] {
        for p in [json!({}), json!({"at": ["x", null]})] {
            let e = s.execute(id, &p).unwrap_err();
            let shown = e.to_string();
            assert!(shown.contains(&format!("`{id}`")), "{id} {p}: {shown}");
            assert!(!shown.contains("`lift.place`"), "{id} {p}: {shown}");
        }
    }
}

#[test]
fn the_view_prompt_takes_a_keyword_or_says_it_is_invalid() {
    let mut s = Session::new();
    // Neither a word that only starts like a keyword nor a point chooses a view.
    for wrong in [Input::Text("pxyz".into()), Input::Text("elephant".into()), Input::Point(Vec2::new(3.0, 4.0))] {
        s.start("lift.place.all_terrain").unwrap();
        let before = s.log.len();
        s.input(wrong.clone()).unwrap();
        let said = s.log[before..].join("\n");
        assert!(said.contains("Invalid option keyword."), "{wrong:?}: {said}");
        let prompt = s.running.as_ref().map(|r| r.machine.prompt(&s).message);
        assert_eq!(prompt.as_deref(), Some("Specify view"), "{wrong:?} left the view prompt");
        s.cancel();
    }
    // The whole word or its shortcut, in any case.
    for (typed, view) in [("p", View::Plan), ("PLAN", View::Plan), ("Elevation", View::Elevation), ("e", View::Elevation)] {
        s.start("lift.place.all_terrain").unwrap();
        s.input(Input::Text(typed.into())).unwrap();
        s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
        s.input(Input::Enter).unwrap();
        let h = *lift_objects(&s).last().unwrap();
        assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(view), "{typed}");
    }
}
