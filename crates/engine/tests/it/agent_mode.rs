//! The engine's agent mode (`file_access::agent`): a coding agent's request, with no folder or with
//! folders. The checks run after the engine has resolved a name, so no spelling gets round them.

use cadcraft_engine::Session;
use cadcraft_engine::file_access::commands::{AGENT_CHECKED_INSIDE, AGENT_REFUSED, FILES};
use cadcraft_engine::file_access::{self, AutomationRoots};
use serde_json::json;

/// The ways a name can be dressed: the engine strips any mix of these in front of a command.
const PREFIXES: [&str; 19] = ["", "_", ".", "-", "'", "-_", "_-", "-.", ".-", "_.", "._", "-_-", "-_.", "--", "__", "..", "'_", "'-", "'-_"];

/// Every FILES id and every alias of one.
fn file_names() -> Vec<(String, String)> {
    let mut v = Vec::new();
    for spec in cadcraft_engine::command_specs() {
        if FILES.contains(&spec.id) {
            v.push((spec.id.to_string(), spec.id.to_string()));
            v.extend(spec.aliases.iter().map(|a| (spec.id.to_string(), (*a).to_string())));
        }
    }
    v
}

/// Whether the line started command `id`: the engine echoes `Command: ID` when one starts.
fn started(s: &mut Session, line: &str, id: &str) -> bool {
    s.cancel();
    let mark = s.log_mark();
    let _ = s.cmdline(line);
    let started = s.log_since(mark).iter().any(|l| l.eq_ignore_ascii_case(&format!("Command: {id}")));
    s.cancel();
    started
}

#[test]
fn every_agent_mode_list_names_commands_that_exist() {
    for (id, _) in AGENT_REFUSED {
        assert!(cadcraft_engine::find_command(id).is_some(), "{id} is not a command");
    }
}

#[test]
fn typed_in_any_dress_no_file_command_starts_for_an_agent_with_no_folder() {
    let mut s = Session::new();
    let names = file_names();
    assert!(names.len() > 60);
    // The control: out of agent mode the same dress does start a command.
    assert!(started(&mut s, "-_open x.dxf", "open"), "the control: -_open should start OPEN outside agent mode");
    let mut bypasses = Vec::new();
    file_access::agent(None, || {
        for (id, name) in &names {
            // Starts, but writes only through paths checked at the write (and has none typed).
            if AGENT_CHECKED_INSIDE.contains(&id.as_str()) {
                continue;
            }
            for prefix in PREFIXES {
                let line = format!("{prefix}{name} x");
                if started(&mut s, &line, id) {
                    bypasses.push(line);
                }
            }
        }
    });
    assert!(bypasses.is_empty(), "{} lines started a file command: {:?}", bypasses.len(), &bypasses[..bypasses.len().min(10)]);
}

#[test]
fn a_bare_system_variable_name_is_setvar_and_setvar_is_refused() {
    let mut s = Session::new();
    for line in ["savefilepath /tmp", "SAVEFILEPATH /tmp", "orthomode 1", "dwgname", "-_savefilepath /tmp"] {
        let started = file_access::agent(None, || started(&mut s, line, "setvar"));
        assert!(!started, "{line}");
    }
    // Out of agent mode it is SETVAR (so the test above is about the mode, not the words).
    assert!(started(&mut s, "orthomode 1", "setvar"));
}

#[test]
fn an_agent_cannot_touch_the_undo_history_or_the_persons_drawings() {
    let mut s = Session::new();
    for i in 0..3 {
        s.execute("circle", &json!({"center": [i * 10, 0], "radius": 1})).unwrap();
    }
    let (n, depth, docs) = (s.doc().unwrap().model.len(), s.state().unwrap().undo.len(), s.docs.len());
    file_access::agent(None, || {
        for id in ["undo", "u", "redo", "mredo", "close", "closeall", "new", "document.switch"] {
            let r = s.execute(id, &json!({"count": 2, "index": 0}));
            assert!(r.is_err(), "{id} ran for an agent: {r:?}");
        }
        // Typed, in any dress, and inside a script (UNDO Begin/End included).
        for prefix in PREFIXES {
            for name in ["undo", "u", "close", "closeall", "new"] {
                let _ = s.cmdline(&format!("{prefix}{name}"));
                s.cancel();
            }
        }
        for line in ["undo begin\ncircle 0,0 1\nundo end\n", "circle 0,0 1\nu\n", "undo control none\n"] {
            let _ = s.script(line);
            s.cancel();
        }
    });
    assert_eq!(s.docs.len(), docs, "a drawing was closed or opened");
    assert_eq!(s.state().unwrap().undo.len(), depth + s.doc().unwrap().model.len().saturating_sub(n), "the undo history changed");
    assert_eq!(s.state().unwrap().undo_ctl.control, cadcraft_engine::undoctl::Control::All);
    assert!(s.state().unwrap().redo.is_empty());
}

#[test]
fn lisp_does_not_start_for_an_agent() {
    let mut s = Session::new();
    file_access::agent(None, || {
        assert!(s.lisp_eval("(+ 1 2)", false, true, Vec::new()).is_err());
        let mark = s.log_mark();
        let _ = s.cmdline("(+ 1 2)");
        assert!(!s.log_since(mark).iter().any(|l| l.trim() == "3"), "a typed LISP form was evaluated");
        assert!(s.execute("lisp", &json!({"code": "(+ 1 2)"})).is_err());
    });
    assert!(s.lisp_eval("(+ 1 2)", false, true, Vec::new()).is_ok(), "LISP works outside agent mode");
}

#[test]
fn with_folders_an_agent_is_confined_to_them_and_still_refused_the_agent_list() {
    let base = std::env::temp_dir().join(format!("craneye-agent-mode-{}", std::process::id()));
    let (w, out) = (base.join("w"), base.join("out"));
    std::fs::create_dir_all(&w).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let (w, out) = (std::fs::canonicalize(&w).unwrap(), std::fs::canonicalize(&out).unwrap());
    let roots = AutomationRoots::new(None, Some(&w)).unwrap();
    let mut s = Session::new();
    file_access::agent(roots.as_ref(), || {
        assert!(s.execute("undo", &json!({})).is_err());
        // A path outside the write folder is refused; no file appears there.
        let r = s.execute("export", &json!({"path": out.join("x.dxf").to_string_lossy()}));
        assert!(r.is_err(), "{r:?}");
        // The person's file, named by a bare typed `qsave`, is outside too.
        let _ = s.cmdline("-_qsave");
    });
    assert!(!out.join("x.dxf").exists());
    let _ = std::fs::remove_dir_all(&base);
}
