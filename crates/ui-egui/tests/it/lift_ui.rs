//! Craneye CAD lift tools in the Tool Sets: the Cranes, Rigging, Loads and Site groups lead the
//! Drafting tool set, each tool button starts its placement command, every group and tool has an
//! icon of its own, and the buttons are named and reachable by keyboard.

use cadcraft_engine::Session;
use cadcraft_engine::doc::lift::{CraneType, LiftKind};
use cadcraft_engine::doc::{Drawing, Handle};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_ui_egui::icons::lift_icons::{LiftIcon, ZoneKind};
use cadcraft_ui_egui::icons::{self, Icon};
use cadcraft_ui_egui::lift_ui::tools::{LARGE_GAP, LARGE_INDENT, LARGE_SIZE, LIFT, LIFT_PLAN, group_icon, large_per_row};
use cadcraft_ui_egui::{CadApp, Services};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

fn harness() -> Harness<'static, CadApp> {
    harness_sized(vec2(1600.0, 1000.0))
}

fn harness_sized(size: egui::Vec2) -> Harness<'static, CadApp> {
    let mut session = Session::empty();
    session.open_drawing(Drawing::new_metric(), "Lift tools", None);
    session.execute("view.set", &json!({"center": [0, 0], "height": 100_000})).unwrap();
    session.settings.osmode = 0;
    let mut app = CadApp::new(session, Services::default());
    app.integrated_titlebar = true;
    app.ui.in_window_menu = false;
    app.canvas.zoom_pending = false;
    let builder = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(size);
    // CADCRAFT_LIFT_SHOTS=<folder>: render the frames this test draws, to look at them.
    let builder = if std::env::var_os("CADCRAFT_LIFT_SHOTS").is_some() { builder.wgpu() } else { builder };
    let mut h = builder.build_ui_state(
        |ui, app: &mut CadApp| {
            app.logic(&ui.ctx().clone());
            app.ui(ui);
        },
        app,
    );
    steps(&mut h, 5);
    h
}

/// Runs `n` frames as the desktop app does, each through its input hooks.
fn steps(h: &mut Harness<'_, CadApp>, n: usize) {
    for _ in 0..n {
        let ctx = h.ctx.clone();
        let mut raw = std::mem::take(h.input_mut());
        h.state_mut().raw_input_hook(&ctx, &mut raw);
        h.state_mut().before_input(&ctx);
        *h.input_mut() = raw;
        h.run_steps(1);
    }
}

fn tap(h: &mut Harness<'_, CadApp>, key: Key) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
    }
    steps(h, 2);
}

fn click_at(h: &mut Harness<'_, CadApp>, pos: Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerMoved(pos));
        h.input_mut().events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        steps(h, 1);
    }
    steps(h, 2);
}

fn running(h: &Harness<'_, CadApp>) -> Option<String> {
    h.state().session.running.as_ref().map(|r| r.id.clone())
}

/// Every (icon, command id, tooltip) of the lift groups.
fn tools() -> Vec<(Icon, &'static str, &'static str)> {
    LIFT.iter().chain(LIFT_PLAN).flat_map(|(_, large, small)| large.iter().chain(small.iter()).copied()).collect()
}

/// What `icon` paints into a 40-pixel square, as a comparable description of its shapes: what a
/// frame shows with it, less what the same frame shows without it.
fn painted(icon: Icon) -> String {
    let frame = |icon: Option<Icon>| {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(icon) = icon {
                icons::paint(ui.painter(), egui::Rect::from_min_size(egui::pos2(10.0, 10.0), vec2(40.0, 40.0)), icon, false);
            }
        });
        out.textures_delta.clear();
        out.shapes.iter().map(|s| format!("{:?}", s.shape)).collect::<Vec<_>>()
    };
    let (empty, with) = (frame(None), frame(Some(icon)));
    with.into_iter().filter(|s| !empty.contains(s)).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_tool_id_resolves_to_a_registered_command() {
    let tools = tools();
    assert!(!tools.is_empty());
    for (_, id, tip) in tools {
        // The site plan underlay tools pick a file: UI commands (their own test below).
        if cadcraft_ui_egui::menus::is_ui_command(id) {
            continue;
        }
        let spec = cadcraft_engine::find_command(id).unwrap_or_else(|| panic!("{tip}: `{id}` is not a command"));
        assert!(spec.interactive.is_some(), "{tip}: `{id}` has no prompts, so its button would do nothing");
    }
}

#[test]
fn every_group_has_an_icon() {
    let mut drawings: Vec<(String, String)> = Vec::new();
    for (name, _, _) in LIFT.iter().chain(LIFT_PLAN) {
        let icon = group_icon(name).unwrap_or_else(|| panic!("group {name} has no icon"));
        assert!(!painted(icon).is_empty(), "the icon of group {name} paints nothing");
    }
    for (icon, id, _) in tools() {
        let shapes = painted(icon);
        assert!(!shapes.is_empty(), "{id}: its icon paints nothing");
        // A tool whose icon draws the same as another's cannot be told apart.
        if let Some((other, _)) = drawings.iter().find(|(o, s)| *s == shapes && o != id) {
            panic!("{id} and {other} have the same icon");
        }
        drawings.push((id.to_string(), shapes));
    }
    // An upstream group has none, so its header is left as it was.
    assert!(group_icon("Draw").is_none());
}

#[test]
fn every_crane_type_has_a_button() {
    let (_, large, small) = LIFT.iter().find(|(name, _, _)| *name == "Cranes").expect("a Cranes group");
    let mut seen = Vec::new();
    for (_, id, _) in large.iter().chain(small.iter()) {
        let mut s = Session::new();
        let r = s.execute(id, &json!({"at": [0, 0]})).unwrap_or_else(|e| panic!("{id}: {e}"));
        let h = r["handle"].as_str().and_then(Handle::parse_hex).unwrap();
        if let Some(LiftKind::Crane(c)) = s.doc().unwrap().lift_of(h).map(|p| p.kind.clone()) {
            seen.push(c.crane_type);
        }
    }
    for t in CraneType::ALL {
        assert!(seen.contains(&t), "no button places a {t:?}");
    }
}

#[test]
fn the_lift_groups_lead_the_drafting_tool_set() {
    let h = harness();
    assert_eq!(h.state().ui.toolset_tab, "Drafting");
    let tab = h.get_by_role_and_label(Role::Tab, "Drafting");
    assert_eq!(tab.accesskit_node().is_selected(), Some(true));
    // The groups' headers in reading order: the lift ones first, then Draw.
    let y = |label: &str| h.get_by_label(label).rect().min.y;
    for (name, _, _) in LIFT {
        assert!(y(name) < y("Draw"), "{name} is not above Draw");
    }
}

#[test]
fn clicking_all_terrain_then_two_points_places_a_crane() {
    let mut h = harness();
    h.get_by_role_and_label(Role::Button, "All-terrain crane").click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some("lift.place.all_terrain"));
    let at = h.state().canvas.xf.unwrap().to_screen(Vec2::new(5_000.0, -10_000.0));
    click_at(&mut h, at);
    h.state_mut().session.input(Input::Enter).unwrap(); // no rotation
    steps(&mut h, 2);
    assert!(running(&h).is_none(), "the placement did not finish");
    let s = &h.state().session;
    let sel = s.selection();
    assert_eq!(sel.len(), 1, "the new crane is selected");
    let p = s.doc().unwrap().lift_of(sel[0]).cloned().expect("a lift object");
    assert!(matches!(p.kind, LiftKind::Crane(c) if c.crane_type == CraneType::AllTerrain));
}

#[test]
fn lift_tools_are_named_and_reachable_by_keyboard() {
    let mut h = harness();
    for (_, id, tip) in tools() {
        let found = h.query_all_by_role(Role::Button).any(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(tip)));
        assert!(found, "no button named {tip} ({id})");
    }
    h.get_by_label("Drafting").focus();
    steps(&mut h, 2);
    let start = h.ctx.memory(|m| m.focused());
    let mut reached = false;
    for _ in 0..12 {
        tap(&mut h, Key::Tab);
        if h.get_by_label("All-terrain crane").is_focused() {
            reached = true;
            break;
        }
    }
    assert!(reached, "Tab from the tool-set tabs does not reach the first crane");
    assert_ne!(h.ctx.memory(|m| m.focused()), start, "egui focus did not move");
    tap(&mut h, Key::Enter);
    steps(&mut h, 2);
    assert_eq!(running(&h).as_deref(), Some("lift.place.all_terrain"));
}

