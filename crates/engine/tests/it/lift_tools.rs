//! Craneye CAD placement tools: one command per tool button (`lift.place.<kind>`), each with a
//! JSON form that is `lift.place` with its type filled in and an interactive machine that asks
//! for the insertion point (with the view as its option) and the rotation, with the object
//! previewed under the cursor from the start.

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
fn interactive_placement_takes_the_view_option_then_point_then_rotation() {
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

/// The prompt the running command shows.
fn asked(s: &Session) -> Option<cadcraft_engine::prompt::Prompt> {
    s.running.as_ref().map(|r| r.machine.prompt(s))
}

#[test]
fn a_started_tool_shows_its_ghost_at_once_and_plan_switches_it() {
    // Clicking a tool button must show the object at the cursor straight away: no prompt to
    // answer first. The view is an option of the insertion-point prompt.
    for (id, _) in TOOLS {
        let mut s = Session::empty();
        s.execute("new", &json!({ "metric": true })).unwrap();
        s.start(id).unwrap();
        let first = asked(&s).unwrap_or_else(|| panic!("{id} finished as it started"));
        assert!(first.accept.point, "{id}: the first prompt does not take a point: {}", first.display());
        assert_eq!(first.match_keyword("p").as_deref(), Some("Plan"), "{id}: Plan is not offered at the first prompt");
        // On the first cursor move the ghost is there, and on screen (the view was fitted at start).
        let mid = s.state().unwrap().view().center;
        let elevation = preview_bounds(&s, mid);
        assert!(inside(&visible(&s), &elevation), "{id}: the ghost {elevation:?} is not shown inside the view {:?}", visible(&s));
        // Plan switches the ghost without leaving the point step.
        s.input(Input::Keyword("Plan".into())).unwrap();
        let again = asked(&s).unwrap_or_else(|| panic!("{id}: Plan ended the command"));
        assert_eq!(again.message, first.message, "{id}: Plan left the insertion-point prompt");
        let mid = s.state().unwrap().view().center;
        assert!(inside(&visible(&s), &preview_bounds(&s, mid)), "{id}: no plan ghost in view");
        s.input(Input::Point(mid)).unwrap();
        s.input(Input::Enter).unwrap();
        assert!(s.running.is_none(), "{id}");
        let h = *lift_objects(&s).last().unwrap();
        assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(View::Plan), "{id}: not placed in plan");
    }
    // A crane's plan ghost is not its elevation ghost.
    let mut s = Session::new();
    s.start("lift.place.crawler_lattice").unwrap();
    let at = Vec2::new(0.0, 0.0);
    let elevation = preview_bounds(&s, at);
    s.input(Input::Text("p".into())).unwrap();
    let plan = preview_bounds(&s, at);
    assert!(!plan.is_empty(), "no plan ghost");
    assert!((plan.width() - elevation.width()).abs() > 1e-6 || (plan.height() - elevation.height()).abs() > 1e-6, "the ghost did not change view");
    // …and Elevation switches it back.
    s.input(Input::Text("e".into())).unwrap();
    let back = preview_bounds(&s, at);
    assert!((back.width() - elevation.width()).abs() < 1e-6 && (back.height() - elevation.height()).abs() < 1e-6, "Elevation did not switch back");
    s.cancel();
}

#[test]
fn pressing_enter_takes_elevation_and_no_rotation() {
    let mut s = Session::new();
    s.start("lift.place.all_terrain").unwrap();
    // Enter at the insertion point asks for it again (it used to take the view).
    s.input(Input::Enter).unwrap();
    assert_eq!(asked(&s).map(|p| p.message).as_deref(), Some("Specify insertion point"), "Enter left the insertion-point prompt");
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
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    let n = lift_objects(&s).len();
    s.input(Input::Text("steep".into())).unwrap();
    assert!(s.running.is_some() && lift_objects(&s).len() == n, "a non-angle placed the object");
    s.cancel();
    assert_eq!(lift_objects(&s).len(), n, "cancel left an object");
}

