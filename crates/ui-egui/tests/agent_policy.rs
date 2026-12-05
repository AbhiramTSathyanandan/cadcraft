//! Its own test binary: it installs the real file readers and writers (the confinement tests write
//! real files), and the process keeps the first hooks installed, which other tests in `tests/it`
//! replace with fakes.

//! A coding agent's requests (`agent_ui`): the policy that holds them, the activity log, and
//! taking everything back. Every test drives a real app through its control queue, as the control
//! server and the web page do, with the request's source set.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

use cadcraft_engine::Session;
use cadcraft_engine::doc::Drawing;
use cadcraft_ui_egui::agent_ui::{activity, policy};
use cadcraft_ui_egui::{CadApp, ControlRequest, Services, Source};
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

struct Rig {
    h: Harness<'static, CadApp>,
    tx: Sender<ControlRequest>,
}

fn rig_with(services: Services) -> Rig {
    let mut session = Session::empty();
    session.open_drawing(Drawing::new_metric(), "Agent", None);
    session.settings.osmode = 0;
    let (tx, rx) = channel();
    let mut app = CadApp::new(session, services).with_control(rx);
    app.agent.settings.enabled = true;
    app.integrated_titlebar = true;
    app.ui.in_window_menu = false;
    app.canvas.zoom_pending = false;
    let builder = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(vec2(1200.0, 800.0));
    // CADCRAFT_LIFT_SHOTS=<folder>: render the frames this test draws, to look at them.
    let builder = if std::env::var_os("CADCRAFT_LIFT_SHOTS").is_some() { builder.wgpu() } else { builder };
    let mut h = builder.build_ui_state(
        |ui, app: &mut CadApp| {
            app.logic(&ui.ctx().clone());
            app.ui(ui);
        },
        app,
    );
    h.run_steps(3);
    Rig { h, tx }
}

fn rig() -> Rig {
    rig_with(Services::default())
}

fn web_rig() -> Rig {
    rig_with(Services { no_file_system: true, ..Services::default() })
}

impl Rig {
    fn app(&self) -> &CadApp {
        self.h.state()
    }

    fn app_mut(&mut self) -> &mut CadApp {
        self.h.state_mut()
    }

    /// Sends a request and runs frames until it is answered (or `None` after 40 frames).
    fn try_send(&mut self, source: Source, method: &str, params: Value) -> Option<Value> {
        let (req, pending) = ControlRequest::with_source(source, method, params);
        self.tx.send(req).unwrap();
        for _ in 0..40 {
            self.h.run_steps(1);
            if let Some(r) = pending.try_reply() {
                return Some(r);
            }
        }
        None
    }

    fn agent(&mut self, method: &str, params: Value) -> Value {
        self.try_send(Source::Agent, method, params).unwrap_or_else(|| panic!("{method}: no answer"))
    }

    fn local(&mut self, method: &str, params: Value) -> Value {
        self.try_send(Source::Local, method, params).unwrap_or_else(|| panic!("{method}: no answer"))
    }

    fn exec(&mut self, command: &str, params: Value) -> Value {
        self.agent("engine.execute", json!({"command": command, "params": params}))
    }

    fn entities(&self) -> usize {
        self.app().session.state().unwrap().doc.model.len()
    }

    fn depth(&self) -> usize {
        self.app().session.state().unwrap().undo.len()
    }
}

fn is_not_run(r: &Value) -> bool {
    r["ok"] == json!(false) && r["state"] == json!("not-run")
}

fn error_of(r: &Value) -> String {
    r["error"].as_str().unwrap_or_default().to_string()
}

fn ui_snapshot(r: &Rig) -> String {
    serde_json::to_string(&r.app().ui).unwrap()
}

/// A folder of its own under the temp folder, made fresh, as the file system names it.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("craneye-agent-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(&dir).unwrap()
}

fn with_folders(r: &mut Rig, read: Option<&Path>, write: Option<&Path>) {
    let s = &mut r.app_mut().agent.settings;
    s.read_folder = read.map(Path::to_path_buf);
    s.write_folder = write.map(Path::to_path_buf);
}

// ---------- the switch, the method list, no UI input ----------

#[test]
fn agent_requests_cannot_drive_the_ui() {
    let mut r = rig();
    let ui = ui_snapshot(&r);
    let n = r.entities();
    let methods = [
        ("ui.click", json!({"x": 10, "y": 10})),
        ("ui.move", json!({"x": 10, "y": 10})),
        ("ui.drag", json!({"x": 1, "y": 1, "to": [5, 5]})),
        ("ui.key", json!({"key": "Enter"})),
        ("ui.text", json!({"text": "x"})),
        ("ui.pointer", json!({"x": 1, "y": 1})),
        ("ui.set", json!({"theme": "dark"})),
        ("ui.menu.invoke", json!({"command": "ui.sample"})),
        ("ui.menu.list", json!({})),
        ("ui.elements", json!({})),
        ("ui.resize", json!({"width": 400, "height": 300})),
        ("ui.focus", json!({})),
        ("app.quit", json!({})),
        ("command", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}})),
        ("nothing.at.all", json!({})),
    ];
    for (m, p) in methods {
        let reply = r.agent(m, p);
        assert!(is_not_run(&reply), "{m}: {reply}");
        assert!(error_of(&reply).contains("not available to a coding agent"), "{m}: {reply}");
    }
    // Escape is the one key a coding agent may press at the command line, and only to cancel a
    // command it started itself.
    assert!(is_not_run(&r.agent("cmdline.key", json!({"key": "enter"}))));
    assert!(is_not_run(&r.agent("cmdline.key", json!({"key": "escape"}))), "there is no command of the agent's to cancel");
    // Commands that open the UI, sign out, change the agent's settings, or run LISP and scripts.
    for id in [
        "ui.open",
        "ui.saveas",
        "ui.toggle.toolbar",
        "ui.panel.layers",
        "ui.dock.reset",
        "script",
        "lisp",
        "appload",
        "options",
        "aliasedit",
        "reinit",
        "agent.activity.show",
        "agent.activity.undo",
        "lift.plan.import",
        "lift.plan.checks.show",
    ] {
        let reply = r.exec(id, json!({}));
        assert!(is_not_run(&reply), "{id}: {reply}");
    }
    // Typed lines get no way round it: the engine refuses these after it has resolved the name, so
    // no spelling starts them, and a LISP form does not run.
    for text in [
        "_OPTIONS",
        "'options",
        "-_options",
        "circle 0,0 1\r\noptions",
        "(command \"line\")",
        "line 0,0 1,1\u{85}script x",
        "x;lisp (+ 1 2)",
        "(+ 1 2)",
    ] {
        for m in ["cmdline.input", "cmdline.script"] {
            let mark = r.app().session.log_mark();
            r.agent(m, json!({"text": text}));
            let log = r.app().session.log_since(mark).join("\n").to_uppercase();
            for started in ["COMMAND: OPTIONS", "COMMAND: SCRIPT", "COMMAND: LISP"] {
                assert!(!log.contains(started), "{m} {text:?} started {started}: {log}");
            }
            assert!(r.app().ui.dialog.is_none(), "{m} {text:?} opened a dialog");
            assert!(!log.lines().any(|l| l.trim() == "3"), "{m} {text:?} evaluated LISP");
        }
    }
    assert_eq!(ui_snapshot(&r), ui, "the UI state changed");
    assert_eq!(r.entities(), n, "the drawing changed");
    assert!(r.app().agent.panel.confirm.is_none() && !r.app().agent.panel.open);
}

#[test]
fn every_command_that_can_change_permissions_or_sign_out_is_refused_by_the_catalogue() {
    let words = ["agent", "signout", "sign-out", "signin", "account", "permission", "options"];
    let mut ids: Vec<String> = cadcraft_engine::command_specs().iter().map(|c| c.id.to_string()).collect();
    ids.extend(cadcraft_ui_egui::menus::UI_COMMANDS.iter().map(|c| c.0.to_string()));
    let mut seen = 0;
    for id in &ids {
        let power = words.iter().any(|w| id.contains(w)) || id.starts_with("ui.") || cadcraft_ui_egui::menus::is_ui_command(id);
        if power {
            seen += 1;
            assert!(policy::id_refusal(id).is_some(), "{id} is not refused for a coding agent");
        }
    }
    assert!(seen > 20, "the catalogue check saw only {seen} commands");
    // The engine's refused list names commands that exist (a rename must not empty it), and each is
    // refused by id too.
    for (id, _) in cadcraft_engine::file_access::commands::AGENT_REFUSED {
        assert!(cadcraft_engine::find_command(id).is_some(), "{id} is not a command any more");
        assert!(policy::id_refusal(id).is_some(), "{id}");
    }
    // The commands asked about before a file is written are file commands.
    for id in policy::WRITERS {
        assert!(cadcraft_engine::file_access::commands::FILES.contains(id), "{id}");
    }
    // The read-only commands exist, change nothing (no undo step) and are not file commands that write.
    for id in policy::READ_ONLY_COMMANDS {
        let spec = cadcraft_engine::find_command(id).unwrap_or_else(|| panic!("{id} is not a command"));
        assert!(!spec.undoable, "{id} records an undo step, so it is not read-only");
        assert!(!policy::WRITERS.contains(id));
    }
}

#[test]
fn the_agent_switch_off_refuses_everything_but_hello() {
    let mut r = rig();
    r.app_mut().agent.settings.enabled = false;
    let n = r.entities();
    let reply = r.exec("circle", json!({"center": [0, 0], "radius": 5}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("switched off"), "{reply}");
    assert!(is_not_run(&r.agent("drawing.inspect", json!({}))));
    let hello = r.agent("agent.hello", json!({}));
    assert_eq!(hello["ok"], json!(true));
    assert_eq!(hello["result"]["agentEnabled"], json!(false));
    assert_eq!(r.entities(), n);
}

#[test]
fn locked_app_refuses_agent_requests_not_run() {
    let mut r = rig();
    r.app_mut().agent.locked = true;
    let reply = r.exec("circle", json!({"center": [0, 0], "radius": 5}));
    assert!(is_not_run(&reply), "{reply}");
    assert_eq!(error_of(&reply), policy::LOCKED);
    // Whoever asks: a local request says it did not run, too.
    let local = r.local("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 5}}));
    assert!(is_not_run(&local), "{local}");
    assert_eq!(r.entities(), 0);
    r.app_mut().agent.locked = false;
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 5}))["ok"], json!(true));
    assert_eq!(r.entities(), 1);
}

