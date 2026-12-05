//! A check that a platform gate on a module stays on that module (Craneye's own file).
//!
//! The app is built on macOS, Windows and Linux, and a change that moves a `#[cfg(...)]` line onto
//! the wrong `mod` compiles on the machine it was made on and breaks the others (the coding-agent
//! host once took the `apple_events` gate and the Windows build stopped compiling). This reads the
//! module list in `main.rs` and the `use crate::<module>` lines of every file and fails when a gated
//! module is used without a gate, or when the list of gated modules changes without this list.

use std::collections::BTreeMap;

/// The modules that are compiled on some platforms only, with the gate each carries.
const GATED: &[(&str, &str)] = &[
    ("apple_events", "#[cfg(any(target_os = \"macos\", test))]"),
    ("build_channel", "#[cfg(test)]"),
    ("cfg_audit", "#[cfg(test)]"),
    ("e2e", "#[cfg(test)]"),
    ("graphics", "#[cfg(any(target_os = \"windows\", test))]"),
    ("native_menu", "#[cfg(target_os = \"macos\")]"),
    ("sheet", "#[cfg(target_os = \"macos\")]"),
    ("stage_manifest", "#[cfg(test)]"),
];

/// Module name to the `#[cfg]` line directly above its `mod` line (none: compiled everywhere).
fn declared(main: &str) -> BTreeMap<String, Option<String>> {
    let mut out = BTreeMap::new();
    let mut gate: Option<String> = None;
    for line in main.lines() {
        let t = line.trim();
        if t.starts_with("#[cfg") {
            gate = Some(t.to_string());
        } else if let Some(rest) =
            t.strip_prefix("mod ").or_else(|| t.strip_prefix("pub mod ")).filter(|r| r.trim_end().ends_with(';') || r.contains("; //"))
        {
            if let Some(name) = rest.split([';', ' ', '{']).next().filter(|n| !n.is_empty())
                && line.starts_with(|c: char| c.is_ascii_lowercase())
            {
                out.insert(name.to_string(), gate.take());
            }
            gate = None;
        } else if !t.starts_with("//") && !t.starts_with("#[") {
            gate = None;
        }
    }
    out
}

#[test]
fn the_platform_gates_are_on_the_modules_they_belong_to() {
    let main = include_str!("main.rs");
    let modules = declared(main);
    let gated: BTreeMap<&str, &str> = GATED.iter().copied().collect();
    for (name, gate) in &modules {
        match (gate, gated.get(name.as_str())) {
            (None, None) => {}
            (Some(g), Some(want)) => assert_eq!(g, want, "module {name} has the wrong gate"),
            (Some(g), None) => {
                panic!("module {name} is gated ({g}) but is not in this list: is the gate on the right module? Add it here once it is")
            }
            (None, Some(want)) => panic!("module {name} should be gated by {want} and is not"),
        }
    }
    // The coding-agent modules are compiled everywhere: the Windows and Linux builds need them.
    for always in ["agent_host", "agent_settings", "control_server", "gate_root"] {
        assert_eq!(modules.get(always), Some(&None), "module {always} must be declared with no gate");
    }
}

#[test]
fn a_gated_module_is_never_used_without_a_gate() {
    let files: &[(&str, &str)] = &[
        ("agent_host.rs", include_str!("agent_host.rs")),
        ("agent_settings.rs", include_str!("agent_settings.rs")),
        ("control_server.rs", include_str!("control_server.rs")),
        ("gate_root.rs", include_str!("gate_root.rs")),
        ("gate_phase.rs", include_str!("gate_phase.rs")),
        ("gate_worker.rs", include_str!("gate_worker.rs")),
        ("main.rs", include_str!("main.rs")),
        ("signin.rs", include_str!("signin.rs")),
        ("workspace.rs", include_str!("workspace.rs")),
    ];
    for (file, text) in files {
        let mut previous = "";
        for line in text.lines() {
            for (name, _) in GATED {
                let used = line.starts_with(&format!("use crate::{name}")) || line.starts_with(&format!("use super::{name}"));
                if used && !previous.trim_start().starts_with("#[cfg") {
                    panic!("{file}: `{}` uses the gated module {name} with no gate of its own", line.trim());
                }
            }
            previous = line;
        }
    }
}