#[test]
fn no_crane_type_is_placed_as_a_simple_outline() {
    // Every crane type has its own drawing (Phase 4): no placement adds a note, and the
    // interactive form says nothing of an outline.
    let mut cranes = 0;
    for (id, placed) in TOOLS {
        let Placed::Crane(_) = placed else { continue };
        cranes += 1;
        let mut s = Session::new();
        let r = s.execute(id, &json!({"at": [0, 0]})).unwrap();
        assert!(r.get("note").is_none(), "{id}: {r}");
        s.start(id).unwrap();
        for i in [Input::Point(Vec2::new(0.0, 0.0)), Input::Enter] {
            s.input(i).unwrap();
        }
        let said = s.log.join("\n").to_lowercase();
        assert!(!said.contains("outline") && !said.contains("later update"), "{id}: {said}");
    }
    assert_eq!(cranes, 10, "every crane type's tool was checked");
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
fn the_view_option_takes_a_keyword_or_says_it_is_invalid() {
    let mut s = Session::new();
    // A word that only starts like a keyword chooses no view and leaves the point prompt.
    for wrong in [Input::Text("pxyz".into()), Input::Text("elephant".into())] {
        s.start("lift.place.all_terrain").unwrap();
        let before = s.log.len();
        s.input(wrong.clone()).unwrap();
        let said = s.log[before..].join("\n");
        assert!(said.contains("Invalid option keyword."), "{wrong:?}: {said}");
        assert_eq!(asked(&s).map(|p| p.message).as_deref(), Some("Specify insertion point"), "{wrong:?} left the insertion-point prompt");
        s.cancel();
    }
    // The whole word or its shortcut, in any case; the last one given wins.
    for (typed, view) in [("p", View::Plan), ("PLAN", View::Plan), ("Elevation", View::Elevation), ("e", View::Elevation)] {
        s.start("lift.place.all_terrain").unwrap();
        let other = if view == View::Plan { "e" } else { "p" };
        s.input(Input::Text(other.into())).unwrap();
        s.input(Input::Text(typed.into())).unwrap();
        s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
        s.input(Input::Enter).unwrap();
        let h = *lift_objects(&s).last().unwrap();
        assert_eq!(s.doc().unwrap().lift_of(h).map(|p| p.view), Some(view), "{typed}");
    }
}

// ---------- Task 3.1b: part commands on one crane, and the block-editing guard ----------

const PART_IDS: [&str; 12] = [
    "lift.jib.fixed_fly",
    "lift.jib.luffing",
    "lift.jib.swing_away",
    "lift.jib.remove",
    "lift.boom.extend",
    "lift.boom.retract",
    "lift.counterweight.add",
    "lift.counterweight.remove",
    "lift.counterweight.carbody",
    "lift.superlift.tray",
    "lift.superlift.wagon",
    "lift.superlift.remove",
];

fn crane_at(s: &mut Session, id: &str, at: [f64; 2]) -> Handle {
    handle_of(&s.execute(id, &json!({"at": at})).unwrap_or_else(|e| panic!("{id}: {e}")))
}

fn crane_params(s: &Session, h: Handle) -> cadcraft_engine::doc::lift::CraneParams {
    match s.doc().unwrap().lift_of(h).map(|p| p.kind.clone()) {
        Some(LiftKind::Crane(c)) => c,
        k => panic!("not a crane: {k:?}"),
    }
}

fn block_entities(s: &Session, h: Handle) -> Vec<cadcraft_engine::doc::Entity> {
    let d = s.doc().unwrap();
    match &d.entity(h).unwrap().kind {
        EntityKind::Insert(i) => d.block(&i.block).unwrap().entities.iter().map(|e| (**e).clone()).collect(),
        k => panic!("{k:?}"),
    }
}

#[test]
fn jib_commands_set_and_remove_a_jib() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [0.0, 0.0]);
    let hook0 = point(&inspect(&mut s, h)["anchors"]["hook"]);
    let r = s.execute("lift.jib.fixed_fly", &json!({"handle": h.hex()})).unwrap();
    assert_eq!(r["changed"], json!(true), "{r}");
    let jib = crane_params(&s, h).jib.expect("a jib");
    assert_eq!(jib.kind, cadcraft_engine::doc::lift::JibKind::FixedFly);
    let hook1 = point(&inspect(&mut s, h)["anchors"]["hook"]);
    assert!((hook1.0 - hook0.0).abs() > 1e-6 || (hook1.1 - hook0.1).abs() > 1e-6, "the hook did not move to the jib tip");
    // Another kind keeps the length and offset.
    s.execute("lift.jib.luffing", &json!({"handle": h.hex()})).unwrap();
    let luffing = crane_params(&s, h).jib.expect("a jib");
    assert_eq!((luffing.length_m, luffing.offset_deg), (jib.length_m, jib.offset_deg));
    let r = s.execute("lift.jib.remove", &json!({"handle": h.hex()})).unwrap();
    assert_eq!(r["changed"], json!(true));
    assert!(crane_params(&s, h).jib.is_none());
    let r = s.execute("lift.jib.remove", &json!({"handle": h.hex()})).unwrap();
    assert_eq!(r["changed"], json!(false), "{r}");
    assert!(r["message"].as_str().is_some_and(|m| m.contains("no jib")), "{r}");
}

