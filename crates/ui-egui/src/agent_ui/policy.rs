//! What a coding agent's request may do, in this order (Craneye's own file):
//!
//! 1. the app is locked: refused, `state: "not-run"` (for every source and for every request that
//!    was held, see [`locked_reply`]);
//! 2. the agent switch is off: refused;
//! 3. the method is not on the list an agent may use (no UI input, no `ui.set`, no menus, no quit),
//!    or it names a UI command or one that changes the agent's own permissions or signs out;
//! 4. read-only: only the methods and commands on the allow-lists of what changes nothing;
//! 5. a UNDO group the person opened is still open, or a command the person started is still
//!    running: refused (the agent never feeds text to, or cancels, what the person is doing);
//! 6. files: the request runs in the engine's agent mode ([`cadcraft_engine::file_access::agent`]):
//!    with folders chosen inside them, and with none every file command is refused by the engine
//!    after it has resolved the command's name, however it was typed, aliased or started. The
//!    friendly refusals here only say it sooner;
//! 7. ask before saving: a request that writes a file waits for the person's answer, asked where
//!    the file is written (the engine refuses the write until the person has approved it), so how
//!    the request was typed does not matter;
//! 8. the request is one undo step labelled "Agent: <tool or command>", also when it fails (then
//!    nothing is left and there is no step), and a request that opens a dialog is undone;
//! 9. it is entered in the activity log, which holds ids and counts only.
//!
//! The commands an agent may never run (undo, close, new, scripts, LISP, the settings) are refused
//! by the engine's agent mode too, so no typed spelling reaches them. A refusal is a reply with
//! `state: "not-run"`: the request did nothing and can be sent again.

use std::sync::Arc;

use cadcraft_engine::file_access::commands as classes;
use cadcraft_engine::file_access::{self, Access, AutomationRoots};
use serde_json::{Value, json};

use super::activity::Entry;
use crate::CadApp;
use crate::control::{self, ControlRequest, Outcome};

/// What a locked app answers (the host's own lock says the same).
pub const LOCKED: &str = crate::host_lock::LOCKED; // craneye: desktop, one text for both locks
pub const SWITCHED_OFF: &str = "Agent access is switched off in Craneye CAD";
pub const NOT_AVAILABLE: &str = "not available to a coding agent";
pub const OPEN_GROUP: &str = "finish the open UNDO group in Craneye CAD first";
pub const NO_FOLDERS: &str = "Choose a folder for the agent in Connect a coding agent";
pub const WEB_NO_FILES: &str = "this copy of Craneye CAD runs in a browser tab, where a coding agent cannot reach files by path";
pub const READ_ONLY: &str = "Craneye CAD is set to read-only for the coding agent";
pub const PERSON_RUNNING: &str = "a command you started is still running in Craneye CAD: finish or cancel it first";
pub const BUSY: &str = "too many requests are waiting for an answer in Craneye CAD: try again in a moment";
pub const NO_ACCOUNT: &str = "nobody is signed in to Craneye CAD with a workspace the agent may work in";
pub const WAITED: &str = "waited too long for an answer in Craneye CAD";
pub const OPENED_DIALOG: &str = "that would open a dialog in Craneye CAD, which is not available to a coding agent";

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

/// The methods that change nothing: the whole of what read-only mode allows (with the commands
/// of [`READ_ONLY_COMMANDS`] through `engine.execute`).
const READ_METHODS: &[&str] = &[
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
];

/// The commands known to change nothing in the drawing, the only ones read-only mode runs. (`dist`
/// is not one: it stores DISTANCE, so "read-only changes nothing" would not be literally true.)
pub const READ_ONLY_COMMANDS: &[&str] = &[
    "entities",
    "texts",
    "list",
    "area",
    "id",
    "status",
    "time",
    "properties.describe",
    "massprop",
    "getvar",
    "sysvars",
    "blocks.list",
    "drawing.inspect",
    "lift.inspect",
    "lift.plan.validate",
    "lift.plan.read",
    "lift.plan.checks",
];

/// Words in a command id that mean it touches the agent's permissions or the sign-in.
const POWER_WORDS: &[&str] = &["agent", "signout", "sign-out", "signin", "sign-in", "account", "permission", "options"];

/// File commands that write a file the person is asked about first (the others of the file class
/// read, or change a setting; under folders they are confined, and none of them is a file written).
pub const WRITERS: &[&str] = &[
    "export",
    "exportpdf",
    "plot",
    "publish",
    "pdfbook",
    "saveas",
    "qsave",
    "wblock",
    "-wblock",
    "layout.saveas",
    "tableexport",
    "dataextraction",
    "eattext",
    "compareexport",
    "lift.plan.export",
];

