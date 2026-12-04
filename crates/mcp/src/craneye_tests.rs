//! The Craneye CAD profile: its name, its instructions, the lift-plan tools through a headless
//! session held to folders, and the rules every result follows.

use std::path::{Path, PathBuf};

use cadcraft_liftplan::{DISCLAIMER, example_json};
use serde_json::{Value, json};

use crate::{Backend, Headless, Profile, Server};

fn craneye(h: Headless) -> Server {
    Server::with_profile(Box::new(h), Profile::craneye())
}

fn rpc(s: &mut Server, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    serde_json::from_str(&s.handle_line(&line).expect("a reply")).unwrap()
}

/// The result of a tool call: the whole result object.
fn call(s: &mut Server, name: &str, args: Value) -> Value {
    let r = rpc(s, "tools/call", json!({"name": name, "arguments": args}));
    assert!(r.get("error").is_none(), "{name}: {r}");
    r["result"].clone()
}

fn block(r: &Value, i: usize) -> String {
    r["content"][i]["text"].as_str().unwrap_or_default().to_string()
}

/// Every string in a JSON value, joined.
fn all_text(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => {
            out.push_str(s);
            out.push('\n');
        }
        Value::Array(a) => a.iter().for_each(|x| all_text(x, out)),
        Value::Object(m) => m.values().for_each(|x| all_text(x, out)),
        _ => {}
    }
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("craneye-mcp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap()
}