#[test]
fn a_type_refuses_a_jib_it_does_not_take() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.rough_terrain", [0.0, 0.0]);
    let before = crane_params(&s, h);
    let e = s.execute("lift.jib.luffing", &json!({"handle": h.hex()})).unwrap_err().to_string();
    let lower = e.to_ascii_lowercase();
    assert!(lower.contains("rough-terrain") && lower.contains("luffing"), "{e}");
    assert_eq!(crane_params(&s, h), before);
}

#[test]
fn lattice_boom_refuses_sections() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.crawler_lattice", [0.0, 0.0]);
    let before = crane_params(&s, h);
    for id in ["lift.boom.extend", "lift.boom.retract"] {
        let e = s.execute(id, &json!({"handle": h.hex()})).unwrap_err().to_string();
        assert!(e.contains("lattice boom has no telescopic sections"), "{id}: {e}");
    }
    assert_eq!(crane_params(&s, h), before);
    // A telescopic boom takes them.
    let t = crane_at(&mut s, "lift.place.all_terrain", [50_000.0, 0.0]);
    let n = crane_params(&s, t).boom.sections;
    s.execute("lift.boom.extend", &json!({"handle": t.hex()})).unwrap();
    assert_eq!(crane_params(&s, t).boom.sections, n + 1);
    s.execute("lift.boom.retract", &json!({"handle": t.hex()})).unwrap();
    assert_eq!(crane_params(&s, t).boom.sections, n);
}

#[test]
fn counterweight_add_stops_at_the_limit() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.truck_mounted", [0.0, 0.0]);
    let mut last = crane_params(&s, h).counterweight.slabs;
    let mut stopped = None;
    for _ in 0..100 {
        let r = s.execute("lift.counterweight.add", &json!({"handle": h.hex()})).unwrap();
        let now = crane_params(&s, h).counterweight.slabs;
        if r["changed"] == json!(false) {
            assert_eq!(now, last, "an unchanged add changed the slabs");
            stopped = Some(r);
            break;
        }
        assert_eq!(now, last + 1);
        last = now;
    }
    let r = stopped.expect("adding slabs never stopped");
    assert!(r["message"].as_str().is_some_and(|m| m.contains(&last.to_string())), "the message names the limit: {r}");
    // …and removing stops at the other end.
    for _ in 0..100 {
        let r = s.execute("lift.counterweight.remove", &json!({"handle": h.hex()})).unwrap();
        if r["changed"] == json!(false) {
            return;
        }
    }
    panic!("removing slabs never stopped");
}