/// Wrapping the large tools must not change an upstream group that fit one row: at exactly the
/// width n buttons need (the indent, n buttons, n − 1 gaps) they stay on one row, and a pixel less
/// wraps the last one.
#[test]
fn a_group_of_large_tools_stays_on_one_row_at_the_width_it_needs() {
    let groups = cadcraft_ui_egui::palettes::DRAFTING.iter().chain(cadcraft_ui_egui::palettes::MODELING);
    let widest = groups.map(|(_, large, _)| large.len()).max().unwrap_or(0);
    assert!(widest >= 4, "Draw and Block have four large tools");
    for n in 1..=widest {
        let needed = LARGE_INDENT + n as f32 * LARGE_SIZE + (n as f32 - 1.0) * LARGE_GAP;
        assert!(large_per_row(needed) >= n, "{n} large tools wrap at the {needed} px they need");
        // (One button is always shown, however narrow the panel.)
        assert!(n == 1 || large_per_row(needed - 1.0) < n, "{n} large tools fit in {} px", needed - 1.0);
    }
    assert_eq!(large_per_row(f32::NAN), 1);
    assert_eq!(large_per_row(0.0), 1);
}

#[test]
fn jib_button_with_nothing_selected_asks_for_a_crane() {
    let mut h = harness();
    h.state_mut().session.set_selection(Vec::new());
    steps(&mut h, 2);
    // The jib is drawn (Task 4.7): the button's name no longer says otherwise, and it is enabled.
    let button = h.get_by_role_and_label(Role::Button, "Fixed fly jib");
    assert!(!button.accesskit_node().is_disabled());
    button.click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some("lift.jib.fixed_fly"));
    let s = &h.state().session;
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(s).message);
    assert_eq!(prompt.as_deref(), Some("Select a crane"));
}

#[test]
fn rig_a_load_button_runs_lift_rig() {
    let mut h = harness();
    let button = h.get_by_role_and_label(Role::Button, "Rig a load");
    assert!(!button.accesskit_node().is_disabled());
    button.click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some("lift.rig"));
    let s = &h.state().session;
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(s).message);
    assert_eq!(prompt.as_deref(), Some("Select crane"));
}

#[test]
fn zone_buttons_are_in_site_and_named() {
    let site = LIFT
        .iter()
        .find(|(name, _, _)| *name == "Site")
        .map(|(_, large, small)| large.iter().chain(small.iter()).copied().collect::<Vec<_>>())
        .unwrap_or_default();
    for (id, label) in [("lift.zone.swing", "Swing zone"), ("lift.zone.exclusion", "Exclusion zone")] {
        let tool = site.iter().find(|(_, cmd, _)| *cmd == id).unwrap_or_else(|| panic!("{id} is not in Site"));
        assert!(tool.2.starts_with(label) && tool.2.contains("does not follow"), "{id}: tooltip {:?}", tool.2);
        let mut h = harness();
        h.get_by_role_and_label(Role::Button, tool.2).click();
        steps(&mut h, 3);
        assert_eq!(running(&h).as_deref(), Some(id));
        let s = &h.state().session;
        assert_eq!(s.running.as_ref().map(|r| r.machine.prompt(s).message).as_deref(), Some("Select crane"));
    }
    assert_ne!(
        painted(Icon::Lift(LiftIcon::Zone(ZoneKind::Swing))),
        painted(Icon::Lift(LiftIcon::Zone(ZoneKind::Exclusion))),
        "the two zone icons look alike"
    );
}

#[test]
fn lift_plan_group_has_dims_and_clearance() {
    let group = LIFT_PLAN
        .iter()
        .find(|(name, _, _)| *name == "Lift plan")
        .map(|(_, large, small)| large.iter().chain(small.iter()).copied().collect::<Vec<_>>())
        .unwrap_or_default();
    let dims: Vec<_> = group.iter().filter(|(_, cmd, _)| cmd.starts_with("lift.dim.")).collect();
    assert_eq!(dims.len(), 6, "the six lift dimensions");
    for (_, cmd, tip) in &dims {
        assert!(tip.contains("does not follow"), "{cmd}: {tip}");
    }
    let clearance = group.iter().find(|(_, cmd, _)| *cmd == "dimaligned").unwrap_or_else(|| panic!("no Clearance button"));
    assert!(clearance.2.starts_with("Clearance"), "{:?}", clearance.2);
    assert!(group_icon("Lift plan").is_some());
    // The group comes last in the Drafting tool set: scrolled to, as a user would.
    let mut h = harness();
    h.get_by_role_and_label(Role::Button, clearance.2).scroll_to_me();
    steps(&mut h, 3);
    h.get_by_role_and_label(Role::Button, clearance.2).click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some("dimaligned"));
    let mut h = harness();
    h.get_by_role_and_label(Role::Button, dims[0].2).scroll_to_me();
    steps(&mut h, 3);
    h.get_by_role_and_label(Role::Button, dims[0].2).click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some(dims[0].1));
}

#[test]
fn title_block_buttons_make_a_sheet_and_the_attribute_editor_edits_it() {
    use cadcraft_engine::doc::{EntityKind, Space};
    use cadcraft_ui_egui::{attedit, menus};
    let group: Vec<_> = LIFT_PLAN.iter().flat_map(|(_, large, small)| large.iter().chain(small.iter()).copied()).collect();
    for (paper, id) in [("A3", "lift.titleblock.a3"), ("A1", "lift.titleblock.a1")] {
        let tool = group.iter().find(|(_, cmd, _)| *cmd == id).unwrap_or_else(|| panic!("no {id} in Lift plan"));
        assert_eq!(tool.2, format!("Title block {paper}"));
        let mut h = harness();
        h.get_by_role_and_label(Role::Button, tool.2).scroll_to_me();
        steps(&mut h, 3);
        h.get_by_role_and_label(Role::Button, tool.2).click();
        steps(&mut h, 3);
        let sheet = format!("Lift plan {paper}");
        assert_eq!(h.state().session.layout_space(), Space::Paper(sheet.clone()), "{id}: the sheet is not current");
        let block = h
            .state()
            .session
            .doc()
            .unwrap()
            .layout(&sheet)
            .unwrap()
            .entities
            .iter()
            .find(|e| matches!(&e.kind, EntityKind::Insert(i) if i.block.starts_with("CRANEYE_TITLE_")))
            .map(|e| e.handle)
            .expect("the title block");
        let app = h.state_mut();
        app.session.set_selection(vec![block]);
        menus::activate(app, "attedit");
        assert_eq!(app.ui.dialog.as_deref(), Some("attedit"));
        let rows: Vec<_> = app.attedit.rows.iter().map(|r| (r.tag.clone(), r.prompt.clone(), r.value.clone())).collect();
        let want = [
            ("PROJECT", "Project"),
            ("CLIENT", "Client"),
            ("TITLE", "Title"),
            ("DRAWING_NO", "Drawing no."),
            ("REVISION", "Revision"),
            ("SCALE", "Scale"),
            ("SHEET", "Sheet"),
            ("DATE", "Date"),
            ("DRAWN_BY", "Drawn by"),
            ("CHECKED_BY", "Checked by"),
            ("APPROVED_BY", "Approved by"),
        ];
        assert_eq!(rows, want.map(|(t, p)| (t.to_string(), p.to_string(), String::new())), "{id}: every field, empty");
        app.attedit.rows[0].typed = "Pier 4".into();
        assert!(attedit::apply(app));
        match &app.session.doc().unwrap().entity(block).unwrap().kind {
            EntityKind::Insert(i) => assert_eq!(i.attribs[0].text.value, "Pier 4"),
            k => panic!("{k:?}"),
        }
    }
}

// ---------- Task 5.7: site plan underlay ----------

