//! What a coding agent's request may do, in this order (Craneye's own file):
//!
//! 1. the app is locked: refused, `state: "not-run"` (for every source, see [`locked_reply`]);
//! 2. the agent switch is off: refused;
//! 3. the method is not on the list an agent may use (no UI input, no `ui.set`, no menus, no quit),
//!    or it names a command an agent may not run (the UI commands, anything that changes the
//!    agent's own permissions or signs out, anything that runs LISP or a script, the dialogs);
//! 4. read-only: only commands that change nothing, no file written;
//! 5. a UNDO group the person opened is still open: refused;
//! 6. files: on the web nothing is reached by path (the browser tab's agent policy is the only
//!    confinement there is, so every command that takes a path is refused, by any route: execute,
//!    command line or script, by id, alias, underscore form or any line break); on the desktop the
//!    request runs inside the folders the person chose and a request that needs files with none
//!    chosen is refused;
//! 7. ask before saving: a request that writes a file waits for the person's answer;
//! 8. the request is one undo step labelled "Agent: <tool or command>", also when it fails (then
//!    nothing is left and there is no step);
//! 9. it is entered in the activity log.
//!
//! A refusal is a reply with `state: "not-run"`: the request did nothing and can be sent again.

use std::sync::Arc;

use cadcraft_engine::file_access::commands as classes;
use cadcraft_engine::file_access::{Access, AutomationRoots, confine};
use serde_json::{Value, json};

use super::activity::Entry;
use crate::CadApp;
use crate::control::{self, ControlRequest, Outcome};

/// What a locked app answers (the host's own lock says the same).
pub const LOCKED: &str = "Craneye CAD is locked until someone signs in.";
pub const SWITCHED_OFF: &str = "Agent access is switched off in Craneye CAD";
pub const NOT_AVAILABLE: &str = "not available to a coding agent";
pub const OPEN_GROUP: &str = "finish the open UNDO group in Craneye CAD first";
pub const NO_FOLDERS: &str = "Choose a folder for the agent in Connect a coding agent";
pub const WEB_NO_FILES: &str = "this copy of Craneye CAD runs in a browser tab, where a coding agent cannot reach files by path";
pub const READ_ONLY: &str = "Craneye CAD is set to read-only for the coding agent";

/// The methods a coding agent may call.
pub const ALLOWED: &[&str] = &[
    "cmdline.input",
    "cmdline.script",
    "cmdline.key",
    "cmdline.state",
    "engine.execute",
    "engine.commands",
    "drawing.inspect",
    "ui.inspect",
    "ui.screenshot",
    "ui.render",
    "app.open",
    "app.save",
    "agent.hello",
    "agent.state",
    "ping",
    "control.methods",
];

/// Answered whatever the agent switch says, so a launcher can tell the person why it is refused.
const EXEMPT: &[&str] = &["agent.hello", "agent.state", "ping", "control.methods"];

/// Methods that change nothing, allowed in read-only mode.
const READS: &[&str] = &[
    "cmdline.state",
    "engine.commands",
    "drawing.inspect",
    "ui.inspect",
    "ui.screenshot",
    "ui.render",
    "agent.hello",
    "agent.state",
    "ping",
    "control.methods",
    "cmdline.key",
    "app.open",
];

/// Commands no agent may run, whatever they are asked: they run LISP or scripts that load files
/// from disk, open the settings, or change what a typed name means.
pub const ALWAYS_REFUSED: &[&str] = &["script", "lisp", "appload", "options", "aliasedit", "reinit"];

/// Words in a command id that mean it touches the agent's permissions or the sign-in.
const POWER_WORDS: &[&str] = &["agent", "signout", "sign-out", "signin", "sign-in", "account", "permission", "options"];

/// File commands that only read what they are given; every other command of the file class writes.
const READERS: &[&str] = &[
    "open",
    "import",
    "insert",
    "minsert",
    "attach",
    "image",
    "imageattach",
    "xattach",
    "pdfimport",
    "blocklibimport",
    "whohas",
    "-xref",
    "xref",
    "xopen",
];

/// A reply that says the request did nothing and can be sent again.
pub fn not_run(why: impl Into<String>) -> Value {
    json!({"ok": false, "error": why.into(), "state": "not-run"})
}

/// The answer a locked app gives every request, whoever sent it.
pub fn locked_reply(app: &CadApp) -> Option<Value> {
    app.agent.locked.then(|| not_run(LOCKED))
}

/// What a request will do, found before it runs.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// The method, as the log shows it.
    pub tool: String,
    /// The command it runs, when it runs one.
    pub command: Option<String>,
    /// The undo step's label.
    pub label: String,
    /// Whether it touches files (and so needs the agent's folders).
    pub files: bool,
    /// Whether it changes the drawing (undoable commands, typed lines).
    pub changes: bool,
    /// Whether it writes a file, and which.
    pub write: Option<Write>,
    /// Paths the request gives that the folders must hold, with how they are used.
    pub paths: Vec<(String, Access)>,
}