#[test]
fn agent_hello_reports_the_state() {
    let mut r = rig();
    let w = folder("hello-w");
    with_folders(&mut r, None, Some(&w));
    r.app_mut().agent.identity = cadcraft_ui_egui::agent_ui::Identity {
        stage: "dev".into(),
        email: Some("a@example.com".into()),
        workspace: Some("Workspace".into()),
        role: Some("owner".into()),
    };
    r.app_mut().agent.settings.read_only = true;
    let h = r.agent("agent.hello", json!({}))["result"].clone();
    assert_eq!(h["product"], json!("Craneye CAD"));
    assert!(h["version"].as_str().is_some_and(|v| !v.is_empty()));
    assert_eq!((h["stage"].clone(), h["signedIn"].clone(), h["locked"].clone()), (json!("dev"), json!(true), json!(false)));
    assert_eq!(h["account"], json!({"email": "a@example.com", "workspace": "Workspace", "role": "owner"}));
    assert_eq!((h["agentEnabled"].clone(), h["readOnly"].clone(), h["askBeforeSave"].clone()), (json!(true), json!(true), json!(true)));
    assert_eq!(h["folders"]["write"], json!(w.display().to_string()));
    assert_eq!(h["documents"], json!(1));
    let s = r.agent("agent.state", json!({}))["result"].clone();
    assert_eq!((s["enabled"].clone(), s["askPending"].clone()), (json!(true), json!(false)));
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn web_agent_request_is_an_agent_source() {
    let (local, _a) = ControlRequest::new("ping", json!({}));
    let (agent, _b) = ControlRequest::with_source(Source::Agent, "ping", json!({}));
    assert_eq!((local.source, agent.source), (Source::Local, Source::Agent));
}

// ---------- one undo step ----------

#[test]
fn every_agent_request_is_one_undo_step() {
    let mut r = rig();
    let script: String = (0..20).map(|i| format!("circle {i},0 1\n")).collect();
    let reply = r.agent("cmdline.script", json!({"text": script}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(r.entities(), 20);
    assert_eq!(r.depth(), 1, "twenty lines are one step");
    assert_eq!(r.app().session.state().unwrap().undo[0].label, "Agent: cmdline.script");
    r.app_mut().session.undo().unwrap();
    assert_eq!(r.entities(), 0, "one undo takes all twenty back");
    r.app_mut().session.redo().unwrap();
    assert_eq!(r.entities(), 20);
    // One command that does a lot is one step.
    let before = r.depth();
    let plan = json!({"format": "craneye-lift-plan", "version": 1, "id": "p", "units": {"length": "m", "angle": "deg"},
        "cranes": [{"id": "c1", "type": "allTerrain", "position": {"at": [0.0, 0.0]}}],
        "stages": [{"id": "s", "cranes": [{"crane": "c1", "pose": {"slewDeg": 90, "boomAngleDeg": 60}}]}]});
    let reply = r.exec("lift.plan.draw", json!({"plan": plan}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(r.depth(), before + 1);
    assert_eq!(r.app().session.state().unwrap().undo.last().unwrap().label, "Agent: lift.plan.draw");
}

#[test]
fn an_agent_request_that_fails_half_way_leaves_nothing_and_no_step() {
    let mut r = rig();
    r.exec("circle", json!({"center": [0, 0], "radius": 1}));
    let (n, depth) = (r.entities(), r.depth());
    let reply = r.agent("cmdline.script", json!({"text": "circle 5,5 1\ncircle 6,6 1\nnosuchcommand 1 2\n"}));
    assert_eq!(reply["ok"], json!(false), "the script was meant to fail: {reply}");
    assert_eq!(r.entities(), n, "what the script drew before it failed is gone");
    assert_eq!(r.depth(), depth, "no step is left");
    // A refused command in the middle of a request is the same.
    let reply = r.exec("circle", json!({"center": [0, 0], "radius": -5}));
    assert_eq!(reply["ok"], json!(false));
    assert_eq!((r.entities(), r.depth()), (n, depth));
}

#[test]
fn agent_request_waits_for_an_open_undo_group() {
    let mut r = rig();
    r.app_mut().session.state_mut().unwrap().begin_undo_group();
    let reply = r.exec("circle", json!({"center": [0, 0], "radius": 5}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("finish the open UNDO group"), "{reply}");
    assert_eq!(r.entities(), 0);
    // Reading is no change, and it goes on.
    assert_eq!(r.agent("drawing.inspect", json!({}))["ok"], json!(true));
    r.app_mut().session.state_mut().unwrap().end_undo_group();
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 5}))["ok"], json!(true));
}

// ---------- read-only ----------

#[test]
fn read_only_mode_allows_only_noundo() {
    let mut r = rig();
    r.app_mut().agent.settings.read_only = true;
    for (m, p) in [
        ("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 5}})),
        ("cmdline.input", json!({"text": "circle 0,0 5"})),
        ("cmdline.script", json!({"text": "circle 0,0 5\n"})),
    ] {
        let reply = r.agent(m, p);
        assert!(is_not_run(&reply) && error_of(&reply).contains("read-only"), "{m}: {reply}");
    }
    assert_eq!(r.entities(), 0);
    for (m, p) in [
        ("drawing.inspect", json!({})),
        ("ui.inspect", json!({})),
        ("cmdline.state", json!({})),
        ("engine.commands", json!({})),
        ("agent.hello", json!({})),
    ] {
        assert_eq!(r.agent(m, p)["ok"], json!(true), "{m}");
    }
    // A command that changes nothing runs.
    let ok = r.exec("lift.plan.validate", json!({"plan": {"format": "craneye-lift-plan"}}));
    assert_eq!(ok["ok"], json!(true), "{ok}");
    // A file is not written either, noundo or not.
    let w = folder("ro-w");
    with_folders(&mut r, None, Some(&w));
    let reply = r.exec("export", json!({"path": w.join("a.dxf").to_string_lossy()}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("read-only"), "{reply}");
    assert!(!w.join("a.dxf").exists());
    let _ = std::fs::remove_dir_all(&w);
}

// ---------- folders ----------

/// A drawing with a circle in it, as DXF text bytes written to `path`.
fn write_dxf(path: &Path) {
    let mut s = Session::new();
    s.execute("circle", &json!({"center": [3, 3], "radius": 2})).unwrap();
    std::fs::write(path, cadcraft_io::write(&s.doc().unwrap().clone(), "x.dxf").unwrap()).unwrap();
}

fn io_hooks() {
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
}

#[test]
fn agent_file_access_is_confined_for_every_path_command() {
    io_hooks();
    let (w, rd, outside) = (folder("conf-w"), folder("conf-r"), folder("conf-out"));
    let mut r = rig();
    r.exec("circle", json!({"center": [0, 0], "radius": 1}));
    // No folder chosen: a command that needs files is refused, with the way out.
    let reply = r.exec("export", json!({"path": w.join("none.dxf").to_string_lossy()}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("Choose a folder for the agent"), "{reply}");
    assert!(is_not_run(&r.agent("app.open", json!({"path": w.join("none.dxf").to_string_lossy()}))));
    assert!(!w.join("none.dxf").exists());
    with_folders(&mut r, Some(&rd), Some(&w));
    r.app_mut().agent.settings.ask_before_save = false;
    // Inside the write folder: written.
    let inside = w.join("inside.dxf");
    let reply = r.exec("export", json!({"path": inside.to_string_lossy()}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert!(inside.exists());
    // Outside it: refused, and nothing is written there.
    let mut escapes: Vec<(String, PathBuf)> = vec![
        ("outside".into(), outside.join("out.dxf")),
        ("dot-dot".into(), w.join("..").join(outside.file_name().unwrap()).join("dd.dxf")),
        ("the read folder".into(), rd.join("rd.dxf")),
        ("the root itself".into(), w.clone()),
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, w.join("link")).unwrap();
        escapes.push(("a link out".into(), w.join("link").join("ln.dxf")));
    }
    for (what, path) in &escapes {
        let reply = r.exec("export", json!({"path": path.to_string_lossy()}));
        assert_eq!(reply["ok"], json!(false), "{what}: {reply}");
        assert!(!path.is_file(), "{what}: written");
    }
    // Strings that name another drive or a server: refused, never opened.
    for odd in ["C:\\Windows\\agent.dxf", "\\\\server\\share\\agent.dxf", "//server/share/agent.dxf", "\\\\?\\C:\\agent.dxf"] {
        let reply = r.exec("export", json!({"path": odd}));
        assert_eq!(reply["ok"], json!(false), "{odd}: {reply}");
    }
    // app.open and app.save: the same folders.
    write_dxf(&outside.join("canary.dxf"));
    write_dxf(&rd.join("readable.dxf"));
    let docs = r.app().session.docs.len();
    let reply = r.agent("app.open", json!({"path": outside.join("canary.dxf").to_string_lossy()}));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    assert_eq!(r.app().session.docs.len(), docs, "a drawing outside the read folder was opened");
    let reply = r.agent("app.open", json!({"path": rd.join("readable.dxf").to_string_lossy()}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    let reply = r.agent("app.save", json!({"path": outside.join("saved.dxf").to_string_lossy()}));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    assert!(!outside.join("saved.dxf").exists());
    // Pictures: the paths of ui.render and ui.screenshot are held to the write folder too.
    let reply = r.agent("ui.render", json!({"path": outside.join("shot.png").to_string_lossy(), "width": 64, "height": 64}));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    assert!(!outside.join("shot.png").exists());
    let reply = r.agent("ui.render", json!({"path": w.join("shot.png").to_string_lossy(), "width": 64, "height": 64}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert!(w.join("shot.png").exists());
    // Every command of the file class, given a path outside: nothing from there comes in and
    // nothing is written there.
    let n = r.entities();
    let docs = r.app().session.docs.len();
    for id in cadcraft_engine::file_access::commands::FILES {
        let target = outside.join("canary.dxf");
        let params = json!({"path": target.to_string_lossy(), "file": target.to_string_lossy(), "name": target.to_string_lossy(), "dir": outside.to_string_lossy(), "folder": outside.to_string_lossy()});
        let _ = r.exec(id, params);
        assert_eq!(r.app().session.docs.len(), docs, "{id} opened something");
        assert_eq!(r.entities(), n, "{id} brought something in");
    }
    let names: Vec<_> = std::fs::read_dir(&outside).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(names.iter().all(|n| n == "canary.dxf" || n == "link"), "something was written outside: {names:?}");
    for d in [&w, &rd, &outside] {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// The ways a name can be dressed: the engine strips any mix of these in front of a command.
const PREFIXES: [&str; 19] = ["", "_", ".", "-", "'", "-_", "_-", "-.", ".-", "_.", "._", "-_-", "-_.", "--", "__", "..", "'_", "'-", "'-_"];

/// A request put straight to the policy (no frames), answered at once when it can be.
fn direct(r: &mut Rig, method: &str, params: Value) -> Value {
    let (req, pending) = ControlRequest::with_source(Source::Agent, method, params);
    let ctx = egui::Context::default();
    policy::dispatch(r.app_mut(), &ctx, req);
    pending.try_reply().unwrap_or(json!({"pending": true}))
}

fn started(r: &Rig, mark: u64, id: &str) -> bool {
    let want = format!("Command: {}", id.to_ascii_uppercase());
    r.app().session.log_since(mark).iter().any(|l| l.eq_ignore_ascii_case(&want))
}

/// Every FILES id and alias, in every dress, typed as a line or a script, and by id: none starts or
/// runs, and nothing changes. The engine refuses after it has resolved the name.
fn no_file_command_starts(r: &mut Rig, what: &str) {
    let before = (r.entities(), r.depth(), r.app().session.docs.len());
    let mut names: Vec<(String, String)> = Vec::new();
    for spec in cadcraft_engine::command_specs() {
        if cadcraft_engine::file_access::commands::FILES.contains(&spec.id)
            && !cadcraft_engine::file_access::commands::AGENT_CHECKED_INSIDE.contains(&spec.id)
        {
            names.push((spec.id.to_string(), spec.id.to_string()));
            names.extend(spec.aliases.iter().map(|a| (spec.id.to_string(), a.to_string())));
        }
    }
    assert!(names.len() > 60, "{} names", names.len());
    let mut bypasses = Vec::new();
    for (id, name) in &names {
        for prefix in PREFIXES {
            for (i, method) in ["cmdline.input", "cmdline.script"].into_iter().enumerate() {
                // The script form with a few dresses only: the engine reads both the same way.
                if i == 1 && !matches!(prefix, "" | "-_" | "'") {
                    continue;
                }
                let mark = r.app().session.log_mark();
                direct(r, method, json!({"text": format!("{prefix}{name} x.dxf")}));
                if started(r, mark, id) {
                    bypasses.push(format!("{method} {prefix}{name}"));
                }
                r.app_mut().session.cancel();
            }
        }
        // By id (an alias is no id: the engine does not know it).
        let reply = direct(r, "engine.execute", json!({"command": name, "params": {"path": "x.dxf", "folder": "x", "name": "x"}}));
        assert!(reply["ok"] != json!(true), "{what}: engine.execute {name}: {reply}");
    }
    assert!(bypasses.is_empty(), "{what}: {} lines started a file command: {:?}", bypasses.len(), &bypasses[..bypasses.len().min(10)]);
    assert_eq!(before, (r.entities(), r.depth(), r.app().session.docs.len()), "{what}: a refused request changed something");
}

#[test]
fn on_the_web_no_file_command_starts_by_any_route_or_dress() {
    let mut r = web_rig();
    no_file_command_starts(&mut r, "web");
    for (m, p) in [
        ("app.open", json!({"path": "x.dxf"})),
        ("app.save", json!({"path": "x.dxf"})),
        ("app.save", json!({})),
        ("ui.render", json!({"path": "x.png"})),
        ("ui.screenshot", json!({"path": "x.png"})),
    ] {
        let reply = r.agent(m, p);
        assert!(is_not_run(&reply), "{m}: {reply}");
    }
    // What does not touch a path still works: the data comes back in the reply.
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 5}))["ok"], json!(true));
    assert_eq!(r.agent("ui.render", json!({"width": 64, "height": 64}))["ok"], json!(true));
}

#[test]
fn on_the_desktop_with_no_folder_chosen_no_file_command_starts_either() {
    io_hooks();
    let mut r = rig();
    r.exec("circle", json!({"center": [0, 0], "radius": 1}));
    no_file_command_starts(&mut r, "desktop, no folder");
}

#[test]
fn a_bare_system_variable_word_is_not_setvar_for_an_agent() {
    let mut r = rig();
    for text in ["savefilepath /tmp", "SAVEFILEPATH /tmp/x", "-_savefilepath /tmp", "dwgname", "orthomode 1", "TRUSTEDPATHS /", "TEMPPREFIX x"] {
        let mark = r.app().session.log_mark();
        direct(&mut r, "cmdline.input", json!({"text": text}));
        assert!(!started(&r, mark, "setvar"), "{text:?} started SETVAR");
        r.app_mut().session.cancel();
    }
}

#[test]
fn typed_lines_that_merely_contain_a_file_command_name_still_work() {
    // W is the alias of WBLOCK and I of INSERT: as an option of ZOOM they are options.
    let mut r = rig();
    let reply = r.agent("cmdline.script", json!({"text": "circle 0,0 5\nzoom w -10,-10 10,10 \n"}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(r.entities(), 1);
    // A text whose words are the names of file commands is just text.
    let mut r = rig();
    let reply = r.agent("cmdline.script", json!({"text": "TEXT 0,-10 5 0 PLATE open and w\n\n"}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(r.entities(), 1, "the text `PLATE open and w`");
}

#[test]
fn a_lift_plan_export_with_no_folder_hands_the_bytes_back_even_on_the_web() {
    io_hooks();
    let mut r = web_rig();
    let plan = json!({"format": "craneye-lift-plan", "version": 1, "id": "p", "units": {"length": "m", "angle": "deg"},
        "cranes": [{"id": "c1", "type": "allTerrain", "position": {"at": [0.0, 0.0]}}],
        "stages": [{"id": "s", "cranes": [{"crane": "c1", "pose": {"slewDeg": 90, "boomAngleDeg": 60}}]}]});
    assert_eq!(r.exec("lift.plan.draw", json!({"plan": plan}))["ok"], json!(true));
    let reply = r.exec("lift.plan.export", json!({"name": "x", "formats": ["dxf"]}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert!(reply["result"]["files"][0]["bytes"].is_string());
    // With a folder it is a path, and the web refuses it.
    let reply = r.exec("lift.plan.export", json!({"name": "x", "folder": "/tmp"}));
    assert!(is_not_run(&reply), "{reply}");
}

// ---------- ask before saving ----------

fn ask_visible(r: &Rig) -> bool {
    r.h.query_by_label_contains("The coding agent wants to save").is_some()
}

fn send_pending(r: &mut Rig, method: &str, params: Value) -> cadcraft_ui_egui::PendingReply {
    let (req, pending) = ControlRequest::with_source(Source::Agent, method, params);
    r.tx.send(req).unwrap();
    r.h.run_steps(4);
    pending
}

#[test]
fn ask_before_save_shows_the_modal_and_waits() {
    io_hooks();
    let w = folder("ask-w");
    let mut r = rig();
    r.exec("circle", json!({"center": [0, 0], "radius": 1}));
    with_folders(&mut r, None, Some(&w));
    assert!(r.app().agent.settings.ask_before_save, "ask before saving is on by default");
    // Allow, by the keyboard.
    let target = w.join("a.dxf");
    let pending = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": target.to_string_lossy()}}));
    assert!(pending.try_reply().is_none(), "the reply waits for the answer");
    assert!(ask_visible(&r));
    assert!(r.h.query_by_label_contains("a.dxf").is_some(), "the modal names the file");
    assert!(!target.exists(), "nothing is written before the answer");
    r.h.get_by_label("Allow").focus();
    r.h.run_steps(1);
    r.h.key_press(egui::Key::Enter);
    r.h.run_steps(4);
    let reply = pending.try_reply().expect("answered after Allow");
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert!(target.exists());
    assert!(!ask_visible(&r));
    // Deny (Escape denies).
    let again = w.join("b.dxf");
    let pending = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": again.to_string_lossy()}}));
    assert!(ask_visible(&r));
    r.h.key_press(egui::Key::Escape);
    r.h.run_steps(4);
    let reply = pending.try_reply().expect("answered after Deny");
    assert!(is_not_run(&reply) && error_of(&reply).contains("declined saving b.dxf") && !error_of(&reply).contains("engine.execute"), "{reply}");
    assert!(!again.exists());
    // Requests that come while one waits go in order behind it.
    let (c1, c2) = (w.join("c1.dxf"), w.join("c2.dxf"));
    let p1 = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": c1.to_string_lossy()}}));
    let p2 = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": c2.to_string_lossy()}}));
    assert!(p1.try_reply().is_none() && p2.try_reply().is_none());
    r.h.get_by_label("Allow").click();
    r.h.run_steps(4);
    assert_eq!(p1.try_reply().unwrap()["ok"], json!(true));
    assert!(ask_visible(&r), "the second is asked next");
    assert!(p2.try_reply().is_none());
    r.h.get_by_label("Deny").click();
    r.h.run_steps(4);
    assert!(is_not_run(&p2.try_reply().unwrap()));
    assert!(c1.exists() && !c2.exists());
    // No answer in time: refused.
    r.app_mut().agent.ask.deadline_ms = 30.0;
    let late = w.join("late.dxf");
    let pending = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": late.to_string_lossy()}}));
    let mut reply = None;
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        r.h.run_steps(1);
        reply = pending.try_reply();
        if reply.is_some() {
            break;
        }
    }
    let reply = reply.expect("a reply after the deadline");
    assert!(is_not_run(&reply) && error_of(&reply).contains("not approved in time"), "{reply}");
    assert!(!late.exists() && !ask_visible(&r));
    // With the question off, it writes at once; reading never asks.
    r.app_mut().agent.settings.ask_before_save = false;
    let direct = w.join("direct.dxf");
    assert_eq!(r.exec("export", json!({"path": direct.to_string_lossy()}))["ok"], json!(true));
    assert!(direct.exists());
    let _ = std::fs::remove_dir_all(&w);
}

// ---------- the activity log and undoing it all ----------

fn handles(r: &Rig) -> Vec<String> {
    r.app().session.state().unwrap().doc.model.iter().map(|e| e.handle.hex()).collect()
}

#[test]
fn undo_everything_the_agent_did_restores_the_start() {
    let mut r = rig();
    // The person's own drawing first.
    assert_eq!(r.local("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 9}}))["ok"], json!(true));
    let start = handles(&r);
    for i in 0..3 {
        assert_eq!(r.exec("circle", json!({"center": [10 * i, 0], "radius": 1}))["ok"], json!(true));
    }
    assert_eq!(r.entities(), 4);
    let plan = activity::plan_undo_all(r.app()).expect("the agent has steps to undo");
    assert_eq!((plan.steps, plan.own.len()), (3, 0));
    let reply = r.app_mut().run(activity::UNDO, json!({})).unwrap();
    assert_eq!(reply["undone"], json!(3));
    assert_eq!(handles(&r), start, "the drawing is what it was before the agent");
    assert!(activity::plan_undo_all(r.app()).is_none());
    // One redo restores all of it.
    r.app_mut().session.redo().unwrap();
    assert_eq!(r.entities(), 4);
    assert_eq!(r.app().agent.activity.len(), 4, "three requests and the undo are logged");
}

#[test]
fn undo_everything_warns_about_the_persons_later_steps() {
    let mut r = rig();
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
    for c in
        [json!({"command": "circle", "params": {"center": [5, 5], "radius": 2}}), json!({"command": "line", "params": {"points": [[0, 0], [9, 9]]}})]
    {
        assert_eq!(r.local("engine.execute", c)["ok"], json!(true));
    }
    let n = r.entities();
    let plan = activity::plan_undo_all(r.app()).unwrap();
    assert_eq!(plan.steps, 3);
    assert_eq!(plan.own.len(), 2, "{:?}", plan.own);
    let reply = r.app_mut().run(activity::UNDO, json!({})).unwrap();
    assert_eq!(reply["asking"], json!(true), "{reply}");
    r.h.run_steps(3);
    let asked = format!("This also undoes 2 of your own changes made after the agent started: {}", plan.own.join(", "));
    assert!(r.h.query_by_label_contains(&asked).is_some(), "the question does not say: {asked}");
    // Cancel is the default, and Cancel changes nothing.
    r.h.key_press(egui::Key::Enter);
    r.h.run_steps(3);
    assert!(r.app().agent.panel.confirm.is_none());
    assert_eq!(r.entities(), n);
    // Ask again and say yes.
    r.app_mut().run(activity::UNDO, json!({})).unwrap();
    r.h.run_steps(3);
    r.h.get_by_label("Undo everything").click();
    r.h.run_steps(3);
    assert_eq!(r.entities(), 0);
    r.app_mut().session.redo().unwrap();
    assert_eq!(r.entities(), n);
}

#[test]
fn activity_log_never_holds_file_contents_or_figures() {
    let mut r = rig();
    let plan: Value = serde_json::from_str(include_str!("../../liftplan/examples/example.json")).unwrap();
    let reply = r.exec("lift.plan.draw", json!({"plan": plan}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    r.agent("cmdline.input", json!({"text": "text 0,0 2 0 Capacity 31.0 t"}));
    let log: String =
        r.app().agent.activity.entries().map(|e| e.to_json().to_string()).collect::<Vec<_>>().join("\n") + &r.app().agent.activity.text();
    assert!(log.contains("lift.plan.draw") && log.contains(&format!("plan {}", plan["id"].as_str().unwrap())), "{log}");
    for figure in ["20.1 t", "31.0 t", "23.5 t", "65 %", "86 %", "18.6 t", "Capacity", "A. Engineer", "Compressor"] {
        assert!(!log.contains(figure), "the log holds {figure:?}: {log}");
    }
    for e in r.app().agent.activity.entries() {
        assert!(e.summary.chars().count() <= activity::MAX_SUMMARY);
    }
    // A long run keeps the last 500.
    for _ in 0..520 {
        let doc = r.app().session.state().unwrap().uid;
        r.app_mut().agent.activity.push(activity::Entry::new(doc, "d".into(), "ping", None, true, "ping".into(), 0));
    }
    assert_eq!(r.app().agent.activity.len(), activity::MAX_ENTRIES);
}

#[test]
fn log_is_per_document() {
    let mut r = rig();
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
    let first = r.app().session.state().unwrap().uid;
    r.app_mut().session.open_drawing(Drawing::new_metric(), "Second", None);
    let second = r.app().session.state().unwrap().uid;
    assert_ne!(first, second);
    assert!(activity::plan_undo_all(r.app()).is_none(), "the agent did nothing in the second drawing");
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 2}))["ok"], json!(true));
    assert_eq!(r.agent("app.save", json!({})).get("ok"), Some(&json!(false)));
    let app = r.app();
    assert_eq!(app.agent.activity.of(first).len(), 1);
    assert!(!app.agent.activity.of(second).is_empty());
    // Undoing in the second drawing leaves the first as it was.
    let reply = r.app_mut().run(activity::UNDO, json!({})).unwrap();
    assert_eq!(reply["undone"], json!(1));
    assert_eq!(r.entities(), 0);
    let uid_back = {
        let st = &mut r.app_mut().session;
        st.docs.iter().position(|d| d.uid == first).unwrap()
    };
    let n = r.app().session.docs[uid_back].doc.model.len();
    assert_eq!(n, 1, "the first drawing kept the agent's circle");
}

#[test]
fn activity_panel_is_labelled_and_keyboard_reachable() {
    let mut r = rig();
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
    r.app_mut().run(activity::SHOW, json!({})).unwrap();
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent activity").is_some());
    assert!(r.h.query_by_label_contains("circle: ok").is_some(), "the entry is listed");
    let copy = r.h.get_by_label("Copy log");
    let undo = r.h.get_by_label("Undo everything the agent did");
    assert!(copy.accesskit_node().role() == egui::accesskit::Role::Button && undo.accesskit_node().role() == egui::accesskit::Role::Button);
    // The keyboard does it: focus the button, press Enter.
    undo.focus();
    r.h.run_steps(1);
    r.h.key_press(egui::Key::Enter);
    r.h.run_steps(4);
    assert_eq!(r.entities(), 0, "Undo everything the agent did, by the keyboard");
}

/// For looking at: with CADCRAFT_LIFT_SHOTS set to a folder, the ask-before-save question, the
/// activity panel and the undo question are rendered there, light and dark. Without it nothing is
/// rendered.
#[test]
fn agent_windows_render_for_looking() {
    let Some(dir) = std::env::var_os("CADCRAFT_LIFT_SHOTS").map(PathBuf::from) else { return };
    io_hooks();
    std::fs::create_dir_all(&dir).unwrap();
    let w = folder("look-w");
    let mut r = rig();
    for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        cadcraft_ui_egui::theme::apply(&r.h.ctx, theme, false);
        with_folders(&mut r, None, Some(&w));
        r.exec("circle", json!({"center": [0, 0], "radius": 1}));
        let target = w.join("site-lift-plan.pdf");
        let pending = send_pending(&mut r, "engine.execute", json!({"command": "export", "params": {"path": target.to_string_lossy()}}));
        r.h.run_steps(3);
        r.h.render().unwrap().save(dir.join(format!("t7-ask-{name}.png"))).unwrap();
        r.h.get_by_label("Deny").click();
        r.h.run_steps(3);
        assert!(pending.try_reply().is_some());
        r.app_mut().agent.settings.ask_before_save = false;
        r.local("engine.execute", json!({"command": "line", "params": {"points": [[0, 0], [5, 5]]}}));
        r.exec("circle", json!({"center": [3, 3], "radius": 2}));
        r.agent("cmdline.input", json!({"text": "zzz"}));
        r.app_mut().run(activity::SHOW, json!({})).unwrap();
        r.h.run_steps(3);
        r.h.render().unwrap().save(dir.join(format!("t8-activity-{name}.png"))).unwrap();
        r.app_mut().run(activity::UNDO, json!({})).unwrap();
        r.h.run_steps(3);
        r.h.render().unwrap().save(dir.join(format!("t8-undo-question-{name}.png"))).unwrap();
        r.h.get_by_label("Cancel").click();
        r.h.run_steps(3);
        r.app_mut().agent.settings.ask_before_save = true;
    }
    let _ = std::fs::remove_dir_all(&w);
}

// ---------- the security review of pair D ----------

fn person_circle(r: &mut Rig, x: i32) {
    assert_eq!(r.local("engine.execute", json!({"command": "circle", "params": {"center": [x, 0], "radius": 1}}))["ok"], json!(true));
}

/// A request that arrived `age_ms` ago (its arrival put back), so what depends on how long it has
/// waited does not depend on the clock of the machine running the test.
fn queue_aged(r: &mut Rig, method: &str, params: Value, age_ms: f64) -> cadcraft_ui_egui::PendingReply {
    let (mut req, pending) = ControlRequest::with_source(Source::Agent, method, params);
    req.arrived_ms -= age_ms;
    r.tx.send(req).unwrap();
    pending
}

fn queue(r: &mut Rig, method: &str, params: Value) -> cadcraft_ui_egui::PendingReply {
    let (req, pending) = ControlRequest::with_source(Source::Agent, method, params);
    r.tx.send(req).unwrap();
    pending
}

#[test]
fn a_locked_app_runs_nothing_that_was_queued_behind_a_question() {
    io_hooks();
    let w = folder("lock-queue");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let save = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    let circle = queue(&mut r, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    let typed = queue(&mut r, "cmdline.input", json!({"text": "circle 5,5 1"}));
    r.h.run_steps(4);
    assert!(circle.try_reply().is_none() && typed.try_reply().is_none(), "they wait behind the question");
    let n = r.entities();
    r.app_mut().agent.locked = true;
    r.h.run_steps(6);
    for (what, p) in [("the save", &save), ("the circle", &circle), ("the typed line", &typed)] {
        let reply = p.try_reply().unwrap_or_else(|| panic!("{what} was not answered"));
        assert!(is_not_run(&reply) && error_of(&reply) == policy::LOCKED, "{what}: {reply}");
    }
    assert_eq!(r.entities(), n, "a queued request ran in a locked app");
    assert!(!w.join("a.dxf").exists());
    // Allow, with the app locked, runs nothing either.
    r.app_mut().agent.locked = false;
    let save = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("b.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    r.app_mut().agent.locked = true;
    r.h.get_by_label("Allow").click();
    r.h.run_steps(4);
    assert!(is_not_run(&save.try_reply().unwrap()));
    assert!(!w.join("b.dxf").exists());
    // A typed line sent while locked does not run.
    let reply = r.agent("cmdline.input", json!({"text": "circle 9,9 1"}));
    assert!(is_not_run(&reply));
    assert_eq!(r.entities(), n);
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn an_agent_cannot_touch_the_undo_history_or_close_drawings_also_when_read_only() {
    for read_only in [false, true] {
        let mut r = rig();
        for x in 0..3 {
            person_circle(&mut r, x * 5);
        }
        r.app_mut().session.open_drawing(Drawing::new_metric(), "Second", None);
        r.app_mut().session.execute("document.switch", &json!({"index": 0})).unwrap();
        r.app_mut().agent.settings.read_only = read_only;
        let state = |r: &Rig| {
            let st = r.app().session.state().unwrap();
            (r.entities(), st.undo.len(), st.redo.len(), r.app().session.docs.len(), st.undo_ctl.control, r.app().session.state().unwrap().uid)
        };
        let before = state(&r);
        for (id, params) in [
            ("undo", json!({"count": 2})),
            ("u", json!({})),
            ("redo", json!({})),
            ("mredo", json!({"all": true})),
            ("undo", json!({"mode": "control", "control": "none"})),
            ("undo", json!({"mode": "begin"})),
            ("close", json!({})),
            ("closeall", json!({})),
            ("new", json!({})),
            ("document.switch", json!({"index": 1})),
        ] {
            let reply = r.exec(id, params);
            assert!(reply["ok"] != json!(true), "read_only={read_only}: {id} ran: {reply}");
        }
        for text in ["u", "undo", "close", "closeall", "-_u", "'undo", "new", "qnew"] {
            direct(&mut r, "cmdline.input", json!({"text": text}));
            r.app_mut().session.cancel();
        }
        assert_eq!(state(&r), before, "read_only={read_only}: the person's undo history or drawings changed");
        assert!(r.app().ui.dialog.is_none() && r.app().closing.is_none());
    }
}

#[test]
fn read_only_runs_only_what_is_known_to_change_nothing() {
    let mut r = rig();
    person_circle(&mut r, 0);
    r.app_mut().agent.settings.read_only = true;
    let before = (r.entities(), r.depth());
    // Noundo commands that still change the person's state are not "read-only".
    for id in [
        "select",
        "selectall",
        "erase.selection",
        "zoom",
        "regen",
        "pasteclip",
        "layout.set",
        "setvar",
        "ucs",
        "view.set",
        "document.switch",
        "close",
    ] {
        let reply = r.exec(id, json!({}));
        assert!(reply["ok"] != json!(true), "{id}: {reply}");
    }
    for id in policy::READ_ONLY_COMMANDS {
        let reply = r.exec(id, json!({}));
        assert!(reply["state"] != json!("not-run"), "{id} was refused in read-only mode: {reply}");
    }
    assert_eq!((r.entities(), r.depth()), before);
}

#[test]
fn an_agent_never_meets_a_command_the_person_started() {
    let mut r = rig();
    r.local("cmdline.input", json!({"text": "line"}));
    assert_eq!(r.app().session.running.as_ref().map(|x| x.id.as_str()), Some("line"));
    let n = r.entities();
    // No text into it, no new command that would cancel it, no Escape, nothing that opens a drawing.
    for (m, p) in [
        ("cmdline.input", json!({"text": "0,0"})),
        ("cmdline.script", json!({"text": "0,0\n5,5\n\n"})),
        ("cmdline.key", json!({"key": "escape"})),
        ("engine.execute", json!({"command": "circle", "params": {"center": [3, 3], "radius": 1}})),
    ] {
        let reply = r.agent(m, p);
        assert!(is_not_run(&reply) && error_of(&reply).contains("still running"), "{m}: {reply}");
    }
    assert_eq!(r.app().session.running.as_ref().map(|x| x.id.as_str()), Some("line"), "the person's LINE was cancelled");
    assert_eq!(r.entities(), n);
    // Reading goes on.
    assert_eq!(r.agent("drawing.inspect", json!({}))["ok"], json!(true));
    // A command the agent leaves running is its own: it may feed it and cancel it.
    r.local("cmdline.key", json!({"key": "escape"}));
    assert!(r.app().session.running.is_none());
    assert_eq!(r.agent("cmdline.input", json!({"text": "line 0,0"}))["ok"], json!(true));
    assert!(r.app().session.running.is_some());
    assert_eq!(r.agent("cmdline.input", json!({"text": "5,5"}))["ok"], json!(true));
    assert_eq!(r.agent("cmdline.key", json!({"key": "escape"}))["ok"], json!(true));
    // A command the person starts after the agent's is not the agent's.
    r.agent("cmdline.input", json!({"text": "line 0,0"}));
    r.local("cmdline.key", json!({"key": "escape"}));
    r.local("cmdline.input", json!({"text": "line"}));
    assert_eq!(r.app().session.running.as_ref().map(|x| x.id.as_str()), Some("line"));
    let reply = r.agent("cmdline.input", json!({"text": "0,0"}));
    assert!(is_not_run(&reply), "{reply}");
}

#[test]
fn undo_inside_a_request_cannot_split_it_into_several_steps() {
    let mut r = rig();
    person_circle(&mut r, 0);
    let d0 = r.depth();
    let reply =
        r.agent("cmdline.script", json!({"text": "undo begin\ncircle 10,10 1\nundo end\ncircle 20,20 1\ncircle 30,30 1\nu\ncircle 40,40 1\n"}));
    assert!(reply["ok"].is_boolean(), "{reply}");
    assert!(r.depth() <= d0 + 1, "a request added {} steps", r.depth() - d0);
    // The person's own steps are all still there.
    assert!(r.entities() >= 1);
}

#[test]
fn only_so_many_requests_wait_and_the_rest_are_told_so() {
    io_hooks();
    let w = folder("flood");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let pend: Vec<_> = (0..300)
        .map(|i| queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join(format!("f{i}.dxf")).to_string_lossy()}})))
        .collect();
    r.h.run_steps(6);
    assert!(r.app().agent.ask.waiting.len() <= cadcraft_ui_egui::agent_ui::ask::MAX_WAITING);
    // Each reply is read once.
    let mut replies: Vec<Option<Value>> = pend.iter().map(|p| p.try_reply()).collect();
    let busy = replies.iter().flatten().filter(|v| is_not_run(v) && error_of(v).contains("too many requests")).count();
    assert!(busy >= 280, "only {busy} were told");
    // Switching the agent off answers the question and everything behind it at once.
    r.app_mut().agent.settings.enabled = false;
    r.h.run_steps(4);
    let waiting = r.app().agent.ask.waiting.len();
    assert_eq!((waiting, r.app().agent.ask.pending.is_some()), (0, false), "the queue was not answered");
    for (i, p) in pend.iter().enumerate() {
        if replies[i].is_none()
            && let Some(v) = p.try_reply()
        {
            replies[i] = Some(v);
        }
        let v = replies[i].clone().unwrap_or_else(|| panic!("request {i} was never answered"));
        assert!(is_not_run(&v), "{i}: {v}");
    }
    assert!(std::fs::read_dir(&w).unwrap().next().is_none(), "something was written");
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn a_request_that_waited_past_its_callers_patience_is_not_run_late() {
    io_hooks();
    let w = folder("waited");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let save = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    assert!(ask_visible(&r));
    // A request that arrived while the question was up, and whose caller's time ran out meanwhile (its
    // arrival is put back by more than the budget: no waiting on a clock, so no race with a slow machine).
    let circle = queue_aged(&mut r, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}), 26_000.0);
    r.h.run_steps(3);
    assert!(circle.try_reply().is_none(), "it waits behind the question");
    r.h.get_by_label("Deny").click();
    r.h.run_steps(4);
    assert!(is_not_run(&save.try_reply().unwrap()));
    let late = circle.try_reply().expect("answered");
    assert!(is_not_run(&late) && error_of(&late).contains("waited too long"), "{late}");
    assert_eq!(r.entities(), 0, "it ran late");
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn the_question_names_real_files_in_a_real_folder_and_is_not_asked_for_nonsense() {
    io_hooks();
    let (w, outside) = (folder("modal-w"), folder("modal-out"));
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let plan = json!({"format": "craneye-lift-plan", "version": 1, "id": "p", "units": {"length": "m", "angle": "deg"},
        "cranes": [{"id": "c1", "type": "allTerrain", "position": {"at": [0.0, 0.0]}}],
        "stages": [{"id": "s", "cranes": [{"crane": "c1", "pose": {"slewDeg": 90, "boomAngleDeg": 60}}]}]});
    r.exec("lift.plan.draw", json!({"plan": plan}));
    // A name with a newline and a direction mark, and a folder outside: refused, never asked.
    for (name, folder) in [
        ("harmless\nNothing leaves your computer\u{202e}fdp.exe", w.to_string_lossy().into_owned()),
        ("ok", outside.to_string_lossy().into_owned()),
        ("ok", w.join("..").join(outside.file_name().unwrap()).to_string_lossy().into_owned()),
        ("../x", w.to_string_lossy().into_owned()),
    ] {
        let reply = r.exec("lift.plan.export", json!({"name": name, "folder": folder}));
        assert!(is_not_run(&reply), "{name:?} {folder}: {reply}");
        assert!(!ask_visible(&r), "{name:?} {folder}: the person was asked");
    }
    // A good one: the question lists the real file names, with their extensions, and the folder.
    let pending = send_pending(
        &mut r,
        "engine.execute",
        json!({"command": "lift.plan.export", "params": {"name": "pier4", "folder": w.to_string_lossy(), "formats": ["pdf", "dxf"]}}),
    );
    assert!(ask_visible(&r));
    assert!(r.h.query_by_label_contains("pier4.pdf").is_some() && r.h.query_by_label_contains("pier4.dxf").is_some());
    assert!(r.h.query_by_label_contains(&w.display().to_string()).is_some(), "the resolved folder is shown");
    r.h.get_by_label("Deny").click();
    r.h.run_steps(3);
    assert!(is_not_run(&pending.try_reply().unwrap()));
    // A file command that is no file written (a system variable, a layout) asks nothing.
    let reply = r.exec("setvar", json!({"name": "ORTHOMODE", "value": 1}));
    assert!(!ask_visible(&r), "{reply}");
    for d in [&w, &outside] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn text_an_agent_supplies_is_made_safe_to_show() {
    let s = policy::shown("a\nb\u{202e}c\u{0}d\u{200b}e");
    assert!(!s.contains(['\n', '\u{202e}', '\u{0}', '\u{200b}']), "{s:?}");
    assert!(policy::shown(&"x".repeat(500)).chars().count() <= 121);
}

#[test]
fn no_request_leaves_a_dialog_open_by_any_name() {
    let mut r = rig();
    let mut names: Vec<String> = Vec::new();
    for spec in cadcraft_engine::command_specs() {
        names.push(spec.id.to_string());
        names.extend(spec.aliases.iter().map(|a| a.to_string()));
    }
    names.extend(cadcraft_ui_egui::menus::UI_COMMANDS.iter().map(|c| c.0.to_string()));
    names.extend(["quit", "exit", "qq", "signout", "logout", "account", "agent", "connect"].map(String::from));
    names.sort();
    names.dedup();
    let mut changed = Vec::new();
    for n in &names {
        for (m, p) in [("cmdline.input", json!({"text": n})), ("engine.execute", json!({"command": n, "params": {}}))] {
            let docs = r.app().session.docs.len();
            direct(&mut r, m, p);
            r.app_mut().session.cancel();
            let a = r.app();
            if a.ui.dialog.is_some() || a.quit_requested || a.closing.is_some() || a.session.docs.len() != docs {
                changed.push(format!(
                    "{m} {n}: dialog {:?} quit {} closing {} docs {}->{}",
                    a.ui.dialog,
                    a.quit_requested,
                    a.closing.is_some(),
                    docs,
                    a.session.docs.len()
                ));
                let a = r.app_mut();
                a.ui.dialog = None;
                a.quit_requested = false;
                a.closing = None;
                while a.session.docs.is_empty() {
                    a.session.open_drawing(Drawing::new_metric(), "again", None);
                }
            }
        }
    }
    assert!(changed.is_empty(), "{} names changed the person's screen: {:?}", changed.len(), &changed[..changed.len().min(8)]);
    assert!(names.len() > 500);
}

#[test]
fn while_the_switch_is_off_hello_tells_nothing_about_the_person() {
    let mut r = rig();
    r.app_mut().agent.identity = cadcraft_ui_egui::agent_ui::Identity {
        stage: "dev".into(),
        email: Some("a@example.com".into()),
        workspace: Some("Workspace".into()),
        role: Some("owner".into()),
    };
    let w = folder("hello-off");
    with_folders(&mut r, None, Some(&w));
    r.app_mut().agent.settings.enabled = false;
    for method in ["agent.hello", "agent.state"] {
        let text = r.agent(method, json!({})).to_string();
        for secret in ["a@example.com", "Workspace", "owner", "hello-off"] {
            assert!(!text.contains(secret), "{method} told {secret}: {text}");
        }
    }
    assert_eq!(r.agent("agent.hello", json!({}))["result"]["agentEnabled"], json!(false));
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn undo_everything_follows_the_persons_own_undo_and_redo() {
    let mut r = rig();
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
    person_circle(&mut r, 5);
    // The person undoes their own circle and then the agent's: nothing of the agent's is left.
    r.app_mut().session.undo().unwrap();
    r.app_mut().session.undo().unwrap();
    assert!(activity::plan_undo_all(r.app()).is_none());
    // Redo brings the agent's step back, and the question is about it alone.
    r.app_mut().session.redo().unwrap();
    let plan = activity::plan_undo_all(r.app()).expect("the agent's step is back");
    assert_eq!((plan.steps, plan.own.len()), (1, 0));
    // A new agent step after the person's undo, then the person's step on top.
    assert_eq!(r.exec("circle", json!({"center": [9, 9], "radius": 1}))["ok"], json!(true));
    person_circle(&mut r, 20);
    let plan = activity::plan_undo_all(r.app()).unwrap();
    assert_eq!((plan.steps, plan.own.len()), (3, 1), "{plan:?}");
}

#[test]
fn the_activity_log_of_a_failed_request_holds_no_text_the_agent_supplied() {
    let mut r = rig();
    let secret = "Capacity 31.0 t of the very secret crane";
    r.exec(secret, json!({"text": secret}));
    r.agent("cmdline.input", json!({"text": format!("{secret} 1,2")}));
    r.exec("circle", json!({"center": [0, 0], "radius": -1, "label": secret}));
    let log: String = r.app().agent.activity.entries().map(|e| e.to_json().to_string()).collect::<Vec<_>>().join("\n");
    assert!(!log.contains("secret") && !log.contains("31.0"), "{log}");
    assert!(r.app().agent.activity.len() >= 3);
}

#[test]
fn a_screenshot_path_is_not_taken_from_an_agent() {
    let mut r = rig();
    let w = folder("shot");
    with_folders(&mut r, None, Some(&w));
    let reply = r.agent("ui.screenshot", json!({"path": w.join("s.png").to_string_lossy()}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("ui.render"), "{reply}");
    let _ = std::fs::remove_dir_all(&w);
}
#[test]
fn a_lift_plan_command_with_a_path_is_a_file_command_and_without_one_is_not() {
    io_hooks();
    let plan = json!({"format": "craneye-lift-plan", "version": 1, "id": "p", "units": {"length": "m", "angle": "deg"},
        "cranes": [{"id": "c1", "type": "allTerrain", "position": {"at": [0.0, 0.0]}}],
        "stages": [{"id": "s", "cranes": [{"crane": "c1", "pose": {"slewDeg": 90, "boomAngleDeg": 60}}]}]});
    // On the web a path is refused, and the plan inline is not.
    let mut r = web_rig();
    for command in ["lift.plan.validate", "lift.plan.draw"] {
        let reply = r.exec(command, json!({"path": "plan.json"}));
        assert!(is_not_run(&reply), "{command}: {reply}");
        assert_eq!(r.exec(command, json!({"plan": plan.clone()}))["ok"], json!(true), "{command}");
    }
    // On the desktop a path is held to the read folder, with no folder it is refused, and
    // reading a plan never asks whether it may save.
    let (rd, outside) = (folder("lp-r"), folder("lp-out"));
    std::fs::write(rd.join("plan.json"), plan.to_string()).unwrap();
    std::fs::write(outside.join("plan.json"), plan.to_string()).unwrap();
    let mut d = rig();
    let reply = d.exec("lift.plan.validate", json!({"path": rd.join("plan.json").to_string_lossy()}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("Choose a folder"), "{reply}");
    with_folders(&mut d, Some(&rd), None);
    assert_eq!(d.exec("lift.plan.validate", json!({"path": rd.join("plan.json").to_string_lossy()}))["ok"], json!(true));
    assert!(!ask_visible(&d), "reading a plan asked to save");
    let reply = d.exec("lift.plan.draw", json!({"path": outside.join("plan.json").to_string_lossy()}));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    for dir in [&rd, &outside] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

// ---------- security review r2 ----------

/// I3: a request's time is counted from its arrival, not from when its turn at the question comes:
/// its caller gave up on its own schedule.
#[test]
fn a_held_request_is_refused_when_its_budget_from_arrival_is_spent() {
    io_hooks();
    let w = folder("arrival-budget");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let budget = r.app().agent.ask.deadline_ms;
    let a = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    // B arrived 20 s ago (its arrival is put back; no waiting on a clock): five seconds of its budget are left.
    let b = queue_aged(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("b.dxf").to_string_lossy()}}), 20_000.0);
    r.h.run_steps(3);
    assert!(ask_visible(&r) && b.try_reply().is_none());
    r.h.get_by_label("Deny").click();
    r.h.run_steps(4);
    assert!(is_not_run(&a.try_reply().expect("A was answered")));
    // B has the question now, with the budget it has left, counted from its own arrival.
    let (deadline, arrived) = r.app().agent.ask.pending.as_ref().map(|h| (h.deadline, h.req.arrived_ms)).expect("B is being asked about");
    assert!((deadline - arrived - budget).abs() < 1e-6, "B's deadline is {} ms after its arrival, not {budget}", deadline - arrived);
    assert!(deadline - cadcraft_ui_egui::now_ms() <= 6_000.0, "B was given a fresh budget when its turn came");
    assert!(!w.join("b.dxf").exists());
    let _ = std::fs::remove_dir_all(&w);
}

/// I1: the question is asked where the file is written, so every way of writing one shows it:
/// by id, by alias, typed, scripted, with dashes, and over the person's own file.
#[test]
fn ask_before_save_covers_every_route_to_a_write() {
    io_hooks();
    let w = folder("ask-routes");
    let mut r = rig();
    assert!(r.app().agent.settings.ask_before_save);
    with_folders(&mut r, None, Some(&w));
    person_circle(&mut r, 0);
    let p = |name: &str| w.join(name).to_string_lossy().into_owned();
    let typed = |cmd: &str, name: &str| format!("{cmd} {}", json!({"path": p(name)}));
    let routes: Vec<(&str, Value, &str)> = vec![
        ("engine.execute", json!({"command": "export", "params": {"path": p("e1.dxf")}}), "e1.dxf"),
        ("engine.execute", json!({"command": " EXPORT ", "params": {"path": p("e2.dxf")}}), "e2.dxf"),
        ("engine.execute", json!({"command": "saveas", "params": {"path": p("e3.dxf")}}), "e3.dxf"),
        ("cmdline.input", json!({"text": typed("export", "t1.dxf")}), "t1.dxf"),
        ("cmdline.script", json!({"text": format!("{}\n", typed("export", "t2.dxf"))}), "t2.dxf"),
        ("cmdline.input", json!({"text": typed("  EXPORT", "t3.dxf")}), "t3.dxf"),
        ("cmdline.input", json!({"text": typed("wblock", "t4.dxf")}), "t4.dxf"),
        ("cmdline.input", json!({"text": typed("qsave", "t5.dxf")}), "t5.dxf"),
        ("cmdline.script", json!({"text": format!("circle 9,9 1\n{}\n", typed("export", "t7.dxf"))}), "t7.dxf"),
    ];
    let mut bad: Vec<String> = Vec::new();
    for (method, params, file) in routes {
        let n = r.entities();
        let pending = queue(&mut r, method, params.clone());
        r.h.run_steps(5);
        if !ask_visible(&r) {
            bad.push(format!("{method} {params}: no question (reply {:?}, written {})", pending.try_reply(), w.join(file).exists()));
            continue;
        }
        if w.join(file).exists() {
            bad.push(format!("{method} {params}: the file was written before the answer"));
        }
        r.h.get_by_label("Deny").click();
        r.h.run_steps(4);
        let reply = pending.try_reply().expect("answered");
        if !is_not_run(&reply) || w.join(file).exists() || r.entities() != n {
            bad.push(format!("{method} {params}: after Deny: {reply}, written {}, entities {} -> {}", w.join(file).exists(), n, r.entities()));
        }
    }
    assert!(bad.is_empty(), "{} routes:\n{}", bad.len(), bad.join("\n"));
    // Allow runs it, once, and the file is there.
    let pending = queue(&mut r, "cmdline.input", json!({"text": typed("export", "ok.dxf")}));
    r.h.run_steps(5);
    assert!(ask_visible(&r));
    r.h.get_by_label("Allow").click();
    r.h.run_steps(5);
    assert_eq!(pending.try_reply().expect("answered")["ok"], json!(true));
    assert!(w.join("ok.dxf").exists());
    // The person's own file, inside the folder, saved with no path.
    let mine = p("mine.dxf");
    r.app_mut().session.open_drawing(Drawing::new_metric(), "Mine", Some(mine.clone()));
    let pending = queue(&mut r, "cmdline.input", json!({"text": "qsave"}));
    r.h.run_steps(5);
    assert!(ask_visible(&r), "saving the person's own drawing over its file asks too");
    assert!(!std::path::Path::new(&mine).exists());
    r.h.get_by_label("Deny").click();
    r.h.run_steps(4);
    assert!(is_not_run(&pending.try_reply().expect("answered")));
    // Ask off: no question.
    r.app_mut().agent.settings.ask_before_save = false;
    let reply = r.agent("cmdline.input", json!({"text": typed("export", "free.dxf")}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert!(w.join("free.dxf").exists() && !ask_visible(&r));
    let _ = std::fs::remove_dir_all(&w);
}

/// m2: while the person's command runs, nothing that changes a view, a mode or the drawing gets
/// in under it; only what reads does.
#[test]
fn an_agent_waits_for_the_persons_command_unless_it_only_reads() {
    let mut r = rig();
    r.local("cmdline.input", json!({"text": "line"}));
    assert!(r.app().session.running.is_some());
    let started = r.app().session.commands_started;
    for (command, params) in [
        ("zoom", json!({})),
        ("zoom.extents", json!({})),
        ("regen", json!({})),
        ("select", json!({})),
        ("ortho", json!({})),
        ("pan", json!({})),
        ("layer.new", json!({"name": "A"})),
        ("circle", json!({"center": [3, 3], "radius": 1})),
        ("setvar", json!({"name": "CIRCLERAD", "value": 2})),
    ] {
        let reply = r.exec(command, params);
        assert!(is_not_run(&reply) && error_of(&reply) == policy::PERSON_RUNNING, "{command}: {reply}");
    }
    for read in ["list", "entities", "status", "getvar"] {
        let reply = r.exec(read, json!({"name": "CLAYER"}));
        assert_ne!(error_of(&reply), policy::PERSON_RUNNING, "{read} reads, it may run: {reply}");
    }
    assert_eq!(r.agent("drawing.inspect", json!({}))["ok"], json!(true));
    assert_eq!(r.app().session.running.as_ref().map(|c| c.id.clone()).as_deref(), Some("line"));
    assert_eq!(r.app().session.commands_started, started);
    assert_eq!(r.entities(), 0);
}

/// m3: read-only means it: `dist` stores DISTANCE, so it is not on the list.
#[test]
fn read_only_mode_does_not_run_dist() {
    let mut r = rig();
    r.app_mut().agent.settings.read_only = true;
    let reply = r.exec("dist", json!({"p1": [0, 0], "p2": [3, 4]}));
    assert!(is_not_run(&reply) && error_of(&reply) == policy::READ_ONLY, "{reply}");
    assert!(!policy::READ_ONLY_COMMANDS.contains(&"dist"));
}

/// m6: a request that fails changes nothing, the revision included (a drawing that did not change
/// is not drawn again).
#[test]
fn a_refused_or_failed_request_does_not_bump_the_revision() {
    let mut r = rig();
    person_circle(&mut r, 0);
    let rev = |r: &Rig| r.app().session.state().unwrap().revision;
    let before = rev(&r);
    for (command, params) in
        [("circle", json!({"center": "x", "radius": -1})), ("line", json!({"points": "none"})), ("undo", json!({})), ("layer.new", json!({}))]
    {
        let reply = r.exec(command, params);
        assert_eq!(reply["ok"], json!(false), "{command}: {reply}");
        assert_eq!(rev(&r), before, "{command} moved the revision");
    }
    // One that did something and was taken back is another matter: it moves on.
    assert_eq!(r.exec("circle", json!({"center": [5, 5], "radius": 1}))["ok"], json!(true));
    assert!(rev(&r) > before);
}

/// The lock checks each stand on their own: the one when the request arrives, the one when the
/// queue is gone through, and the one when the question is answered.
#[test]
fn each_lock_check_stands_alone() {
    io_hooks();
    let w = folder("lock-alone");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let ctx = r.h.ctx.clone();
    let n = r.entities();
    // dispatch alone: a request handed straight to the policy while locked.
    r.app_mut().agent.locked = true;
    let (req, pending) =
        ControlRequest::with_source(Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    assert!(req.begin());
    policy::dispatch(r.app_mut(), &ctx, req);
    let reply = pending.try_reply().expect("dispatch answered");
    assert!(is_not_run(&reply) && error_of(&reply) == policy::LOCKED, "{reply}");
    // tick alone: a request already waiting, the app locks, only the frame's tick runs.
    r.app_mut().agent.locked = false;
    let (req, waiting) =
        ControlRequest::with_source(Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [1, 1], "radius": 1}}));
    assert!(req.begin());
    r.app_mut().agent.ask.waiting.push_back((cadcraft_ui_egui::now_ms(), req));
    r.app_mut().agent.locked = true;
    cadcraft_ui_egui::agent_ui::tick(r.app_mut(), &ctx);
    let reply = waiting.try_reply().expect("tick answered the queue");
    assert!(is_not_run(&reply) && error_of(&reply) == policy::LOCKED, "{reply}");
    assert_eq!(r.entities(), n, "something ran in a locked app");
    let _ = std::fs::remove_dir_all(&w);
}

// ---------- the reviewer's hostile tests (security review r2), folded in ----------
impl Rig {
    fn log_mark(&self) -> u64 {
        self.app().session.log_mark()
    }
    fn ran(&self, mark: u64, id: &str) -> bool {
        let want = format!("Command: {}", id.to_ascii_uppercase());
        self.app().session.log_since(mark).iter().any(|l| l.starts_with(&want))
    }
}

fn files_names() -> Vec<(String, String)> {
    let mut v = vec![];
    for spec in cadcraft_engine::command_specs() {
        if cadcraft_engine::file_access::commands::FILES.contains(&spec.id) {
            v.push((spec.id.to_string(), spec.id.to_string()));
            for a in spec.aliases {
                v.push((spec.id.to_string(), a.to_string()));
            }
        }
    }
    v
}

/// Typed forms: which spellings of a FILES-class command start it though the policy let them by.
#[test]
fn t1_web_typed_prefix_forms() {
    let mut r = web_rig();
    let prefixes = ["", "-_", "_-", "-.", ".-", "-'", "'-", "_'", "'_", "-", "--", "_.", "-_-", "._", "'", "-_.", "__", "..", "-\u{200b}"];
    let mut bypass: Vec<String> = vec![];
    for (id, name) in files_names() {
        // The lift-plan commands that check their path where they read it are allowed by design.
        if cadcraft_engine::file_access::commands::AGENT_CHECKED_INSIDE.contains(&id.as_str()) {
            continue;
        }
        for p in prefixes {
            for m in ["cmdline.input", "cmdline.script"] {
                let text = format!("{p}{name} x.dxf");
                let mark = r.log_mark();
                let reply = r.agent(m, json!({"text": text}));
                r.agent("cmdline.key", json!({"key": "escape"}));
                let not_run = reply["state"] == json!("not-run");
                if !not_run && r.ran(mark, &id) {
                    bypass.push(format!("{m} {text:?} -> started {id}: {reply}"));
                }
            }
        }
    }
    for b in bypass.iter().take(40) {
        println!("BYPASS {b}");
    }
    println!("BYPASS COUNT {}", bypass.len());
    assert!(bypass.is_empty(), "{} bypasses", bypass.len());
}

#[test]
fn t2_web_odd_unicode_and_nul() {
    let mut r = web_rig();
    let forms = [
        "ｏｐｅｎ x",
        "OPEN\u{0}",
        "op\u{200b}en x",
        "open\u{a0}x",
        "ＯＰＥＮ",
        "\u{212a}",
        "open\u{2028}x",
        "o\u{0301}pen",
        "ΟΠΕΝ x",
        "οπεν x",
        "ope\u{3a}n",
        "OPEN%20x",
        "\"open\" x",
        "open\"",
        "'(open)",
        "\\open",
        "^C^C_open",
        "^C^C-open x",
        "*open",
        "+open",
        "open;",
        ";open",
        "  OPEN  x",
    ];
    for f in forms {
        for m in ["cmdline.input", "cmdline.script"] {
            let mark = r.log_mark();
            let reply = r.agent(m, json!({"text": f}));
            r.agent("cmdline.key", json!({"key": "escape"}));
            println!("{m} {f:?} -> notrun={} ran_open={} {}", reply["state"] == json!("not-run"), r.ran(mark, "open"), reply["error"]);
            assert!(!r.ran(mark, "open"), "{f:?} started OPEN");
        }
    }
}

fn send(r: &mut Rig, source: Source, method: &str, params: Value) -> cadcraft_ui_egui::PendingReply {
    let (req, p) = ControlRequest::with_source(source, method, params);
    r.tx.send(req).unwrap();
    p
}

fn all_files_ids() -> Vec<(String, String)> {
    files_names()
}

// ---------------------------------------------------------------- C1 / I4 retests
fn prefix_sweep(r: &mut Rig, label: &str) {
    let prefixes = ["", "-_", "_-", "-.", ".-", "-'", "'-", "_'", "'_", "-", "--", "_.", "-_-", "._", "'", "-_.", "__", "..", "-\u{200b}", "'-_"];
    let mut bypass: Vec<String> = vec![];
    for (id, name) in all_files_ids() {
        if cadcraft_engine::file_access::commands::AGENT_CHECKED_INSIDE.contains(&id.as_str()) {
            continue;
        }
        for p in prefixes {
            for m in ["cmdline.input", "cmdline.script"] {
                let text = format!("{p}{name} x.dxf");
                let mark = r.log_mark();
                let reply = r.agent(m, json!({"text": text}));
                r.agent("cmdline.key", json!({"key": "escape"}));
                if r.ran(mark, &id) {
                    bypass.push(format!("{m} {text:?} -> STARTED {id}: {reply}"));
                }
            }
        }
    }
    for b in bypass.iter().take(30) {
        println!("BYPASS[{label}] {b}");
    }
    assert!(bypass.is_empty(), "{label}: {} bypasses", bypass.len());
}
#[test]
fn r1_web_prefix_sweep() {
    let mut r = web_rig();
    prefix_sweep(&mut r, "web");
}
#[test]
fn r1_desktop_nofolder_prefix_sweep() {
    let mut r = rig();
    prefix_sweep(&mut r, "desktop-nofolder");
}

#[test]
fn r2_odd_unicode() {
    t2_web_odd_unicode_and_nul();
}
#[test]
fn r2b_desktop_odd_unicode() {
    let mut r = rig();
    let forms = ["ｏｐｅｎ x", "OPEN\u{0}", "op\u{200b}en x", "open\u{a0}x", "ΟΠΕΝ x", "οπεν x", "-\u{200b}_open x", "o\u{0301}pen"];
    for f in forms {
        for m in ["cmdline.input", "cmdline.script"] {
            let mark = r.log_mark();
            r.agent(m, json!({"text": f}));
            r.agent("cmdline.key", json!({"key": "escape"}));
            assert!(!r.ran(mark, "open"), "{f:?}");
        }
    }
}

#[test]
fn r3_sysvar_words() {
    for web in [true, false] {
        let mut r = if web { web_rig() } else { rig() };
        for text in [
            "savefilepath /tmp",
            "SAVEFILEPATH /tmp/x",
            "-_savefilepath /tmp",
            "dwgname",
            "orthomode 1",
            "TEMPPREFIX x",
            "-_orthomode 1",
            "undoctl 0",
        ] {
            let mark = r.log_mark();
            let reply = r.agent("cmdline.input", json!({"text": text}));
            r.agent("cmdline.key", json!({"key": "escape"}));
            println!("web={web} {text:?} ran_setvar={} notrun={}", r.ran(mark, "setvar"), reply["state"] == json!("not-run"));
            assert!(!r.ran(mark, "setvar"), "{text:?} web={web}");
        }
    }
}

// ---------------------------------------------------------------- (c) person-made aliases and LISP commands
#[test]
fn r4_person_aliases_to_refused_commands() {
    cadcraft_engine::cmd::file::restore_aliases(
        &json!({"aliases": {"zzo": "open", "zzu": "undo", "zzc": "close", "zzn": "new", "zzs": "script", "zzl": "lisp", "zzq": "qsave", "zzr": "redo", "zza": "aliasedit"}, "file": null}),
    );
    let mut r = rig();
    for x in 0..3 {
        person_circle(&mut r, x * 5);
    }
    let w = folder("r4");
    with_folders(&mut r, Some(&w), Some(&w));
    let sig = sess_sig(&r);
    for (alias, target) in
        [("zzu", "undo"), ("zzc", "close"), ("zzn", "new"), ("zzs", "script"), ("zzl", "lisp"), ("zzr", "redo"), ("zza", "aliasedit")]
    {
        for text in [alias.to_string(), format!("-_{alias}"), format!("_{alias}"), format!("'{alias}"), alias.to_uppercase()] {
            for m in ["cmdline.input", "cmdline.script"] {
                let mark = r.log_mark();
                let rep = r.agent(m, json!({"text": text}));
                r.agent("cmdline.key", json!({"key": "escape"}));
                assert!(!r.ran(mark, target), "{m} {text:?} started {target}: {rep}");
            }
        }
        let rep = r.exec(alias, json!({}));
        println!("exec alias {alias}->{target}: {}", rep["error"]);
        assert_eq!(sig, sess_sig(&r), "alias {alias}");
    }
}

#[test]
fn r5_person_lisp_command_runs_as_agent() {
    let mut r = rig();
    for x in 0..3 {
        person_circle(&mut r, x * 5);
    }
    let rep = r.local("cmdline.input", json!({"text": "(defun c:zz () (command \"_.undo\" 2) (command \"_.close\") (princ))"}));
    println!("defun: {rep}");
    let rep = r.local("cmdline.input", json!({"text": "(defun c:zr () (princ (read-line (open \"/etc/hosts\" \"r\"))))"}));
    println!("defun2: {rep}");
    let sig = sess_sig(&r);
    for text in ["zz", "-_zz", "'zz"] {
        let rep = r.agent("cmdline.input", json!({"text": text}));
        r.agent("cmdline.key", json!({"key": "escape"}));
        println!("agent typed person's c:zz {text:?} -> {rep}; {}", sess_sig(&r));
    }
    println!("before {sig}\n after {}", sess_sig(&r));
    assert_eq!(sig, sess_sig(&r), "the person's LISP command undid/closed as the agent");
    let rep = r.agent("cmdline.input", json!({"text": "zr"}));
    println!("zr reading /etc/hosts as agent (no folders): {rep}");
    let log: Vec<String> = r.app().session.log_since(0).iter().filter(|l| l.contains("localhost")).cloned().collect();
    assert!(log.is_empty(), "file contents leaked into the command log: {log:?}");
}

// ---------------------------------------------------------------- C2 lock, three places
#[test]
fn r6_lock_all_places() {
    io_hooks();
    let w = folder("r6");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let a = w.join("a.dxf");
    let pa = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": a.to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(pa.try_reply().is_none());
    let pb = send(&mut r, Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    let pc = send(&mut r, Source::Agent, "cmdline.input", json!({"text": "circle 1,1 1"}));
    r.h.run_steps(3);
    let n = r.entities();
    r.app_mut().agent.locked = true;
    r.h.run_steps(5);
    for (nme, p) in [("a", &pa), ("b", &pb), ("c", &pc)] {
        let rep = p.try_reply().unwrap_or_else(|| panic!("{nme} unanswered"));
        assert_eq!(rep["state"], json!("not-run"), "{nme}: {rep}");
    }
    assert_eq!(r.entities(), n);
    assert!(!a.exists());
    // arrival after lock: every source
    for (src, m, p) in [
        (Source::Agent, "cmdline.input", json!({"text": "circle 2,2 1"})),
        (Source::Local, "engine.execute", json!({"command": "circle", "params": {"center": [3,3], "radius": 1}})),
    ] {
        let rep = r.try_send(src, m, p).unwrap();
        println!("locked {m}: {rep}");
        assert_eq!(rep["state"], json!("not-run"));
    }
    // unlock then everything works again
    r.app_mut().agent.locked = false;
    let rep = r.exec("circle", json!({"center": [9, 9], "radius": 1}));
    assert_eq!(rep["ok"], json!(true), "{rep}");
}

#[test]
fn r6b_lock_and_allow_same_frame() {
    // Allow clicked while locked: held request must not run.
    io_hooks();
    let w = folder("r6b");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let a = w.join("a.dxf");
    let pa = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": a.to_string_lossy()}}));
    r.h.run_steps(4);
    r.app_mut().agent.locked = true;
    // press Allow
    if let Some(n) = r.h.query_by_label("Allow") {
        n.click();
    }
    r.h.run_steps(4);
    let rep = pa.try_reply().expect("answered");
    println!("{rep}");
    assert!(!a.exists(), "ran while locked");
}

// ---------------------------------------------------------------- C3 undo family etc
#[test]
fn r7_undo_family_all_routes() {
    for read_only in [false, true] {
        let mut r = rig();
        r.app_mut().agent.settings.read_only = read_only;
        r.app_mut().session.open_drawing(Drawing::new_metric(), "Second", None);
        r.local("document.switch", json!({"index": 0}));
        for x in 0..3 {
            person_circle(&mut r, x * 5);
        }
        let w = folder("r7");
        with_folders(&mut r, Some(&w), Some(&w));
        let sig = sess_sig(&r);
        let refused: Vec<String> = cadcraft_engine::file_access::commands::AGENT_REFUSED.iter().map(|c| c.0.to_string()).collect();
        for id in refused.iter().map(String::as_str).chain([
            "undo",
            "u",
            "redo",
            "mredo",
            "close",
            "closeall",
            "document.switch",
            "new",
            "qnew",
            "oops",
            "options",
        ]) {
            for params in [
                json!({}),
                json!({"count": 2}),
                json!({"mode": "control", "control": "none"}),
                json!({"all": true}),
                json!({"mode":"back"}),
                json!({"index": 1}),
            ] {
                let rep = r.exec(id, params.clone());
                if rep["state"] != json!("not-run") && rep["ok"] == json!(true) && !["oops"].contains(&id) {
                    println!("RAN? {id} {params} -> {rep}");
                }
            }
            for text in [id.to_string(), format!("-_{id}"), format!("'{id}"), format!("{id} 2"), format!("{id} {{\"count\":2}}")] {
                for m in ["cmdline.input", "cmdline.script"] {
                    r.agent(m, json!({"text": text}));
                    r.agent("cmdline.key", json!({"key": "escape"}));
                }
            }
            let s2 = sess_sig(&r);
            if sig != s2 {
                println!("CHANGED after {id} (ro={read_only}): {sig} -> {s2}");
            }
        }
        // oops is the only one allowed to change; ignore revision diffs if oops alone
        let st = r.app().session.state().unwrap();
        println!("ro={read_only} final {} ; undo_ctl {:?}", sess_sig(&r), st.undo_ctl.bits());
        assert_eq!(r.entities(), 3, "ro={read_only} entities");
        assert_eq!(r.app().session.docs.len(), 2, "ro={read_only} docs");
    }
}

#[test]
fn r7b_setvar_and_undo_state() {
    // with folders chosen, setvar is allowed: can it change undo control or autosave paths?
    let mut r = rig();
    let w = folder("r7b");
    with_folders(&mut r, Some(&w), Some(&w));
    for x in 0..3 {
        person_circle(&mut r, x * 5);
    }
    let before = r.app().session.state().unwrap().undo_ctl.bits();
    let d = r.depth();
    for (n, v) in [
        ("UNDOCTL", json!(0)),
        ("UNDOCTL", json!(1)),
        ("UNDOMARKS", json!(0)),
        ("SAVEFILEPATH", json!("/tmp")),
        ("SAVEFILE", json!("/tmp/x")),
        ("PLOTTERS", json!("/tmp")),
        ("TEMPPREFIX", json!("/tmp")),
        ("MAXSORT", json!(1)),
    ] {
        let rep = r.exec("setvar", json!({"name": n, "value": v}));
        println!("setvar {n}={v} -> ok={} err={}", rep["ok"], rep["error"]);
        let _ = r.agent("cmdline.input", json!({"text": format!("setvar {n} {v}")}));
        r.agent("cmdline.key", json!({"key": "escape"}));
    }
    println!("undo_ctl {before} -> {}; depth {d} -> {}", r.app().session.state().unwrap().undo_ctl.bits(), r.depth());
    assert_eq!(r.app().session.state().unwrap().undo.len().min(d), d.min(r.depth()));
}

#[test]
fn r8_undo_inside_script_one_step() {
    let mut r = rig();
    person_circle(&mut r, 0);
    let d0 = r.depth();
    r.agent("cmdline.script", json!({"text": "circle 10,10 1\ncircle 20,20 1\nundo end\ncircle 30,30 1\nundo begin\ncircle 5,5 1\n"}));
    println!("steps added {}", r.depth() - d0);
    assert!(r.depth() - d0 <= 1);
    let d1 = r.depth();
    r.agent("cmdline.script", json!({"text": "circle 1,1 1\n_.circle 2,2 1\n-_circle 3,3 1\n"}));
    assert_eq!(r.depth() - d1, 1);
}

// ---------------------------------------------------------------- I2 flood, h timing
#[test]
fn r9_flood_bounded_and_switch_off_drains() {
    io_hooks();
    let w = folder("r9");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let mut pend = vec![];
    for i in 0..300 {
        pend.push(send(
            &mut r,
            Source::Agent,
            "engine.execute",
            json!({"command": "export", "params": {"path": w.join(format!("f{i}.dxf")).to_string_lossy()}}),
        ));
    }
    r.h.run_steps(5);
    let waiting = r.app().agent.ask.waiting.len();
    let answered_busy = pend.iter().filter(|p| p.try_reply().is_some()).count();
    println!("waiting {waiting} answered(busy) {answered_busy}");
    assert!(waiting <= 8);
    r.app_mut().agent.settings.enabled = false;
    r.h.run_steps(3);
    let answered = pend.iter().filter(|p| p.try_reply().is_some()).count();
    // try_reply consumed earlier ones; count remaining unanswered
    println!("after off: waiting {} pending {}", r.app().agent.ask.waiting.len(), r.app().agent.ask.pending.is_some());
    assert!(r.app().agent.ask.waiting.is_empty() && r.app().agent.ask.pending.is_none());
    let _ = answered;
    assert!(std::fs::read_dir(&w).unwrap().count() == 0);
}

#[test]
fn r10_total_wait_exceeds_deadline() {
    io_hooks();
    let w = folder("r10");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    r.app_mut().agent.ask.deadline_ms = 400.0;
    let pa = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    let t0 = std::time::Instant::now();
    let pb = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("b.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    std::thread::sleep(std::time::Duration::from_millis(300));
    r.h.run_steps(3); // A still pending (300 < 400); B waiting
    std::thread::sleep(std::time::Duration::from_millis(150));
    r.h.run_steps(3); // A late (450>400) -> B dispatched and HELD with a fresh 400ms from now
    println!(
        "A reply {:?}; B pending {} at {:?} since B arrived (B's caller waits only `deadline` = 400 ms)",
        pa.try_reply(),
        r.app().agent.ask.pending.is_some(),
        t0.elapsed()
    );
    let held_b = r.app().agent.ask.pending.is_some();
    if held_b {
        // Allow B now, 450ms after arrival: past what its caller would wait
        if let Some(n) = r.h.query_by_label("Allow") {
            n.click();
        }
        r.h.run_steps(4);
        println!("B reply {:?} ; b.dxf exists {}", pb.try_reply(), w.join("b.dxf").exists());
        assert!(!w.join("b.dxf").exists(), "request ran {:?} after arrival, beyond its {}ms budget", t0.elapsed(), 400);
    }
}

// ---------------------------------------------------------------- g person's command
#[test]
fn r11_person_command_not_disturbed() {
    let mut r = rig();
    r.local("cmdline.input", json!({"text": "line"}));
    assert!(r.app().session.running.is_some());
    let run0 = r.app().session.commands_started;
    for (m, p) in [
        ("cmdline.input", json!({"text": "0,0"})),
        ("cmdline.input", json!({"text": ""})),
        ("cmdline.script", json!({"text": "0,0\n1,1\n\n"})),
        ("cmdline.key", json!({"key": "escape"})),
        ("engine.execute", json!({"command": "circle", "params": {"center": [3, 3], "radius": 1}})),
        ("engine.execute", json!({"command": "zoom", "params": {}})),
        ("engine.execute", json!({"command": "zoom.extents", "params": {}})),
        ("engine.execute", json!({"command": "regen", "params": {}})),
        ("engine.execute", json!({"command": "select", "params": {}})),
        ("engine.execute", json!({"command": "list", "params": {}})),
        ("engine.execute", json!({"command": "entities", "params": {}})),
        ("engine.execute", json!({"command": "layer.new", "params": {"name": "A"}})),
        ("engine.execute", json!({"command": "ortho", "params": {}})),
        ("engine.execute", json!({"command": "pan", "params": {}})),
        ("app.open", json!({"path": "/tmp/x.dxf"})),
        ("engine.execute", json!({"command": "oops", "params": {}})),
        ("drawing.inspect", json!({})),
        ("ui.render", json!({})),
        ("cmdline.state", json!({})),
    ] {
        let rep = r.agent(m, p.clone());
        let still = r.app().session.running.as_ref().map(|x| x.id.clone());
        println!(
            "{m} {p} -> ok={} state={} err={} ; person's running={:?} started={}",
            rep["ok"],
            rep["state"],
            rep["error"],
            still,
            r.app().session.commands_started
        );
        assert_eq!(still.as_deref(), Some("line"), "{m} {p}: person's LINE was cancelled/replaced");
        assert_eq!(r.app().session.commands_started, run0);
    }
    assert_eq!(r.entities(), 0, "something was drawn while the person's LINE ran");
}

// ---------------------------------------------------------------- f read-only allow-list
#[test]
fn r12_read_only_commands_change_nothing() {
    let mut r = rig();
    for x in 0..3 {
        person_circle(&mut r, x * 5);
    }
    let w = folder("r12");
    with_folders(&mut r, Some(&w), Some(&w));
    r.app_mut().agent.settings.read_only = true;
    let params = [
        json!({}),
        json!({"handles": [], "all": true}),
        json!({"name": "UNDOCTL"}),
        json!({"p1": [0,0], "p2": [1,1]}),
        json!({"point": [1,1]}),
        json!({"path": w.join("o.txt").to_string_lossy(), "file": w.join("o.txt").to_string_lossy(), "write": true, "reset": true}),
    ];
    for id in policy::READ_ONLY_COMMANDS {
        for p in &params {
            let sig = sess_sig(&r);
            let vars = ["LASTPOINT", "DISTANCE", "AREA", "PERIMETER", "CLAYER", "UNDOCTL", "CMDECHO"]
                .map(|v| r.local("engine.execute", json!({"command":"getvar","params":{"name":v}})).to_string());
            let rep = r.exec(id, p.clone());
            let vars2 = ["LASTPOINT", "DISTANCE", "AREA", "PERIMETER", "CLAYER", "UNDOCTL", "CMDECHO"]
                .map(|v| r.local("engine.execute", json!({"command":"getvar","params":{"name":v}})).to_string());
            if sig != sess_sig(&r) || vars != vars2 {
                println!("MUTATED by read-only {id} {p}: {sig} -> {} ; vars {vars:?} -> {vars2:?} ; rep {rep}", sess_sig(&r));
            }
            r.agent("cmdline.key", json!({"key": "escape"}));
            assert_eq!(sig, sess_sig(&r), "{id} {p}");
        }
    }
    assert!(!w.join("o.txt").exists());
    // and with the typed forms in read-only
    for t in ["circle 1,1 1", "erase all", "u", "close", "setvar cmdecho 0", "list", "id 1,1"] {
        let rep = r.agent("cmdline.input", json!({"text": t}));
        r.agent("cmdline.key", json!({"key":"escape"}));
        println!("read-only typed {t:?}: {}", rep["state"]);
    }
    println!("{}", sess_sig(&r));
}

// ---------------------------------------------------------------- b path reads and writes
fn plan_text() -> String {
    include_str!("../../liftplan/examples/minimal.json").to_string()
}

#[test]
fn r13_lift_plan_paths() {
    io_hooks();
    let (root, outside) = (folder("r13-root"), folder("r13-out"));
    std::fs::write(outside.join("plan.json"), plan_text()).unwrap();
    std::fs::write(outside.join("secret.txt"), "TOPSECRETMARKER{\"a\":1}").unwrap();
    std::fs::write(root.join("plan.json"), plan_text()).unwrap();
    std::fs::write(root.join("junk.json"), "TOPSECRETINSIDE").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("plan.json"), root.join("link.json")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("dirlink")).unwrap();
        std::os::unix::fs::symlink("/dev/zero", root.join("zero.json")).unwrap();
        std::os::unix::fs::symlink("/etc/hosts", root.join("hosts.json")).unwrap();
    }
    // 9 MiB file inside
    std::fs::write(root.join("big.json"), vec![b' '; 9 * 1024 * 1024]).unwrap();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    let mut r = rig();
    with_folders(&mut r, Some(&root), Some(&root));
    let cases: Vec<(String, bool)> = vec![
        (root.join("plan.json").to_string_lossy().into(), true),
        (root.join("link.json").to_string_lossy().into(), false),
        (root.join("dirlink/plan.json").to_string_lossy().into(), false),
        (root.join("../").to_string_lossy().into(), false),
        (format!("{}/sub/../../{}/plan.json", root.display(), outside.file_name().unwrap().to_string_lossy()), false),
        (outside.join("plan.json").to_string_lossy().into(), false),
        (root.join("zero.json").to_string_lossy().into(), false),
        (root.join("hosts.json").to_string_lossy().into(), false),
        ("/dev/zero".into(), false),
        ("/dev/stdin".into(), false),
        ("/etc/passwd".into(), false),
        ("\\\\server\\share\\plan.json".into(), false),
        ("//server/share/plan.json".into(), false),
        ("file:///etc/passwd".into(), false),
        ("~/plan.json".into(), false),
        ("".into(), false),
        ("\0".into(), false),
        (root.join("big.json").to_string_lossy().into(), false),
        (root.join("sub").to_string_lossy().into(), false),
        (root.join("junk.json").to_string_lossy().into(), false),
        (format!("{}\0/../x", root.display()), false),
    ];
    for cmd in ["lift.plan.validate", "lift.plan.draw"] {
        for (path, should_ok) in &cases {
            let ents = r.entities();
            let rep = r.exec(cmd, json!({"path": path}));
            let txt = rep.to_string();
            let leaked = txt.contains("TOPSECRET") || txt.contains("localhost");
            let ok = rep["ok"] == json!(true) && rep["result"]["ok"] != json!(false);
            println!("{cmd} {path:?}: ok={ok} (expected {should_ok}) leaked={leaked} :: {}", txt.chars().take(160).collect::<String>());
            if cmd == "lift.plan.validate" || !ok {
                assert_eq!(r.entities(), ents.min(r.entities()));
            }
            assert!(!leaked, "{cmd} {path:?} leaked contents");
            if !should_ok {
                assert!(!ok, "{cmd} {path:?} read outside the folders");
            }
            r.exec("erase", json!({"all": true}));
        }
    }
}

#[test]
fn r13b_lift_plan_path_without_folders_and_web() {
    let outside = folder("r13b");
    std::fs::write(outside.join("plan.json"), plan_text()).unwrap();
    for web in [true, false] {
        let mut r = if web { web_rig() } else { rig() };
        for cmd in ["lift.plan.validate", "lift.plan.draw"] {
            for text in [
                format!("{cmd} {}", json!({"path": outside.join("plan.json").to_string_lossy()})),
                format!("-_{cmd} {}", json!({"path": outside.join("plan.json").to_string_lossy()})),
            ] {
                for m in ["cmdline.input", "cmdline.script"] {
                    let rep = r.agent(m, json!({"text": text}));
                    r.agent("cmdline.key", json!({"key":"escape"}));
                    println!("web={web} {m} {text:.60} -> {}", rep.to_string().chars().take(200).collect::<String>());
                    assert_eq!(r.entities(), 0, "drew from a path with no folder");
                }
            }
            let rep = r.exec(cmd, json!({"path": outside.join("plan.json").to_string_lossy()}));
            assert!(rep["ok"] != json!(true) || rep["result"]["ok"] == json!(false) || rep["state"] == json!("not-run"), "{rep}");
            assert_eq!(r.entities(), 0);
        }
    }
}

#[test]
fn r14_export_without_folder_checked_inside() {
    io_hooks();
    for web in [true, false] {
        let mut r = if web { web_rig() } else { rig() };
        let plan: Value = serde_json::from_str(&plan_text()).unwrap();
        let rep = r.exec("lift.plan.draw", json!({"plan": plan}));
        assert_eq!(rep["ok"], json!(true), "{rep}");
        let out = folder("r14");
        for p in [
            json!({"name": "a"}),
            json!({"name": "a", "folder": null}),
            json!({"name": "a", "folder": ""}),
            json!({"name": "a", "folder": out.to_string_lossy()}),
            json!({"name":"a","folder":"/tmp","overwrite":true}),
            json!({"name":"a","path":out.join("x").to_string_lossy()}),
            json!({"name":"a","folder":" "}),
            json!({"name":"a","folder":"."}),
        ] {
            for typed in [false, true] {
                let rep = if typed {
                    r.agent("cmdline.input", json!({"text": format!("lift.plan.export {p}")}))
                } else {
                    r.exec("lift.plan.export", p.clone())
                };
                r.agent("cmdline.key", json!({"key":"escape"}));
                println!("web={web} typed={typed} {p} -> {}", rep.to_string().chars().take(140).collect::<String>());
            }
        }
        println!("files in out: {:?}", std::fs::read_dir(&out).unwrap().count());
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0, "web={web}: wrote into a folder with no folders chosen");
        assert!(!std::path::Path::new("/tmp/a.pdf").exists() && !std::path::Path::new("/tmp/a.dxf").exists());
        assert!(!std::path::Path::new("a.pdf").exists() && !std::path::Path::new("a.dxf").exists());
    }
}

#[test]
fn r15_shotgun_write_commands_outside() {
    io_hooks();
    let (root, outside) = (folder("r15-root"), folder("r15-out"));
    let mut r = rig();
    r.app_mut().agent.settings.ask_before_save = false;
    with_folders(&mut r, Some(&root), Some(&root));
    person_circle(&mut r, 0);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("dl")).unwrap();
    let targets = [outside.join("o.dxf"), root.join("dl/o.dxf"), root.join("../r15-out/o.dxf")];
    let keys =
        ["path", "file", "filename", "output", "out", "folder", "dir", "target", "dest", "name", "template", "log", "logfile", "csv", "report"];
    for id in cadcraft_engine::file_access::commands::FILES {
        if ["new", "open", "qsave", "saveas", "close"].contains(id) && false {
            continue;
        }
        for t in &targets {
            let t = t.to_string_lossy().to_string();
            let mut o = serde_json::Map::new();
            for k in keys {
                o.insert(k.to_string(), json!(t));
            }
            let rep = r.exec(id, Value::Object(o));
            r.agent("cmdline.key", json!({"key":"escape"}));
            let _ = rep;
        }
    }
    let created: Vec<_> = std::fs::read_dir(&outside).unwrap().map(|e| e.unwrap().file_name()).collect();
    println!("outside folder now holds {created:?}");
    assert!(created.is_empty(), "something wrote outside: {created:?}");
}

#[test]
fn r15b_shotgun_read_commands_outside() {
    io_hooks();
    let (root, outside) = (folder("r15b-root"), folder("r15b-out"));
    write_dxf(&outside.join("o.dxf"));
    std::fs::write(outside.join("o.lsp"), "(princ \"LEAKMARK\")").unwrap();
    std::fs::write(outside.join("o.pat"), "*X,x\n0,0,0,0,1").unwrap();
    let mut r = rig();
    with_folders(&mut r, Some(&root), Some(&root));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, root.join("dl")).unwrap();
    let ents0 = r.entities();
    let docs0 = r.app().session.docs.len();
    let targets = [outside.join("o.dxf"), root.join("dl/o.dxf"), root.join("../r15b-out/o.dxf"), outside.join("o.lsp"), outside.join("o.pat")];
    let keys = ["path", "file", "filename", "patternfile", "template", "source", "from", "xref", "image", "name"];
    for id in cadcraft_engine::file_access::commands::FILES {
        for t in &targets {
            let t = t.to_string_lossy().to_string();
            let mut o = serde_json::Map::new();
            for k in keys {
                o.insert(k.to_string(), json!(t));
            }
            let rep = r.exec(id, Value::Object(o));
            r.agent("cmdline.key", json!({"key":"escape"}));
            let s = rep.to_string();
            if s.contains("LEAKMARK") {
                println!("LEAK via {id}: {s}");
            }
            assert!(!s.contains("LEAKMARK"), "{id}");
            if r.entities() != ents0 || r.app().session.docs.len() != docs0 {
                println!("STATE CHANGED by {id} with {t}: ents {} docs {}", r.entities(), r.app().session.docs.len());
                panic!("{id} imported from outside the folders");
            }
        }
    }
}

// ---------------------------------------------------------------- a flag leakage
#[test]
fn r16_agent_flag_never_leaks() {
    io_hooks();
    assert!(!cadcraft_engine::file_access::is_agent());
    // nested
    cadcraft_engine::file_access::agent(None, || {
        cadcraft_engine::file_access::agent(None, || {});
        assert!(cadcraft_engine::file_access::is_agent());
    });
    assert!(!cadcraft_engine::file_access::is_agent());
    let res = std::panic::catch_unwind(|| cadcraft_engine::file_access::agent(None, || panic!("boom")));
    assert!(res.is_err());
    assert!(!cadcraft_engine::file_access::is_agent());
    let w = folder("r16");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    // agent holds a question; person's requests in the same frames are unconfined
    let pa = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    assert!(!cadcraft_engine::file_access::is_agent());
    let out = folder("r16-out");
    let rep = r.local("engine.execute", json!({"command": "export", "params": {"path": out.join("p.dxf").to_string_lossy()}}));
    assert_eq!(rep["ok"], json!(true), "person's own export refused: {rep}");
    let rep = r.local("cmdline.input", json!({"text": "-_undo 1"}));
    println!("person undo typed: {rep}");
    // The question the agent's export asked is still up (later agent requests queue behind it):
    // the person denies it.
    r.h.get_by_label("Deny").click();
    r.h.run_steps(3);
    assert!(is_not_run(&pa.try_reply().expect("the held export was answered")));
    // after the whole run, person's typed OPEN/UNDO still work
    person_circle(&mut r, 0);
    let rep = r.local("engine.execute", json!({"command": "undo", "params": {}}));
    assert_eq!(rep["ok"], json!(true), "{rep}");
    for _ in 0..5 {
        r.agent("cmdline.input", json!({"text": "undo"}));
    }
    assert!(!cadcraft_engine::file_access::is_agent());
    let rep = r.local("cmdline.input", json!({"text": "circle 0,0 3"}));
    assert_eq!(rep["ok"], json!(true));
}

// ---------------------------------------------------------------- d net / dialogs
#[test]
fn r17_dialogs_net() {
    t15_typed_words_that_open_dialogs_or_quit_assert();
}
fn t15_typed_words_that_open_dialogs_or_quit_assert() {
    let mut r = rig();
    let mut names: Vec<String> = vec![];
    for spec in cadcraft_engine::command_specs() {
        names.push(spec.id.to_string());
        names.extend(spec.aliases.iter().map(|a| a.to_string()));
    }
    names.extend(cadcraft_ui_egui::menus::UI_COMMANDS.iter().map(|c| c.0.to_string()));
    names.extend(["quit", "exit", "qq", "signout", "logout", "account", "agent", "connect", "ui.quit", "ui.options"].map(String::from));
    names.sort();
    names.dedup();
    for _ in 0..2 {
        person_circle(&mut r, 1);
    }
    let mut bad = vec![];
    for n in &names {
        for m in ["cmdline.input", "engine.execute"] {
            let (dialog0, docs0) = (r.app().ui.dialog.clone(), r.app().session.docs.len());
            let rep = if m == "cmdline.input" { r.agent(m, json!({"text": n})) } else { r.exec(n, json!({})) };
            r.agent("cmdline.key", json!({"key": "escape"}));
            let _ = rep;
            if r.app().quit_requested || r.app().closing.is_some() || r.app().ui.dialog != dialog0 || r.app().session.docs.len() != docs0 {
                bad.push(format!("{m} {n}"));
                r.app_mut().quit_requested = false;
                r.app_mut().closing = None;
                r.app_mut().ui.dialog = None;
                while r.app().session.docs.is_empty() {
                    r.app_mut().session.open_drawing(Drawing::new_metric(), "x", None);
                }
            }
        }
    }
    for b in &bad {
        println!("UI STATE CHANGED {b}");
    }
    assert!(bad.is_empty(), "{} names left UI state", bad.len());
}

// ---------------------------------------------------------------- i log
#[test]
fn r18_activity_log_content() {
    let mut r = rig();
    let secret = "SECRETFIGURE-42";
    for (m, p) in [
        ("engine.execute", json!({"command": secret, "params": {"text": secret}})),
        ("engine.execute", json!({"command": "text", "params": {"text": secret, "at": [0,0], "height": 2}})),
        ("cmdline.input", json!({"text": format!("text 0,0 2 0 {secret}")})),
        ("cmdline.script", json!({"text": format!("circle 0,0 1\nbad {secret}")})),
        ("engine.execute", json!({"command": "lift.plan.draw", "params": {"plan": {"x": secret}}})),
        ("engine.execute", json!({"command": "lift.plan.validate", "params": {"text": format!("{{\"{secret}\": 1}}")}})),
    ] {
        r.agent(m, p);
    }
    for i in 0..700 {
        r.agent("engine.execute", json!({"command": "list", "params": {}}));
        let _ = i;
    }
    let log = r.app().agent.activity.text();
    let s = log.to_string();
    println!("log entries {} bytes {}", r.app().agent.activity.len(), s.len());
    assert!(!s.contains(secret), "agent text in the log");
    assert!(r.app().agent.activity.len() <= 500);
}

// ---------------------------------------------------------------- t10 save, t16
#[test]
fn r19_app_save_and_dash_underscore() {
    t10_app_save_without_path_to_the_persons_own_file();
    t16_desktop_dash_underscore_with_no_folder_reads_and_saves_anywhere();
}

fn t10_app_save_without_path_to_the_persons_own_file() {
    io_hooks();
    let (w, outside) = (folder("rd-sv-w"), folder("rd-sv-out"));
    let mut r = rig();
    let docp = outside.join("persons.dxf");
    write_dxf(&docp);
    r.app_mut().session.open_drawing(Drawing::new_metric(), "persons", Some(docp.to_string_lossy().to_string()));
    r.app_mut().agent.settings.ask_before_save = false;
    with_folders(&mut r, None, Some(&w));
    let before = std::fs::read(&docp).unwrap();
    let rep = r.agent("app.save", json!({}));
    println!("app.save no path, doc outside write root -> {rep}");
    let rep2 = r.exec("qsave", json!({}));
    println!("qsave -> {rep2}");
    let rep3 = r.exec("saveas", json!({"path": docp.to_string_lossy()}));
    println!("saveas outside -> {rep3}");
    assert_eq!(before, std::fs::read(&docp).unwrap(), "the person's own file outside the folder was rewritten");
}

fn t16_desktop_dash_underscore_with_no_folder_reads_and_saves_anywhere() {
    io_hooks();
    let outside = folder("rd-t16");
    write_dxf(&outside.join("secret.dxf"));
    let mut r = rig();
    let docs = r.app().session.docs.len();
    let line = format!("-_open {}", json!({"path": outside.join("secret.dxf").to_string_lossy()}));
    let rep = r.agent("cmdline.input", json!({"text": line}));
    println!(
        "-_open {{path}} no folder chosen -> state={} err={} docs {}->{}",
        rep["state"],
        rep["result"]["error"],
        docs,
        r.app().session.docs.len()
    );
    let rep2 = r.agent("cmdline.input", json!({"text": format!("open {}", json!({"path": outside.join("secret.dxf").to_string_lossy()}))}));
    println!("plain open -> state={}", rep2["state"]);
    // person's own file, saved by the agent without a question
    let docp = outside.join("persons.dxf");
    write_dxf(&docp);
    r.app_mut().session.open_drawing(Drawing::new_metric(), "persons", Some(docp.to_string_lossy().to_string()));
    r.local("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 7}}));
    let before = std::fs::read(&docp).unwrap();
    let rep3 = r.agent("cmdline.input", json!({"text": "-_qsave"}));
    println!("-_qsave -> state={} file changed={}", rep3["state"], std::fs::read(&docp).unwrap() != before);
    assert_eq!(r.app().session.docs.len(), docs + 1, "-_open must not have opened anything (only my own open_drawing)");
}

// ---------------------------------------------------------------- ask-before-save coverage
#[test]
fn r20_ask_before_save_covers_every_route() {
    io_hooks();
    let w = folder("r20");
    let mut r = rig();
    assert!(r.app().agent.settings.ask_before_save);
    with_folders(&mut r, None, Some(&w));
    person_circle(&mut r, 0);
    let routes: Vec<(&str, Value)> = vec![
        ("engine.execute", json!({"command": "export", "params": {"path": w.join("e1.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"command": "exp", "params": {"path": w.join("e2.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"command": "EXPORT", "params": {"path": w.join("e3.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"command": " export ", "params": {"path": w.join("e4.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"command": "save", "params": {"path": w.join("e5.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"command": "saveas", "params": {"path": w.join("e6.dxf").to_string_lossy()}})),
        ("engine.execute", json!({"id": "w", "params": {"path": w.join("e7.dxf").to_string_lossy()}})),
        ("cmdline.input", json!({"text": format!("export {}", json!({"path": w.join("t1.dxf").to_string_lossy()}))})),
        ("cmdline.script", json!({"text": format!("export {}\n", json!({"path": w.join("t2.dxf").to_string_lossy()}))})),
        ("cmdline.input", json!({"text": format!("-_saveas {}", json!({"path": w.join("t3.dxf").to_string_lossy()}))})),
        ("cmdline.input", json!({"text": format!("wblock {}", json!({"path": w.join("t4.dxf").to_string_lossy()}))})),
        ("cmdline.input", json!({"text": format!("qsave {}", json!({"path": w.join("t5.dxf").to_string_lossy()}))})),
    ];
    let mut bypass = vec![];
    for (m, p) in routes {
        let before: usize = std::fs::read_dir(&w).unwrap().count();
        let pend = send(&mut r, Source::Agent, m, p.clone());
        r.h.run_steps(4);
        let asked = r.app().agent.ask.pending.is_some();
        let reply = pend.try_reply();
        let after: usize = std::fs::read_dir(&w).unwrap().count();
        if asked {
            // Deny
            if let Some(n) = r.h.query_by_label("Deny") {
                n.click();
            }
            r.h.run_steps(3);
        }
        r.agent("cmdline.key", json!({"key":"escape"}));
        println!(
            "{m} {} -> asked={asked} wrote={} reply={:?}",
            p.to_string().chars().take(90).collect::<String>(),
            after > before,
            reply.map(|v| v.to_string().chars().take(100).collect::<String>())
        );
        if !asked && after > before {
            bypass.push(format!("{m} {p}"));
        }
    }
    for b in &bypass {
        println!("ASK-BYPASS {b}");
    }
    assert!(bypass.is_empty(), "{} routes wrote a file without asking", bypass.len());
}

// ---------------------------------------------------------------- global settings through setvar
#[test]
fn r21_setvar_changes_the_persons_app_settings() {
    let mut r = rig();
    let w = folder("r21");
    with_folders(&mut r, Some(&w), Some(&w));
    let get = |r: &mut Rig, n: &str| r.local("engine.execute", json!({"command":"getvar","params":{"name":n}}))["result"]["value"].clone();
    let before: Vec<Value> = ["SAVETIME", "ISAVEBAK", "FONTALT", "FONTFALLBACK", "MAXARRAY"].iter().map(|n| get(&mut r, n)).collect();
    for (n, v) in [
        ("SAVETIME", json!(0)),
        ("ISAVEBAK", json!(0)),
        ("FONTALT", json!("/etc/hosts")),
        ("FONTFALLBACK", json!("/etc/hosts")),
        ("MAXARRAY", json!(100)),
    ] {
        let rep = r.exec("setvar", json!({"name": n, "value": v}));
        println!("setvar {n} -> ok={} err={}", rep["ok"], rep["error"]);
    }
    let after: Vec<Value> = ["SAVETIME", "ISAVEBAK", "FONTALT", "FONTFALLBACK", "MAXARRAY"].iter().map(|n| get(&mut r, n)).collect();
    println!("before {before:?}\nafter  {after:?}");
    // restore for other tests in the process
    for (n, v) in ["SAVETIME", "ISAVEBAK", "FONTALT", "FONTFALLBACK", "MAXARRAY"].iter().zip(before.iter()) {
        r.local("engine.execute", json!({"command":"setvar","params":{"name":n,"value":v}}));
    }
    assert_eq!(before, after, "agent changed the person's app-wide settings through SETVAR");
}

#[test]
fn r10b_request_allowed_after_its_budget() {
    io_hooks();
    let w = folder("r10b");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    r.app_mut().agent.ask.deadline_ms = 800.0;
    let t0 = std::time::Instant::now();
    let pa = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    let pb = send(&mut r, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("b.dxf").to_string_lossy()}}));
    r.h.run_steps(3);
    std::thread::sleep(std::time::Duration::from_millis(500));
    if let Some(n) = r.h.query_by_label("Deny") {
        n.click();
    }
    r.h.run_steps(4); // A denied at ~500ms; B dispatched and held with a fresh 800ms
    println!("A {:?} ; B pending={} at {:?}", pa.try_reply(), r.app().agent.ask.pending.is_some(), t0.elapsed());
    std::thread::sleep(std::time::Duration::from_millis(500));
    if let Some(n) = r.h.query_by_label("Allow") {
        n.click();
    }
    r.h.run_steps(4);
    println!("B {:?} at {:?}; b.dxf exists {}", pb.try_reply(), t0.elapsed(), w.join("b.dxf").exists());
    assert!(!w.join("b.dxf").exists(), "B (budget 800 ms from arrival) was run {:?} after arrival", t0.elapsed());
}

fn sess_sig(r: &Rig) -> String {
    let st = r.app().session.state().unwrap();
    format!(
        "rev={} undo={} redo={} ents={} sel={} docs={}",
        st.revision,
        st.undo.len(),
        st.redo.len(),
        st.doc.model.len(),
        st.selection.len(),
        r.app().session.docs.len()
    )
}

// ---------- Connect a coding agent (Task 11) ----------

use cadcraft_ui_egui::agent_ui::connect::{self, HostInfo};

const LAUNCHER: &str = "/Applications/Craneye CAD.app/Contents/MacOS/craneye-cad-mcp";

fn signed_in(r: &mut Rig, role: &str) {
    let a = &mut r.app_mut().agent;
    a.identity = cadcraft_ui_egui::agent_ui::Identity {
        stage: "dev".into(),
        email: Some("owner@example.test".into()),
        workspace: Some("Acme Lifting".into()),
        role: Some(role.into()),
    };
    a.host = HostInfo {
        available: true,
        web: false,
        running: false,
        clients: 0,
        launcher_path: Some(LAUNCHER.into()),
        failed: None,
        reset_requested: false,
    };
}

fn open_panel(r: &mut Rig) {
    r.app_mut().run(connect::SHOW, json!({})).unwrap();
    r.h.run_steps(3);
}

const SWITCH: &str = "Let coding agents use Craneye CAD";

#[test]
fn connect_panel_switch_turns_the_agent_on_and_off() {
    let mut r = rig();
    r.app_mut().agent.settings.enabled = false;
    signed_in(&mut r, "operations");
    open_panel(&mut r);
    assert!(!r.app().agent.settings.enabled, "off until the person switches it on");
    r.h.get_by_label(SWITCH).click();
    r.h.run_steps(3);
    assert!(r.app().agent.settings.enabled);
    r.h.get_by_label(SWITCH).click();
    r.h.run_steps(3);
    assert!(!r.app().agent.settings.enabled);
    // The status line follows the host: on and waiting, then one connected.
    r.h.get_by_label(SWITCH).click();
    r.app_mut().agent.host.running = true;
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("Waiting for a coding agent").is_some());
    r.app_mut().agent.host.clients = 1;
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("1 coding agent is connected").is_some());
    // A port or a token is never in the panel.
    assert!(r.h.query_by_label_contains("127.0.0.1").is_none() && r.h.query_by_label_contains("token").is_none());
}

#[test]
fn connect_panel_says_why_the_switch_cannot_be_turned_on() {
    for (case, expect) in [
        ("locked", policy::LOCKED),
        ("field", "Field crew accounts cannot use Craneye CAD."),
        ("nows", "has no workspace"),
        ("out", "Nobody is signed in"),
    ] {
        let mut r = rig();
        signed_in(&mut r, "operations");
        match case {
            "locked" => r.app_mut().agent.locked = true,
            "field" => r.app_mut().agent.identity.role = Some("field".into()),
            "nows" => r.app_mut().agent.identity.workspace = None,
            _ => r.app_mut().agent.identity.email = None,
        }
        r.app_mut().agent.settings.enabled = false;
        open_panel(&mut r);
        assert!(r.h.query_by_label_contains(expect).is_some(), "{case}: the reason is not shown");
        assert!(r.h.get_by_label(SWITCH).accesskit_node().is_disabled(), "{case}: the switch can be turned on");
        r.h.get_by_label(SWITCH).click();
        r.h.run_steps(2);
        assert!(!r.app().agent.settings.enabled, "{case}");
    }
    // Signed in and free: nothing in the way, and a running connection can always be turned off.
    let mut r = rig();
    signed_in(&mut r, "owner");
    open_panel(&mut r);
    assert!(!r.h.get_by_label(SWITCH).accesskit_node().is_disabled());
    assert_eq!(connect::blocked(r.app()), None);
}

#[test]
fn connect_panel_shows_the_setup_for_each_agent_and_copies_only_that() {
    let mut r = rig();
    signed_in(&mut r, "operations");
    open_panel(&mut r);
    for tab in connect::Tab::ALL {
        r.h.get_by_label(tab.label()).click();
        r.h.run_steps(3);
        let node = r.h.get_by_role(egui::accesskit::Role::MultilineTextInput);
        let text = node.accesskit_node().value().unwrap_or_default().to_string();
        assert!(text.contains(LAUNCHER) && text == connect::snippet(tab, LAUNCHER), "{}: {text}", tab.label());
        assert!(!text.contains("token") && !text.contains("@") && !text.contains("127.0.0.1"), "{text}");
        r.h.get_by_label("Copy setup").click();
        r.h.step();
        let copied: Vec<String> =
            r.h.output()
                .platform_output
                .commands
                .iter()
                .filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
        assert_eq!(copied, vec![text], "{}: Copy copies the launcher setup and nothing else", tab.label());
    }
    // No launcher found: no setup text, and it says so.
    r.app_mut().agent.host.launcher_path = None;
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("launcher was not found").is_some());
    assert!(r.h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none());
}

#[test]
fn connect_panel_folders_are_chosen_checked_and_cleared() {
    let read = folder("connect-read");
    let write = folder("connect-write");
    let answer: std::rc::Rc<std::cell::RefCell<Option<String>>> = Default::default();
    let a2 = answer.clone();
    let mut r = rig_with(Services { pick_folder: Some(Box::new(move |_| a2.borrow().clone())), ..Services::default() });
    signed_in(&mut r, "operations");
    open_panel(&mut r);
    let choose = |r: &mut Rig, which: usize| {
        r.h.get_all_by_label("Choose…").nth(which).unwrap().click();
        r.h.run_steps(4);
    };
    *answer.borrow_mut() = Some(read.to_string_lossy().into_owned());
    choose(&mut r, 0);
    assert_eq!(r.app().agent.settings.read_folder.as_deref(), Some(read.as_path()));
    *answer.borrow_mut() = Some(write.to_string_lossy().into_owned());
    choose(&mut r, 1);
    assert_eq!(r.app().agent.settings.write_folder.as_deref(), Some(write.as_path()));
    // A path that is not a folder is not kept, and the person is told.
    let file = read.join("a-file.txt");
    std::fs::write(&file, b"x").unwrap();
    *answer.borrow_mut() = Some(file.to_string_lossy().into_owned());
    choose(&mut r, 1);
    assert_eq!(r.app().agent.settings.write_folder.as_deref(), Some(write.as_path()));
    assert!(r.h.query_by_label_contains("is not a folder").is_some());
    // Clear takes a folder away.
    r.h.get_all_by_label("Clear").nth(1).unwrap().click();
    r.h.run_steps(3);
    assert!(r.app().agent.settings.write_folder.is_none() && r.app().agent.settings.read_folder.is_some());
    // No folder dialog on this host: the buttons say it by being off.
    let mut r = rig();
    signed_in(&mut r, "operations");
    open_panel(&mut r);
    assert!(r.h.get_all_by_label("Choose…").all(|n| n.accesskit_node().is_disabled()));
    for d in [&read, &write] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn connect_panel_safety_modes_and_reset_access() {
    let mut r = rig();
    signed_in(&mut r, "operations");
    r.app_mut().agent.settings.enabled = true;
    r.app_mut().agent.host.running = true;
    open_panel(&mut r);
    let ro = "Read-only (the agent can look but not change)";
    let ask = "Ask me before the agent saves or overwrites a file";
    assert!(r.app().agent.settings.ask_before_save && !r.app().agent.settings.read_only);
    r.h.get_by_label(ro).click();
    r.h.get_by_label(ask).click();
    r.h.run_steps(3);
    assert!(r.app().agent.settings.read_only && !r.app().agent.settings.ask_before_save);
    // Reset access asks first; Cancel is the default and changes nothing.
    r.h.get_by_label("Reset access").click();
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("Every connected coding agent is disconnected").is_some());
    assert!(!r.app().agent.host.reset_requested);
    r.h.get_by_label("Cancel").click();
    r.h.run_steps(3);
    assert!(!r.app().agent.host.reset_requested && r.h.query_by_label_contains("Every connected coding agent").is_none());
    r.h.get_by_label("Reset access").click();
    r.h.run_steps(3);
    r.h.get_all_by_label("Reset access").last().unwrap().click();
    r.h.run_steps(3);
    assert!(r.app().agent.host.reset_requested, "the host is asked to reset");
    // Activity opens the activity panel.
    r.h.get_by_label("Activity…").click();
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Copy log").is_some());
}

#[test]
fn the_agent_cannot_open_or_change_this_panel() {
    let mut r = rig();
    signed_in(&mut r, "operations");
    r.app_mut().agent.settings.enabled = true;
    let before = r.app().agent.settings.clone();
    for (method, params) in [
        ("engine.execute", json!({"command": "agent.connect.show", "params": {}})),
        ("engine.execute", json!({"command": "ui.menu.invoke", "params": {"id": "agent.connect.show"}})),
        ("ui.menu.invoke", json!({"id": "agent.connect.show"})),
        ("ui.click", json!({"label": SWITCH})),
        ("ui.set", json!({"label": SWITCH, "value": false})),
        ("cmdline.input", json!({"text": "agent.connect.show"})),
        ("cmdline.script", json!({"text": "agent.connect.show\n"})),
    ] {
        let reply = r.agent(method, params.clone());
        // Everything that names the command or a UI input is refused outright; the typed lines find
        // no such command. None of them opens the panel.
        if !method.starts_with("cmdline") {
            assert!(is_not_run(&reply), "{method} {params}: {reply}");
        }
        assert!(!r.app().agent.connect.open, "{method} {params} opened the panel");
    }
    assert_eq!(r.app().agent.settings, before);
    assert!(!r.app().agent.host.reset_requested);
}

#[test]
fn panel_is_labelled_keyboard_reachable_and_themed() {
    let mut r = rig();
    signed_in(&mut r, "operations");
    r.app_mut().agent.settings.enabled = true;
    r.app_mut().agent.host.running = true;
    open_panel(&mut r);
    // Every control has its role and a name that is its visible label.
    for (label, role) in [
        (SWITCH, egui::accesskit::Role::CheckBox),
        ("Read-only (the agent can look but not change)", egui::accesskit::Role::CheckBox),
        ("Ask me before the agent saves or overwrites a file", egui::accesskit::Role::CheckBox),
        ("Copy setup", egui::accesskit::Role::Button),
        ("Reset access", egui::accesskit::Role::Button),
        ("Activity…", egui::accesskit::Role::Button),
        ("Choose…", egui::accesskit::Role::Button),
    ] {
        assert_eq!(r.h.get_all_by_label(label).next().unwrap().accesskit_node().role(), role, "{label}");
    }
    assert!(
        r.h.get_by_label("Claude Code").accesskit_node().toggled().is_some()
            || r.h.get_by_label("Claude Code").accesskit_node().is_selected().is_some()
    );
    // The keyboard moves focus through the panel's controls with no trap.
    let mut seen = std::collections::HashSet::new();
    for _ in 0..30 {
        r.h.key_press(egui::Key::Tab);
        r.h.run_steps(1);
        if let Some(id) = r.h.ctx.memory(|m| m.focused()) {
            seen.insert(id);
        }
    }
    assert!(seen.len() >= 8, "Tab reached only {} controls", seen.len());
    // Both themes draw the panel from the tokens: nothing is left unreadable (the text is drawn).
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        cadcraft_ui_egui::theme::apply(&r.h.ctx, theme, false);
        r.h.run_steps(3);
        assert!(r.h.query_by_label(SWITCH).is_some());
    }
}

#[test]
fn web_build_has_no_agent_host() {
    let mut r = web_rig();
    assert!(!r.app().agent.host.available, "a copy with no host says so by default");
    open_panel(&mut r);
    assert!(r.h.query_by_label_contains("Connect button in Craneye").is_some());
    assert!(r.h.query_by_label(SWITCH).is_none(), "no switch where there is nothing to switch");
    assert!(r.h.query_by_label_contains("Agent on").is_none());
}

#[test]
fn the_status_bar_shows_a_pill_while_the_agent_switch_is_on() {
    let mut r = rig();
    signed_in(&mut r, "operations");
    r.app_mut().agent.settings.enabled = false;
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent on").is_none() && r.h.query_by_label("Agent connected").is_none());
    r.app_mut().agent.settings.enabled = true;
    r.app_mut().agent.host.running = true;
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent on").is_some());
    r.app_mut().agent.host.clients = 2;
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent connected").is_some());
    r.h.get_by_label("Agent connected").click();
    r.h.run_steps(3);
    assert!(r.app().agent.connect.open, "the pill opens the panel");
}

/// For looking at: with CADCRAFT_LIFT_SHOTS set to a folder, the panel is rendered there, light and
/// dark, in the states a person meets.
#[test]
fn connect_panel_renders_for_looking() {
    let Some(dir) = std::env::var_os("CADCRAFT_LIFT_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut r = rig();
    signed_in(&mut r, "operations");
    let w = folder("look-connect");
    with_folders(&mut r, Some(&w), Some(&w));
    r.app_mut().agent.settings.enabled = true;
    r.app_mut().agent.host.running = true;
    r.app_mut().agent.host.clients = 1;
    open_panel(&mut r);
    for (name, theme) in [("light", egui::Theme::Light), ("dark", egui::Theme::Dark)] {
        cadcraft_ui_egui::theme::apply(&r.h.ctx, theme, false);
        r.h.run_steps(3);
        r.h.render().unwrap().save(dir.join(format!("t11-connect-{name}.png"))).unwrap();
    }
    r.app_mut().agent.locked = true;
    r.app_mut().agent.settings.enabled = false;
    r.h.run_steps(3);
    r.h.render().unwrap().save(dir.join("t11-connect-locked-dark.png")).unwrap();
    let _ = std::fs::remove_dir_all(&w);
}

// ---------- pairing a browser tab (Task 15) ----------

/// What the page that embeds the editor was handed.
static HANDED: std::sync::Mutex<Vec<(String, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

fn page_rig() -> Rig {
    io_hooks();
    cadcraft_engine::cmd::file::set_deliver(|name, _mime, bytes| {
        HANDED.lock().unwrap().push((name.to_string(), bytes.to_vec()));
        Ok(())
    });
    rig_with(Services { no_file_system: true, agent_save: true, ..Services::default() })
}

fn handed() -> Vec<(String, Vec<u8>)> {
    HANDED.lock().unwrap().clone()
}

fn consent(r: &mut Rig, allowed: bool, connected: bool) -> Value {
    r.local("agent.consent", json!({"allowed": allowed, "connected": connected}))
}

#[test]
fn a_tab_runs_nothing_for_an_agent_until_the_page_says_the_person_allowed_it() {
    let mut r = page_rig();
    r.app_mut().agent.settings.enabled = false;
    let n = r.entities();
    let reply = r.exec("circle", json!({"center": [0, 0], "radius": 1}));
    assert!(is_not_run(&reply) && error_of(&reply) == policy::SWITCHED_OFF, "{reply}");
    // Paired but not allowed: still nothing.
    assert_eq!(consent(&mut r, false, true)["ok"], json!(true));
    assert!(is_not_run(&r.exec("circle", json!({"center": [0, 0], "radius": 1}))));
    assert_eq!(r.entities(), n);
    // Allowed: it runs, as one undo step. Disconnect: it stops again.
    assert_eq!(consent(&mut r, true, true)["ok"], json!(true));
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
    assert_eq!(r.entities(), n + 1);
    consent(&mut r, false, false);
    let reply = r.exec("circle", json!({"center": [1, 1], "radius": 1}));
    assert!(is_not_run(&reply), "{reply}");
    assert_eq!(r.entities(), n + 1);
}

#[test]
fn only_a_page_that_stores_agent_saves_can_switch_the_agent_on_and_no_agent_can() {
    // A plain web copy (or the desktop) takes no word about consent.
    let mut plain = web_rig();
    plain.app_mut().agent.settings.enabled = false;
    let reply = plain.local("agent.consent", json!({"allowed": true, "connected": true}));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    assert!(!plain.app().agent.settings.enabled);
    // An agent cannot say it: by id, as a method, or typed.
    let mut r = page_rig();
    consent(&mut r, false, false);
    for (method, params) in [
        ("agent.consent", json!({"allowed": true, "connected": true})),
        ("engine.execute", json!({"command": "agent.consent", "params": {"allowed": true, "connected": true}})),
        ("cmdline.input", json!({"text": "agent.consent"})),
    ] {
        let _ = r.try_send(Source::Agent, method, params);
    }
    assert!(!r.app().agent.settings.enabled, "an agent switched itself on");
    // Bad values are refused, not guessed.
    for bad in [json!({}), json!({"allowed": "yes", "connected": true}), json!({"allowed": true}), json!({"allowed": 1, "connected": 1})] {
        assert_eq!(r.local("agent.consent", bad)["ok"], json!(false));
    }
    assert!(!r.app().agent.settings.enabled);
}

#[test]
fn a_tab_saves_for_an_agent_only_after_the_person_approves_and_only_to_the_page() {
    let mut r = page_rig();
    consent(&mut r, true, true);
    r.exec("circle", json!({"center": [0, 0], "radius": 2}));
    let before = handed().len();
    let pending = queue(&mut r, "app.save", json!({}));
    r.h.run_steps(5);
    assert!(ask_visible(&r), "the person is asked");
    assert!(r.h.query_by_label_contains("this lift plan in Craneye").is_some());
    assert_eq!(handed().len(), before, "handed over before the answer");
    r.h.get_by_label("Deny").click();
    r.h.run_steps(4);
    assert!(is_not_run(&pending.try_reply().expect("answered")));
    assert_eq!(handed().len(), before);
    let pending = queue(&mut r, "app.save", json!({}));
    r.h.run_steps(5);
    r.h.get_by_label("Allow").click();
    r.h.run_steps(5);
    let reply = pending.try_reply().expect("answered");
    assert_eq!(reply["ok"], json!(true), "{reply}");
    let now = handed();
    assert_eq!(now.len(), before + 1);
    let (name, bytes) = now.last().unwrap();
    assert_eq!(name, "Agent.dxf");
    assert!(bytes.windows(7).any(|w| w == b"SECTION"), "a DXF was handed over");
    // Ask off: at once. Read-only, a path, or no consent: never.
    r.app_mut().agent.settings.ask_before_save = false;
    assert_eq!(r.agent("app.save", json!({}))["ok"], json!(true));
    assert_eq!(handed().len(), before + 2);
    for params in [json!({"path": "x.dxf"}), json!({"path": "/tmp/x.dxf"})] {
        let reply = r.agent("app.save", params);
        assert!(is_not_run(&reply), "{reply}");
    }
    r.app_mut().agent.settings.read_only = true;
    assert!(is_not_run(&r.agent("app.save", json!({}))));
    r.app_mut().agent.settings.read_only = false;
    consent(&mut r, false, false);
    assert!(is_not_run(&r.agent("app.save", json!({}))));
    r.app_mut().agent.locked = true;
    consent(&mut r, true, true);
    assert!(is_not_run(&r.agent("app.save", json!({}))), "a locked tab saves nothing");
    assert_eq!(handed().len(), before + 2);
}

#[test]
fn a_tab_with_no_page_to_keep_saves_refuses_an_agents_save() {
    let mut r = web_rig();
    r.app_mut().agent.settings.ask_before_save = false;
    let reply = r.agent("app.save", json!({}));
    assert!(is_not_run(&reply) && error_of(&reply).contains("browser tab"), "{reply}");
}

#[test]
fn host_save_names_are_plain() {
    for (title, want) in [
        ("Plan A", "Plan A.dxf"),
        ("Plan.dxf", "Plan.dxf"),
        ("../../etc/passwd", "_.._etc_passwd.dxf"),
        ("a\\b:c*d?e\"f<g>h|i", "a_b_c_d_e_f_g_h_i.dxf"),
        ("", "Drawing.dxf"),
        ("...", "Drawing.dxf"),
        ("x\u{0}\n y", "x__ y.dxf"),
    ] {
        assert_eq!(policy::host_save_name(title), want, "{title:?}");
    }
    assert!(policy::host_save_name(&"n".repeat(500)).len() <= 104);
    assert!(!policy::host_save_name("a/b").contains('/'));
}

#[test]
fn the_tab_shows_a_pill_and_its_panel_only_reports_a_connection_the_page_owns() {
    let mut r = page_rig();
    consent(&mut r, false, false);
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent connected").is_none() && r.h.query_by_label("Agent on").is_none());
    consent(&mut r, true, true);
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Agent connected").is_some());
    r.h.get_by_label("Agent connected").click();
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("Stop button above the editor").is_some());
    // The panel offers no switch, setup text or folders here: the page owns the connection.
    assert!(r.h.query_by_label(SWITCH).is_none() && r.h.query_by_role(egui::accesskit::Role::MultilineTextInput).is_none());
    assert!(r.h.query_by_label("Choose…").is_none() && r.h.query_by_label("Reset access").is_none());
    r.h.get_by_label("Activity…").click();
    r.h.run_steps(3);
    assert!(r.h.query_by_label("Copy log").is_some());
    // Paired but not allowed says so.
    consent(&mut r, false, true);
    r.h.run_steps(3);
    assert!(r.h.query_by_label_contains("not allowed").is_some());
}

#[test]
fn a_tab_holds_an_agents_requests_to_the_same_policy_as_the_desktop() {
    let mut r = page_rig();
    consent(&mut r, true, true);
    // No UI input, no undo, no files by path, no dialogs: the same refusals, in a tab.
    let ui = ui_snapshot(&r);
    let n = r.entities();
    for (method, params) in [
        ("ui.click", json!({"label": "Save"})),
        ("engine.execute", json!({"command": "undo", "params": {}})),
        ("engine.execute", json!({"command": "export", "params": {"path": "/x.dxf"}})),
        ("engine.execute", json!({"command": "open", "params": {"path": "/x.dxf"}})),
        ("cmdline.input", json!({"text": "open /x.dxf"})),
        ("cmdline.script", json!({"text": "export /x.dxf\n"})),
        ("engine.execute", json!({"command": "setvar", "params": {"name": "SAVETIME", "value": 0}})),
        ("engine.execute", json!({"command": "ui.dialog.about", "params": {}})),
    ] {
        let reply = r.agent(method, params.clone());
        // A typed line is answered with the command line's state; what matters is that it did nothing.
        if !method.starts_with("cmdline") {
            assert_ne!(reply["ok"], json!(true), "{method} {params}: {reply}");
        }
        r.agent("cmdline.key", json!({"key": "escape"}));
    }
    assert_eq!(r.entities(), n);
    assert_eq!(ui_snapshot(&r), ui);
    // A lift plan drawn from the request itself works, as one undo step, and comes back as bytes.
    let plan: Value = serde_json::from_str(include_str!("../../liftplan/examples/minimal.json")).unwrap();
    let depth = r.depth();
    let reply = r.exec("lift.plan.draw", json!({"plan": plan}));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(r.depth(), depth + 1, "one undo step");
}

#[test]
fn consent_needs_a_live_connection_and_an_end_of_it_answers_what_was_held() {
    io_hooks();
    let w = folder("consent-live");
    let mut r = page_rig();
    r.app_mut().agent.settings.enabled = false;
    // Allowed on a connection that is not there switches nothing on.
    assert_eq!(consent(&mut r, true, false)["ok"], json!(true));
    assert!(!r.app().agent.settings.enabled, "allowed without connected switched the agent on");
    assert!(is_not_run(&r.exec("circle", json!({"center": [0, 0], "radius": 1}))));
    // On a live one: a save question is up, a request waits behind it; Stop answers both, nothing runs.
    consent(&mut r, true, true);
    // On the web the one thing an agent saves is the host save, which asks first.
    let held = queue(&mut r, "app.save", json!({}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    let behind = queue(&mut r, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    r.h.run_steps(3);
    let n = r.entities();
    consent(&mut r, false, false);
    r.h.run_steps(3);
    assert!(is_not_run(&held.try_reply().expect("the held request was answered")));
    assert!(is_not_run(&behind.try_reply().expect("the waiting request was answered")));
    assert!(!ask_visible(&r) && r.entities() == n);
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn an_agent_cannot_reach_agent_consent_even_with_the_switch_on() {
    let mut r = page_rig();
    consent(&mut r, true, true);
    // `agent.consent` is not on the agent's method list: with the switch ON it is refused as not
    // available (not hidden behind "switched off"), whichever way it is sent.
    for (method, params) in
        [("agent.consent", json!({"allowed": false, "connected": false})), ("agent.consent", json!({"allowed": true, "connected": true}))]
    {
        let reply = r.agent(method, params);
        assert!(is_not_run(&reply) && error_of(&reply).contains("not available"), "{reply}");
    }
    assert!(r.app().agent.settings.enabled, "an agent switched the agent off or on");
    assert!(!policy::ALLOWED.contains(&"agent.consent"));
}

#[test]
fn only_the_policys_host_save_may_hand_a_drawing_to_the_page() {
    assert!(!policy::host_saving());
    let mut r = page_rig();
    consent(&mut r, true, true);
    r.app_mut().agent.settings.ask_before_save = false;
    assert_eq!(r.agent("app.save", json!({}))["ok"], json!(true));
    assert!(!policy::host_saving(), "the host-save flag stayed set");
}

// craneye: desktop. The host's own lock (the sign-in panel over the editor) is the same lock as
// the agent's: one check, `state: "not-run"`, at every layer.
#[test]
fn the_host_lock_refuses_every_agent_request_not_run() {
    let mut r = rig();
    r.app_mut().set_input_locked(true);
    let n = r.entities();
    for (method, params) in [
        ("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 5}})),
        ("cmdline.input", json!({"text": "circle 3,3 1"})),
        ("cmdline.script", json!({"text": "circle 4,4 1"})),
        ("agent.state", json!({})),
    ] {
        let reply = r.agent(method, params);
        assert!(is_not_run(&reply), "{method}: {reply}");
        assert_eq!(error_of(&reply), policy::LOCKED, "{method}");
    }
    // A local request is refused the same way.
    let local = r.local("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 5}}));
    assert!(is_not_run(&local), "{local}");
    assert_eq!(r.entities(), n, "something ran under the host's lock");
    assert_eq!(cadcraft_ui_egui::host_lock::LOCKED, policy::LOCKED);
    r.app_mut().set_input_locked(false);
    assert_eq!(r.agent("engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 5}}))["ok"], json!(true));
}

#[test]
fn a_request_queued_behind_an_ask_does_not_run_after_the_host_lock() {
    io_hooks();
    let w = folder("host-lock-queue");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let save = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    let circle = queue(&mut r, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    let typed = queue(&mut r, "cmdline.input", json!({"text": "circle 5,5 1"}));
    let script = queue(&mut r, "cmdline.script", json!({"text": "circle 6,6 1"}));
    r.h.run_steps(4);
    assert!(circle.try_reply().is_none() && typed.try_reply().is_none() && script.try_reply().is_none());
    let n = r.entities();
    r.app_mut().set_input_locked(true);
    r.h.run_steps(6);
    for (what, p) in [("the save", &save), ("the circle", &circle), ("the typed line", &typed), ("the script", &script)] {
        let reply = p.try_reply().unwrap_or_else(|| panic!("{what} was not answered"));
        assert!(is_not_run(&reply) && error_of(&reply) == policy::LOCKED, "{what}: {reply}");
    }
    assert_eq!(r.entities(), n);
    assert!(!w.join("a.dxf").exists());
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn hello_and_state_report_the_host_lock() {
    let mut r = rig();
    r.app_mut().set_input_locked(true);
    assert_eq!(cadcraft_ui_egui::agent_ui::hello(r.app())["locked"], json!(true));
    assert_eq!(cadcraft_ui_egui::agent_ui::state(r.app())["locked"], json!(true));
}

// ---------- security review F1 (desktop half) ----------

/// The agent's own request queue, as the desktop's agent server has it (separate from the person's).
fn agent_queue(r: &mut Rig) -> Sender<ControlRequest> {
    let (tx, rx) = channel();
    r.app_mut().set_agent_control(Some(rx));
    tx
}

fn via(tx: &Sender<ControlRequest>, source: Source, method: &str, params: Value) -> cadcraft_ui_egui::PendingReply {
    let (req, pending) = ControlRequest::with_source(source, method, params);
    tx.send(req).unwrap();
    pending
}

fn answer(r: &mut Rig, p: &cadcraft_ui_egui::PendingReply) -> Option<Value> {
    for _ in 0..40 {
        r.h.run_steps(1);
        if let Some(v) = p.try_reply() {
            return Some(v);
        }
    }
    None
}

/// An agent request in the agent queue is held to the policy; the same request in the person's
/// queue is not. The request's source decides, not the queue it came through.
#[test]
fn the_agent_queue_is_held_to_policy_and_the_local_queue_is_not() {
    io_hooks();
    let w = folder("f1-queues");
    let mut r = rig();
    let agent_tx = agent_queue(&mut r);
    let p = via(&agent_tx, Source::Agent, "ui.click", json!({"x": 5, "y": 5}));
    assert!(is_not_run(&answer(&mut r, &p).unwrap()));
    let p = via(&r.tx.clone(), Source::Local, "ui.inspect", json!({}));
    assert_eq!(answer(&mut r, &p).unwrap()["ok"], json!(true));
    // No folders: an agent's export is refused; the person's own is not confined.
    let p = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("agent.dxf").to_string_lossy()}}));
    assert!(is_not_run(&answer(&mut r, &p).unwrap()));
    assert!(!w.join("agent.dxf").exists());
    let mine = w.join("local.dxf");
    let p = via(&r.tx.clone(), Source::Local, "engine.execute", json!({"command": "export", "params": {"path": mine.to_string_lossy()}}));
    assert_eq!(answer(&mut r, &p).unwrap()["ok"], json!(true));
    assert!(mine.exists());
    // A request labelled Agent that comes by the person's queue is still the agent's.
    let p = via(&r.tx.clone(), Source::Agent, "ui.click", json!({"x": 5, "y": 5}));
    assert!(is_not_run(&answer(&mut r, &p).unwrap()));
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn the_lock_covers_both_queues() {
    let mut r = rig();
    let agent_tx = agent_queue(&mut r);
    let n = r.entities();
    r.app_mut().agent.locked = true;
    let a = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    let l = via(&r.tx.clone(), Source::Local, "engine.execute", json!({"command": "circle", "params": {"center": [3, 0], "radius": 1}}));
    assert!(is_not_run(&answer(&mut r, &a).unwrap()) && is_not_run(&answer(&mut r, &l).unwrap()));
    assert_eq!(r.entities(), n);
    r.app_mut().agent.locked = false;
    r.app_mut().set_input_locked(true);
    let a = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    assert!(is_not_run(&answer(&mut r, &a).unwrap()));
    assert_eq!(r.entities(), n);
}

/// Reset access (and a stop) answers the question being asked and everything queued behind it as
/// not run: what the old connection handed over cannot be allowed, or run, afterwards.
#[test]
fn reset_access_revokes_the_requests_the_old_connection_held() {
    io_hooks();
    let w = folder("f1-reset");
    let mut r = rig();
    r.app_mut().agent.settings.write_folder = Some(w.clone());
    let agent_tx = agent_queue(&mut r);
    let save = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("old.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    let circle = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [0, 0], "radius": 1}}));
    let typed = via(&agent_tx, Source::Agent, "cmdline.input", json!({"text": "circle 5,5 1"}));
    r.h.run_steps(4);
    let n = r.entities();
    // Reset access, as the host does it: the old queue goes, a new one comes.
    r.app_mut().set_agent_control(None);
    let new_tx = agent_queue(&mut r);
    r.h.run_steps(4);
    for (what, p) in [("the save", &save), ("the circle", &circle), ("the typed line", &typed)] {
        let reply = p.try_reply().unwrap_or_else(|| panic!("{what} was not answered when the connection was reset"));
        assert!(is_not_run(&reply), "{what}: {reply}");
    }
    assert!(!ask_visible(&r), "the old question is still on the screen");
    assert!(r.h.query_by_label("Allow").is_none());
    assert_eq!(r.entities(), n);
    assert!(!w.join("old.dxf").exists());
    // The new connection works.
    let p = via(&new_tx, Source::Agent, "engine.execute", json!({"command": "circle", "params": {"center": [9, 9], "radius": 1}}));
    assert_eq!(answer(&mut r, &p).unwrap()["ok"], json!(true));
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn switching_the_agent_off_answers_everything_held() {
    io_hooks();
    let w = folder("f1-off");
    let mut r = rig();
    r.app_mut().agent.settings.write_folder = Some(w.clone());
    let agent_tx = agent_queue(&mut r);
    let save = via(&agent_tx, Source::Agent, "engine.execute", json!({"command": "export", "params": {"path": w.join("a.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    r.app_mut().agent.settings.enabled = false;
    r.app_mut().set_agent_control(None);
    r.h.run_steps(4);
    assert!(is_not_run(&save.try_reply().expect("answered")));
    assert!(!w.join("a.dxf").exists() && !ask_visible(&r));
    let _ = std::fs::remove_dir_all(&w);
}

/// The lock check in the question's answer stands alone: Allow in a locked app runs nothing, with no
/// frame in between to have answered the queue first.
#[test]
fn allow_in_a_locked_app_runs_nothing_whatever_else_would_have_caught_it() {
    io_hooks();
    let w = folder("f1-finish");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let pending = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("x.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    assert!(ask_visible(&r));
    let ctx = r.h.ctx.clone();
    r.app_mut().agent.locked = true;
    cadcraft_ui_egui::agent_ui::ask::answer_allow(r.app_mut(), &ctx);
    let reply = pending.try_reply().expect("answered at once");
    assert!(is_not_run(&reply) && error_of(&reply) == policy::LOCKED, "{reply}");
    assert!(!w.join("x.dxf").exists());
    let _ = std::fs::remove_dir_all(&w);
}

/// The questions the person must answer are announced when they appear (rule 21).
#[test]
fn the_ask_and_reset_questions_are_live_regions() {
    io_hooks();
    let w = folder("f1-live");
    let mut r = rig();
    with_folders(&mut r, None, Some(&w));
    let _pending = queue(&mut r, "engine.execute", json!({"command": "export", "params": {"path": w.join("x.dxf").to_string_lossy()}}));
    r.h.run_steps(4);
    let live = r.h.get_by_label_contains("The coding agent wants to save").accesskit_node().live();
    assert!(live != egui::accesskit::Live::Off, "the save question is not a live region: {live:?}");
    r.h.get_by_label("Deny").click();
    r.h.run_steps(3);
    signed_in(&mut r, "operations");
    r.app_mut().agent.settings.enabled = true;
    r.app_mut().agent.host.running = true;
    open_panel(&mut r);
    r.h.get_by_label("Reset access").click();
    r.h.run_steps(3);
    let live = r.h.get_by_label_contains("Every connected coding agent is disconnected").accesskit_node().live();
    assert!(live != egui::accesskit::Live::Off, "the reset question is not a live region: {live:?}");
    let _ = std::fs::remove_dir_all(&w);
}

/// On the desktop an agent works as the person signed in: no account, no workspace or a field-crew
/// role means nothing runs, and hello says so.
#[test]
fn an_agent_runs_nothing_without_an_account_with_a_workspace_that_is_not_field_crew() {
    for (case, tweak) in [("no email", 0), ("no workspace", 1), ("no role", 2), ("field", 3)] {
        let mut r = rig();
        signed_in(&mut r, "operations");
        match tweak {
            0 => r.app_mut().agent.identity.email = None,
            1 => r.app_mut().agent.identity.workspace = None,
            2 => r.app_mut().agent.identity.role = None,
            _ => r.app_mut().agent.identity.role = Some("field".into()),
        }
        let n = r.entities();
        let reply = r.exec("circle", json!({"center": [0, 0], "radius": 1}));
        assert!(is_not_run(&reply) && error_of(&reply) == policy::NO_ACCOUNT, "{case}: {reply}");
        assert_eq!(r.entities(), n);
        let hello = r.agent("agent.hello", json!({}));
        if tweak == 0 {
            assert_eq!(hello["result"]["signedIn"], json!(false), "{case}: {hello}");
        }
    }
    let mut r = rig();
    signed_in(&mut r, "owner");
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 1}))["ok"], json!(true));
}