#[test]
fn site_plan_underlay_button_is_in_site() {
    use cadcraft_ui_egui::lift_ui::underlay::WEB_REFUSAL;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PICKS: AtomicUsize = AtomicUsize::new(0);
    let site: Vec<_> =
        LIFT.iter().filter(|(name, _, _)| *name == "Site").flat_map(|(_, large, small)| large.iter().chain(small.iter()).copied()).collect();
    let tool = site.iter().find(|(_, cmd, _)| *cmd == "lift.underlay").expect("no Site plan underlay in Site");
    assert_eq!(tool.2, "Site plan underlay");
    for (id, tip) in [("lift.underlay.image", "Site plan image (desktop only)"), ("lift.underlay.xref", "Site plan reference (desktop only)")] {
        assert!(site.iter().any(|(_, cmd, t)| *cmd == id && *t == tip), "no {tip} in Site");
    }
    // On the web the button asks the browser for a PDF or DXF/DWG to bring into this drawing.
    let services = Services {
        no_file_system: true,
        pick_into: Some(Box::new(|| {
            PICKS.fetch_add(1, Ordering::SeqCst);
        })),
        ..Services::default()
    };
    let app = CadApp::new(Session::new(), services);
    let mut h = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(vec2(1400.0, 900.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    h.get_by_role_and_label(Role::Button, tool.2).scroll_to_me();
    steps(&mut h, 3);
    h.get_by_role_and_label(Role::Button, tool.2).click();
    steps(&mut h, 3);
    assert_eq!(PICKS.load(Ordering::SeqCst), 1, "the web's file picker was not shown");
    // Images and references are refused on the web, with the reason.
    for kind in ["image", "xref"] {
        let e = h.state_mut().run("lift.underlay", json!({"kind": kind})).expect_err(kind);
        assert_eq!(e.to_string(), WEB_REFUSAL);
    }
    // The image and reference buttons say why on the web.
    for tip in ["Site plan image (desktop only)", "Site plan reference (desktop only)"] {
        h.get_by_role_and_label(Role::Button, tip).click();
        steps(&mut h, 3);
        assert!(h.state().session.log.iter().any(|l| l.contains(WEB_REFUSAL)), "{tip}: the reason was not given");
    }
    assert_eq!(PICKS.load(Ordering::SeqCst), 1);
}

#[test]
fn an_underlay_routes_by_its_file_type() {
    use cadcraft_ui_egui::lift_ui::underlay::{Kind, WEB_REFUSAL, desktop_command, web_command};
    assert_eq!(web_command("Site Plan.PDF"), Ok("pdfimport"));
    assert_eq!(web_command("site.dxf"), Ok("import"));
    assert_eq!(web_command("site.dwg"), Ok("import"));
    for name in ["site.png", "site.jpg", "site", "site.pdf.exe"] {
        assert_eq!(web_command(name), Err(WEB_REFUSAL.to_string()), "{name}");
    }
    // The desktop offers all four.
    assert_eq!(desktop_command("site.pdf", None), Ok("pdfimport"));
    assert_eq!(desktop_command("site.dwg", None), Ok("import"));
    assert_eq!(desktop_command("site.jpeg", None), Ok("imageattach"));
    assert_eq!(desktop_command("site.dwg", Some(Kind::Xref)), Ok("xattach"));
    assert!(desktop_command("site.txt", None).is_err());
}

#[test]
fn what_an_underlay_brought_in_is_scaled_next() {
    let mut app = CadApp::new(Session::new(), Services::default());
    // Brought in far from where the view is.
    let r = app.run("line", json!({"points": [[500000, 500000], [500010, 500000]]})).unwrap();
    cadcraft_ui_egui::lift_ui::underlay::scale_next(&mut app, &json!({"handles": r["handles"]}));
    let v = app.run("view.get", json!({})).unwrap();
    let (cx, cy, vh) = (v["center"][0].as_f64().unwrap(), v["center"][1].as_f64().unwrap(), v["height"].as_f64().unwrap());
    assert!((cx - 500005.0).abs() < 10.0 && (cy - 500000.0).abs() < 10.0 && vh < 100.0, "the view does not show what came in: {v}");
    let s = &app.session;
    assert_eq!(
        s.running.as_ref().map(|r| r.machine.prompt(s).message).as_deref(),
        Some("First point of a known distance"),
        "the imported objects are already selected"
    );
}

// ---------- Task 3.2c: lift grips on the canvas ----------

fn place_selected(h: &mut Harness<'_, CadApp>, p: serde_json::Value) -> Handle {
    let r = h.state_mut().session.execute("lift.place", &p).unwrap();
    let c = r["handle"].as_str().and_then(Handle::parse_hex).unwrap();
    h.state_mut().session.set_selection(vec![c]);
    steps(h, 3);
    c
}

fn anchor(h: &mut Harness<'_, CadApp>, c: Handle, key: &str) -> Vec2 {
    let r = h.state_mut().session.execute("lift.inspect", &json!({"handle": c.hex()})).unwrap();
    Vec2::new(r["anchors"][key][0].as_f64().unwrap(), r["anchors"][key][1].as_f64().unwrap())
}

fn screen(h: &Harness<'_, CadApp>, p: Vec2) -> Pos2 {
    h.state().canvas.xf.unwrap().to_screen(p)
}

fn world(h: &Harness<'_, CadApp>, p: Pos2) -> Vec2 {
    h.state().canvas.xf.unwrap().to_world(p)
}

fn crane_params(h: &Harness<'_, CadApp>, c: Handle) -> cadcraft_engine::doc::lift::CraneParams {
    match h.state().session.doc().unwrap().lift_of(c).map(|p| p.kind.clone()) {
        Some(LiftKind::Crane(k)) => k,
        k => panic!("{k:?}"),
    }
}

const CRANE_AT: [i64; 2] = [-10_000, -30_000];

#[test]
fn lift_grips_appear_on_a_selected_crane() {
    use cadcraft_ui_egui::lift_ui::grips::of_selection;
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    assert_eq!(of_selection(h.state_mut()).len(), 4, "elevation, no jib");
    h.state_mut().session.execute("lift.jib.fixed_fly", &json!({"handle": c.hex()})).unwrap();
    steps(&mut h, 2);
    assert_eq!(of_selection(h.state_mut()).len(), 5, "elevation with a jib");
    let p = place_selected(&mut h, json!({"type": "all_terrain", "view": "plan", "at": CRANE_AT}));
    let _ = p;
    assert_eq!(of_selection(h.state_mut()).len(), 2, "plan");
    place_selected(&mut h, json!({"type": "load", "view": "elevation", "at": CRANE_AT}));
    assert!(of_selection(h.state_mut()).is_empty(), "a load has no lift grips");
    // Two lift objects selected: both cranes' grips.
    h.state_mut().session.set_selection(vec![c, p]);
    steps(&mut h, 2);
    assert_eq!(of_selection(h.state_mut()).len(), 7);
}

#[test]
fn lift_grips_skip_a_crane_on_a_locked_layer() {
    use cadcraft_ui_egui::lift_ui::grips::of_selection;
    let mut h = harness();
    h.state_mut().session.execute("layer.new", &json!({"name": "Cranes", "current": true})).unwrap();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    assert_eq!(of_selection(h.state_mut()).len(), 4);
    h.state_mut().session.execute("layer.set", &json!({"name": "Cranes", "locked": true})).unwrap();
    h.state_mut().session.set_selection(vec![c]);
    steps(&mut h, 2);
    assert!(of_selection(h.state_mut()).is_empty(), "a crane on a locked layer offers lift grips");
    // …and a click where the boom tip is starts no lift grip edit.
    let tip = anchor(&mut h, c, "boomTip");
    let at = screen(&h, tip);
    click_at(&mut h, at);
    assert_ne!(running(&h).as_deref(), Some("lift.grip"));
}

#[test]
fn clicking_a_lift_grip_starts_the_lift_grip_edit() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let tip = anchor(&mut h, c, "boomTip");
    let at = screen(&h, tip);
    click_at(&mut h, at);
    assert_eq!(running(&h).as_deref(), Some("lift.grip"));
}

#[test]
fn click_move_click_poses_the_boom() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let p0 = crane_params(&h, c);
    let (tip, pivot) = (anchor(&mut h, c, "boomTip"), anchor(&mut h, c, "boomPivot"));
    let at = screen(&h, tip);
    click_at(&mut h, at);
    let target = screen(&h, pivot + (tip - pivot) * 1.15 + Vec2::new(-1500.0, 0.0));
    let want = world(&h, target);
    click_at(&mut h, target);
    assert!(running(&h).is_none(), "the second click did not end the edit");
    let now = anchor(&mut h, c, "boomTip");
    assert!((now - want).len() < 1.0, "the tip {now:?} is not where clicked {want:?}");
    h.state_mut().session.undo().unwrap();
    assert_eq!(crane_params(&h, c), p0, "one undo did not restore the crane");
}

