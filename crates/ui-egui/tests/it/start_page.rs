//! The Start page (Craneye CAD): New blank drawing, Open and the recent files, each reachable by
//! name; the sample drawing is left to the Help menu.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services};
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn harness(a: CadApp) -> egui_kittest::Harness<'static, CadApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_context_setup(cadcraft_ui_egui::framework::install_headless)
        .with_size(egui::vec2(1200.0, 800.0))
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            a,
        );
    h.run_steps(3);
    h
}

#[test]
fn start_page_offers_new_blank_open_and_recent() {
    let mut a = CadApp::new(Session::empty(), Services::default());
    a.ui.recent_files = vec!["/tmp/a/one.dxf".into(), "/tmp/b/two.dxf".into()];
    let mut h = harness(a);
    for name in ["New blank drawing", "Open...", "one.dxf", "two.dxf"] {
        let found = egui_kittest::kittest::By::new().label_contains(name).role(egui::accesskit::Role::Button);
        assert_eq!(h.query_all(found).count(), 1, "{name}: one button with this name on the Start page");
    }
    assert!(h.query_by_label_contains("Open sample drawing").is_none(), "the sample drawing left the Start page");

    h.get_by_label("New blank drawing").click();
    h.run_steps(3);
    let app = h.state_mut();
    assert_eq!(app.session.docs.len(), 1, "one new drawing is open");
    let units = app.session.execute("getvar", &json!({ "name": "INSUNITS" })).unwrap()["value"].clone();
    assert_eq!(units, json!(4), "the new drawing is metric (millimetres)");
    assert!(!app.ui.start_tab, "the Start page gave way to the drawing");
}
