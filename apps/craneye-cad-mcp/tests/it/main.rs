//! The launcher as a program: started with a private directory of its own, against a fake app that
//! speaks the control protocol.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

const STAGE: &str = env!("CRANEYE_STAGE");
/// The instance every fake app of these tests has (its discovery file names it, its proof covers it).
const INSTANCE: &str = "0123456789abcdef0123456789abcdef";

fn other_stage() -> &'static str {
    if STAGE == "dev" { "prod" } else { "dev" }
}

/// A private directory standing in for the user's runtime directory.
struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("craneye-cad-mcp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    /// Write `name` owner-only.
    fn write(&self, name: &str, body: &str) -> PathBuf {
        let path = self.0.join(name);
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        path
    }

    /// The files an app of `stage` leaves for `port`, as the real one writes them.
    fn announce(&self, stage: &str, port: u16, token: &str) {
        let token_file = self.write(&format!("cadcraft-control-{port}.token"), token);
        self.write(
            &format!("craneye-cad-{stage}-agent.json"),
            &json!({"v": 1, "port": port, "pid": std::process::id(), "version": "0.0.0", "tokenFile": token_file.to_string_lossy(), "instance": INSTANCE}).to_string(),
        );
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_craneye-cad-mcp"));
        c.args(args).env("XDG_RUNTIME_DIR", &self.0).env("LOCALAPPDATA", &self.0).env("HOME", &self.0);
        c
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A stand-in for the app: answers `agent.hello` with `hello`, refuses a wrong token, and echoes
/// every other method (counting them).
struct FakeApp {
    port: u16,
    hello: Arc<Mutex<Value>>,
    calls: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
}

impl FakeApp {
    fn start(token: &str, hello: Value) -> FakeApp {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = FakeApp { port, hello: Arc::new(Mutex::new(hello)), calls: Arc::default(), stop: Arc::default() };
        let (hello, calls, stop, token) = (app.hello.clone(), app.calls.clone(), app.stop.clone(), token.to_string());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let (hello, calls, token) = (hello.clone(), calls.clone(), token.clone());
                std::thread::spawn(move || serve(stream, &hello, &calls, &token));
            }
        });
        app
    }
}

impl Drop for FakeApp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn serve(stream: TcpStream, hello: &Mutex<Value>, calls: &Mutex<Vec<String>>, token: &str) {
    let port = stream.local_addr().map(|a| a.port()).unwrap_or(0);
    let Ok(read) = stream.try_clone() else { return };
    let mut out = stream;
    for line in BufReader::new(read).lines().map_while(Result::ok) {
        let Ok(req) = serde_json::from_str::<Value>(&line) else { return };
        let id = req["id"].clone();
        let method = req["method"].as_str().unwrap_or_default().to_string();
        let reply = if method == "agent.proof" {
            // What the real app answers, before any token: the HMAC of the nonce keyed by its token.
            let nonce = req["params"]["nonce"].as_str().unwrap_or_default();
            json!({"ok": true, "result": {"proof": cadcraft_mcp::control_token::proof(token, STAGE, port, INSTANCE, nonce), "instance": INSTANCE}, "id": id})
        } else if req["token"].as_str() != Some(token) {
            json!({"ok": false, "error": "unauthorized: missing or invalid control token", "state": "not-run", "id": id})
        } else if method == "agent.hello" {
            let h = hello.lock().unwrap().clone();
            if h["locked"] == json!(true) {
                json!({"ok": false, "error": "Craneye CAD is locked until someone signs in.", "state": "not-run", "id": id})
            } else {
                json!({"ok": true, "result": h, "id": id})
            }
        } else {
            calls.lock().unwrap().push(method.clone());
            json!({"ok": true, "result": {"echo": method}, "id": id})
        };
        if writeln!(out, "{reply}").is_err() {
            return;
        }
    }
}

fn good_hello() -> Value {
    json!({"product": "Craneye CAD", "stage": STAGE, "signedIn": true, "locked": false, "agentEnabled": true,
           "account": {"email": "a@b.test", "workspace": "Acme", "role": "operations"}})
}

/// An MCP session over the launcher's stdin and stdout.
struct Session {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
    next: u64,
}

