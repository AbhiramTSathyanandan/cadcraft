//! The sign-in code stays out of the web build and out of the shared UI crate.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// Names of the packages reachable from `root` in `cargo metadata`'s resolve graph.
fn reachable(platform: Option<&str>, root: &str) -> BTreeSet<String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(["metadata", "--format-version", "1", "--offline", "--manifest-path"]).arg(&manifest);
    if let Some(p) = platform {
        cmd.args(["--filter-platform", p]);
    }
    let out = cmd.output().expect("cargo metadata runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let meta: Value = serde_json::from_slice(&out.stdout).expect("metadata is JSON");
    let names: HashMap<&str, &str> =
        meta["packages"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap())).collect();
    let deps: HashMap<&str, Vec<&str>> = meta["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n["deps"].as_array().unwrap().iter().map(|d| d["pkg"].as_str().unwrap()).collect()))
        .collect();
    let start = names.iter().find(|(_, n)| **n == root).map(|(id, _)| *id).expect("the root package exists");
    let (mut seen, mut todo) = (BTreeSet::new(), vec![start]);
    while let Some(id) = todo.pop() {
        if seen.insert(id) {
            todo.extend(deps.get(id).into_iter().flatten().copied());
        }
    }
    seen.into_iter().map(|id| names[id].to_string()).collect()
}

#[test]
fn web_build_has_no_account_code() {
    let web = reachable(Some("wasm32-unknown-unknown"), "cadcraft-web");
    assert!(web.contains("cadcraft-ui-egui"), "the walk reached the UI crate");
    for banned in ["cadcraft-account", "keyring", "keyring-core"] {
        assert!(!web.contains(banned), "the web build reaches {banned}");
    }
    let ui = reachable(None, "cadcraft-ui-egui");
    assert!(!ui.contains("cadcraft-account"), "cadcraft-ui-egui depends on the account crate");
}
