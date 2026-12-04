//! The Lift plan checks panel: what the geometry of the last drawn lift plan says against the plan
//! and against itself (`lift.plan.checks`), one row per warning. A row with a place zooms the
//! model to it, where a small amber ring marks it. Opening the panel changes nothing in the
//! drawing, and no figure is read: the warnings are about lengths, angles and positions.

use egui::RichText;
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The UI command that opens the panel (the Lift plan group's button).
pub const SHOW: &str = "lift.plan.checks.show";
/// The dialog id.
pub const DIALOG: &str = "lift-plan-checks";

/// One warning as the panel lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub code: String,
    pub geometry: bool,
    pub pointer: String,
    pub message: String,
    /// Where it is, in site metres.
    pub at: Option<[f64; 2]>,
}

/// What the panel shows.
#[derive(Default)]
pub struct State {
    pub plan_id: String,
    pub rows: Vec<Row>,
    /// Why there are no rows to show (no plan drawn), when that is so.
    pub note: Option<String>,
    pub disclaimer: String,
}

fn rows_of(v: &Value) -> Vec<Row> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    Some(Row {
                        code: c.get("code")?.as_str()?.to_string(),
                        geometry: c.get("kind").and_then(Value::as_str) != Some("sheet"),
                        pointer: c.get("pointer").and_then(Value::as_str).unwrap_or_default().to_string(),
                        message: c.get("message")?.as_str()?.to_string(),
                        at: c.get("at").and_then(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Read the checks of the plan in the active drawing into the panel's state.
pub fn refresh(app: &mut CadApp) {
    match app.session.execute("lift.plan.checks", &json!({})) {
        Ok(v) => {
            app.lift_checks = State {
                plan_id: v["planId"].as_str().unwrap_or_default().to_string(),
                rows: rows_of(&v["checks"]),
                note: None,
                disclaimer: v["disclaimer"].as_str().unwrap_or_default().to_string(),
            };
        }
        Err(e) => app.lift_checks = State { note: Some(e.to_string()), ..State::default() },
    }
}

/// Open the panel on the plan drawn in the active drawing.
pub fn open(app: &mut CadApp) {
    refresh(app);
    app.ui.dialog = Some(DIALOG.into());
}

/// Route the UI command; `None` for any other id.
pub fn route(app: &mut CadApp, id: &str, _params: &Value) -> Option<Result<Value, String>> {
    if id != SHOW {
        return None;
    }
    open(app);
    Some(Ok(json!({ "checks": app.lift_checks.rows.len() })))
}

/// Show the model around site point `at` (metres).
fn zoom_to(app: &mut CadApp, at: [f64; 2]) {
    let k = app.session.doc().map(|d| cadcraft_engine::doc::lift::metres_scale(d.header.i64("INSUNITS", 0))).unwrap_or(1.0);
    let _ = app.run("layout.set", json!({ "name": "Model" }));
    let _ = app.run("view.set", json!({ "center": [at[0] * k, at[1] * k], "height": 60.0 * k }));
}

pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let t = Tokens::get();
    let mut zoom: Option<[f64; 2]> = None;
    let mut refresh_now = false;
    let st = &app.lift_checks;
    egui::Window::new(crate::tl!("Lift plan checks"))
        .id(egui::Id::unique("Lift plan checks"))
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(520.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            if let Some(note) = &st.note {
                ui.label(note);
            } else {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::tl!("Plan:")).color(t.text_dim));
                    ui.label(&st.plan_id);
                });
                ui.add_space(4.0);
                if st.rows.is_empty() {
                    ui.label(crate::tl!("No warnings: the plan's numbers agree with each other and with the drawing."));
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for r in &st.rows {
                        let colour = if r.geometry { t.warn } else { t.text_dim };
                        let kind = if r.geometry { crate::tl!("Warning") } else { crate::tl!("Note") };
                        let text = format!("{kind}: {}", r.message);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&r.code).color(colour).strong());
                        });
                        let resp = if r.at.is_some() {
                            let label = ui.selectable_label(false, text.clone());
                            let name = text.clone();
                            label.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.clone()));
                            label
                        } else {
                            ui.label(&text)
                        };
                        if let (true, Some(at)) = (resp.clicked(), r.at) {
                            zoom = Some(at);
                        }
                        ui.add_space(6.0);
                    }
                });
            }
            ui.add_space(6.0);
            if ui.button(crate::tl!("Refresh")).clicked() {
                refresh_now = true;
            }
            if !st.disclaimer.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&st.disclaimer).color(t.text_dim));
            }
        });
    if let Some(at) = zoom {
        zoom_to(app, at);
    }
    if refresh_now {
        refresh(app);
    }
}