/// A reply that says the request did nothing and can be sent again.
pub fn not_run(why: impl Into<String>) -> Value {
    json!({"ok": false, "error": why.into(), "state": "not-run"})
}

/// The answer a locked app gives every request, whoever sent it.
pub fn locked_reply(app: &CadApp) -> Option<Value> {
    app.is_locked().then(|| not_run(LOCKED))
}

/// What a request will do, found before it runs.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// The method, as the log shows it.
    pub tool: String,
    /// The command it runs, when it is one the engine knows (never the agent's own text).
    pub command: Option<String>,
    /// The undo step's label.
    pub label: String,
    /// Whether it touches files (and so needs the agent's folders).
    pub files: bool,
    /// Whether it changes the drawing (undoable commands, typed lines).
    pub changes: bool,
    /// Whether it uses the command line or the open drawings (and so must not meet the person's own
    /// command).
    pub session: bool,
    /// Whether it writes a file, and which.
    pub write: Option<Write>,
    /// A web save: the drawing goes to the page that embeds the editor, which stores it with the
    /// plan, and nowhere else (craneye).
    pub host_save: bool,
    /// Paths the request gives that the folders must hold, with how they are used.
    pub paths: Vec<(String, Access)>,
}

/// A file a request would write, for the question asked first: what the person reads, made safe.
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    /// The names of the files, as they will be written.
    pub names: String,
    /// The folder, as the file system names it when it can.
    pub folder: String,
}

/// Text an agent supplied, made safe to show: no control or direction characters, no newlines,
/// and not longer than a line.
pub fn shown(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2028}' | '\u{2029}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}') { '?' } else { c })
        .take(120)
        .collect();
    if s.chars().count() > 120 {
        out.push('…');
    }
    out
}

/// The name a web save is stored under: the drawing's title as a plain `.dxf` name.
pub fn host_save_name(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .take(100)
        .collect();
    let stem = stem.trim().trim_end_matches(".dxf").trim().trim_matches('.');
    format!("{}.dxf", if stem.is_empty() { "Drawing" } else { stem })
}

/// Whether `id` is a file command that writes a file (the person is asked first).
pub fn is_writer(id: &str) -> bool {
    WRITERS.contains(&id)
}

/// Why a command the engine runs by exact id may not be run by an agent; `None` when it may. The
/// engine's agent mode refuses the rest (file commands, undo, close ...) after its own resolution.
pub fn id_refusal(id: &str) -> Option<String> {
    let power = POWER_WORDS.iter().any(|w| id.contains(w));
    if id.starts_with("ui.") || crate::menus::is_ui_command(id) || power {
        return Some(format!("{id} is {NOT_AVAILABLE}"));
    }
    if let Some((_, why)) = classes::AGENT_REFUSED.iter().find(|(c, _)| *c == id) {
        return Some(format!("{id} is {NOT_AVAILABLE}: {why}"));
    }
    None
}

fn path_param(p: &Value) -> Option<String> {
    p.get("path").and_then(Value::as_str).map(str::to_string)
}

fn split_path(path: &str) -> Write {
    let p = std::path::Path::new(path);
    let folder = p.parent().filter(|f| !f.as_os_str().is_empty());
    let resolved = folder.and_then(|f| std::fs::canonicalize(f).ok()).or_else(|| folder.map(std::path::Path::to_path_buf));
    Write {
        names: shown(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())),
        folder: shown(&resolved.map(|f| f.display().to_string()).unwrap_or_else(|| "the current folder".into())),
    }
}

/// The files `lift.plan.export` would write, as named in the question: the sheet and its data
/// sheet, the drawing.
fn export_files(name: &str, formats: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    for f in formats {
        match f.as_str() {
            "pdf" => {
                v.push(format!("{name}.pdf"));
                v.push(format!("{name}-lift-data.pdf"));
            }
            other => v.push(format!("{name}.{other}")),
        }
    }
    v
}