#[test]
fn part_commands_use_the_selected_crane_or_ask_for_one() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [0.0, 0.0]);
    // JSON with nothing selected and no handle.
    s.set_selection(Vec::new());
    let e = s.execute("lift.jib.fixed_fly", &json!({})).unwrap_err().to_string();
    assert!(e.contains("select one crane first"), "{e}");
    // Selected: the JSON form and the interactive form use it at once.
    s.set_selection(vec![h]);
    s.execute("lift.counterweight.add", &json!({})).unwrap();
    s.start("lift.jib.fixed_fly").unwrap();
    assert!(s.running.is_none(), "with a crane selected the command finishes as it starts");
    assert!(crane_params(&s, h).jib.is_some());
    // Nothing selected: it asks, a point on a line is refused, a point on the crane applies.
    let line = s.execute("line", &json!({"points": [[-80_000, -5_000], [-60_000, -5_000]]})).unwrap();
    let _ = line;
    s.set_selection(Vec::new());
    s.start("lift.jib.remove").unwrap();
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(&s).message);
    assert_eq!(prompt.as_deref(), Some("Select a crane"));
    let before = s.log.len();
    s.input(Input::Point(Vec2::new(-70_000.0, -5_000.0))).unwrap();
    assert!(s.log[before..].join("\n").contains("That is not a crane. Select a crane"), "{:?}", &s.log[before..]);
    assert!(s.running.is_some(), "it stopped asking");
    // A point on one of the crane's lines (placed at the origin unturned, so block = world).
    let on = block_entities(&s, h)
        .into_iter()
        .find_map(|e| match e.kind {
            EntityKind::Line(l) => Some(Vec2::new((l.a.x + l.b.x) / 2.0, (l.a.y + l.b.y) / 2.0)),
            _ => None,
        })
        .expect("the crane has a line");
    s.input(Input::Point(on)).unwrap();
    assert!(s.running.is_none(), "a pick on the crane did not finish the command");
    assert!(crane_params(&s, h).jib.is_none(), "the jib was not removed");
}

#[test]
fn each_part_command_is_one_undo_step() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.crawler_lattice", [0.0, 0.0]);
    for id in ["lift.jib.fixed_fly", "lift.counterweight.add", "lift.counterweight.carbody", "lift.superlift.tray", "lift.jib.remove"] {
        let (p0, g0) = (crane_params(&s, h), block_entities(&s, h));
        let depth = s.state().unwrap().undo.len();
        let r = s.execute(id, &json!({"handle": h.hex()})).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert_eq!(r["changed"], json!(true), "{id}: {r}");
        assert_eq!(s.state().unwrap().undo.len(), depth + 1, "{id}");
        s.undo().unwrap();
        assert_eq!((crane_params(&s, h), block_entities(&s, h)), (p0, g0), "{id}: one undo did not restore the crane");
        s.redo().unwrap();
    }
    // A command that changes nothing leaves no undo step.
    let h2 = crane_at(&mut s, "lift.place.all_terrain", [80_000.0, 0.0]);
    let depth = s.state().unwrap().undo.len();
    s.execute("lift.superlift.remove", &json!({"handle": h2.hex()})).unwrap();
    assert_eq!(s.state().unwrap().undo.len(), depth);
}

#[test]
fn part_commands_never_say_not_drawn() {
    // Every part is drawn (Task 4.8): no part command returns a note, and no registered command's
    // label says anything is not drawn.
    let ids = [
        "lift.jib.fixed_fly",
        "lift.jib.luffing",
        "lift.jib.remove",
        "lift.boom.extend",
        "lift.boom.retract",
        "lift.counterweight.add",
        "lift.counterweight.remove",
        "lift.counterweight.carbody",
        "lift.superlift.tray",
        "lift.superlift.wagon",
        "lift.superlift.remove",
    ];
    for place in ["lift.place.crawler_lattice", "lift.place.wheeled_lattice", "lift.place.all_terrain"] {
        let mut s = Session::new();
        let h = crane_at(&mut s, place, [0.0, 0.0]);
        for id in ids {
            if let Ok(r) = s.execute(id, &json!({"handle": h.hex()})) {
                assert!(r.get("note").is_none(), "{place} {id}: {r}");
            }
        }
        assert!(!s.log.join("\n").contains("not drawn"), "{place}");
    }
    for c in cadcraft_engine::command_specs() {
        assert!(!c.label.contains("not drawn"), "{}: {}", c.id, c.label);
    }
}