/// A file a request would write, for the question asked first.
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    pub name: String,
    pub folder: String,
}

/// Whether `id` is of the file class and writes (every file command but the readers).
pub fn is_writer(id: &str) -> bool {
    classes::FILES.contains(&id) && !READERS.contains(&id)
}

/// How a name reaches a command: by `engine.execute`, or typed in a line or script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Execute,
    Text,
}

/// The spellings a typed name can take: as typed, without the marks that stand before a command
/// (`_OPEN`, `'OPEN`, `.OPEN`), and as the Latin keys of a Greek-layout name.
fn spellings(name: &str) -> Vec<String> {
    let lower = name.trim().to_lowercase();
    let bare = lower.trim_start_matches(['_', '.', '\'']).to_string();
    let mut v = vec![lower, bare.clone(), bare.trim_start_matches('-').to_string()];
    if let Some(latin) = cadcraft_engine::keyboard::latin_keys(&bare) {
        v.push(latin);
    }
    v.retain(|s| !s.is_empty());
    v.dedup();
    v
}

/// Why command `id` (already resolved) may not be run by an agent this way; `None` when it may.
pub fn id_refusal(id: &str, via: Via, web: bool) -> Option<String> {
    let power = POWER_WORDS.iter().any(|w| id.contains(w));
    if id.starts_with("ui.")
        || crate::menus::is_ui_command(id)
        || power
        || ALWAYS_REFUSED.contains(&id)
        || classes::REFUSED.iter().any(|(c, _)| *c == id)
    {
        return Some(format!("{id} is {NOT_AVAILABLE}"));
    }
    if classes::FILES.contains(&id) {
        if web {
            return Some(format!("{id}: {WEB_NO_FILES}"));
        }
        if via == Via::Text {
            return Some(format!(
                "{id} reads or writes files: a coding agent runs it with engine.execute, app.open or app.save, which keep to the chosen folders"
            ));
        }
    }
    None
}

/// Why the name (or alias, however spelled) `name` may not be run by an agent this way.
pub fn name_refusal(name: &str, via: Via, web: bool) -> Option<String> {
    for s in spellings(name) {
        let mut ids = vec![s.clone(), cadcraft_engine::cmd::resolve_alias(&s)];
        ids.extend(cadcraft_engine::cmd::file::user_alias_command(&s));
        for id in ids {
            if let Some(why) = id_refusal(&id, via, web) {
                return Some(why);
            }
        }
    }
    None
}

/// Why typed text (a line or a script) may not be run by an agent. Every word of it is looked at,
/// not just the first: in a script the words after a finished command are commands again, and a
/// line break is any of `\n`, `\r`, or a semicolon. A word that begins a LISP form is refused too.
pub fn text_refusal(text: &str, web: bool) -> Option<String> {
    for word in text.split(|c: char| c.is_whitespace() || c == ';' || c == '\u{0085}' || c == '\u{2028}' || c == '\u{2029}') {
        if word.starts_with('(') || (word.starts_with('!') && word.len() > 1 && word.contains('(')) {
            return Some(format!("LISP is {NOT_AVAILABLE}"));
        }
        if word.is_empty() {
            continue;
        }
        if let Some(why) = name_refusal(word, Via::Text, web) {
            return Some(why);
        }
    }
    None
}

fn path_param(p: &Value) -> Option<String> {
    p.get("path").and_then(Value::as_str).map(str::to_string)
}

fn split_path(path: &str) -> Write {
    let p = std::path::Path::new(path);
    Write {
        name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string()),
        folder: p.parent().map(|f| f.display().to_string()).filter(|f| !f.is_empty()).unwrap_or_else(|| "the current folder".into()),
    }
}