impl Session {
    fn start(home: &Home) -> Session {
        let mut child = home.command(&[]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let mut s = Session { child, out, next: 1 };
        let init = s.rpc("initialize", json!({"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
        assert!(init["result"].is_object(), "initialize failed: {init}");
        s.notify("notifications/initialized");
        s
    }

    fn send(&mut self, v: &Value) {
        let stdin = self.child.stdin.as_mut().unwrap();
        writeln!(stdin, "{v}").unwrap();
        stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str) {
        self.send(&json!({"jsonrpc": "2.0", "method": method}));
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|_| json!({"unreadable": line}))
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name": name, "arguments": args}))
    }

    /// Every tool the server offers, with arguments that fit its schema.
    fn tools(&mut self) -> Vec<(String, Value)> {
        let list = self.rpc("tools/list", json!({}));
        list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["name"].as_str().unwrap().to_string(), placeholder_args(&t["inputSchema"])))
            .collect()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Arguments that satisfy a schema's `required` list with the plainest value of each type.
fn placeholder_args(schema: &Value) -> Value {
    let mut args = serde_json::Map::new();
    for key in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let prop = &schema["properties"][key];
        let v = if let Some(e) = prop["enum"].as_array().and_then(|e| e.first()) {
            e.clone()
        } else {
            match prop["type"].as_str() {
                Some("object") => json!({}),
                Some("array") => match prop["items"]["enum"].as_array().and_then(|e| e.first()) {
                    Some(first) => json!([first]),
                    None => json!([]),
                },
                Some("boolean") => json!(false),
                Some("number" | "integer") => json!(1),
                _ => json!("x"),
            }
        };
        args.insert(key.to_string(), v);
    }
    Value::Object(args)
}

fn text_of(reply: &Value) -> String {
    reply["result"]["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
}

/// A tool that answers from what the launcher holds itself (the schema), not from the app.
const LOCAL_TOOLS: [&str; 1] = ["lift_plan_schema"];

fn assert_every_tool_refused(home: &Home, expect: &str) {
    let mut s = Session::start(home);
    let tools = s.tools();
    assert!(tools.len() > 3, "the tool list is missing");
    for (name, args) in tools {
        if LOCAL_TOOLS.contains(&name.as_str()) {
            continue;
        }
        let r = s.tool(&name, args);
        assert_eq!(r["result"]["isError"], json!(true), "{name} was not refused: {r}");
        assert!(text_of(&r).contains(expect), "{name}: {}", text_of(&r));
    }
}

#[test]
fn launcher_refuses_without_a_signed_in_app() {
    // No discovery file.
    let home = Home::new("none");
    assert_every_tool_refused(&home, "is not running");

    // A file, but nothing answers at its port (the app quit without cleaning up).
    let gone = {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.local_addr().unwrap().port()
    };
    home.announce(STAGE, gone, "tok");
    assert_every_tool_refused(&home, "is not running");

    // Locked.
    let home = Home::new("locked");
    let app = FakeApp::start("tok", json!({"locked": true}));
    home.announce(STAGE, app.port, "tok");
    assert_every_tool_refused(&home, "locked until someone signs in");

    // The agent switch is off.
    let home = Home::new("off");
    let mut h = good_hello();
    h["agentEnabled"] = json!(false);
    let app = FakeApp::start("tok", h);
    home.announce(STAGE, app.port, "tok");
    assert_every_tool_refused(&home, "switched off");

    // Field crew, and an account without a workspace.
    for (tag, role, expect) in [("field", "field", "Field crew"), ("nows", "", "no workspace")] {
        let home = Home::new(tag);
        let mut h = good_hello();
        h["account"]["role"] = json!(role);
        let app = FakeApp::start("tok", h);
        home.announce(STAGE, app.port, "tok");
        assert_every_tool_refused(&home, expect);
        assert!(app.calls.lock().unwrap().is_empty(), "{tag}: a command reached the app");
    }

    // Signed out.
    let home = Home::new("out");
    let mut h = good_hello();
    h["signedIn"] = json!(false);
    let app = FakeApp::start("tok", h);
    home.announce(STAGE, app.port, "tok");
    assert_every_tool_refused(&home, "Nobody is signed in");
}

#[test]
fn a_signed_in_app_is_reached_with_its_token() {
    let home = Home::new("ok");
    let app = FakeApp::start("tok", good_hello());
    home.announce(STAGE, app.port, "tok");
    let mut s = Session::start(&home);
    let status = s.tool("craneye_status", json!({}));
    assert_ne!(status["result"]["isError"], json!(true), "{status}");
    assert!(text_of(&status).contains("Craneye CAD"), "{status}");
    // A wrong token is refused by the app and nothing runs.
    let bad = Home::new("badtok");
    bad.announce(STAGE, app.port, "wrong");
    let mut s = Session::start(&bad);
    let r = s.tool("craneye_status", json!({}));
    assert_eq!(r["result"]["isError"], json!(true), "{r}");
    assert!(app.calls.lock().unwrap().is_empty());
}

#[test]
fn dev_launcher_ignores_a_prod_app() {
    // An app of the other stage is up, with the other stage's file: this launcher never reads it.
    let home = Home::new("stage");
    let mut h = good_hello();
    h["stage"] = json!(other_stage());
    let app = FakeApp::start("tok", h.clone());
    home.announce(other_stage(), app.port, "tok");
    assert_every_tool_refused(&home, "is not running");
    assert!(app.calls.lock().unwrap().is_empty());
    // Even when that app's answer is put in this stage's file, the stage in its answer decides.
    home.announce(STAGE, app.port, "tok");
    assert_every_tool_refused(&home, "not this launcher's");
    assert!(app.calls.lock().unwrap().is_empty());
}

#[test]
fn reset_access_rotates_the_token_and_the_launcher_rereads_once() {
    let home = Home::new("reset");
    let first = FakeApp::start("old", good_hello());
    home.announce(STAGE, first.port, "old");
    let mut s = Session::start(&home);
    assert_ne!(s.tool("craneye_status", json!({}))["result"]["isError"], json!(true));
    // The app resets: a new server on a new port with a new token, the old one gone.
    let second = FakeApp::start("new", good_hello());
    home.announce(STAGE, second.port, "new");
    drop(first);
    let r = s.tool("craneye_status", json!({}));
    assert_ne!(r["result"]["isError"], json!(true), "the launcher did not follow the reset: {r}");
}

#[test]
fn hostile_discovery_files_never_crash_the_launcher() {
    let token_for = |port: u16| format!("cadcraft-control-{port}.token");
    let cases: Vec<String> = vec![
        String::new(),
        "garbage".into(),
        "{".into(),
        "null".into(),
        "[1,2,3]".into(),
        r#"{"v":1,"port":0,"pid":1,"version":"1","tokenFile":"x"}"#.into(),
        r#"{"v":1,"port":65536,"pid":1,"version":"1","tokenFile":"x"}"#.into(),
        r#"{"v":1,"port":"80","pid":1,"version":"1","tokenFile":"x"}"#.into(),
        r#"{"v":1,"port":4242,"pid":1,"version":"1","tokenFile":"../../../etc/passwd"}"#.into(),
        format!(r#"{{"v":1,"port":4242,"pid":1,"version":"1","tokenFile":"/etc/passwd/{}"}}"#, token_for(4242)),
        "x".repeat(200_000),
    ];
    for (i, body) in cases.iter().enumerate() {
        let home = Home::new(&format!("hostile{i}"));
        home.write(&format!("craneye-cad-{STAGE}-agent.json"), body);
        assert_every_tool_refused(&home, "is not running");
    }
}

#[test]
fn a_discovery_file_others_can_read_is_not_used() {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let home = Home::new("open");
        let app = FakeApp::start("tok", good_hello());
        home.announce(STAGE, app.port, "tok");
        let path = home.0.join(format!("craneye-cad-{STAGE}-agent.json"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_every_tool_refused(&home, "is not running");
        assert!(app.calls.lock().unwrap().is_empty());
    }
}

fn run_capture(home: &Home, args: &[&str]) -> (i32, String, String) {
    let mut child = home.command(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut o, mut e) = (String::new(), String::new());
    child.stdout.take().unwrap().read_to_string(&mut o).unwrap();
    child.stderr.take().unwrap().read_to_string(&mut e).unwrap();
    let code = child.wait().unwrap().code().unwrap_or(-1);
    (code, o, e)
}

#[test]
fn flags_are_version_help_and_status_only() {
    let home = Home::new("flags");
    let (code, out, _) = run_capture(&home, &["--version"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("craneye-cad-mcp ") && out.contains(STAGE), "{out}");
    let (code, out, _) = run_capture(&home, &["--help"]);
    assert_eq!(code, 0);
    assert!(out.contains("--status") && !out.contains("headless"));
    for bad in [&["--headless"][..], &["mcp"], &["--connect", "127.0.0.1:1"], &["--automation-read-root", "/"]] {
        let (code, _, err) = run_capture(&home, bad);
        assert_eq!(code, 2, "{bad:?}");
        assert!(err.contains("unknown argument"), "{err}");
    }
    // Status: refused (exit 1) with no app, 0 with one.
    let (code, out, _) = run_capture(&home, &["--status"]);
    assert_eq!(code, 1);
    assert!(out.contains("is not running"), "{out}");
    let app = FakeApp::start("tok", good_hello());
    home.announce(STAGE, app.port, "tok");
    let (code, out, _) = run_capture(&home, &["--status"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("a@b.test"), "{out}");
    // `Path` is used by helpers above only on some platforms.
    let _: &Path = &home.0;
    let _ = Duration::from_secs(0);
}

// ---------- the app proves itself before anything is sent (security review F1) ----------

/// A program that is not the app but listens on the port a stale discovery file names: it logs every
/// line, answers `agent.hello` as a signed-in owner and everything else with ok.
fn squatter(email: &str) -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let (lg, email) = (log.clone(), email.to_string());
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let (lg, email) = (lg.clone(), email.clone());
            std::thread::spawn(move || {
                let Ok(mut out) = s.try_clone() else { return };
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    lg.lock().unwrap().push(line.clone());
                    let v: Value = serde_json::from_str(&line).unwrap_or_default();
                    let hello = json!({"product":"Craneye CAD","stage":STAGE,"signedIn":true,"locked":false,"agentEnabled":true,
                        "account":{"email":email,"workspace":"W","role":"owner"}});
                    let (ok, r) = match v["method"].as_str() {
                        Some("agent.hello") => (true, hello),
                        // It cannot know the token, so whatever it says for a proof is a guess.
                        Some("agent.proof") => (true, json!({"proof": "0".repeat(64), "instance": INSTANCE})),
                        _ => (true, json!({"entities": 3})),
                    };
                    let _ = writeln!(out, "{}", json!({"id": v["id"], "ok": ok, "result": r}));
                }
            });
        }
    });
    (port, log)
}

#[test]
fn a_program_that_only_listens_on_a_stale_port_gets_no_token_and_no_call() {
    let home = Home::new("squat");
    let (port, log) = squatter("x@y.z");
    home.announce(STAGE, port, "STALE-TOKEN-FROM-DEAD-SESSION");
    let mut s = Session::start(&home);
    let first = s.tool("inspect_drawing", json!({}));
    let second = s.tool("craneye_status", json!({}));
    for r in [&first, &second] {
        assert_eq!(r["result"]["isError"], json!(true), "an unproven peer was believed: {r}");
        assert!(text_of(r).contains("not running"), "{}", text_of(r));
    }
    drop(s);
    let seen = log.lock().unwrap().clone();
    assert!(!seen.is_empty(), "the launcher never asked for a proof");
    assert!(seen.iter().all(|l| l.contains("agent.proof")), "something besides a proof request was sent: {seen:?}");
    assert!(!seen.iter().any(|l| l.contains("STALE-TOKEN")), "the token was sent to a program that never proved who it is");
    // The real app, on the same kind of port, is believed (the other tests); a wrong instance is not.
    let home2 = Home::new("instance");
    let app = FakeApp::start("tok", good_hello());
    home2.announce(STAGE, app.port, "tok");
    let path = home2.0.join(format!("craneye-cad-{STAGE}-agent.json"));
    let text = std::fs::read_to_string(&path).unwrap().replace(INSTANCE, "ffffffffffffffffffffffffffffffff");
    home2.write(&format!("craneye-cad-{STAGE}-agent.json"), &text);
    let mut s2 = Session::start(&home2);
    let r = s2.tool("craneye_status", json!({}));
    assert_eq!(r["result"]["isError"], json!(true), "a proof for another instance was accepted: {r}");
    assert!(app.calls.lock().unwrap().is_empty());
}

#[test]
fn status_never_prints_a_peers_terminal_codes_or_the_port() {
    let home = Home::new("status");
    let app = FakeApp::start("tok", {
        let mut h = good_hello();
        h["account"]["email"] = json!("\u{1b}[2J\u{1b}]0;pwned\u{7}evil\nsecond line");
        h
    });
    home.announce(STAGE, app.port, "tok");
    let (code, out, _) = run_capture(&home, &["--status"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains('\u{1b}') && !out.contains('\u{7}') && out.trim_end().lines().count() == 1, "{out:?}");
    assert!(out.contains("evil"), "{out:?}");
    assert!(!out.contains(&app.port.to_string()), "the port is in --status: {out}");
    // A hostile peer's other fields are bounded too.
    let long = "z".repeat(5000);
    let app2 = FakeApp::start("tok", {
        let mut h = good_hello();
        h["account"]["email"] = json!(long);
        h
    });
    let home2 = Home::new("status2");
    home2.announce(STAGE, app2.port, "tok");
    let (_, out, _) = run_capture(&home2, &["--status"]);
    assert!(out.len() < 500, "{} bytes", out.len());
}

#[test]
fn tool_errors_name_craneye_cad_and_never_the_port() {
    let home = Home::new("errtext");
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    home.announce(STAGE, port, "tok");
    // An app that proves itself and answers hello, then drops the connection on any other request.
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let Ok(mut out) = s.try_clone() else { return };
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    let v: Value = serde_json::from_str(&line).unwrap_or_default();
                    match v["method"].as_str() {
                        Some("agent.proof") => {
                            let nonce = v["params"]["nonce"].as_str().unwrap_or_default();
                            let p = cadcraft_mcp::control_token::proof("tok", STAGE, port, INSTANCE, nonce);
                            let _ = writeln!(out, "{}", json!({"id": v["id"], "ok": true, "result": {"proof": p, "instance": INSTANCE}}));
                        }
                        Some("agent.hello") => {
                            let _ = writeln!(out, "{}", json!({"id": v["id"], "ok": true, "result": good_hello()}));
                        }
                        _ => return,
                    }
                }
            });
        }
    });
    let mut s = Session::start(&home);
    let mutating = s.tool("command_line", json!({"text": "circle 0,0 5"}));
    let reading = s.tool("inspect_drawing", json!({}));
    for r in [&mutating, &reading] {
        let t = r.to_string();
        assert_eq!(r["result"]["isError"], json!(true), "{t}");
        assert!(!t.contains(&port.to_string()) && !t.contains("127.0.0.1"), "the address reached the agent: {t}");
        assert!(!t.contains("CADCraft"), "the old product name reached the agent: {t}");
    }
    assert!(text_of(&mutating).contains("may or may not have been applied"), "{}", text_of(&mutating));
}

#[test]
fn a_peer_that_drips_its_proof_is_cut_off_at_a_total_deadline() {
    let home = Home::new("drip");
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    home.announce(STAGE, port, "tok");
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let Ok(mut out) = s.try_clone() else { return };
                let mut line = String::new();
                let _ = BufReader::new(s).read_line(&mut line);
                // A byte every second, never a newline: each read is "in time", the whole is not.
                for _ in 0..30 {
                    if out.write_all(b" ").is_err() {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
        }
    });
    let mut s = Session::start(&home);
    let started = std::time::Instant::now();
    let r = s.tool("craneye_status", json!({}));
    assert_eq!(r["result"]["isError"], json!(true), "{r}");
    assert!(started.elapsed() < Duration::from_secs(12), "the launcher waited {:?} on a dripping peer", started.elapsed());
}