#[test]
fn shift_click_sets_angle_only() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let p0 = crane_params(&h, c);
    let (tip, pivot) = (anchor(&mut h, c, "boomTip"), anchor(&mut h, c, "boomPivot"));
    let at = screen(&h, tip);
    click_at(&mut h, at);
    let target = screen(&h, pivot + Vec2::new(15_000.0, 30_000.0));
    // Shift held from before the second click until after it.
    h.input_mut().events.push(Event::ModifiersChanged(Modifiers::SHIFT));
    h.input_mut().events.push(Event::PointerMoved(target));
    steps(&mut h, 1);
    for pressed in [true, false] {
        h.input_mut().events.push(Event::PointerButton { pos: target, button: PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT });
        steps(&mut h, 1);
    }
    h.input_mut().events.push(Event::ModifiersChanged(Modifiers::NONE));
    steps(&mut h, 2);
    let p1 = crane_params(&h, c);
    assert_eq!(p1.boom.length_m, p0.boom.length_m, "Shift kept the length");
    assert_ne!(p1.boom.angle_deg, p0.boom.angle_deg);
}

#[test]
fn dynamic_and_ordinary_grips_still_work() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let ins = Vec2::new(CRANE_AT[0] as f64, CRANE_AT[1] as f64);
    let at = screen(&h, ins);
    click_at(&mut h, at);
    assert_eq!(running(&h).as_deref(), Some("grip"), "the insertion-point grip did not start the ordinary grip edit");
    let to = screen(&h, ins + Vec2::new(5_000.0, 2_000.0));
    let want = world(&h, to);
    click_at(&mut h, to);
    let now = anchor(&mut h, c, "slewCentre");
    assert!((now - want).len() < 1.0, "the crane did not move with its insertion grip: {now:?} vs {want:?}");
}

// ---------- Task 3.3b: the Lift section in Properties ----------

/// Types `text` into the Properties field labelled `label` and commits it with Enter.
fn type_into(h: &mut Harness<'_, CadApp>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::TextInput, label).focus();
    steps(h, 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    steps(h, 1);
    if !text.is_empty() {
        h.get_by_role_and_label(Role::TextInput, label).type_text(text);
    } else {
        h.key_press(Key::Backspace);
    }
    steps(h, 2);
    h.key_press(Key::Enter);
    steps(h, 3);
}

fn field_value(h: &Harness<'_, CadApp>, label: &str) -> String {
    h.get_by_role_and_label(Role::TextInput, label).accesskit_node().value().unwrap_or_default().to_string()
}

fn undo_depth(h: &Harness<'_, CadApp>) -> usize {
    h.state().session.state().unwrap().undo.len()
}

fn radius_m(h: &mut Harness<'_, CadApp>, c: Handle) -> f64 {
    let r = h.state_mut().session.execute("lift.inspect", &json!({"handle": c.hex()})).unwrap();
    r["anchors"]["radiusM"].as_f64().unwrap()
}

fn last_lines(h: &Harness<'_, CadApp>, n: usize) -> String {
    let log = &h.state().session.log;
    log[log.len().saturating_sub(n)..].join("\n")
}

#[test]
fn section_shows_for_exactly_one_lift_object() {
    let mut h = harness();
    assert!(h.query_by_label("Lift object").is_none(), "nothing selected");
    let line = h.state_mut().session.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap()["handles"][0]
        .as_str()
        .and_then(Handle::parse_hex)
        .unwrap();
    h.state_mut().session.set_selection(vec![line]);
    steps(&mut h, 3);
    assert!(h.query_by_label("Lift object").is_none(), "a line");
    let a = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    assert!(h.query_by_label("Lift object").is_some(), "one crane");
    assert!(h.query_by_role_and_label(Role::TextInput, "Boom angle (°)").is_some());
    let b = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": [20_000, -30_000]}));
    h.state_mut().session.set_selection(vec![a, b]);
    steps(&mut h, 3);
    assert!(h.query_by_label("Lift object").is_none(), "two cranes");
    place_selected(&mut h, json!({"type": "load", "view": "elevation", "at": [0, 0]}));
    assert!(h.query_by_label("Lift object").is_some(), "one load");
    assert!(h.query_by_role_and_label(Role::TextInput, "Height (m)").is_some());
    assert!(h.query_by_role_and_label(Role::TextInput, "Boom angle (°)").is_none());
}

#[test]
fn typing_radius_sets_angle() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT, "params": {"boom": {"lengthM": 40}}}));
    let p0 = crane_params(&h, c);
    type_into(&mut h, "Radius (m)", "20");
    assert!((radius_m(&mut h, c) - 20.0).abs() < 1e-3, "radius {}", radius_m(&mut h, c));
    let p1 = crane_params(&h, c);
    assert_eq!(p1.boom.length_m, p0.boom.length_m);
    assert_ne!(p1.boom.angle_deg, p0.boom.angle_deg);
}

#[test]
fn radius_beyond_boom_length_is_refused_with_a_message() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT, "params": {"boom": {"lengthM": 40}}}));
    let (p0, d0) = (crane_params(&h, c), undo_depth(&h));
    type_into(&mut h, "Radius (m)", "500");
    assert_eq!((crane_params(&h, c), undo_depth(&h)), (p0, d0));
    assert!(last_lines(&h, 3).contains("out of reach"), "{}", last_lines(&h, 3));
}

#[test]
fn typing_boom_angle_commits_one_undo_step() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let d0 = undo_depth(&h);
    type_into(&mut h, "Boom angle (°)", "45");
    assert!((crane_params(&h, c).boom.angle_deg - 45.0).abs() < 1e-9);
    assert_eq!(undo_depth(&h), d0 + 1);
    // A unit typed after the number is accepted.
    type_into(&mut h, "Boom angle (°)", "50°");
    assert!((crane_params(&h, c).boom.angle_deg - 50.0).abs() < 1e-9);
}

#[test]
fn typed_values_are_clamped_and_shown_clamped() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    type_into(&mut h, "Boom angle (°)", "200");
    let max = cadcraft_engine::doc::lift::limits(CraneType::AllTerrain).boom_angle.max;
    assert!((crane_params(&h, c).boom.angle_deg - max).abs() < 1e-9);
    assert_eq!(field_value(&h, "Boom angle (°)"), format!("{max:.1}"), "the field shows the clamped value");
    let said = last_lines(&h, 3);
    assert!(said.contains("Boom angle limited to") && said.contains(&format!("{max:.0}")), "{said}");
}

#[test]
fn typed_nonsense_is_refused_and_changes_nothing() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let (p0, d0) = (crane_params(&h, c), undo_depth(&h));
    for text in ["abc", "NaN", "1e400", ""] {
        let before = h.state().session.log.len();
        type_into(&mut h, "Boom angle (°)", text);
        assert_eq!((crane_params(&h, c), undo_depth(&h)), (p0.clone(), d0), "{text:?}");
        let said = h.state().session.log[before..].join("\n");
        assert!(said.contains("Boom angle: enter a number of degrees."), "{text:?}: {said}");
    }
}

#[test]
fn size_rows_follow_the_type() {
    let mut h = harness();
    place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    assert!(h.query_by_role_and_label(Role::TextInput, "Axles").is_some());
    assert!(h.query_by_role_and_label(Role::TextInput, "Carrier length (m)").is_some());
    assert!(h.query_by_label("Outriggers").is_some());
    assert!(h.query_by_role_and_label(Role::TextInput, "Track gauge (m)").is_none());
    place_selected(&mut h, json!({"type": "crawler_lattice", "view": "elevation", "at": CRANE_AT}));
    assert!(h.query_by_role_and_label(Role::TextInput, "Track gauge (m)").is_some());
    assert!(h.query_by_role_and_label(Role::TextInput, "Track length (m)").is_some());
    assert!(h.query_by_role_and_label(Role::TextInput, "Axles").is_none());
    assert!(h.query_by_label("Outriggers").is_none(), "a crawler has no outriggers");
}