/// What request `req` will do, or why it may not be done (steps 2 to 4 of the policy).
pub fn classify(app: &CadApp, req: &ControlRequest) -> Result<Plan, String> {
    let (m, p) = (req.method.as_str(), &req.params);
    if !ALLOWED.contains(&m) {
        return Err(format!("{m} is {NOT_AVAILABLE}"));
    }
    if !app.agent.settings.enabled && !EXEMPT.contains(&m) {
        return Err(SWITCHED_OFF.to_string());
    }
    let web = app.services.no_file_system;
    let mut plan = Plan { tool: m.to_string(), label: format!("Agent: {m}"), ..Plan::default() };
    match m {
        "engine.execute" => {
            let raw = p.get("command").or_else(|| p.get("id")).and_then(Value::as_str).ok_or("missing `command`")?;
            let id = cadcraft_engine::cmd::resolve_alias(raw.trim().to_lowercase().trim_start_matches(['_', '.', '\'']));
            // The one file-class command that can do its work without a path: an export with no
            // folder hands the bytes back, so it is allowed where no files can be reached.
            let bytes_only = id == "lift.plan.export" && p.get("params").and_then(|x| x.get("folder")).is_none_or(Value::is_null);
            if let Some(why) = name_refusal(raw, Via::Execute, web && !bytes_only) {
                return Err(why);
            }
            plan.command = Some(id.clone());
            plan.label = format!("Agent: {id}");
            plan.changes = cadcraft_engine::find_command(&id).is_none_or(|s| s.undoable);
            plan.files = classes::FILES.contains(&id.as_str()) && !bytes_only;
            if is_writer(&id) && !bytes_only {
                let params = p.get("params").unwrap_or(&Value::Null);
                plan.write = Some(match (params.get("folder").and_then(Value::as_str), params.get("name").and_then(Value::as_str)) {
                    (Some(folder), Some(name)) => Write { name: name.to_string(), folder: folder.to_string() },
                    _ => path_param(params).map(|x| split_path(&x)).unwrap_or(Write { name: "a file".into(), folder: "a folder you chose".into() }),
                });
            }
            if let Some(path) = path_param(p.get("params").unwrap_or(&Value::Null)) {
                plan.paths.push((path, if is_writer(&id) { Access::Write } else { Access::Read }));
            }
        }
        "cmdline.input" | "cmdline.script" => {
            let text = p.get("text").and_then(Value::as_str).unwrap_or("");
            if let Some(why) = text_refusal(text, web) {
                return Err(why);
            }
            plan.changes = true;
            let first = text.split_whitespace().next().unwrap_or("").to_uppercase();
            plan.command = (m == "cmdline.input" && !first.is_empty()).then(|| first.chars().take(24).collect());
        }
        "cmdline.key" => {
            if !matches!(p.get("key").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref(), Some("escape" | "esc")) {
                return Err(format!("cmdline.key {NOT_AVAILABLE} except Escape"));
            }
        }
        "app.open" => {
            let path = path_param(p).ok_or("missing path")?;
            plan.files = true;
            plan.paths.push((path, Access::Read));
        }
        "app.save" => {
            plan.files = true;
            plan.changes = false;
            let path = path_param(p);
            plan.write = Some(match &path {
                Some(path) => split_path(path),
                None => {
                    let st = app.session.state().map_err(|e| e.to_string())?;
                    st.path.as_deref().map(split_path).unwrap_or(Write { name: st.title.clone(), folder: "a folder you chose".into() })
                }
            });
            if let Some(path) = path {
                plan.paths.push((path, Access::Write));
            }
        }
        "ui.render" | "ui.screenshot" => {
            if let Some(path) = path_param(p) {
                plan.files = true;
                plan.write = Some(split_path(&path));
                plan.paths.push((path, Access::Write));
            }
        }
        _ => {}
    }
    if plan.files && web {
        return Err(WEB_NO_FILES.to_string());
    }
    // Read-only: only what changes nothing, and no file written.
    if app.agent.settings.read_only && !EXEMPT.contains(&m) {
        let harmless = match m {
            "engine.execute" => !plan.changes,
            "cmdline.input" | "cmdline.script" => false,
            other => READS.contains(&other),
        };
        if !harmless || plan.write.is_some() {
            return Err(READ_ONLY.to_string());
        }
    }
    Ok(plan)
}

/// The folders a request runs inside: `None` when the request needs no files or none are chosen
/// and it needs none. A request that needs files with no folder chosen is refused.
pub fn roots(app: &CadApp, plan: &Plan) -> Result<Option<Arc<AutomationRoots>>, String> {
    let s = &app.agent.settings;
    if s.read_folder.is_none() && s.write_folder.is_none() {
        return if plan.files { Err(NO_FOLDERS.to_string()) } else { Ok(None) };
    }
    match AutomationRoots::new(s.read_folder.as_deref(), s.write_folder.as_deref()) {
        Ok(r) => Ok(r),
        Err(e) if plan.files => Err(e),
        Err(_) => Ok(None),
    }
}

/// Whether the active drawing has a UNDO group the person opened.
fn group_open(app: &CadApp) -> bool {
    app.session.state().is_ok_and(|s| s.undo_ctl.group.is_some())
}

/// Everything before the request runs (steps 2 to 6): its plan and folders, or why not.
pub fn prepare(app: &CadApp, req: &ControlRequest) -> Result<(Plan, Option<Arc<AutomationRoots>>), String> {
    let plan = classify(app, req)?;
    if plan.changes && group_open(app) {
        return Err(OPEN_GROUP.to_string());
    }
    let roots = roots(app, &plan)?;
    if let Some(r) = &roots {
        for (path, access) in &plan.paths {
            r.check(path, *access)?;
        }
    }
    Ok((plan, roots))
}