/// What request `req` will do, or why it may not be done (steps 2 to 5 of the policy).
pub fn classify(app: &CadApp, req: &ControlRequest) -> Result<Plan, String> {
    let (m, p) = (req.method.as_str(), &req.params);
    if !ALLOWED.contains(&m) {
        return Err(format!("{m} is {NOT_AVAILABLE}"));
    }
    if !app.agent.settings.enabled && !EXEMPT.contains(&m) {
        return Err(SWITCHED_OFF.to_string());
    }
    // craneye: on the desktop an agent works as the person signed in: with nobody signed in, no
    // workspace, or a field-crew role, nothing runs, whatever the launcher checked.
    if app.agent.host.available && !app.agent.host.web && !EXEMPT.contains(&m) {
        let who = &app.agent.identity;
        let role = who.role.as_deref().unwrap_or_default();
        if who.email.is_none() || who.workspace.as_deref().is_none_or(str::is_empty) || role.is_empty() || role == "field" {
            return Err(NO_ACCOUNT.to_string());
        }
    }
    let web = app.services.no_file_system;
    let mut plan = Plan { tool: m.to_string(), label: format!("Agent: {m}"), ..Plan::default() };
    let mut read_only_command = false;
    match m {
        "engine.execute" => {
            let raw = p.get("command").or_else(|| p.get("id")).and_then(Value::as_str).ok_or("missing `command`")?;
            let id = raw.trim().to_lowercase();
            if let Some(why) = id_refusal(&id) {
                return Err(why);
            }
            let spec = cadcraft_engine::find_command(&id);
            if spec.is_some() {
                plan.command = Some(id.clone());
                plan.label = format!("Agent: {id}");
            }
            read_only_command = READ_ONLY_COMMANDS.contains(&id.as_str());
            plan.changes = spec.is_none_or(|s| s.undoable);
            // A lift-plan command given no path or folder takes and gives its data in the request:
            // the one sort of file command that can work where no file can be reached.
            let key = match id.as_str() {
                "lift.plan.export" => Some("folder"),
                "lift.plan.validate" | "lift.plan.draw" => Some("path"),
                _ => None,
            };
            let params = p.get("params").unwrap_or(&Value::Null);
            let bytes_only = key.is_some_and(|k| params.get(k).is_none_or(Value::is_null));
            plan.files = classes::FILES.contains(&id.as_str()) && !bytes_only;
            if is_writer(&id) && !bytes_only {
                plan.write = Some(match (params.get("folder").and_then(Value::as_str), params.get("name").and_then(Value::as_str)) {
                    (Some(folder), Some(name)) => {
                        if !cadcraft_engine::cmd::lift_plan_export_name_ok(name.trim()) {
                            return Err("`name` is not a plain file name".to_string());
                        }
                        let formats: Vec<String> = params
                            .get("formats")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                            .filter(|v: &Vec<String>| !v.is_empty())
                            .unwrap_or_else(|| vec!["pdf".into(), "dxf".into()]);
                        let files = export_files(name.trim(), &formats);
                        for f in &files {
                            plan.paths.push((std::path::Path::new(folder).join(f).to_string_lossy().into_owned(), Access::Write));
                        }
                        let w = split_path(&std::path::Path::new(folder).join("x").to_string_lossy());
                        Write { names: shown(&files.join(", ")), folder: w.folder }
                    }
                    _ => path_param(params).map(|x| split_path(&x)).unwrap_or(Write { names: "a file".into(), folder: "a folder you chose".into() }),
                });
            }
            if let Some(path) = path_param(params)
                && plan.paths.is_empty()
            {
                plan.paths.push((path, if is_writer(&id) { Access::Write } else { Access::Read }));
            }
        }
        "cmdline.input" | "cmdline.script" => {
            plan.changes = true;
            plan.session = true;
        }
        "cmdline.key" => {
            // Escape cancels what is running and clears the selection: the person's, unless the
            // agent started the command.
            if !matches!(p.get("key").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref(), Some("escape" | "esc")) {
                return Err(format!("cmdline.key {NOT_AVAILABLE} except Escape"));
            }
            if app.session.running.is_some() && !owns_running(app) {
                return Err(PERSON_RUNNING.to_string());
            }
            if !owns_running(app) {
                return Err("Escape is for a command the agent started: there is none running".to_string());
            }
            plan.session = true;
        }
        "app.open" => {
            let path = path_param(p).ok_or("missing path")?;
            plan.files = true;
            plan.session = true;
            plan.paths.push((path, Access::Read));
        }
        // On the web a save with no path goes to the embedding page, which keeps it with the plan:
        // a file only in the sense that the person is asked first. A path names a file, which
        // there are none of.
        "app.save" if web && app.services.agent_save && path_param(p).is_none() => {
            plan.session = true;
            plan.host_save = true;
            let title = app.session.state().map(|st| st.title.clone()).map_err(|e| e.to_string())?;
            plan.write = Some(Write { names: shown(&host_save_name(&title)), folder: shown(crate::tl!("this lift plan in Craneye")) });
        }
        "app.save" => {
            plan.files = true;
            plan.session = true;
            let path = path_param(p);
            plan.write = Some(match &path {
                Some(path) => split_path(path),
                None => {
                    let st = app.session.state().map_err(|e| e.to_string())?;
                    st.path.as_deref().map(split_path).unwrap_or(Write { names: shown(&st.title), folder: "a folder you chose".into() })
                }
            });
            if let Some(path) = path {
                plan.paths.push((path, Access::Write));
            }
        }
        "ui.render" => {
            if let Some(path) = path_param(p) {
                plan.files = true;
                plan.write = Some(split_path(&path));
                plan.paths.push((path, Access::Write));
            }
        }
        // The picture is written some frames later, outside the request: the agent gets it in the
        // reply, or asks `ui.render` for a file, which is written inside the folders.
        "ui.screenshot" if path_param(p).is_some() => {
            return Err("ui.screenshot returns the picture in its reply: use ui.render with a path to write a file".to_string());
        }
        _ => {}
    }
    if plan.files && web {
        return Err(WEB_NO_FILES.to_string());
    }
    // Read-only: only what is known to change nothing, and no file written.
    if app.agent.settings.read_only && !EXEMPT.contains(&m) {
        let harmless = READ_METHODS.contains(&m) || (m == "engine.execute" && read_only_command);
        if !harmless || plan.write.is_some() {
            return Err(READ_ONLY.to_string());
        }
    }
    // The agent never meets what the person is doing: no text into their command, no Escape, and
    // nothing that changes the view, a mode or the drawing under it. Only what reads is let by.
    let pure_read = READ_METHODS.contains(&m) || (m == "engine.execute" && read_only_command);
    if !pure_read && app.session.running.is_some() && !owns_running(app) {
        return Err(PERSON_RUNNING.to_string());
    }
    Ok(plan)
}