#[test]
fn types_without_superlift_refuse_it() {
    for (place, name) in [
        ("lift.place.rough_terrain", "Rough-terrain"),
        ("lift.place.truck_mounted", "Truck-mounted"),
        ("lift.place.crawler_telescopic", "Telescopic crawler"),
        ("lift.place.tower", "Tower"),
        ("lift.place.mobile_tower", "Mobile tower"),
        ("lift.place.mini_spider", "Mini crawler (spider)"),
        ("lift.place.pick_and_carry", "Pick-and-carry"),
    ] {
        let mut s = Session::new();
        let h = crane_at(&mut s, place, [0.0, 0.0]);
        let before = crane_params(&s, h);
        for id in ["lift.superlift.tray", "lift.superlift.wagon"] {
            let e = s.execute(id, &json!({"handle": h.hex()})).unwrap_err().to_string();
            assert!(e.contains(name), "{place} {id}: {e}");
        }
        assert_eq!(crane_params(&s, h), before, "{place}: nothing changed");
    }
}

#[test]
fn an_all_terrain_superlift_says_it_is_boom_guying() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [0.0, 0.0]);
    let r = s.execute("lift.superlift.tray", &json!({"handle": h.hex()})).unwrap();
    assert_eq!(r["changed"], json!(true), "{r}");
    assert!(r["message"].as_str().is_some_and(|m| m.contains("boom guying")), "{r}");
    // lift.inspect reports the rear reach; with guying there is no tray behind, so it is the tail.
    let i = s.execute("lift.inspect", &json!({"handle": h.hex()})).unwrap();
    let (rear, tail) = (i["anchors"]["rearReachM"].as_f64(), i["anchors"]["tailSwingM"].as_f64());
    assert!(rear.is_some() && rear == tail, "{i}");
    let cl = crane_at(&mut s, "lift.place.crawler_lattice", [0.0, 0.0]);
    s.execute("lift.superlift.tray", &json!({"handle": cl.hex()})).unwrap();
    let i = s.execute("lift.inspect", &json!({"handle": cl.hex()})).unwrap();
    assert!(i["anchors"]["rearReachM"].as_f64() > i["anchors"]["tailSwingM"].as_f64(), "{i}");
}

#[test]
fn jib_commands_say_nothing_about_drawing() {
    // Jibs are drawn (Task 4.7): no jib command returns a note, and no jib label says otherwise.
    for (place, jib) in [
        ("lift.place.crawler_lattice", "lift.jib.fixed_fly"),
        ("lift.place.crawler_lattice", "lift.jib.luffing"),
        ("lift.place.all_terrain", "lift.jib.swing_away"),
    ] {
        let mut s = Session::new();
        let h = crane_at(&mut s, place, [0.0, 0.0]);
        let r = s.execute(jib, &json!({"handle": h.hex()})).unwrap();
        assert!(r.get("note").is_none(), "{jib}: {r}");
        assert!(s.log.join("\n").find("not drawn").is_none(), "{jib}");
    }
    for id in ["lift.jib.fixed_fly", "lift.jib.luffing", "lift.jib.swing_away"] {
        let label = cadcraft_engine::find_command(id).map(|c| c.label).unwrap_or_default();
        assert!(!label.is_empty() && !label.contains("not drawn"), "{id}: {label}");
    }
}

#[test]
fn block_editing_a_lift_object_is_refused_with_a_message() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [0.0, 0.0]);
    let (p0, g0) = (crane_params(&s, h), block_entities(&s, h));
    let e = s.execute("bedit", &json!({"handle": h.hex()})).unwrap_err().to_string();
    assert!(e.contains("lift object"), "bedit: {e}");
    let e = s.execute("refedit", &json!({"handles": [h.hex()]})).unwrap_err().to_string();
    assert!(e.contains("lift object"), "refedit: {e}");
    assert_eq!((crane_params(&s, h), block_entities(&s, h)), (p0, g0));
}