#[test]
fn site_rows_follow_the_kind() {
    let mut h = harness();
    let field = |h: &Harness<'_, CadApp>, label: &str| h.query_by_role_and_label(Role::TextInput, label).is_some();
    place_selected(&mut h, json!({"type": "site", "view": "elevation", "at": CRANE_AT, "params": {"kind": "tank"}}));
    assert!(field(&h, "Diameter (m)") && !field(&h, "Width (m)"), "a tank shows its diameter");
    place_selected(&mut h, json!({"type": "site", "view": "elevation", "at": CRANE_AT, "params": {"kind": "fence"}}));
    assert!(field(&h, "Length (m)") && !field(&h, "Width (m)"), "a fence shows its length");
    place_selected(&mut h, json!({"type": "site", "view": "elevation", "at": CRANE_AT, "params": {"kind": "building"}}));
    assert!(field(&h, "Width (m)") && field(&h, "Height (m)") && !field(&h, "Depth (m)"), "a building in elevation has no depth row");
    let b = place_selected(&mut h, json!({"type": "site", "view": "plan", "at": CRANE_AT, "params": {"kind": "building"}}));
    assert!(field(&h, "Depth (m)"), "a building in plan shows its depth");
    type_into(&mut h, "Depth (m)", "20");
    let p = h.state().session.doc().unwrap().lift_of(b).cloned();
    assert!(matches!(p.map(|p| p.kind), Some(LiftKind::Site(s)) if s.depth_m == Some(20.0)), "typing the depth did not set it");
}

#[test]
fn rigging_rows_follow_the_kind() {
    let mut h = harness();
    let field = |h: &Harness<'_, CadApp>, label: &str| h.query_by_role_and_label(Role::TextInput, label).is_some();
    let rig = |kind: &str, view: &str| json!({"type": "rigging", "view": view, "at": CRANE_AT, "params": {"kind": kind}});
    place_selected(&mut h, rig("sling2Leg", "plan"));
    assert!(field(&h, "Leg (m)") && field(&h, "Spread (m)") && !field(&h, "Spread width (m)") && !field(&h, "Drop (m)"), "two-leg sling");
    let four = place_selected(&mut h, rig("sling4Leg", "plan"));
    assert!(field(&h, "Spread width (m)"), "a four-leg sling in plan shows its spread across");
    type_into(&mut h, "Spread width (m)", "1.5");
    assert!(
        matches!(h.state().session.doc().unwrap().lift_of(four).map(|p| &p.kind), Some(LiftKind::Rigging(r)) if r.spread_width_m == Some(1.5)),
        "typing the width did not set it"
    );
    place_selected(&mut h, rig("sling4Leg", "elevation"));
    assert!(!field(&h, "Spread width (m)"), "a four-leg sling in elevation shows its near pair only");
    let beam = place_selected(&mut h, rig("spreaderBeam", "elevation"));
    assert!(field(&h, "Top slings (m)") && field(&h, "Drop (m)"), "spreader beam");
    type_into(&mut h, "Drop (m)", "2.5");
    assert!(
        matches!(h.state().session.doc().unwrap().lift_of(beam).map(|p| &p.kind), Some(LiftKind::Rigging(r)) if r.drop_m == Some(2.5)),
        "typing the drop did not set it"
    );
    place_selected(&mut h, rig("liftingBeam", "elevation"));
    assert!(field(&h, "Link (m)") && field(&h, "Drop (m)") && !field(&h, "Leg (m)"), "lifting beam");
    place_selected(&mut h, rig("shackle", "elevation"));
    assert!(field(&h, "Size (m)") && !field(&h, "Spread (m)"), "shackle");
}

// ---------- Task 4.3: the tower's trolley grip ----------

#[test]
fn tower_shows_a_trolley_grip_and_no_boom_angle_grip() {
    use cadcraft_engine::doc::lift::GripId;
    use cadcraft_ui_egui::lift_ui::grips::of_selection;
    let mut h = harness();
    place_selected(&mut h, json!({"type": "tower", "view": "elevation", "at": CRANE_AT}));
    let ids: Vec<GripId> = of_selection(h.state_mut()).iter().map(|g| g.1).collect();
    assert!(ids.contains(&GripId::Trolley), "a tower shows its trolley grip: {ids:?}");
    assert!(!ids.contains(&GripId::BoomAngle), "a flat-top jib does not luff: {ids:?}");
}

// ---------- Task 4.7: jibs are drawn ----------

#[test]
fn jib_button_label_has_no_not_drawn() {
    for (_, id, label) in tools() {
        if id.starts_with("lift.jib.") {
            assert!(!label.contains("not drawn"), "{id}: {label}");
        }
    }
}

// ---------- Task 4.8: nothing is left undrawn ----------

#[test]
fn no_lift_tool_says_not_drawn() {
    for (_, id, label) in tools() {
        assert!(!label.contains("not drawn"), "{id}: {label}");
    }
}

// ---------- Task 4.11: Properties rows for the new parameters ----------

fn field_shown(h: &Harness<'_, CadApp>, label: &str) -> bool {
    h.query_by_role_and_label(Role::TextInput, label).is_some()
}

fn check_box(h: &Harness<'_, CadApp>, label: &str) -> bool {
    h.query_by_role_and_label(Role::CheckBox, label).is_some()
}

#[test]
fn rows_follow_each_new_type() {
    let mut h = harness();
    place_selected(&mut h, json!({"type": "tower", "view": "elevation", "at": CRANE_AT}));
    for label in ["Jib length (m)", "Trolley (m)", "Mast height (m)", "Base width (m)", "Counter-jib (m)", "Slabs"] {
        assert!(field_shown(&h, label), "tower: {label}");
    }
    for label in ["Axles", "Boom angle (°)", "Boom length (m)", "Width (m)", "Articulation (°)", "Pad (m)"] {
        assert!(!field_shown(&h, label), "tower: no {label}");
    }
    place_selected(&mut h, json!({"type": "mobile_tower", "view": "elevation", "at": CRANE_AT}));
    for label in ["Jib angle (°)", "Jib length (m)", "Trolley (m)", "Mast height (m)", "Pad (m)"] {
        assert!(field_shown(&h, label), "mobile tower: {label}");
    }
    assert!(!field_shown(&h, "Boom angle (°)"));
    assert!(check_box(&h, "Mats"), "mobile tower: Mats");
    place_selected(&mut h, json!({"type": "pick_and_carry", "view": "plan", "at": CRANE_AT}));
    assert!(field_shown(&h, "Articulation (°)"), "pick-and-carry: Articulation");
    assert!(!field_shown(&h, "Slew (°)"), "pick-and-carry: no Slew");
    place_selected(&mut h, json!({"type": "mini_spider", "view": "elevation", "at": CRANE_AT}));
    assert!(field_shown(&h, "Pad (m)") && check_box(&h, "Mats"), "spider: Pad and Mats");
    place_selected(&mut h, json!({"type": "crawler_lattice", "view": "elevation", "at": CRANE_AT}));
    assert!(check_box(&h, "Mats") && check_box(&h, "Carbody ballast") && field_shown(&h, "Slabs"), "crawler lattice");
    assert!(!field_shown(&h, "Superlift radius (m)"), "no superlift yet");
    place_selected(
        &mut h,
        json!({"type": "crawler_lattice", "view": "elevation", "at": CRANE_AT, "params": {"superlift": {"kind": "tray", "mastM": 20, "radiusM": 15}, "jib": {"kind": "luffing", "lengthM": 20, "offsetDeg": 20}}}),
    );
    for label in ["Superlift mast (m)", "Superlift radius (m)", "Jib length (m)", "Jib offset (°)", "Boom length (m)"] {
        assert!(field_shown(&h, label), "crawler lattice with superlift and jib: {label}");
    }
    assert!(h.query_by_label("Jib kind").is_some(), "the jib kind choice");
    for label in ["Trolley (m)", "Articulation (°)", "Counter-jib (m)", "Mast height (m)"] {
        assert!(!field_shown(&h, label), "crawler lattice: no {label}");
    }
    place_selected(
        &mut h,
        json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT, "params": {"superlift": {"kind": "tray", "mastM": 8}}}),
    );
    assert!(field_shown(&h, "Superlift mast (m)") && !field_shown(&h, "Superlift radius (m)"), "an all-terrain's guying has no radius");
    for label in ["Trolley (m)", "Articulation (°)", "Counter-jib (m)", "Mast height (m)", "Jib length (m)"] {
        assert!(!field_shown(&h, label), "all-terrain without a jib: no {label}");
    }
}

