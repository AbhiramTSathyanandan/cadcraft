//! A coding agent's whole journey on the desktop, through the REAL launcher binary (Craneye's own file).
//!
//! `cargo build -p craneye-cad-mcp` first, then
//! `cargo test -p cadcraft e2e -- --ignored --nocapture` (set `CADCRAFT_E2E_LOG=<file>` to keep the transcript,
//! `CADCRAFT_E2E_SHOTS=<folder>` for the pictures). The app here is a real `CadApp` with its real
//! `AgentHost` (real loopback server, token, proof, discovery file) drawn by the test harness; the launcher
//! is the shipped `craneye-cad-mcp` binary speaking MCP on its stdin and stdout. What it cannot do: sign
//! in (the account is set directly), and the native folder dialog (folders are set directly).

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};

use cadcraft_engine::Session;
use cadcraft_engine::doc::Drawing;
use cadcraft_ui_egui::agent_ui::{Identity, activity};
use cadcraft_ui_egui::{CadApp, Services};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use crate::agent_host::AgentHost;

struct World {
    app: CadApp,
    host: AgentHost,
}

/// What the launcher thread asks of the person at the window.
enum Gui {
    SwitchOn,
    SwitchOff,
    ResetAccess,
    Lock(bool),
    Role(&'static str),
    /// The next save question is answered like this (true: Allow).
    Answer(bool),
    UndoDepth,
    UndoEverything,
    Shot(&'static str),
    Entities,
}

fn tool(
    out: &mut BufReader<std::process::ChildStdout>,
    stdin: &mut std::process::ChildStdin,
    id: &mut u64,
    name: &str,
    args: Value,
) -> (bool, String) {
    *id += 1;
    writeln!(stdin, "{}", json!({"jsonrpc": "2.0", "id": *id, "method": "tools/call", "params": {"name": name, "arguments": args}})).unwrap();
    let mut line = String::new();
    out.read_line(&mut line).unwrap();
    let v: Value = serde_json::from_str(&line).unwrap_or_else(|_| json!({"unreadable": line}));
    let text = v["result"]["content"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n"))
        .unwrap_or_else(|| v.to_string());
    (v["result"]["isError"] == json!(true) || v.get("error").is_some(), text)
}

#[test]
#[ignore = "needs the built launcher; run by hand"]
fn a_coding_agent_works_through_the_real_launcher() {
    crate::install_io();
    let launcher: PathBuf = std::env::var_os("CRANEYE_LAUNCHER")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../craneye-main/target/debug/craneye-cad-mcp"));
    assert!(launcher.exists(), "build the launcher first: {}", launcher.display());
    let work = std::env::temp_dir().join(format!("craneye-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let (outbox, inside) = (work.join("saves"), work.join("outside"));
    std::fs::create_dir_all(&outbox).unwrap();
    std::fs::create_dir_all(&inside).unwrap();
    let log_path = std::env::var_os("CADCRAFT_E2E_LOG").map(PathBuf::from);
    let shots = std::env::var_os("CADCRAFT_E2E_SHOTS").map(PathBuf::from);

    let mut session = Session::empty();
    session.open_drawing(Drawing::new_metric(), "Pier 4", None);
    let mut app = CadApp::new(session, Services::default());
    app.agent.identity = Identity {
        stage: "dev".into(),
        email: Some("qa-reviewer@craneye-qa.dev".into()),
        workspace: Some("QA Workspace".into()),
        role: Some("operations".into()),
    };
    app.agent.settings.write_folder = Some(std::fs::canonicalize(&outbox).unwrap());
    app.agent.settings.read_folder = Some(std::fs::canonicalize(&outbox).unwrap());
    app.integrated_titlebar = true;
    app.ui.in_window_menu = false;
    app.canvas.zoom_pending = false;
    let host = AgentHost::new("dev", None);
    let builder = Harness::builder().with_context_setup(cadcraft_ui_egui::framework::install_headless).with_size(egui::vec2(1400.0, 900.0));
    let builder = if shots.is_some() { builder.wgpu() } else { builder };
    let mut h = builder.build_ui_state(
        |ui, w: &mut World| {
            w.host.sync(&mut w.app, &ui.ctx().clone());
            w.app.logic(&ui.ctx().clone());
            w.app.ui(ui);
        },
        World { app, host },
    );
    h.run_steps(3);

    let (gui_tx, gui_rx): (Sender<(Gui, Sender<String>)>, Receiver<(Gui, Sender<String>)>) = channel();
    let (log_tx, log_rx) = channel::<String>();
    let (outbox2, inside2) = (outbox.clone(), inside.clone());
    let example = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/liftplan/examples/example.json")).unwrap();
    let thread = std::thread::spawn(move || {
        let mut child =
            Command::new(&launcher).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the launcher starts");
        let mut stdin = child.stdin.take().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut id = 0u64;
        let gui = |g: Gui| -> String {
            let (tx, rx) = channel();
            gui_tx.send((g, tx)).unwrap();
            rx.recv().unwrap()
        };
        let say = |s: String| {
            let _ = log_tx.send(s);
        };
        writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"1"}}})).unwrap();
        let mut l = String::new();
        out.read_line(&mut l).unwrap();
        writeln!(stdin, "{}", json!({"jsonrpc":"2.0","method":"notifications/initialized"})).unwrap();
        let mut call = |label: &str, name: &str, args: Value| -> (bool, String) {
            let r = tool(&mut out, &mut stdin, &mut id, name, args);
            let first: String = r.1.lines().take(14).collect::<Vec<_>>().join("\n");
            say(format!("--- {label} [{name}] {}\n{}\n", if r.0 { "ISERROR" } else { "ok" }, first));
            r
        };
        let plan: Value = serde_json::from_str(&example).unwrap();
        call("1 status, switch off (app has no server)", "craneye_status", json!({}));
        gui(Gui::SwitchOn);
        call("2 status, switched on", "craneye_status", json!({}));
        let before = gui(Gui::UndoDepth);
        let (e, drew) = call("3 draw the docs example", "draw_lift_plan", json!({"plan": plan}));
        let after = gui(Gui::UndoDepth);
        say(format!("--- 3b undo steps before {before}, after {after} (one request = one step)\n"));
        assert!(!e, "the example did not draw: {drew}");
        say(format!("--- 3c entities now {}\n", gui(Gui::Entities)));
        gui(Gui::Shot("e2e-sheet"));
        call("4 read the plan back", "read_lift_plan", json!({}));
        call("5 validate a bad plan", "validate_lift_plan", json!({"plan": {"format": "craneye-lift-plan", "version": 1, "cranes": "none"}}));
        // Export: the person is asked first. Allow.
        gui(Gui::Answer(true));
        let (_, exp) = call("6 export, person ALLOWS", "export_lift_plan", json!({"name": "pier4", "formats": ["pdf", "dxf"]}));
        say(format!(
            "--- 6b files in the chosen folder: {:?}\n",
            std::fs::read_dir(&outbox2).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>()
        ));
        let _ = exp;
        // Deny.
        gui(Gui::Answer(false));
        call("7 export, person DENIES", "export_lift_plan", json!({"name": "pier4-denied", "formats": ["dxf"]}));
        say(format!("--- 7b a denied export left: {}\n", outbox2.join("pier4-denied.dxf").exists()));
        // Outside the folder.
        call(
            "8 write outside the folder (typed export)",
            "command_line",
            json!({"text": format!("export {}", json!({"path": inside2.join("x.dxf").to_string_lossy()}))}),
        );
        call("8b execute export outside", "execute", json!({"command": "export", "params": {"path": inside2.join("y.dxf").to_string_lossy()}}));
        say(format!("--- 8c anything written outside: {}\n", std::fs::read_dir(&inside2).unwrap().count()));
        call("9 undo through the agent", "execute", json!({"command": "undo", "params": {}}));
        // Reset access.
        say(format!("--- 10 reset access: {}\n", gui(Gui::ResetAccess)));
        call("10b the agent after a reset (reconnects with the new secret)", "craneye_status", json!({}));
        // Undo everything.
        say(format!("--- 11 Undo everything the agent did: {}\n", gui(Gui::UndoEverything)));
        say(format!("--- 11b entities after: {}\n", gui(Gui::Entities)));
        // Locked.
        gui(Gui::Lock(true));
        call("12 locked app", "craneye_status", json!({}));
        call("12b locked app, a drawing request", "command_line", json!({"text": "circle 0,0 5"}));
        gui(Gui::Lock(false));
        // Field crew.
        gui(Gui::Role("field"));
        call("13 field-crew account", "craneye_status", json!({}));
        call("13b field-crew account, a request", "command_line", json!({"text": "circle 0,0 5"}));
        gui(Gui::Role("operations"));
        // Switched off.
        gui(Gui::SwitchOff);
        call("14 switched off", "craneye_status", json!({}));
        call("14b switched off, a request", "command_line", json!({"text": "circle 0,0 5"}));
        let _ = child.kill();
        let _ = child.wait();
        say("DONE".into());
    });

