//! File ▸ Import lift plan (`lift.plan.import`, a UI command): a lift-plan file picked by hand and
//! drawn as a whole sheet.
//!
//! The steps: pick the file (the desktop's file dialog, or the browser's picker, which hands the
//! file's bytes to [`bring_in_bytes`]); read it and check it with `lift.plan.validate`; when it has
//! errors, list each with its place in the file and draw nothing; otherwise draw it with
//! `lift.plan.draw`, say how many warnings it has with the disclaimer, and open the Lift plan
//! checks panel when there are any. A person's pick is the only way a file reaches this route:
//! an agent sends the plan to `lift.plan.draw` itself.

use egui::RichText;
use serde_json::{Value, json};

use crate::theme::Tokens;
use crate::{CadApp, Pick};

/// The UI command.
pub const IMPORT: &str = "lift.plan.import";
/// The dialog that lists a refused file's errors.
pub const DIALOG: &str = "lift-plan-import-errors";
/// The most a plan file may be (bytes): a plan is a few kilobytes; this is for a wrong file.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

/// One error of a refused file.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub pointer: String,
    pub message: String,
}

/// What the error dialog shows.
#[derive(Default)]
pub struct State {
    pub name: String,
    pub rows: Vec<Row>,
}

/// Route [`IMPORT`]; `None` for any other id.
pub fn route(app: &mut CadApp, id: &str, _params: &Value) -> Option<Result<Value, String>> {
    if id != IMPORT {
        return None;
    }
    if app.services.no_file_system {
        return Some(match &app.services.pick_plan {
            Some(pick) => {
                pick();
                Ok(json!({ "picking": true }))
            }
            None => Err(format!("{IMPORT}: this build cannot pick a file")),
        });
    }
    let r = app.pick_then(Pick::Open, move |app, path| {
        // The size first: a wrong file picked from "All files" is not read into memory to be refused.
        let len = std::fs::metadata(&path).map_err(|e| format!("{path}: {e}"))?.len();
        if len > MAX_BYTES as u64 {
            let e = too_large(&path);
            app.session.echo(e.clone());
            return Err(e);
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(std::fs::File::open(&path).map_err(|e| format!("{path}: {e}"))?, MAX_BYTES as u64 + 1),
            &mut bytes,
        )
        .map_err(|e| format!("{path}: {e}"))?;
        let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(path);
        bring_in_bytes(app, &name, &bytes)
    });
    Some(r.unwrap_or_else(|| Err(format!("{IMPORT}: this build has no file dialog"))))
}

/// Read, check and draw the lift-plan file `name` with these `bytes`.
pub fn bring_in_bytes(app: &mut CadApp, name: &str, bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > MAX_BYTES {
        let e = too_large(name);
        app.session.echo(e.clone());
        return Err(e);
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        let e = format!("{name} is not a text file: a lift plan is JSON, saved as UTF-8");
        app.session.echo(e.clone());
        return Err(e);
    };
    let checked = app.run("lift.plan.validate", json!({ "text": text })).map_err(|e| e.to_string())?;
    if checked["ok"] != json!(true) {
        let rows = rows_of(&checked["errors"]);
        app.session.echo(format!("Lift plan {name}: {} problem{}; nothing was drawn.", rows.len(), if rows.len() == 1 { "" } else { "s" }));
        app.lift_import = State { name: name.to_string(), rows };
        app.ui.dialog = Some(DIALOG.into());
        return Ok(checked);
    }
    let drawn = app.run("lift.plan.draw", json!({ "text": text })).map_err(|e| e.to_string())?;
    if drawn["ok"] == json!(false) {
        // Passed the check and still refused (the draw's own limits): the same dialog.
        let rows = rows_of(&drawn["errors"]);
        app.session.echo(format!("Lift plan {name}: {} problem{}; nothing was drawn.", rows.len(), if rows.len() == 1 { "" } else { "s" }));
        app.lift_import = State { name: name.to_string(), rows };
        app.ui.dialog = Some(DIALOG.into());
        return Ok(drawn);
    }
    let id = drawn["planId"].as_str().unwrap_or_default().to_string();
    // Every notice counts: warnings about the geometry, and notes about the sheet (its scale, its
    // second sheet, text cut short), which a person must see too.
    let notices = drawn["warnings"].as_array().map(Vec::as_slice).unwrap_or_default();
    let notes = notices.iter().filter(|c| c["kind"] == json!("sheet")).count();
    let warnings = notices.len() - notes;
    let plural = |n: usize, one: &str, many: &str| if n == 1 { one.to_string() } else { many.to_string() };
    app.session.echo(format!(
        "Lift plan {id} drawn: {warnings} {}, {notes} {}. {}",
        plural(warnings, "warning", "warnings"),
        plural(notes, "note", "notes"),
        drawn["disclaimer"].as_str().unwrap_or_default()
    ));
    if !notices.is_empty() {
        crate::lift_ui::plan_checks::open(app);
    }
    Ok(drawn)
}

/// What a file larger than [`MAX_BYTES`] is told.
pub fn too_large(name: &str) -> String {
    format!("{name} is larger than {} MiB, which no lift plan is", MAX_BYTES / 1024 / 1024)
}

fn rows_of(v: &Value) -> Vec<Row> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|e| Row {
                    pointer: e["pointer"].as_str().unwrap_or_default().to_string(),
                    message: e["message"].as_str().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The dialog: each problem with its place in the file.
pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let t = Tokens::get();
    let st = &app.lift_import;
    egui::Window::new(crate::tl!("Lift plan not drawn"))
        .id(egui::Id::unique("Lift plan not drawn"))
        .open(open)
        .collapsible(false)
        .resizable(true)
        .default_width(560.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.label(format!("{}: {}", st.name, crate::tl!("the file has problems, so nothing was drawn.")));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for r in &st.rows {
                    ui.label(RichText::new(if r.pointer.is_empty() { "/" } else { r.pointer.as_str() }).color(t.text_dim).monospace());
                    ui.label(&r.message);
                    ui.add_space(6.0);
                }
            });
        });
}
