//! What the person allows a coding agent, kept between runs (Craneye's own file).
//!
//! `<settings dir>/agent.json` holds the two safety modes and the two folders, and nothing else:
//! never a token, an address, an account or the switch itself. The agent switch is off at every
//! start, so a coding agent never reaches the app unless the person turned it on in this run.
//! A file that is not ours (garbage, huge, the wrong types, relative folders) is ignored.

use std::io;
use std::path::{Path, PathBuf};

use cadcraft_ui_egui::agent_ui::AgentSettings;
use serde_json::{Value, json};

/// The file's name inside the settings folder.
pub(crate) const FILE: &str = "agent.json";

/// The most that is read of the file: a real one is a few hundred bytes.
const MAX_BYTES: u64 = 64 * 1024;

/// The settings the person had, or the defaults (switch off, ask before saving, no folders).
pub(crate) fn load(dir: Option<&Path>) -> AgentSettings {
    let Some(dir) = dir else { return AgentSettings::default() };
    let Ok(file) = std::fs::File::open(dir.join(FILE)) else { return AgentSettings::default() };
    let mut text = String::new();
    if io::Read::read_to_string(&mut io::Read::take(file, MAX_BYTES + 1), &mut text).is_err() || text.len() as u64 > MAX_BYTES {
        return AgentSettings::default();
    }
    parse(&text)
}

/// The settings in `text`; anything not understood is left at its default.
pub(crate) fn parse(text: &str) -> AgentSettings {
    let mut s = AgentSettings::default();
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text) else { return s };
    if let Some(b) = o.get("readOnly").and_then(Value::as_bool) {
        s.read_only = b;
    }
    if let Some(b) = o.get("askBeforeSave").and_then(Value::as_bool) {
        s.ask_before_save = b;
    }
    let folder = |key: &str| o.get(key).and_then(Value::as_str).map(PathBuf::from).filter(|p| p.is_absolute());
    s.read_folder = folder("readFolder");
    s.write_folder = folder("writeFolder");
    s
}

/// The file's text for `s`.
pub(crate) fn render(s: &AgentSettings) -> String {
    let path = |p: &Option<PathBuf>| p.as_ref().map(|p| p.to_string_lossy().into_owned());
    json!({"v": 1, "readOnly": s.read_only, "askBeforeSave": s.ask_before_save, "readFolder": path(&s.read_folder), "writeFolder": path(&s.write_folder)})
        .to_string()
}

/// Whether the part of `a` that is kept is the same as `b`'s (the switch is not kept).
pub(crate) fn same(a: &AgentSettings, b: &AgentSettings) -> bool {
    a.read_only == b.read_only && a.ask_before_save == b.ask_before_save && a.read_folder == b.read_folder && a.write_folder == b.write_folder
}

/// Keep `s` in `dir`.
pub(crate) fn save(dir: &Path, s: &AgentSettings) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), render(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("craneye-agent-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn folders_and_modes_persist_and_reload() {
        let dir = tmp("roundtrip");
        let folder = std::env::temp_dir().canonicalize().unwrap();
        let s = AgentSettings {
            enabled: true,
            read_only: true,
            ask_before_save: false,
            read_folder: Some(folder.join("in")),
            write_folder: Some(folder.join("out")),
        };
        save(&dir, &s).unwrap();
        let back = load(Some(&dir));
        assert!(same(&back, &s), "{back:?}");
        // The switch is never kept: the next start is off.
        assert!(!back.enabled);
        // Nothing but the modes and folders is in the file: no token, no address, no account.
        let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
        for word in ["token", "email", "@", "port", "127.0.0.1", "enabled", "workspace", "role"] {
            assert!(!text.to_lowercase().contains(word), "{word} in {text}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_ours_gives_the_defaults() {
        let d = AgentSettings::default();
        for text in
            ["", "garbage", "[]", "null", "{\"readOnly\":\"yes\"}", "{\"readFolder\":5,\"writeFolder\":\"relative/dir\"}", &"x".repeat(100_000)]
        {
            assert!(same(&parse(text), &d), "{text:.40}");
        }
        let dir = tmp("huge");
        std::fs::write(dir.join(FILE), vec![b' '; 200_000]).unwrap();
        assert!(same(&load(Some(&dir)), &d));
        assert!(same(&load(Some(&dir.join("missing"))), &d) && same(&load(None), &d));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