#[test]
fn exploding_a_lift_object_leaves_plain_geometry() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [1000.0, 2000.0]);
    let p0 = s.doc().unwrap().lift_of(h).cloned().unwrap();
    let parts = block_entities(&s, h).len();
    let before: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.execute("explode", &json!({"handles": [h.hex()]})).unwrap();
    let d = s.doc().unwrap();
    assert!(d.entity(h).is_none(), "the reference is still there");
    let new: Vec<_> = d.model.iter().filter(|e| !before.contains(&e.handle)).collect();
    assert_eq!(new.len(), parts, "explode did not leave one object per part");
    assert!(new.iter().all(|e| !matches!(e.kind, EntityKind::Insert(_)) && d.lift_of(e.handle).is_none()));
    s.undo().unwrap();
    assert_eq!(s.doc().unwrap().lift_of(h), Some(&p0), "one undo did not bring the crane back");
}

#[test]
fn hostile_part_command_params_never_panic() {
    let mut s = Session::new();
    let h = crane_at(&mut s, "lift.place.all_terrain", [0.0, 0.0]);
    let line = s.execute("line", &json!({"points": [[0, 0], [1, 1]]})).unwrap()["handles"][0].clone();
    for id in PART_IDS {
        for p in [
            json!(null),
            json!([]),
            json!({}),
            json!({"handle": "zz"}),
            json!({"handle": -1}),
            json!({"handle": 1e308}),
            json!({"handle": line}),
            json!({"handle": "x".repeat(10_000)}),
            json!({"handle": h.hex(), "params": {"boom": null}}),
            json!({"handle": [h.hex()]}),
        ] {
            no_panic(&mut s, id, &p);
        }
        // Over and over, past every limit.
        for _ in 0..40 {
            no_panic(&mut s, id, &json!({"handle": h.hex()}));
        }
        s.start(id).ok();
        for i in [Input::Point(Vec2::new(f64::NAN, 0.0)), Input::Text("x".into()), Input::Pick(vec![Handle(u64::MAX)]), Input::Enter] {
            let _ = s.input(i);
        }
        s.cancel();
        let p = s.doc().unwrap().lift_of(h).cloned().unwrap();
        assert_eq!(p.clone().clamped(), p, "{id}: out of range");
    }
}

/// Task 4.0, Review Focus 1: a crane saved by an earlier build, whose block holds the geometry an
/// older recipe drew (fingerprint-consistent), opens with exactly that geometry; its first edit
/// redraws it with the current recipe; one undo puts the saved geometry back.
#[test]
fn crane_saved_with_older_geometry_opens_as_saved_then_redraws() {
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    let mut s = Session::new();
    let h = handle_of(&s.execute("lift.place.tower", &json!({"at": [100, 200]})).unwrap());
    // What an older recipe drew: the same kinds of entities in the same order, elsewhere.
    let name = match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.block.clone(),
        k => panic!("{k:?}"),
    };
    {
        let d = s.doc_mut().unwrap();
        let old = d.block(&name).cloned().unwrap();
        let mut blk = (*old).clone();
        let mut store = cadcraft_engine::doc::EntityStore::new();
        for e in old.entities.iter() {
            let mut e = (**e).clone();
            e.kind.transform(&cadcraft_engine::geom::Mat3::translate(Vec2::new(250.0, 0.0)));
            store.push(e);
        }
        blk.entities = store;
        d.blocks.insert(name.clone(), std::sync::Arc::new(blk));
    }
    let saved_kinds = |s: &Session, h: Handle| -> Vec<EntityKind> {
        let d = s.doc().unwrap();
        let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("not a reference") };
        d.block(&i.block).unwrap().entities.iter().map(|e| e.kind.clone()).collect()
    };
    let older = saved_kinds(&s, h);
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "older.dxf"})).unwrap();
    let crane = s
        .doc()
        .unwrap()
        .model
        .iter()
        .map(|e| e.handle)
        .find(|h| s.doc().unwrap().lift_of(*h).is_some())
        .expect("the crane came back as a lift object");
    let reopened = saved_kinds(&s, crane);
    assert_eq!(reopened.len(), older.len());
    for (a, b) in reopened.iter().zip(&older) {
        assert_eq!(format!("{a:?}"), format!("{b:?}"), "the saved geometry was not kept as saved");
    }
    s.execute("lift.set", &json!({"handle": crane.hex(), "params": {"slewDeg": 90}})).unwrap();
    let redrawn = saved_kinds(&s, crane);
    assert_ne!(format!("{redrawn:?}"), format!("{older:?}"), "the edit did not redraw the crane");
    s.undo().unwrap();
    assert_eq!(format!("{:?}", saved_kinds(&s, crane)), format!("{older:?}"), "one undo did not bring the saved geometry back");
}

