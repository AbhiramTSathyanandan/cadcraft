//! `lift.plan.validate` and `lift.plan.draw`: a Craneye lift-plan file checked, or drawn as a
//! whole sheet in one command and one undo step.
//!
//! The file is the engineer's (`cadcraft_liftplan`): its figures are drawn as typed and never
//! computed with. The sheet is built only from the registered lift commands, run inside this one
//! (`lift.place`, `lift.set`, `lift.radius`, `lift.rig`, `lift.attach`, `lift.zone`, `lift.dim`,
//! `lift.titleblock`, `text`), so it is drawn exactly as a person would draw it by hand, and a
//! failure anywhere puts the drawing back as it was.

mod checks;
mod draw;
mod export;
mod read;
mod sheet;
pub(crate) mod store;
mod table;

use cadcraft_liftplan::{DISCLAIMER, LiftPlan, Problem};
use serde_json::{Value, json};

use super::{CommandSpec, bad};
use crate::{Result, Session};

const VALIDATE: &str = "lift.plan.validate";
const DRAW: &str = "lift.plan.draw";
const CHECKS: &str = "lift.plan.checks";
pub(super) const READ: &str = "lift.plan.read";
pub(super) const EXPORT: &str = "lift.plan.export";

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(VALIDATE, "Validate Lift Plan", run_validate)
            .params(
                "{plan: a Craneye lift plan as an object | text: the same plan as JSON text | path: a lift-plan file in a folder the agent \
                 may read} → {ok, errors: [{code, pointer, message}], warnings, summary: {cranes, loads, stages}, disclaimer}. Checks the plan without drawing anything: \
                 every error, each with the JSON pointer of its place in the plan",
            )
            .noundo(),
        CommandSpec::new(CHECKS, "Lift Plan Checks", run_checks)
            .params(
                "{planId?: the plan's id (the only plan drawn when left out)} → {planId, checks: [{code, kind: geometry|sheet, severity, \
                 pointer, crane?, stage?, at?: [x, y] site metres, message, stated?, drawn?}], disclaimer}. The notices of the plan's last \
                 draw, kept in the drawing: what the geometry says against the plan and against itself, and how the sheet shows it. \
                 Nothing is changed; no figure is read",
            )
            .noundo(),
        CommandSpec::new(READ, "Read Lift Plan", read::run)
            .params(
                "{planId?: the plan's id (the only plan drawn when left out)} → {planId, plan: the lift-plan JSON as it was drawn, \
                 drawn: {craneId: {stageId: {slewDeg, boomAngleDeg, radiusM, hookHeightM, effectiveDims}}}, changedSinceDraw: [{pointer, \
                 stated, drawing}], editedByHand: [{handle, role, pointer}], disclaimer}. Reads the plan back out of the drawing and what the \
                 drawing has now. changedSinceDraw lists the pose numbers a person changed by hand after the draw (a boom dragged); \
                 the plan kept in the drawing is never rewritten by reading it",
            )
            .noundo(),
        CommandSpec::new(EXPORT, "Export Lift Plan", export::run)
            .params(
                "{planId?, formats?: [\"pdf\", \"dxf\"] (both when left out), name: the name of the output without a folder or extension, \
                 folder?: where to write them (else the output comes back as base64 `bytes`), overwrite?: true to replace an existing output} \
                 → {files: [{format, sheet?, path | name + bytes: base64}]}. The sheet as PDF (the data sheet as a second PDF when there is \
                 one) and the drawing as DXF; the open drawing keeps its own name. Refuses to replace an existing output unless overwrite is true, and a failed export takes away the files it made",
            )
            .noundo(),
        CommandSpec::new(DRAW, "Draw Lift Plan", run_draw).params(
            "{plan: a Craneye lift plan as an object | text: the same plan as JSON text | path: a lift-plan file in a folder the agent may \
             read, replace?: true (default) | false} → {ok, \
             planId, layout, handles: {cranes: {craneId: {stageId: {elevation, plan}}}, loads, rigging, site, zones, dims, \
             titleBlock}, warnings, overwritten, disclaimer} or {ok: false, errors}. Draws the whole sheet in one undo step: each \
             crane in plan at its site position and in elevation once per stage, loads and rigging on the hooks, site objects, zones, \
             dimensions and the title block. Drawing the same plan id again replaces what it drew before (overwritten lists what \
             had been changed by hand); anything else in the drawing is left alone. The tab the user is on stays the current one. An invalid plan draws nothing",
        ),
    ]
}

/// The most a lift-plan file read from a path may be, bytes: a plan is a few kilobytes.
#[cfg(not(target_arch = "wasm32"))]
const MAX_PLAN_BYTES: u64 = 8 * 1024 * 1024;

/// The lift-plan file at `path`, read under the automation folders (when there are any): its size
/// is looked at before it is read.
#[cfg(not(target_arch = "wasm32"))]
fn read_path(cmd: &str, path: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    crate::file_access::check_read(path).map_err(|e| bad(cmd, e))?;
    // A plain file, looked at before it is opened: opening a pipe (FIFO) would wait for a writer
    // and hold the window, and a device (`/dev/zero`) never ends.
    let plain = |m: std::io::Result<std::fs::Metadata>| {
        m.map_err(|e| bad(cmd, format!("{path}: {e}")))
            .and_then(|m| if m.is_file() { Ok(m) } else { Err(bad(cmd, format!("{path} is not a plain file"))) })
    };
    plain(std::fs::metadata(path))?;
    let f = std::fs::File::open(path).map_err(|e| bad(cmd, format!("{path}: {e}")))?;
    let len = plain(f.metadata())?.len();
    if len > MAX_PLAN_BYTES {
        return Err(bad(cmd, format!("{path} is larger than {} MiB, which no lift plan is", MAX_PLAN_BYTES / 1024 / 1024)));
    }
    let mut bytes = Vec::new();
    f.take(MAX_PLAN_BYTES + 1).read_to_end(&mut bytes).map_err(|e| bad(cmd, format!("{path}: {e}")))?;
    Ok(bytes)
}