/// Whether the command running now is one the agent started (and nothing has started since).
fn owns_running(app: &CadApp) -> bool {
    app.session.running.is_some() && app.agent.owned_command == Some(app.session.commands_started)
}

/// The folders a request runs inside: `None` when none are chosen and it needs none. A request
/// that needs files with no folder chosen is refused.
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
    // A locked app runs nothing, whatever was queued before it locked.
    if let Some(reply) = locked_reply(app) {
        let _ = req.reply.send(reply);
        return;
    }
    // Behind a request waiting for the person's answer: in order, but only so many.
    if app.agent.ask.pending.is_some() || !app.agent.ask.waiting.is_empty() {
        if app.agent.ask.waiting.len() >= super::ask::MAX_WAITING {
            refuse(app, &req, BUSY.to_string());
        } else {
            app.agent.ask.waiting.push_back((crate::now_ms(), req));
        }
        return;
    }
    match prepare(app, &req) {
        Err(why) => refuse(app, &req, why),
        Ok((plan, _)) if plan.write.is_some() && app.agent.settings.ask_before_save => super::ask::hold(app, req, plan),
        Ok((plan, roots)) => run(app, ctx, req, plan, roots, false),
    }
}

/// Answer `req` as not run, and enter it in the log (the reason is ours, not the agent's text).
pub fn refuse(app: &mut CadApp, req: &ControlRequest, why: String) {
    log(app, &req.method, None, false, "refused".to_string());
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

/// What a request's reply says about itself, without file contents, figures or the agent's own
/// text: the command or tool, counts and the plan's id.
fn summary_of(plan: &Plan, reply: &Value) -> String {
    let what = plan.command.clone().unwrap_or_else(|| plan.tool.clone());
    if reply["ok"] != json!(true) {
        return format!("{what}: failed");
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

thread_local! {
    /// The policy's own host save is running on this thread (the one thing that may hand a drawing to the page).
    static HOST_SAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the policy's host save is running: the web page's delivery hook asks, so that no other
/// command that delivers a file can send it to the page as the lift plan's drawing.
pub fn host_saving() -> bool {
    HOST_SAVING.with(std::cell::Cell::get)
}

struct HostSaving;

impl HostSaving {
    fn start() -> Self {
        HOST_SAVING.with(|h| h.set(true));
        HostSaving
    }
}

impl Drop for HostSaving {
    fn drop(&mut self) {
        HOST_SAVING.with(|h| h.set(false));
    }
}

/// Hand the active drawing, as a DXF, to the page that embeds the editor (it stores it with the lift
/// plan). Called only once the person has approved, or ask-before-save is off.
fn host_save(app: &mut CadApp) -> Value {
    let _saving = HostSaving::start();
    let title = match app.session.state() {
        Ok(st) => st.title.clone(),
        Err(e) => return json!({"ok": false, "error": e.to_string()}),
    };
    let name = host_save_name(&title);
    let bytes = match app.session.execute("document.bytes", &json!({"format": "dxf"})) {
        Ok(v) => v.get("data").and_then(Value::as_str).and_then(cadcraft_engine::cmd::file::base64_decode),
        Err(e) => return json!({"ok": false, "error": e.to_string()}),
    };
    let Some(bytes) = bytes else { return json!({"ok": false, "error": "the drawing could not be written"}) };
    let Some(deliver) = cadcraft_engine::cmd::file::deliver() else {
        return json!({"ok": false, "error": "this copy of Craneye CAD cannot hand a drawing to a page"});
    };
    match deliver(&name, "application/dxf", &bytes) {
        Ok(()) => json!({"ok": true, "result": {"name": name, "bytes": bytes.len()}}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Run request `req` (steps 6, 8 and 9): in the agent mode, inside the folders, as one undo step,
/// then log it.
///
/// With ask-before-save on and `approved` false, a write the request makes anywhere (however it
/// was typed) is refused where the file would be written, the request is taken back, and it is
/// held for the person's question; Allow runs it again with `approved` true. So the question is
/// asked at the write itself, not from what the agent's text looks like.
pub fn run(app: &mut CadApp, ctx: &egui::Context, req: ControlRequest, plan: Plan, roots: Option<Arc<AutomationRoots>>, approved: bool) {
    let approval = if approved {
        file_access::Approval::Approved
    } else if app.agent.settings.ask_before_save {
        file_access::Approval::Ask
    } else {
        file_access::Approval::NotAsked
    };
    // The drawing as it is, to put back when the request fails half way.
    let start = app.session.state().ok().map(|st| (st.uid, st.doc.clone(), st.selection.clone(), st.undo.len(), st.redo.clone(), st.revision));
    let dialog_before = app.ui.dialog.clone();
    let (closing_was, quit_before) = (app.closing.is_some(), app.quit_requested);
    let (started_before, owned_before) = (app.session.commands_started, owns_running(app));
    if plan.changes
        && let Ok(st) = app.session.state_mut()
    {
        st.begin_undo_group();
    }
    let outcome = if plan.host_save {
        file_access::agent_with(roots.as_ref(), approval, || Outcome::Done(host_save(app)))
    } else {
        file_access::agent_with(roots.as_ref(), approval, || control::handle(app, ctx, &req))
    };
    let wanted = file_access::take_wanted_write();
    if let Some((uid, ..)) = &start
        && let Some(st) = app.session.docs.iter_mut().find(|d| d.uid == *uid)
    {
        st.end_undo_group();
    }
    // A request that opened a dialog is undone: the person did not ask for it, and the agent
    // cannot answer it.
    let asked_to_close = !closing_was && app.closing.is_some();
    let opened_dialog = app.ui.dialog != dialog_before || asked_to_close || app.quit_requested != quit_before;
    if opened_dialog {
        app.ui.dialog = dialog_before;
        if asked_to_close {
            app.closing = None;
        }
        app.quit_requested = quit_before;
    }
    let outcome = if opened_dialog { Outcome::Done(not_run(OPENED_DIALOG)) } else { outcome };
    let reply_value = match &outcome {
        Outcome::Done(v) => Some(v.clone()),
        Outcome::Screenshot { .. } => None,
    };
    // A write that needs the person's approval is a request that did not happen, whatever the
    // command said about it.
    let failed = wanted.is_some() || reply_value.as_ref().is_some_and(|v| v["ok"] != json!(true));
    let mut rolled_back = false;
    if let Some((uid, doc, selection, depth, redo, revision)) = start
        && let Some(st) = app.session.docs.iter_mut().find(|d| d.uid == uid)
    {
        if failed && plan.changes {
            // Nothing is left and there is no step.
            st.doc = doc;
            st.selection = selection;
            st.undo.truncate(depth);
            st.redo = redo;
            // A request that changed nothing leaves the revision alone (nothing to redraw); one
            // that changed something and was taken back moves it on, so no cache keeps the half-way state.
            if st.revision != revision {
                st.revision += 1;
            }
            rolled_back = true;
        } else if st.undo.len() > depth
            && let Some(step) = st.undo.get_mut(depth)
        {
            step.label = plan.label.clone();
        }
    }
    if rolled_back {
        app.session.cancel();
    }
    // A command the request left running is the agent's, until another one starts.
    let owned = app.session.running.is_some() && !rolled_back && (app.session.commands_started != started_before || owned_before);
    app.agent.owned_command = owned.then_some(app.session.commands_started);
    if let Some(path) = wanted {
        let mut plan = plan;
        plan.write = Some(split_path(&path.to_string_lossy()));
        super::ask::hold(app, req, plan);
        return;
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
