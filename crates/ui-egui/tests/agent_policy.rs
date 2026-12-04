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
    // Escape is the one key a coding agent may press at the command line.
    assert!(is_not_run(&r.agent("cmdline.key", json!({"key": "enter"}))));
    assert_eq!(r.agent("cmdline.key", json!({"key": "escape"}))["ok"], json!(true));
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
    // Typed lines get no way round it: underscore forms, other line breaks, LISP forms.
    for text in ["_OPTIONS", "'options", "circle 0,0 1\r\noptions", "(command \"line\")", "line 0,0 1,1\u{85}script x", "x;lisp (+ 1 2)"] {
        for m in ["cmdline.input", "cmdline.script"] {
            let reply = r.agent(m, json!({"text": text}));
            assert!(is_not_run(&reply), "{m} {text:?}: {reply}");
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
            assert!(policy::id_refusal(id, policy::Via::Execute, false).is_some(), "{id} is not refused for a coding agent");
        }
    }
    assert!(seen > 20, "the catalogue check saw only {seen} commands");
    // The always-refused list names commands that exist (a rename must not empty it).
    for id in policy::ALWAYS_REFUSED {
        assert!(cadcraft_engine::find_command(id).is_some(), "{id} is not a command any more");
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

#[test]
fn on_the_web_a_file_command_is_refused_by_every_route() {
    let mut r = web_rig();
    let before = (r.entities(), r.depth(), r.app().session.docs.len());
    let mut names: Vec<String> = Vec::new();
    for spec in cadcraft_engine::command_specs() {
        if cadcraft_engine::file_access::commands::FILES.contains(&spec.id) {
            names.push(spec.id.to_string());
            names.extend(spec.aliases.iter().map(|a| a.to_string()));
        }
    }
    assert!(names.len() > 60, "{} names", names.len());
    for name in &names {
        for spelled in [name.clone(), name.to_uppercase(), format!("_{name}"), format!(".{name}")] {
            let params = json!({"path": "x.dxf", "folder": "x", "name": "x"});
            let reply = r.exec(&spelled, params);
            assert!(is_not_run(&reply), "engine.execute {spelled}: {reply}");
        }
        for text in [
            format!("{name} x"),
            format!("line 0,0 1,1\r{name} x"),
            format!("line 0,0 1,1\n\n{name}"),
            format!("zzz;{name}"),
            format!("_{} x", name.to_uppercase()),
        ] {
            for m in ["cmdline.input", "cmdline.script"] {
                let reply = r.agent(m, json!({"text": text}));
                assert!(is_not_run(&reply), "{m} {text:?}: {reply}");
            }
        }
    }
    for (m, p) in [
        ("app.open", json!({"path": "x.dxf"})),
        ("app.save", json!({"path": "x.dxf"})),
        ("app.save", json!({})),
        ("ui.render", json!({"path": "x.png"})),
        ("ui.screenshot", json!({"path": "x.png"})),
    ] {
        let reply = r.agent(m, p);
        assert!(is_not_run(&reply) && error_of(&reply).contains("browser tab"), "{m}: {reply}");
    }
    assert_eq!(before, (r.entities(), r.depth(), r.app().session.docs.len()), "a refused request changed something");
    // What does not touch a path still works: the data comes back in the reply.
    assert_eq!(r.exec("circle", json!({"center": [0, 0], "radius": 5}))["ok"], json!(true));
    assert_eq!(r.agent("ui.render", json!({"width": 64, "height": 64}))["ok"], json!(true));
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
    assert!(is_not_run(&reply) && error_of(&reply).contains("denied"), "{reply}");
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