fn io_hooks() {
    cadcraft_engine::cmd::file::set_io(cadcraft_engine::cmd::file::IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
}

fn confined(read: Option<&Path>, write: Option<&Path>) -> Headless {
    Headless::default().with_automation_roots(cadcraft_engine::file_access::AutomationRoots::new(read, write).unwrap())
}

fn example() -> Value {
    serde_json::from_str(example_json()).unwrap()
}

/// A fake app with a window, to list tools as the launcher does.
struct Windowed;

impl Backend for Windowed {
    fn call(&mut self, _method: &str, _params: Value) -> Result<Value, String> {
        Ok(json!({}))
    }
    fn has_ui(&self) -> bool {
        true
    }
    fn describe(&self) -> String {
        "a test app".into()
    }
}

#[test]
fn craneye_profile_names_craneye_cad_and_never_cadcraft_or_autocad() {
    let mut s = craneye(Headless::default());
    let init = rpc(&mut s, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(init["result"]["serverInfo"]["name"], "craneye-cad");
    assert_eq!(init["result"]["serverInfo"]["title"], "Craneye CAD");
    let mut text = String::new();
    all_text(&init, &mut text);
    all_text(&rpc(&mut s, "tools/list", json!({})), &mut text);
    let resources = rpc(&mut s, "resources/list", json!({}));
    all_text(&resources, &mut text);
    for r in resources["result"]["resources"].as_array().unwrap() {
        let uri = r["uri"].as_str().unwrap();
        if uri != "craneye://drawing" {
            all_text(&rpc(&mut s, "resources/read", json!({"uri": uri})), &mut text);
        }
    }
    all_text(&rpc(&mut s, "prompts/list", json!({})), &mut text);
    all_text(
        &rpc(&mut s, "prompts/get", json!({"name": "draw_lift_plan_from_documents", "arguments": {"documents": "chart", "site": "yard"}})),
        &mut text,
    );
    let lower = text.to_lowercase();
    for word in ["cadcraft", "autocad"] {
        assert!(!lower.contains(word), "the Craneye profile says {word}: {}", lower.lines().find(|l| l.contains(word)).unwrap_or_default());
    }
    assert!(text.contains("Craneye CAD"));
}

#[test]
fn upstream_profile_is_unchanged() {
    let mut s = Server::new(Box::new(Headless::default()));
    let init = rpc(&mut s, "initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(init["result"]["serverInfo"]["name"], "cadcraft");
    assert_eq!(init["result"]["serverInfo"]["title"], "CADCraft");
    assert!(init["result"]["instructions"].as_str().unwrap().starts_with("CADCraft is a 2D/3D CAD drafting app (an AutoCAD clone)."));
    assert!(init["result"]["capabilities"].get("prompts").is_none());
    let tools = rpc(&mut s, "tools/list", json!({}));
    assert_eq!(tools["result"], crate::tools::tool_definitions(false));
    assert!(!tools["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"].as_str().unwrap().contains("lift_plan")));
    let uris: Vec<String> = rpc(&mut s, "resources/list", json!({}))["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(uris, ["cadcraft://drawing", "cadcraft://commands"]);
    assert_eq!(rpc(&mut s, "prompts/list", json!({}))["error"]["code"], -32601);
    // A Craneye tool is not an upstream tool.
    assert_eq!(rpc(&mut s, "tools/call", json!({"name": "draw_lift_plan", "arguments": {}}))["error"]["code"], -32602);
}

#[test]
fn ui_click_is_not_offered_in_the_craneye_profile() {
    let mut s = Server::with_profile(Box::new(Windowed), Profile::craneye());
    let tools = rpc(&mut s, "tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(!names.contains(&"ui_click"), "{names:?}");
    for want in [
        "craneye_status",
        "lift_plan_schema",
        "validate_lift_plan",
        "draw_lift_plan",
        "read_lift_plan",
        "export_lift_plan",
        "execute",
        "screenshot",
        "ui_inspect",
    ] {
        assert!(names.contains(&want), "{want} missing from {names:?}");
    }
    // Asking for it anyway is an unknown tool, and nothing reaches the app.
    let r = rpc(&mut s, "tools/call", json!({"name": "ui_click", "arguments": {"x": 1, "y": 2}}));
    assert_eq!(r["error"]["code"], -32602, "{r}");
    // Without a window there is nothing to screenshot or inspect.
    let mut h = craneye(Headless::default());
    let names: Vec<String> =
        rpc(&mut h, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert!(!names.iter().any(|n| n == "screenshot" || n == "ui_inspect"));
}

#[test]
fn instructions_fit_and_mention_the_five_steps() {
    let mut s = craneye(Headless::default());
    let init = rpc(&mut s, "initialize", json!({"protocolVersion": "2025-06-18"}));
    let text = init["result"]["instructions"].as_str().unwrap();
    let own = Profile::craneye().instructions().unwrap();
    assert!(own.chars().count() <= 1500, "{} characters", own.chars().count());
    assert!(text.starts_with(own));
    for step in ["(1)", "(2)", "(3)", "(4)", "(5)"] {
        assert!(own.contains(step), "{step}");
    }
    for word in [
        "lift_plan_schema",
        "validate_lift_plan",
        "draw_lift_plan",
        "export_lift_plan",
        "Never ask Craneye CAD for capacities or charts: it has none.",
    ] {
        assert!(own.contains(word), "the instructions do not say {word}");
    }
    assert!(own.contains("never silence a warning by changing a figure"), "{own}");
}

#[test]
fn prompts_list_has_the_workflow_prompt() {
    let mut s = craneye(Headless::default());
    let list = rpc(&mut s, "prompts/list", json!({}));
    let p = &list["result"]["prompts"][0];
    assert_eq!(p["name"], "draw_lift_plan_from_documents");
    let args: Vec<&str> = p["arguments"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(args, ["documents", "site"]);
    let got = rpc(
        &mut s,
        "prompts/get",
        json!({"name": "draw_lift_plan_from_documents", "arguments": {"documents": "Chart.pdf pages 3-4", "site": "Pier 4"}}),
    );
    let text = got["result"]["messages"][0]["content"]["text"].as_str().unwrap();
    assert!(
        text.contains("Chart.pdf pages 3-4") && text.contains("Pier 4") && text.contains(DISCLAIMER) && text.contains("craneye://lift-plan/workflow")
    );
    assert_eq!(rpc(&mut s, "prompts/get", json!({"name": "other"}))["error"]["code"], -32602);
}

#[test]
fn the_resources_are_the_schema_the_example_and_the_workflow() {
    let mut s = craneye(Headless::default());
    let read = |s: &mut Server, uri: &str| {
        rpc(s, "resources/read", json!({"uri": uri}))["result"]["contents"][0]["text"].as_str().unwrap_or_default().to_string()
    };
    let schema: Value = serde_json::from_str(&read(&mut s, "craneye://lift-plan/schema")).unwrap();
    assert!(schema.is_object());
    let example: Value = serde_json::from_str(&read(&mut s, "craneye://lift-plan/example")).unwrap();
    assert_eq!(example, self::example());
    let workflow = read(&mut s, "craneye://lift-plan/workflow");
    for word in ["five steps", "validate_lift_plan", "tandem", "pose", DISCLAIMER] {
        assert!(workflow.to_lowercase().contains(&word.to_lowercase()), "the workflow does not say {word}");
    }
    assert_eq!(rpc(&mut s, "resources/read", json!({"uri": "cadcraft://drawing"}))["error"]["code"], -32002);
    let drawing = read(&mut s, "craneye://drawing");
    assert!(drawing.contains("counts"));
}

#[test]
fn lift_plan_tools_round_trip_headless() {
    io_hooks();
    let (rd, wr) = (scratch("rt-r"), scratch("rt-w"));
    let mut s = craneye(confined(Some(&rd), Some(&wr)));
    // The schema, with the disclaimer first.
    let schema = call(&mut s, "lift_plan_schema", json!({}));
    assert_eq!(block(&schema, 0), DISCLAIMER);
    assert!(serde_json::from_str::<Value>(&block(&schema, 1)).unwrap().is_object());
    // A bad plan: the errors come first, with their pointers, and the tool fails.
    let bad = call(&mut s, "validate_lift_plan", json!({"plan": {"format": "craneye-lift-plan", "version": 1, "cranes": "none"}}));
    assert_eq!(bad["isError"], json!(true), "{bad}");
    assert!(block(&bad, 1).starts_with("Errors (") && block(&bad, 1).contains("/cranes"), "{}", block(&bad, 1));
    // The example: valid, drawn in one undo step, read back, exported into the write folder.
    let ok = call(&mut s, "validate_lift_plan", json!({"plan": example()}));
    assert_ne!(ok["isError"], json!(true), "{ok}");
    let drawn = call(&mut s, "draw_lift_plan", json!({"plan": example()}));
    assert_ne!(drawn["isError"], json!(true), "{drawn}");
    let reply: Value = serde_json::from_str(drawn["content"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap()).unwrap();
    assert_eq!(reply["ok"], json!(true));
    let plan_id = reply["planId"].as_str().unwrap().to_string();
    let read = call(&mut s, "read_lift_plan", json!({"planId": plan_id}));
    let back: Value = serde_json::from_str(&block(&read, read["content"].as_array().unwrap().len() - 1)).unwrap();
    assert_eq!(back["plan"]["id"], json!(plan_id));
    let export = call(&mut s, "export_lift_plan", json!({"planId": plan_id, "formats": ["pdf", "dxf"], "name": "pier4"}));
    assert_ne!(export["isError"], json!(true), "{export}");
    assert!(std::fs::read(wr.join("pier4.pdf")).unwrap().starts_with(b"%PDF"));
    assert!(wr.join("pier4.dxf").is_file());
    // Refused to replace without the flag, allowed with it.
    let again = call(&mut s, "export_lift_plan", json!({"formats": ["dxf"], "name": "pier4"}));
    assert_eq!(again["isError"], json!(true));
    let again = call(&mut s, "export_lift_plan", json!({"formats": ["dxf"], "name": "pier4", "overwrite": true}));
    assert_ne!(again["isError"], json!(true), "{again}");
    // The whole sheet was one undo step.
    let undone = call(&mut s, "execute", json!({"command": "undo", "params": {}}));
    let undone: Value = serde_json::from_str(&block(&undone, 0)).unwrap();
    assert_eq!(undone["undone"].as_array().map(Vec::len), Some(1), "{undone}");
    let d: Value = serde_json::from_str(&block(&call(&mut s, "inspect_drawing", json!({})), 0)).unwrap();
    assert_eq!(d["counts"].as_object().map(|c| c.values().filter_map(Value::as_u64).sum::<u64>()), Some(0), "{d}");
    for d in [&rd, &wr] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_plan_path_is_read_by_the_app_inside_its_folders() {
    io_hooks();
    let (rd, outside) = (scratch("path-r"), scratch("path-out"));
    std::fs::write(rd.join("plan.json"), example_json()).unwrap();
    std::fs::write(outside.join("plan.json"), example_json()).unwrap();
    let mut s = craneye(confined(Some(&rd), None));
    let ok = call(&mut s, "validate_lift_plan", json!({"path": rd.join("plan.json").to_string_lossy()}));
    assert_ne!(ok["isError"], json!(true), "{ok}");
    let no = call(&mut s, "validate_lift_plan", json!({"path": outside.join("plan.json").to_string_lossy()}));
    assert_eq!(no["isError"], json!(true));
    assert!(block(&no, 1).contains("outside"), "{}", block(&no, 1));
    // Both a plan and a path is a mistake, not a choice.
    let both = call(&mut s, "validate_lift_plan", json!({"plan": example(), "path": rd.join("plan.json").to_string_lossy()}));
    assert_eq!(both["isError"], json!(true));
    for d in [&rd, &outside] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn every_lift_plan_result_carries_the_disclaimer() {
    io_hooks();
    let w = scratch("disc");
    let mut s = craneye(confined(None, Some(&w)));
    let cases: Vec<(&str, Value)> = vec![
        ("lift_plan_schema", json!({})),
        ("validate_lift_plan", json!({"plan": example()})),
        ("validate_lift_plan", json!({"plan": {"x": 1}})),
        ("validate_lift_plan", json!({"path": "/nonexistent/plan.json"})),
        ("read_lift_plan", json!({})),
        ("export_lift_plan", json!({"formats": ["pdf"], "name": "x"})),
        ("draw_lift_plan", json!({"plan": example()})),
        ("draw_lift_plan", json!({})),
        ("read_lift_plan", json!({})),
        ("export_lift_plan", json!({"formats": ["pdf"], "name": "x"})),
        ("export_lift_plan", json!({"formats": ["pdf"], "name": "../x"})),
    ];
    for (name, args) in cases {
        let r = call(&mut s, name, args.clone());
        assert_eq!(block(&r, 0), DISCLAIMER, "{name} {args}: {r}");
    }
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn craneye_status_says_who_answers_and_where_files_go() {
    let w = scratch("status");
    let mut s = craneye(confined(None, Some(&w)));
    let r = call(&mut s, "craneye_status", json!({}));
    let h: Value = serde_json::from_str(&block(&r, 0)).unwrap();
    assert_eq!(h["product"], "Craneye CAD");
    assert_eq!((h["locked"].clone(), h["agentEnabled"].clone()), (json!(false), json!(true)));
    assert_eq!(h["folders"]["write"], json!(w.display().to_string()));
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn launch_opens_craneye_cad() {
    let args = crate::backend::launch_args("7979");
    assert_eq!(args[..2], ["-a", "Craneye CAD"]);
    assert!(args.contains(&"--control".to_string()) && args.contains(&"7979".to_string()));
    assert!(!args.iter().any(|a| a.to_lowercase().contains("cadcraft")));
}

/// The relay derives its tool list from the same `profile.json` (it drops `open`, every `path` and
/// `overwrite` input, and adds `select_tab`). This copy must stay the relay's file; where the
/// relay's worktree is beside this one, it is compared.
#[test]
fn the_profile_is_the_relays_profile() {
    let mine: Value = serde_json::from_str(include_str!("../resources/profile.json")).unwrap();
    let relay = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../../backend/.worktrees/cad-relay/apps/cad-relay/src/profile.json");
    if let Ok(text) = std::fs::read_to_string(relay) {
        let theirs: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(mine, theirs, "crates/mcp/resources/profile.json is not the relay's profile.json");
    }
    // What the web relay takes out of the desktop list, stated once: files by path.
    let tools = mine["tools"].as_array().unwrap();
    let with_path: Vec<&str> =
        tools.iter().filter(|t| t["inputSchema"]["properties"].get("path").is_some()).map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(with_path, ["validate_lift_plan", "draw_lift_plan", "render", "open", "save", "screenshot"]);
    assert!(tools.iter().any(|t| t["name"] == "export_lift_plan" && t["inputSchema"]["properties"].get("overwrite").is_some()));
    assert!(!tools.iter().any(|t| t["name"] == "ui_click"));
    // The desktop list is this file's list, tool for tool.
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let mut s = Server::with_profile(Box::new(Windowed), Profile::craneye());
    let offered: Vec<String> =
        rpc(&mut s, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(offered, names);
    assert_eq!(mine["disclaimer"], json!(DISCLAIMER));
}
