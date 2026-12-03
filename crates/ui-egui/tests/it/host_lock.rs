//! Craneye CAD: while the host locks the window (sign-in panel up), typed commands, shortcuts,
//! control requests and file opens do nothing to the drawings; autosave and the drawings stay.

use std::path::PathBuf;

use cadcraft_engine::Session;
use cadcraft_ui_egui::control::ControlRequest;
use cadcraft_ui_egui::{CadApp, Services};
use egui_kittest::Harness;
use serde_json::json;

fn harness(locked: bool) -> Harness<'static, CadApp> {
    let mut a = CadApp::new(Session::empty(), Services::default());
    a.run("new", json!({})).unwrap();
    a.ui.start_tab = false;
    a.set_input_locked(locked);
    let mut h =
        Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(egui::vec2(1200.0, 800.0)).build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            a,
        );
    h.run_steps(3);
    h
}

fn entities(app: &CadApp) -> usize {
    app.session.doc().map_or(0, |d| d.model.handles().len())
}

/// Types a LINE at the command line and presses Cmd+S, as a person at the keyboard would.
fn type_line_and_save(h: &mut Harness<'static, CadApp>) {
    h.event(egui::Event::Text("line 0,0 100,100".into()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    h.run_steps(3);
}

#[test]
fn typed_commands_and_shortcuts_do_nothing_while_locked() {
    // The same keys draw a line when the window is not locked (the test's input reaches the app).
    let mut open = harness(false);
    type_line_and_save(&mut open);
    assert!(entities(open.state()) > 0, "the unlocked window took the typed LINE");

    let mut h = harness(true);
    let before = entities(h.state());
    type_line_and_save(&mut h);
    let app = h.state();
    assert_eq!(entities(app), before, "a typed LINE drew while locked");
    assert!(!app.session.state().unwrap().is_dirty(), "the drawing changed while locked");
    assert!(app.session.running.is_none(), "a command started while locked");
    assert!(app.ui.dialog.is_none(), "Cmd+S opened a dialog while locked");
}

#[test]
fn control_requests_are_refused_and_file_opens_wait_while_locked() {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut a = CadApp::new(Session::empty(), Services::default()).with_control(rx);
    a.run("new", json!({})).unwrap();
    a.set_input_locked(true);
    let (req, reply) = ControlRequest::new("cmdline.input", json!({ "text": "line 0,0 5,5\n" }));
    tx.send(req).unwrap();
    let ctx = egui::Context::default();
    a.logic(&ctx);
    let answer = reply.try_reply().expect("the request was answered");
    assert_eq!(answer["ok"], false, "{answer}");
    assert_eq!(entities(&a), 0, "the control request drew while locked");

    let docs = a.session.docs.len();
    let missing = PathBuf::from("/nonexistent/craneye-lock-test.dxf");
    a.open_path(&missing);
    assert_eq!(a.session.docs.len(), docs, "a file opened while locked");
    assert_eq!(a.locked_opens(), vec![missing.clone()], "the open waits for the unlock");
    a.set_input_locked(false);
    assert!(a.locked_opens().is_empty(), "the waiting open was handed on at unlock");
}

#[test]
fn commands_are_refused_while_locked_except_about_and_the_quit_prompts_save() {
    use cadcraft_ui_egui::host_lock::LOCKED;
    let mut a = CadApp::new(Session::empty(), Services::default());
    a.run("new", json!({})).unwrap();
    a.session.execute("line", &json!({ "points": [[0, 0], [1, 1]] })).unwrap(); // unsaved
    a.set_input_locked(true);

    let before = entities(&a);
    assert_eq!(a.run("line", json!({ "points": [[0, 0], [2, 2]] })).err().as_deref(), Some(LOCKED), "run drew while locked");
    a.start("circle");
    assert!(a.session.running.is_none(), "start began a command while locked");
    assert_eq!(entities(&a), before);
    assert!(a.run("ui.dialog.about", json!({})).is_ok(), "About stays reachable");
    assert_eq!(a.run("document.switch", json!({ "index": 0 })).err().as_deref(), Some(LOCKED));

    // Quit from the lock panel: the unsaved-changes question's Save goes through `run` (qsave,
    // bsave, document.switch), so its commands still run while that question is open.
    assert!(a.request_quit(), "the quit waits for the question");
    assert!(a.run("document.switch", json!({ "index": 0 })).is_ok(), "the quit question's commands were refused");
    // Only those: anything else is still refused while the question is open.
    assert_eq!(a.run("line", json!({ "points": [[0, 0], [3, 3]] })).err().as_deref(), Some(LOCKED), "a drawing command ran during the quit");
    a.start("circle");
    assert!(a.session.running.is_none(), "start began a command during the quit");
    assert_eq!(entities(&a), before);
}