/// The world box the screen shows (the view is untwisted in these tests).
fn visible(s: &Session) -> Bounds2 {
    let v = s.state().unwrap().view();
    let (w, h) = s.viewport_px;
    let half = Vec2::new(v.height * w / h / 2.0, v.height / 2.0);
    Bounds2::new(v.center - half, v.center + half)
}

fn inside(outer: &Bounds2, inner: &Bounds2) -> bool {
    !inner.is_empty() && outer.contains(inner.min) && outer.contains(inner.max)
}

fn object_bounds(s: &Session, h: Handle) -> Bounds2 {
    let d = s.doc().unwrap();
    entity_bounds(d, d.entity(h).unwrap(), 0)
}

#[test]
fn interactive_placement_keeps_the_object_in_view() {
    // In a fresh drawing of either unit: a crane is tens of metres, so tens of thousands of
    // millimetres or over a thousand inches against a sheet-sized view.
    for metric in [true, false] {
        for (id, _) in TOOLS {
            let mut s = Session::empty();
            s.execute("new", &json!({ "metric": metric })).unwrap();
            let before = s.state().unwrap().view();
            s.start(id).unwrap();
            // The ghost at the middle of the screen is on the screen, whole.
            let mid = s.state().unwrap().view().center;
            let ghost = preview_bounds(&s, mid);
            assert!(inside(&visible(&s), &ghost), "{id} (metric {metric}): the ghost {ghost:?} is not inside the view {:?}", visible(&s));
            // Zooming only ever goes out, around the same centre.
            let now = s.state().unwrap().view();
            assert!(now.height >= before.height - 1e-9, "{id}: zoomed in");
            assert!(now.center.dist(before.center) < 1e-9, "{id}: the view centre moved");
            // Placed near a corner of the screen, the object is still all on screen.
            let corner = visible(&s).min + (visible(&s).max - visible(&s).min) * 0.9;
            s.input(Input::Point(corner)).unwrap();
            s.input(Input::Enter).unwrap();
            assert!(s.running.is_none(), "{id}");
            let h = *lift_objects(&s).last().unwrap();
            assert!(inside(&visible(&s), &object_bounds(&s, h)), "{id} (metric {metric}): the placed object is not inside the view");
        }
    }
}

#[test]
fn a_small_object_in_a_wide_view_keeps_the_view() {
    let mut s = Session::empty();
    s.execute("new", &json!({ "metric": true })).unwrap();
    s.state_mut().unwrap().set_view(cadcraft_engine::View { center: Vec2::new(0.0, 0.0), height: 1_000_000.0, twist: 0.0 });
    let before = s.state().unwrap().view();
    s.start("lift.place.rigging.shackle").unwrap();
    s.input(Input::Point(Vec2::new(10.0, 10.0))).unwrap();
    s.input(Input::Enter).unwrap();
    assert_eq!(s.state().unwrap().view(), before, "a view that already shows the object was changed");
}