/// Handle one agent request: refuse it, hold it for the person's answer, or run it.
pub fn dispatch(app: &mut CadApp, ctx: &egui::Context, req: ControlRequest) {
    // Behind a request waiting for the person's answer: in order.
    if app.agent.ask.pending.is_some() || !app.agent.ask.waiting.is_empty() {
        app.agent.ask.waiting.push_back(req);
        return;
    }
    match prepare(app, &req) {
        Err(why) => refuse(app, &req, why),
        Ok((plan, _)) if plan.write.is_some() && app.agent.settings.ask_before_save => super::ask::hold(app, req, plan),
        Ok((plan, roots)) => run(app, ctx, req, plan, roots),
    }
}

/// Answer `req` as not run, and enter it in the log.
pub fn refuse(app: &mut CadApp, req: &ControlRequest, why: String) {
    log(app, &req.method, None, false, format!("refused: {why}"));
    let _ = req.reply.send(not_run(why));
}

/// Enter a request in the activity log.
pub fn log(app: &mut CadApp, tool: &str, command: Option<String>, ok: bool, summary: String) {
    let (uid, document, depth) = match app.session.state() {
        Ok(st) => (st.uid, st.title.clone(), st.undo.len()),
        Err(_) => (0, String::new(), 0),
    };
    app.agent.activity.push(Entry::new(uid, document, tool, command, ok, summary, depth));
}

/// What a request's reply says about itself, without file contents or figures: counts and ids.
fn summary_of(plan: &Plan, reply: &Value) -> String {
    let what = plan.command.clone().unwrap_or_else(|| plan.tool.clone());
    if reply["ok"] != json!(true) {
        let e = reply["error"].as_str().unwrap_or("failed");
        return format!("{what}: failed: {}", e.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
    }
    let r = &reply["result"];
    let mut parts = vec![format!("{what}: ok")];
    if r["ok"] == json!(false) {
        parts = vec![format!("{what}: refused, {} problems", r["errors"].as_array().map_or(0, Vec::len))];
    } else {
        if let Some(n) = r["handles"].as_array().map(Vec::len) {
            parts.push(format!("{n} objects"));
        }
        if let Some(n) = r["warnings"].as_array().map(Vec::len) {
            parts.push(format!("{n} warnings"));
        }
        if let Some(id) = r["planId"].as_str() {
            parts.push(format!("plan {}", id.chars().filter(|c| !c.is_control()).take(40).collect::<String>()));
        }
    }
    parts.join(", ")
}

/// Run request `req` (steps 6 and 8, 9): inside the folders, as one undo step, then log it.
pub fn run(app: &mut CadApp, ctx: &egui::Context, req: ControlRequest, plan: Plan, roots: Option<Arc<AutomationRoots>>) {
    // The drawing as it is, to put back when the request fails half way.
    let start = app.session.state().ok().map(|st| (st.uid, st.doc.clone(), st.selection.clone(), st.undo.len(), st.redo.clone()));
    if plan.changes
        && let Ok(st) = app.session.state_mut()
    {
        st.begin_undo_group();
    }
    let outcome = confine(roots.as_ref(), || control::handle(app, ctx, &req));
    if let Some((uid, ..)) = &start
        && let Some(st) = app.session.docs.iter_mut().find(|d| d.uid == *uid)
    {
        st.end_undo_group();
    }
    let reply_value = match &outcome {
        Outcome::Done(v) => Some(v.clone()),
        Outcome::Screenshot { .. } => None,
    };
    let failed = reply_value.as_ref().is_some_and(|v| v["ok"] != json!(true));
    let mut rolled_back = false;
    if let Some((uid, doc, selection, depth, redo)) = start
        && let Some(st) = app.session.docs.iter_mut().find(|d| d.uid == uid)
    {
        if failed && plan.changes {
            // Nothing is left and there is no step.
            st.doc = doc;
            st.selection = selection;
            st.undo.truncate(depth);
            st.redo = redo;
            st.revision += 1;
            rolled_back = true;
        } else if st.undo.len() > depth {
            if let Some(step) = st.undo.get_mut(depth) {
                step.label = plan.label.clone();
            }
            app.agent.activity.note_first_step(uid, depth);
        }
    }
    if rolled_back {
        app.session.cancel();
    }
    match outcome {
        Outcome::Done(v) => {
            log(app, &plan.tool, plan.command.clone(), !failed, summary_of(&plan, &v));
            let _ = req.reply.send(v);
        }
        Outcome::Screenshot { path } => {
            log(app, &plan.tool, plan.command.clone(), true, format!("{}: asked for", plan.tool));
            crate::capture::admit(app, ctx, path, req.reply.clone());
        }
    }
}