#[test]
fn typing_trolley_moves_the_hook() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "tower", "view": "elevation", "at": CRANE_AT}));
    let d0 = undo_depth(&h);
    type_into(&mut h, "Trolley (m)", "30");
    assert!((radius_m(&mut h, c) - 30.0).abs() < 1e-6, "radius {}", radius_m(&mut h, c));
    assert_eq!(undo_depth(&h), d0 + 1);
    // Beyond the jib: clamped and said.
    type_into(&mut h, "Trolley (m)", "500");
    let t = crane_params(&h, c).boom.trolley_m;
    assert!(t < crane_params(&h, c).boom.length_m, "trolley {t}");
    assert!(last_lines(&h, 3).contains("Trolley limited to"), "{}", last_lines(&h, 3));
}

#[test]
fn typing_mast_height_raises_the_jib() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "tower", "view": "elevation", "at": CRANE_AT}));
    let before = anchor(&mut h, c, "boomPivot").y;
    type_into(&mut h, "Mast height (m)", "50");
    assert!((crane_params(&h, c).chassis.mast_height_m - 50.0).abs() < 1e-9);
    assert!(anchor(&mut h, c, "boomPivot").y > before, "the jib rose");
}

#[test]
fn mats_check_box_sets_mats_and_one_undo_step() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "mini_spider", "view": "elevation", "at": CRANE_AT}));
    let (m0, d0) = (crane_params(&h, c).outriggers.mats, undo_depth(&h));
    h.get_by_role_and_label(Role::CheckBox, "Mats").click();
    steps(&mut h, 3);
    assert_eq!(crane_params(&h, c).outriggers.mats, !m0);
    assert_eq!(undo_depth(&h), d0 + 1);
    let carbody = place_selected(&mut h, json!({"type": "crawler_lattice", "view": "elevation", "at": CRANE_AT}));
    h.get_by_role_and_label(Role::CheckBox, "Carbody ballast").click();
    steps(&mut h, 3);
    assert!(crane_params(&h, carbody).counterweight.carbody);
}

// ---------- The jib-tip grip's name ----------

#[test]
fn a_jib_tip_grip_is_named_jib_tip() {
    use cadcraft_engine::doc::lift::GripId;
    use cadcraft_ui_egui::lift_ui::grips::describe;
    let mut h = harness();
    for (ty, want, angle) in [("tower", "Jib tip", false), ("mobile_tower", "Jib tip", true), ("all_terrain", "Boom tip", true)] {
        let c = place_selected(&mut h, json!({"type": ty, "view": "elevation", "at": CRANE_AT}));
        let text = describe(h.state(), c, GripId::BoomLength).unwrap_or_default();
        assert!(text.starts_with(want), "{ty}: {text}");
        // A jib that does not luff has no angle to keep.
        assert_eq!(text.contains("Shift: angle only"), angle, "{ty}: {text}");
    }
}

// ---------- Task 4.11 fix round 1 ----------

#[test]
fn typing_a_count_commits_it_and_says_when_it_is_limited() {
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let d0 = undo_depth(&h);
    type_into(&mut h, "Axles", "3");
    assert_eq!(crane_params(&h, c).chassis.axles, 3);
    assert_eq!(undo_depth(&h), d0 + 1);
    type_into(&mut h, "Axles", "99");
    let max = cadcraft_engine::doc::lift::limits(CraneType::AllTerrain).axles.max;
    assert_eq!(crane_params(&h, c).chassis.axles, max);
    assert!(last_lines(&h, 3).contains(&format!("Axles limited to {max}")), "{}", last_lines(&h, 3));
    let c = place_selected(&mut h, json!({"type": "crawler_lattice", "view": "elevation", "at": CRANE_AT}));
    let d0 = undo_depth(&h);
    type_into(&mut h, "Slabs", "10");
    assert_eq!(crane_params(&h, c).counterweight.slabs, 10);
    assert_eq!(undo_depth(&h), d0 + 1);
    type_into(&mut h, "Slabs", "99");
    let max = cadcraft_engine::doc::lift::limits(CraneType::CrawlerLattice).slabs.max;
    assert_eq!(crane_params(&h, c).counterweight.slabs, max);
    assert!(last_lines(&h, 3).contains(&format!("Slabs limited to {max}")), "{}", last_lines(&h, 3));
}

#[test]
fn the_outriggers_choice_sits_with_the_size_rows() {
    let mut h = harness();
    place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    let y = |h: &Harness<'_, CadApp>, role: Role, label: &str| h.get_by_role_and_label(role, label).rect().min.y;
    let outriggers = y(&h, Role::ComboBox, "Outriggers");
    assert!(
        outriggers > y(&h, Role::TextInput, "Pad (m)") && outriggers < y(&h, Role::Label, "Counterweight"),
        "Outriggers is not among the size rows"
    );
}

#[test]
fn a_mobile_tower_angle_grip_is_named_jib_angle() {
    use cadcraft_engine::doc::lift::GripId;
    use cadcraft_ui_egui::lift_ui::grips::describe;
    let mut h = harness();
    let c = place_selected(&mut h, json!({"type": "mobile_tower", "view": "elevation", "at": CRANE_AT}));
    let text = describe(h.state(), c, GripId::BoomAngle).unwrap_or_default();
    assert!(text.starts_with("Jib angle"), "{text}");
    let a = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    assert!(describe(h.state(), a, GripId::BoomAngle).unwrap_or_default().starts_with("Boom angle"));
}

// ---------- Agent MCP Task 2: the engineer's own dimensions in Properties ----------

/// The colours of every painted text that contains `needle`.
fn text_colours(h: &Harness<'_, CadApp>, needle: &str) -> Vec<egui::Color32> {
    fn walk(shape: &egui::Shape, needle: &str, out: &mut Vec<egui::Color32>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, needle, out)),
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                out.extend(t.galley.job.sections.iter().map(|s| s.format.color));
                out.push(t.fallback_color);
                out.extend(t.override_text_color);
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|s| walk(&s.shape, needle, &mut out));
    out
}

fn open_dimensions(h: &mut Harness<'_, CadApp>) {
    if h.query_by_role_and_label(Role::TextInput, "Boom pivot height (m)").is_none()
        && h.query_by_role_and_label(Role::TextInput, "Tail swing (m)").is_none()
    {
        h.get_by_role_and_label(Role::DisclosureTriangle, "Dimensions").click();
        steps(h, 3);
    }
}

#[test]
fn dimensions_section_lists_the_types_dims() {
    use cadcraft_engine::doc::lift::{DimField, dim_limits};
    let mut h = harness_sized(vec2(1600.0, 2400.0));
    for (t, name) in [(CraneType::AllTerrain, "all_terrain"), (CraneType::CrawlerLattice, "crawler_lattice"), (CraneType::MiniSpider, "mini_spider")]
    {
        place_selected(&mut h, json!({"type": name, "view": "elevation", "at": CRANE_AT}));
        open_dimensions(&mut h);
        let uses: Vec<DimField> = dim_limits(t).into_iter().map(|(f, _)| f).collect();
        for f in DimField::ALL {
            // A dimension with a Size row of its own (a carrier length) is edited there.
            let field = h.query_by_role_and_label(Role::TextInput, f.label()).is_some();
            if !uses.contains(&f) {
                assert!(!field, "{t:?}: {} is not used by the type", f.label());
            }
        }
        for f in [DimField::BoomPivotHeight, DimField::TailSwing] {
            assert!(h.query_by_role_and_label(Role::TextInput, f.label()).is_some(), "{t:?}: no {} row", f.label());
        }
        let outriggers = h.query_by_role_and_label(Role::TextInput, DimField::OutriggerSpreadTrans.label()).is_some();
        assert_eq!(outriggers, uses.contains(&DimField::OutriggerSpreadTrans), "{t:?}");
    }
    // Typing a dimension sets it through lift.set: one undo step, drawn as typed.
    let c = place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT}));
    open_dimensions(&mut h);
    let d0 = undo_depth(&h);
    type_into(&mut h, "Boom pivot height (m)", "3.4");
    assert_eq!(crane_params(&h, c).dims.and_then(|d| d.boom_pivot_height_m), Some(3.4));
    assert_eq!(undo_depth(&h), d0 + 1);
    let pivot = anchor(&mut h, c, "boomPivot");
    let ground = anchor(&mut h, c, "slewCentre");
    let k = cadcraft_engine::doc::lift::metres_scale(h.state().session.doc().unwrap().header.i64("INSUNITS", 0));
    assert!(((pivot.y - ground.y) / k - 3.4).abs() < 1e-6, "the pivot is drawn 3.4 m up");
}

