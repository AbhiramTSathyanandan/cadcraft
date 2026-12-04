//! `cadcraft-cli mcp` is Craneye CAD's server: it refuses to start without both folders (AGENTS
//! rule 18), calls itself Craneye CAD, and draws a lift plan into the write folder.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

const INIT: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;

fn run(args: &[&str], requests: &[Value]) -> Output {
    let mut input = format!("{INIT}\n");
    for (i, r) in requests.iter().enumerate() {
        let mut r = r.clone();
        r["jsonrpc"] = json!("2.0");
        r["id"] = json!(i + 2);
        input.push_str(&format!("{r}\n"));
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_cadcraft-cli"))
        .arg("mcp")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cadcraft-cli");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    child.wait_with_output().expect("wait for cadcraft-cli")
}

fn replies(out: &Output) -> Vec<Value> {
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn folder(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("craneye-cli-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap()
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[test]
fn cli_mcp_refuses_to_start_without_roots() {
    let dir = folder("noroots");
    let d = s(&dir);
    for args in [vec![], vec!["--automation-read-root", &d], vec!["--automation-write-root", &d]] {
        let out = run(&args, &[]);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?} answered MCP requests: {}", String::from_utf8_lossy(&out.stdout));
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("--automation-read-root") && err.contains("--automation-write-root"), "{args:?}: {err}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_server_is_craneye_cad_and_draws_a_lift_plan_into_the_write_folder() {
    let (rd, wr) = (folder("serve-r"), folder("serve-w"));
    let example: Value = serde_json::from_str(include_str!("../../../crates/liftplan/examples/example.json")).unwrap();
    let call = |name: &str, args: Value| json!({"method": "tools/call", "params": {"name": name, "arguments": args}});
    let out = run(
        &["--automation-read-root", &s(&rd), "--automation-write-root", &s(&wr)],
        &[
            json!({"method": "tools/list", "params": {}}),
            call("draw_lift_plan", json!({"plan": example})),
            call("export_lift_plan", json!({"formats": ["pdf", "dxf"], "name": "pier4"})),
        ],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let r = replies(&out);
    let by_id = |id: u64| r.iter().find(|v| v["id"] == id).unwrap_or_else(|| panic!("no reply {id}: {r:?}"));
    assert_eq!(by_id(1)["result"]["serverInfo"]["name"], "craneye-cad");
    let names: Vec<&str> = by_id(2)["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"draw_lift_plan") && !names.contains(&"ui_click"), "{names:?}");
    for id in [3, 4] {
        let res = &by_id(id)["result"];
        assert_ne!(res["isError"], json!(true), "{res}");
        assert_eq!(res["content"][0]["text"], "Figures supplied by the engineer; not checked by Craneye.");
    }
    assert!(std::fs::read(wr.join("pier4.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(wr.join("pier4.dxf").is_file());
    // For looking at: CRANEYE_MCP_SHOTS=<folder> keeps the PDF there.
    if let Some(dir) = std::env::var_os("CRANEYE_MCP_SHOTS") {
        let _ = std::fs::create_dir_all(&dir);
        std::fs::copy(wr.join("pier4.pdf"), Path::new(&dir).join("t9-mcp-pier4.pdf")).unwrap();
    }
    for d in [&rd, &wr] {
        let _ = std::fs::remove_dir_all(d);
    }
}
