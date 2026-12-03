//! Craneye CAD defaults the interface keeps: new drawings are metric (MEASUREINIT 1), including
//! for a profile saved before that default, while a choice of imperial made since is kept.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services};
use serde_json::{Value, json};

fn app() -> CadApp {
    CadApp::new(Session::empty(), Services::default())
}

fn insunits(app: &mut CadApp) -> Value {
    app.session.execute("getvar", &json!({ "name": "INSUNITS" })).unwrap()["value"].clone()
}

#[test]
fn new_from_the_interface_is_metric() {
    let mut a = app();
    a.start("new");
    assert_eq!(a.session.docs.len(), 1, "no drawing was made");
    assert_eq!(insunits(&mut a), json!(4), "a new drawing is in millimetres");
}

#[test]
fn a_profile_from_before_the_metric_default_keeps_new_drawings_metric() {
    // Saved by a build whose default was imperial: MEASUREINIT 0 nobody chose, no Craneye mark.
    let mut old: Value = serde_json::from_str(&app().profile_json()).unwrap();
    old["sysvars"]["MEASUREINIT"] = json!(0);
    old.as_object_mut().unwrap().remove("craneyeUnits");
    let mut b = app();
    b.load_profile(&old.to_string());
    assert!(b.session.settings.measureinit, "an old profile turned new drawings imperial");
    // The rest of that profile is still restored.
    old["sysvars"]["PICKBOX"] = json!(9);
    let mut c = app();
    c.load_profile(&old.to_string());
    assert!((c.session.settings.pickbox - 9.0).abs() < 1e-9);
}

#[test]
fn imperial_chosen_since_is_kept() {
    let mut a = app();
    a.session.execute("options", &json!({ "MEASUREINIT": 0 })).unwrap();
    let mut b = app();
    b.load_profile(&a.profile_json());
    assert!(!b.session.settings.measureinit, "the user's choice of imperial was lost");
    b.start("new");
    assert_eq!(insunits(&mut b), json!(1));
}

/// The rectangles of the floating windows shown, a few frames after opening `dialog` in an app
/// with a drawing, in a 1200×800 window; and the screen.
fn windows_after(dialog: &str) -> (Vec<egui::Rect>, egui::Rect) {
    let mut a = app();
    a.run("new", json!({})).unwrap();
    a.ui.start_tab = false;
    a.ui.dialog = Some(dialog.into());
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
    h.run_steps(4);
    let ctx = h.ctx.clone();
    let rects = ctx
        .memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle && m.areas().is_visible(l)).filter_map(|l| m.area_rect(l.id)).collect());
    (rects, ctx.content_rect())
}

#[test]
fn a_dialog_opens_centred_below_the_title_bar() {
    let (rects, screen) = windows_after("units");
    assert_eq!(rects.len(), 1, "one floating window: {rects:?}");
    let r = rects[0];
    // egui's own place for it was 16 px from the top left, over the title bar and toolbar.
    assert!(r.top() > screen.top() + 48.0, "{r:?} covers the title bar");
    assert!((r.center().x - screen.center().x).abs() < screen.width() * 0.15, "{r:?} is not centred in {screen:?}");
    assert!((r.center().y - screen.center().y).abs() < screen.height() * 0.2, "{r:?} is not centred in {screen:?}");
}

#[test]
fn the_units_drop_downs_have_names_of_their_own() {
    use egui_kittest::kittest::Queryable;
    let mut a = app();
    a.run("new", json!({})).unwrap();
    a.ui.start_tab = false;
    a.ui.dialog = Some("units".into());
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
    h.run_steps(4);
    for name in ["Type (length)", "Precision (length)", "Type (angle)", "Precision (angle)", "Units to scale inserted content"] {
        let combo = egui_kittest::kittest::By::new().label(name).role(egui::accesskit::Role::ComboBox);
        assert_eq!(h.query_all(combo).count(), 1, "{name}: one drop-down, and only one, has this name");
    }
}

/// The About window shows only what CADCraft is (name, version, description, the credit line
/// the licence requires, the licence): no Contributors or Models tab (owner's request).
#[test]
fn the_about_window_has_no_contributors_or_models_tab() {
    use egui_kittest::kittest::Queryable;
    let mut a = app();
    a.run("new", json!({})).unwrap();
    a.ui.start_tab = false;
    a.ui.dialog = Some("about".into());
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
    h.run_steps(4);
    assert!(h.query_by_label_contains("MIT OR Apache-2.0").is_some(), "the About content is not shown");
    for tab in ["Contributors", "Models"] {
        assert!(h.query_by_label(tab).is_none(), "the About window still offers {tab}");
    }
}

/// The text painted in one frame on `ctx`, with where each piece sits.
fn frame_text(app: &mut CadApp, ctx: &egui::Context) -> Vec<(String, egui::Pos2)> {
    fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(s) => out.push((s.galley.text().to_string(), s.pos)),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| {
        app.logic(ui.ctx());
        app.ui(ui);
    });
    output.textures_delta.clear();
    let mut out = Vec::new();
    for s in &output.shapes {
        collect(&s.shape, &mut out);
    }
    out
}

/// The web shows the first frame until the next input: if that frame were laid out with other fonts
/// than the next, the first click would be resolved against widgets that then move (a lost click,
/// or a tool other than the one under the pointer). The first frame is laid out as the next one.
#[test]
fn the_first_frame_is_laid_out_as_the_next() {
    let ctx = egui::Context::default();
    cadcraft_ui_egui::framework::install_headless(&ctx);
    let mut a = CadApp::new(Session::new(), Services::default());
    let first = frame_text(&mut a, &ctx);
    let second = frame_text(&mut a, &ctx);
    let moved: Vec<_> = first.iter().zip(&second).filter(|(a, b)| a != b).take(5).collect();
    assert!(first.len() == second.len() && moved.is_empty(), "the second frame moved text: {} -> {} pieces, {moved:?}", first.len(), second.len());
}