#[test]
fn clamped_dim_is_shown_amber_with_the_reason() {
    // Tall enough that the whole Lift section is painted.
    let mut h = harness_sized(vec2(1600.0, 2400.0));
    place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT, "params": {"dims": {"boomPivotHeightM": 50}}}));
    steps(&mut h, 2);
    let reason = "outside the drawable range, drawn at";
    assert!(h.query_by_label_contains(reason).is_some(), "the reason is written, not only coloured");
    let colours = text_colours(&h, reason);
    let warn = cadcraft_ui_egui::theme::Tokens::get().warn;
    assert!(colours.contains(&warn), "in the warning colour: {colours:?}");
    // In range, no warning.
    place_selected(&mut h, json!({"type": "all_terrain", "view": "elevation", "at": CRANE_AT, "params": {"dims": {"boomPivotHeightM": 3.0}}}));
    open_dimensions(&mut h);
    assert!(h.query_by_label_contains(reason).is_none());
}

#[test]
fn a_pick_and_carry_front_or_rear_body_can_be_typed_alone() {
    let mut h = harness_sized(vec2(1600.0, 2400.0));
    let c = place_selected(&mut h, json!({"type": "pick_and_carry", "view": "elevation", "at": CRANE_AT}));
    h.get_by_role_and_label(Role::DisclosureTriangle, "Dimensions").click();
    steps(&mut h, 3);
    let rear0 = h.state_mut().session.execute("lift.inspect", &json!({"handle": c.hex()})).unwrap()["effectiveDims"]["rearBodyM"].as_f64().unwrap();
    type_into(&mut h, "Front body (m)", "3.0");
    let d = crane_params(&h, c).dims.unwrap_or_default();
    assert_eq!(d.front_body_m, Some(3.0), "{:?}", last_lines(&h, 3));
    let rear = d.rear_body_m.unwrap_or(f64::NAN);
    assert!((crane_params(&h, c).chassis.length_m - (3.0 + rear)).abs() < 1e-9, "the rear body kept what was drawn");
    assert!((rear - rear0).abs() < 1e-9, "the rear body stayed as drawn: {rear} vs {rear0}");
    type_into(&mut h, "Rear body (m)", "4.0");
    let d = crane_params(&h, c).dims.unwrap_or_default();
    assert_eq!((d.front_body_m, d.rear_body_m), (Some(3.0), Some(4.0)));
}

// ---------- Task 5: the Lift plan checks panel ----------

/// A plan whose boom passes through a tall building, and whose pose says a radius the boom does not
/// have: two warnings, each with a place.
fn plan_with_warnings() -> serde_json::Value {
    json!({
        "format": "craneye-lift-plan", "version": 1, "id": "panel-plan", "units": {"length": "m", "angle": "deg"},
        "site": {"objects": [{"id": "tower", "kind": "building", "at": [0.0, 8.0], "widthM": 8, "depthM": 8, "heightM": 60}]},
        "cranes": [{"id": "c1", "type": "allTerrain", "position": {"at": [0.0, 0.0]}}],
        "stages": [{"id": "lift", "cranes": [{"crane": "c1", "pose": {"slewDeg": 90, "boomAngleDeg": 60, "radiusM": 5.0}}]}]
    })
}

#[test]
fn plan_checks_button_is_in_lift_plan() {
    let tool = LIFT_PLAN.iter().flat_map(|(_, l, s)| l.iter().chain(s.iter())).find(|(_, id, _)| *id == "lift.plan.checks.show");
    let Some((_, id, tip)) = tool else { panic!("no Lift plan checks button") };
    assert!(cadcraft_ui_egui::menus::is_ui_command(id));
    assert!(tip.contains("Lift Plan Checks"), "{tip}");
}

#[test]
fn plan_checks_panel_lists_warnings_and_zooms_to_one() {
    let mut h = harness();
    h.state_mut().session.execute("lift.plan.draw", &json!({"plan": plan_with_warnings()})).unwrap();
    let k = cadcraft_engine::doc::lift::metres_scale(h.state().session.doc().unwrap().header.i64("INSUNITS", 0));
    // Somewhere else, so zooming to a warning is a change.
    h.state_mut().session.execute("view.set", &json!({"center": [9.0e6, 9.0e6], "height": 1000})).unwrap();
    h.state_mut().run(cadcraft_ui_egui::lift_ui::plan_checks::SHOW, json!({})).unwrap();
    steps(&mut h, 3);
    assert!(h.query_by_label("Lift plan checks").is_some(), "the panel is open");
    assert!(h.query_by_label_contains("panel-plan").is_some(), "it names the plan");
    // A row for each warning that has a place; the one about the boom and the building.
    let rows = &h.state().lift_checks.rows;
    assert!(rows.iter().any(|r| r.code == "boom_clashes_with_site_object") && rows.iter().any(|r| r.code == "radius_mismatch"), "{rows:?}");
    let at = rows.iter().find(|r| r.code == "boom_clashes_with_site_object").and_then(|r| r.at).unwrap();
    h.get_by_label_contains("passes through site object").click();
    steps(&mut h, 3);
    let view = h.state_mut().session.execute("view.get", &json!({})).unwrap();
    let c = (view["center"][0].as_f64().unwrap(), view["center"][1].as_f64().unwrap());
    assert!(
        (c.0 - at[0] * k).abs() < 1e-6 * k.max(1.0) && (c.1 - at[1] * k).abs() < 1e-6 * k.max(1.0),
        "the view is centred on {c:?}, the warning is at {at:?}"
    );
    // Opening it changed nothing in the drawing.
    assert_eq!(h.state().session.layout_space(), cadcraft_engine::doc::Space::Model);
}

#[test]
fn plan_checks_panel_without_a_plan_says_so() {
    let mut h = harness();
    h.state_mut().run(cadcraft_ui_egui::lift_ui::plan_checks::SHOW, json!({})).unwrap();
    steps(&mut h, 3);
    assert!(h.query_by_label_contains("no lift plan is drawn").is_some());
}

/// For looking at: with CADCRAFT_LIFT_SHOTS set to a folder, the panel with three warnings in the
/// light and the dark theme is rendered there. Without it nothing is rendered.
#[test]
fn plan_checks_panel_renders_in_light_and_dark() {
    let Some(dir) = std::env::var_os("CADCRAFT_LIFT_SHOTS").map(std::path::PathBuf::from) else { return };
    let mut h = harness_sized(vec2(900.0, 640.0));
    let mut plan = plan_with_warnings();
    plan["stages"][0]["cranes"][0]["loadAt"] = json!([60.0, 60.0]);
    h.state_mut().session.execute("lift.plan.draw", &json!({"plan": plan})).unwrap();
    h.state_mut().run(cadcraft_ui_egui::lift_ui::plan_checks::SHOW, json!({})).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        cadcraft_ui_egui::theme::apply(&h.ctx, theme, false);
        steps(&mut h, 4);
        h.render().unwrap().save(dir.join(format!("t5-checks-{name}.png"))).unwrap();
    }
}

// ---------- Task 6: Import Lift Plan ----------