#[cfg(target_arch = "wasm32")]
fn read_path(cmd: &str, _path: &str) -> Result<Vec<u8>> {
    Err(bad(cmd, "this build has no files to read a path from: give the plan as `plan` or `text`"))
}

/// The file the request carries: `plan` (an object), `text` (JSON text) or `path` (a file), read
/// and checked.
fn read(cmd: &str, p: &Value) -> Result<std::result::Result<LiftPlan, Vec<Problem>>> {
    let given = ["plan", "text", "path"].iter().filter(|k| p.get(**k).is_some_and(|v| !v.is_null())).count();
    if given > 1 {
        return Err(bad(cmd, "give the file once: `plan` (an object), `text` (JSON text) or `path`, not more than one"));
    }
    let bytes = match (p.get("plan"), p.get("text"), p.get("path")) {
        (Some(plan), _, _) if !plan.is_null() => serde_json::to_vec(plan).map_err(|e| bad(cmd, format!("`plan` could not be read: {e}")))?,
        (_, Some(Value::String(t)), _) => t.clone().into_bytes(),
        (_, Some(t), _) if !t.is_null() => return Err(bad(cmd, "`text` must be the lift-plan file as JSON text")),
        (_, _, Some(Value::String(path))) => read_path(cmd, path)?,
        (_, _, Some(v)) if !v.is_null() => return Err(bad(cmd, "`path` must be the path of a lift-plan file")),
        _ => return Err(bad(cmd, "`plan` (the lift-plan file as an object), `text` (as JSON text) or `path` is required")),
    };
    Ok(cadcraft_liftplan::parse(&bytes))
}

fn refused(errors: &[Problem]) -> Value {
    json!({ "ok": false, "errors": errors, "warnings": [], "disclaimer": DISCLAIMER })
}

/// The plan the request names, or the only one drawn.
/// Whether `name` is a plain name for `lift.plan.export`'s outputs.
pub(crate) fn export_name_ok(name: &str) -> bool {
    export::name_ok(name.trim())
}

pub(super) fn plan_id_arg(cmd: &str, s: &Session, p: &Value) -> Result<String> {
    let ids = store::plan_ids(s.doc()?);
    match p.get("planId") {
        None | Some(Value::Null) => match ids.len() {
            1 => Ok(ids.into_iter().next().unwrap_or_default()),
            0 => Err(bad(cmd, "no lift plan is drawn in this drawing")),
            _ => Err(bad(cmd, format!("several lift plans are drawn here ({}); give `planId`", ids.into_iter().collect::<Vec<_>>().join(", ")))),
        },
        Some(Value::String(id)) if ids.contains(id) => Ok(id.clone()),
        Some(Value::String(id)) => Err(bad(cmd, format!("no lift plan \"{}\" is drawn here", id.chars().take(60).collect::<String>()))),
        Some(_) => Err(bad(cmd, "`planId` must be a plan's id")),
    }
}

fn run_checks(s: &mut Session, p: &Value) -> Result<Value> {
    let id = plan_id_arg(CHECKS, s, p)?;
    let text =
        store::stored(s.doc()?, &id, store::CHECKS).ok_or_else(|| bad(CHECKS, format!("no checks are kept for plan \"{id}\"; draw it again")))?;
    let checks: Value = serde_json::from_str(&text).map_err(|e| bad(CHECKS, format!("the kept checks could not be read: {e}")))?;
    Ok(json!({ "ok": true, "planId": id, "checks": checks, "disclaimer": DISCLAIMER }))
}

fn run_validate(_s: &mut Session, p: &Value) -> Result<Value> {
    Ok(match read(VALIDATE, p)? {
        Err(errors) => refused(&errors),
        Ok(plan) => json!({
            "ok": true,
            "errors": [],
            "warnings": [],
            "summary": { "cranes": plan.cranes.len(), "loads": plan.loads.len(), "stages": plan.stages.len() },
            "disclaimer": DISCLAIMER,
        }),
    })
}

fn run_draw(s: &mut Session, p: &Value) -> Result<Value> {
    let replace = match p.get("replace") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad(DRAW, "`replace` must be true or false")),
    };
    let plan = match read(DRAW, p)? {
        Err(errors) => return Ok(refused(&errors)),
        Ok(plan) => plan,
    };
    let text = serde_json::to_string(&plan).map_err(|e| bad(DRAW, format!("the plan could not be kept: {e}")))?;
    let saved = s.state()?.doc.clone();
    // The tab the user is on: drawing a plan works on the sheet, and puts the user back.
    let space = s.layout_space();
    let result = draw::draw(s, &plan, &text, replace, &saved);
    if result.is_err() {
        s.state_mut()?.doc = saved;
    }
    back_to(s, &space);
    match result {
        Ok(v) => Ok(v),
        Err(problem) => Ok(refused(&[problem])),
    }
}

/// Switches back to the tab `space` when the drawing is on another and still has it.
fn back_to(s: &mut Session, space: &cadcraft_doc::Space) {
    if s.layout_space() == *space {
        return;
    }
    let name = match space {
        cadcraft_doc::Space::Model => "Model".to_string(),
        cadcraft_doc::Space::Paper(n) => n.clone(),
    };
    if let Some(c) = crate::cmd::find_command("layout.set") {
        let _ = (c.run)(s, &json!({ "name": name }));
    }
}