    let mut answer: Option<bool> = None;
    let mut log = String::new();
    let mut done = false;
    let mut next_shot = 0;
    while !done {
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(15));
        while let Ok(line) = log_rx.try_recv() {
            if line == "DONE" {
                done = true;
            } else {
                println!("{line}");
                log.push_str(&line);
            }
        }
        // The save question: answered as the person is told to.
        if let Some(allow) = answer
            && h.query_by_label_contains("The coding agent wants to save").is_some()
        {
            h.get_by_label(if allow { "Allow" } else { "Deny" }).click();
            h.run_steps(3);
            answer = None;
        }
        while let Ok((g, reply)) = gui_rx.try_recv() {
            let say = match g {
                Gui::SwitchOn => {
                    h.state_mut().app.run("agent.connect.show", json!({})).unwrap();
                    h.run_steps(3);
                    h.get_by_label("Let coding agents use Craneye CAD").click();
                    for _ in 0..20 {
                        h.run_steps(2);
                        if h.state().host.port().is_some() {
                            break;
                        }
                    }
                    format!("running={}", h.state().host.port().is_some())
                }
                Gui::SwitchOff => {
                    h.state_mut().app.run("agent.connect.show", json!({})).unwrap();
                    h.run_steps(3);
                    h.get_by_label("Let coding agents use Craneye CAD").click();
                    h.run_steps(4);
                    format!("running={}", h.state().host.port().is_some())
                }
                Gui::ResetAccess => {
                    h.state_mut().app.run("agent.connect.show", json!({})).unwrap();
                    h.run_steps(3);
                    let old = h.state().host.port();
                    h.get_by_label("Reset access").click();
                    h.run_steps(3);
                    h.get_all_by_label("Reset access").last().unwrap().click();
                    h.run_steps(6);
                    format!(
                        "port changed {} -> {} (running {})",
                        old.is_some(),
                        h.state().host.port().is_some_and(|p| Some(p) != old),
                        h.state().host.port().is_some()
                    )
                }
                Gui::Lock(on) => {
                    h.state_mut().app.set_input_locked(on);
                    h.run_steps(3);
                    format!("locked={on}")
                }
                Gui::Role(r) => {
                    h.state_mut().app.agent.identity.role = Some(r.into());
                    h.run_steps(3);
                    format!("role={r}")
                }
                Gui::Answer(a) => {
                    answer = Some(a);
                    "ok".into()
                }
                Gui::UndoDepth => h.state().app.session.state().map(|s| s.undo.len()).unwrap_or(0).to_string(),
                Gui::Entities => h.state().app.session.state().map(|s| s.doc.model.len()).unwrap_or(0).to_string(),
                Gui::UndoEverything => {
                    let r = h.state_mut().app.run(activity::UNDO, json!({"confirm": true}));
                    h.run_steps(3);
                    format!("{r:?}")
                }
                Gui::Shot(name) => {
                    next_shot += 1;
                    // The drawn sheet, the panel closed.
                    h.state_mut().app.agent.connect.open = false;
                    h.state_mut().app.run("zoom.extents", json!({})).ok();
                    h.run_steps(8);
                    if let Some(dir) = &shots {
                        std::fs::create_dir_all(dir).unwrap();
                        h.render().unwrap().save(dir.join(format!("{name}-{next_shot}.png"))).unwrap();
                    }
                    "saved".into()
                }
            };
            let _ = reply.send(say);
        }
    }
    let _ = thread.join();
    if let Some(p) = log_path {
        std::fs::write(p, log).unwrap();
    }
    let _ = std::fs::remove_dir_all(&work);
}