fn harness_with(services: Services) -> Harness<'static, CadApp> {
    let app = CadApp::new(Session::new(), services);
    let mut h = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(vec2(1400.0, 900.0)).build_ui_state(
        |ui, app: &mut CadApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        app,
    );
    steps(&mut h, 3);
    h
}

fn tagged_entities(app: &CadApp) -> usize {
    let st = app.session.state().unwrap();
    std::iter::once(&st.doc.model)
        .chain(st.doc.layouts.iter().map(|l| &l.entities))
        .flat_map(|s| s.iter())
        .filter(|e| cadcraft_engine::doc::xdata_of(&e.common.xdata, "CRANEYE_PLAN").is_some())
        .count()
}

#[test]
fn import_lift_plan_is_in_the_file_menu_and_the_lift_plan_group() {
    let entry = cadcraft_ui_egui::menus::UI_COMMANDS.iter().find(|c| c.0 == "lift.plan.import").expect("no lift.plan.import UI command");
    assert_eq!(entry.2, &["File", "Import Lift Plan..."]);
    let tool = LIFT_PLAN.iter().flat_map(|(_, l, s)| l.iter().chain(s.iter())).find(|(_, id, _)| *id == "lift.plan.import");
    let Some((_, _, tip)) = tool else { panic!("no Import Lift Plan button in the Lift plan group") };
    assert!(tip.contains("Import Lift Plan"), "{tip}");
}

#[test]
fn import_with_errors_lists_them_and_draws_nothing() {
    let mut h = harness_with(Services::default());
    let before = h.state().session.state().unwrap().doc.model.len();
    let bad = br#"{"format": "craneye-lift-plan", "version": 1, "units": {"length": "m", "angle": "deg"}, "cranes": "none"}"#;
    let r = cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(h.state_mut(), "bad.json", bad).unwrap();
    assert_eq!(r["ok"], json!(false));
    steps(&mut h, 3);
    let rows = &h.state().lift_import.rows;
    assert!(rows.len() >= 2, "{rows:?}");
    assert!(rows.iter().all(|r| !r.message.is_empty()) && rows.iter().any(|r| r.pointer == "/cranes"), "{rows:?}");
    // The dialog names the file and shows each place in it.
    assert!(h.query_by_label_contains("bad.json").is_some());
    assert!(h.query_by_label("/cranes").is_some());
    // Nothing was drawn, and the drawing has no plan in it.
    assert_eq!(h.state().session.state().unwrap().doc.model.len(), before);
    assert_eq!(tagged_entities(h.state()), 0);
    assert!(h.state().session.log.iter().any(|l| l.contains("nothing was drawn")));
    // Files that are not a plan are refused in words, not drawn.
    assert!(cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(h.state_mut(), "x.json", &[0xff, 0xfe, 0x00]).is_err());
    let big = vec![b' '; cadcraft_ui_egui::lift_ui::plan_import::MAX_BYTES + 1];
    assert!(cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(h.state_mut(), "big.json", &big).is_err());
    assert_eq!(tagged_entities(h.state()), 0);
}

#[test]
fn import_draws_says_the_warnings_and_opens_the_checks_when_there_are_some() {
    let mut h = harness_with(Services::default());
    let r = cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(h.state_mut(), "plan.json", plan_with_warnings().to_string().as_bytes()).unwrap();
    assert_eq!(r["ok"], json!(true));
    steps(&mut h, 3);
    assert!(tagged_entities(h.state()) > 10);
    let said = h
        .state()
        .session
        .log
        .iter()
        .find(|l| l.starts_with("Lift plan panel-plan drawn: "))
        .cloned()
        .unwrap_or_else(|| panic!("{:?}", h.state().session.log));
    assert!(said.contains(" 2 warnings, ") && said.ends_with("Figures supplied by the engineer; not checked by Craneye."), "{said}");
    let notes = r["warnings"].as_array().unwrap().iter().filter(|c| c["kind"] == json!("sheet")).count();
    assert!(said.contains(&format!(", {notes} note")), "{said}");
    assert!(h.query_by_label("Lift plan checks").is_some(), "the checks panel opened");
    // The shipped example has no geometry warning but carries notes about its sheet (scale, a
    // second sheet): they are said, and the panel opens for them too.
    let mut h = harness_with(Services::default());
    let r = cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(
        h.state_mut(),
        "ok.json",
        include_str!("../../../liftplan/examples/example.json").as_bytes(),
    )
    .unwrap();
    assert_eq!(r["ok"], json!(true));
    steps(&mut h, 3);
    let notes = r["warnings"].as_array().unwrap().iter().filter(|c| c["kind"] == json!("sheet")).count();
    assert!(notes > 0, "the example is expected to carry sheet notes");
    assert!(
        h.state().session.log.iter().any(|l| l.contains(" drawn: 0 warnings, ") && l.contains(&format!("{notes} note"))),
        "{:?}",
        h.state().session.log
    );
    assert!(h.query_by_label("Lift plan checks").is_some(), "the panel opens for notes");
}

#[test]
fn import_routes_json_on_web_and_desktop() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static PICKS: AtomicUsize = AtomicUsize::new(0);
    // The web asks the browser for a `.json` file; the file comes back as bytes.
    let mut h = harness_with(Services {
        no_file_system: true,
        pick_plan: Some(Box::new(|| {
            PICKS.fetch_add(1, Ordering::SeqCst);
        })),
        ..Services::default()
    });
    let r = h.state_mut().run("lift.plan.import", json!({})).unwrap();
    assert_eq!(r["picking"], json!(true));
    assert_eq!(PICKS.load(Ordering::SeqCst), 1);
    // A build with no way to pick says so.
    let mut none = harness_with(Services { no_file_system: true, ..Services::default() });
    assert!(none.state_mut().run("lift.plan.import", json!({})).is_err());
    // The desktop's dialog answers with a path; the file at it is read and drawn.
    let dir = std::env::temp_dir().join(format!("craneye-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("picked-plan.json");
    std::fs::write(&path, plan_with_warnings().to_string()).unwrap();
    let answer = path.to_string_lossy().into_owned();
    let mut d = harness_with(Services { pick_open: Some(Box::new(move || Some(answer.clone()))), ..Services::default() });
    d.state_mut().run("lift.plan.import", json!({})).unwrap();
    steps(&mut d, 3);
    assert!(tagged_entities(d.state()) > 10, "the picked file was not drawn: {:?}", d.state().session.log);
    let _ = std::fs::remove_dir_all(&dir);
}

/// For looking at: with CADCRAFT_LIFT_SHOTS set to a folder, the import error dialog is rendered
/// there. Without it nothing is rendered.
#[test]
fn import_errors_dialog_renders_for_looking() {
    let Some(dir) = std::env::var_os("CADCRAFT_LIFT_SHOTS").map(std::path::PathBuf::from) else { return };
    let mut h = harness_sized(vec2(900.0, 640.0));
    let bad = br#"{"format": "craneye-lift-plan", "version": 1, "units": {"length": "m", "angle": "deg"}, "cranes": "none", "stages": [{"id": "s1", "cranes": [{"crane": "ghost", "pose": {"radiusM": -3}}]}]}"#;
    cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(h.state_mut(), "site-lift.json", bad).unwrap();
    steps(&mut h, 4);
    std::fs::create_dir_all(&dir).unwrap();
    h.render().unwrap().save(dir.join("t6-import-errors.png")).unwrap();
}

#[test]
fn a_big_file_picked_on_the_desktop_is_refused_before_it_is_read() {
    let dir = std::env::temp_dir().join(format!("craneye-import-big-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("big.json");
    std::fs::File::create(&path).unwrap().set_len(cadcraft_ui_egui::lift_ui::plan_import::MAX_BYTES as u64 + 1).unwrap();
    let answer = path.to_string_lossy().into_owned();
    let mut d = harness_with(Services { pick_open: Some(Box::new(move || Some(answer.clone()))), ..Services::default() });
    let _ = d.state_mut().run("lift.plan.import", json!({}));
    steps(&mut d, 3);
    assert_eq!(tagged_entities(d.state()), 0);
    assert!(d.state().session.log.iter().any(|l| l.contains("larger than 8 MiB")), "{:?}", d.state().session.log);
    let _ = std::fs::remove_dir_all(&dir);
}
