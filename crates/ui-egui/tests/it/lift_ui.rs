//! Craneye CAD lift tools in the Tool Sets: the Cranes, Rigging, Loads and Site groups lead the
//! Drafting tool set, each tool button starts its placement command, every group and tool has an
//! icon of its own, and the buttons are named and reachable by keyboard.

use cadcraft_engine::Session;
use cadcraft_engine::doc::lift::{CraneType, LiftKind};
use cadcraft_engine::doc::{Drawing, Handle};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::prompt::Input;
use cadcraft_ui_egui::icons::{self, Icon};
use cadcraft_ui_egui::lift_ui::tools::{LARGE_GAP, LARGE_INDENT, LARGE_SIZE, LIFT, group_icon, large_per_row};
use cadcraft_ui_egui::{CadApp, Services};
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

fn harness() -> Harness<'static, CadApp> {
    let mut session = Session::empty();
    session.open_drawing(Drawing::new_metric(), "Lift tools", None);
    session.execute("view.set", &json!({"center": [0, 0], "height": 100_000})).unwrap();
    session.settings.osmode = 0;
    let mut app = CadApp::new(session, Services::default());
    app.integrated_titlebar = true;
    app.ui.in_window_menu = false;
    app.canvas.zoom_pending = false;
    let mut h = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(vec2(1600.0, 1000.0)).build_ui_state(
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
    LIFT.iter().flat_map(|(_, large, small)| large.iter().chain(small.iter()).copied()).collect()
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
        let spec = cadcraft_engine::find_command(id).unwrap_or_else(|| panic!("{tip}: `{id}` is not a command"));
        assert!(spec.interactive.is_some(), "{tip}: `{id}` has no prompts, so its button would do nothing");
    }
}

#[test]
fn every_group_has_an_icon() {
    let mut drawings: Vec<(String, String)> = Vec::new();
    for (name, _, _) in LIFT {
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
    h.state_mut().session.input(Input::Enter).unwrap(); // the view: Elevation
    steps(&mut h, 2);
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
    // The tooltip says the jib is not drawn yet (ruling 9), and the button is enabled.
    let button = h.get_by_role_and_label(Role::Button, "Fixed fly jib (not drawn yet)");
    assert!(!button.accesskit_node().is_disabled());
    button.click();
    steps(&mut h, 3);
    assert_eq!(running(&h).as_deref(), Some("lift.jib.fixed_fly"));
    let s = &h.state().session;
    let prompt = s.running.as_ref().map(|r| r.machine.prompt(s).message);
    assert_eq!(prompt.as_deref(), Some("Select a crane"));
}