#[test]
fn json_placement_never_changes_the_view() {
    let mut s = Session::empty();
    s.execute("new", &json!({ "metric": false })).unwrap();
    let before = s.state().unwrap().view();
    s.execute("lift.place.all_terrain", &json!({ "at": [5, 5] })).unwrap();
    s.execute("lift.place", &json!({ "type": "tower", "view": "elevation", "at": [-50, 0] })).unwrap();
    assert_eq!(s.state().unwrap().view(), before);
}

/// Whether all of `b` (world) is on the screen of a view that may be twisted.
fn on_screen(s: &Session, b: &Bounds2) -> bool {
    let v = s.state().unwrap().view();
    let (w, h) = s.viewport_px;
    let (centre, bw, bh) = cadcraft_engine::View::twisted_box(*b, v.twist);
    let off = (centre - v.center).rotate(v.twist);
    !b.is_empty() && off.x.abs() + bw / 2.0 <= v.height * w / h / 2.0 + 1e-6 && off.y.abs() + bh / 2.0 <= v.height / 2.0 + 1e-6
}

#[test]
fn placement_keeps_the_object_in_a_twisted_view() {
    // A tall, narrow screen turned a quarter: the crane's height lies along the narrow side.
    let mut s = Session::empty();
    s.viewport_px = (500.0, 1600.0);
    s.execute("new", &json!({ "metric": true })).unwrap();
    let v = s.state().unwrap().view();
    s.state_mut().unwrap().set_view(cadcraft_engine::View { twist: std::f64::consts::FRAC_PI_2, ..v });
    s.start("lift.place.all_terrain").unwrap();
    let mid = s.state().unwrap().view().center;
    assert!(on_screen(&s, &preview_bounds(&s, mid)), "the ghost is not on the twisted screen");
    s.input(Input::Point(mid)).unwrap();
    s.input(Input::Enter).unwrap();
    let h = *lift_objects(&s).last().unwrap();
    assert!(on_screen(&s, &object_bounds(&s, h)), "the placed crane is not on the twisted screen");
    // Placed half way to the left edge of the twisted screen: the crane rises toward that edge
    // (its up is the screen's left) and past it, while across the screen's tall side it fits,
    // so only a check on the screen's own axes sees it leave.
    let v = s.state().unwrap().view();
    let (w, hpx) = s.viewport_px;
    let half = Vec2::new(v.height * w / hpx / 2.0, v.height / 2.0);
    let corner = (v.center.rotate(v.twist) - Vec2::new(half.x * 0.5, 0.0)).rotate(-v.twist);
    s.start("lift.place.all_terrain").unwrap();
    s.input(Input::Point(corner)).unwrap();
    s.input(Input::Enter).unwrap();
    let h = *lift_objects(&s).last().unwrap();
    assert!(on_screen(&s, &object_bounds(&s, h)), "the crane placed toward the edge is not on the twisted screen");
}

#[test]
fn placement_through_a_layout_viewport_keeps_its_scale() {
    let mut s = Session::empty();
    s.execute("new", &json!({ "metric": true })).unwrap();
    s.execute("layout.set", &json!({ "name": "Layout1" })).unwrap();
    let r = s.execute("mview", &json!({ "count": 1, "p1": [20, 20], "p2": [220, 120] })).unwrap();
    let vp = r["viewports"][0].as_str().unwrap().to_string();
    s.execute("mspace", &json!({ "handle": vp })).unwrap();
    let scale = |s: &Session| s.state().unwrap().zoom_viewport().map(|v| v.view_height);
    let before = scale(&s);
    assert!(before.is_some(), "not inside an unlocked layout viewport");
    s.start("lift.place.all_terrain").unwrap();
    let at = s.state().unwrap().view().center;
    s.input(Input::Point(at)).unwrap();
    s.input(Input::Enter).unwrap();
    assert!(s.running.is_none());
    assert_eq!(scale(&s), before, "placing changed the viewport's scale");
    assert!(s.log.iter().any(|l| l.contains("outside this viewport")), "no word that the crane is partly outside: {:?}", s.log);
}
