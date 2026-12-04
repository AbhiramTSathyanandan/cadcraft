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

#[test]
fn a_write_waits_for_the_persons_approval_where_it_is_made() {
    use file_access::Approval;
    let dir = std::env::temp_dir().join(format!("craneye-approval-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let roots = AutomationRoots::new(None, Some(&dir)).unwrap();
    let target = std::fs::canonicalize(&dir).unwrap().join("a.dxf");
    // Not asked: allowed inside the folder. Asked: refused and noted, the first file only.
    assert!(file_access::agent_with(roots.as_ref(), Approval::NotAsked, || file_access::check_write(&target)).is_ok());
    let refused = file_access::agent_with(roots.as_ref(), Approval::Ask, || {
        let first = file_access::check_write(&target);
        let second = file_access::check_write(target.with_file_name("b.dxf"));
        (first, second, file_access::take_wanted_write())
    });
    assert_eq!(refused.0.clone().unwrap_err(), file_access::NEEDS_APPROVAL);
    assert_eq!(refused.1.clone().unwrap_err(), file_access::NEEDS_APPROVAL);
    assert_eq!(refused.2.as_deref(), Some(target.as_path()));
    // Approved: allowed, nothing noted. A path outside is refused for its own reason, not asked about.
    assert!(file_access::agent_with(roots.as_ref(), Approval::Approved, || file_access::check_write(&target)).is_ok());
    assert!(file_access::take_wanted_write().is_none());
    let outside = std::env::temp_dir().join("craneye-approval-outside.dxf");
    let e = file_access::agent_with(roots.as_ref(), Approval::Ask, || file_access::check_write(&outside)).unwrap_err();
    assert_ne!(e, file_access::NEEDS_APPROVAL);
    assert!(file_access::take_wanted_write().is_none());
    // The person's own requests (not agent mode) are never asked.
    assert!(file_access::check_write(&target).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

/// I2: an agent changes the drawing, not the person's session: every application-wide variable
/// is refused (also by the bare words typed at the command line), the drawing's own are open.
#[test]
fn an_agent_cannot_set_the_persons_application_wide_variables() {
    use cadcraft_engine::sysvars;
    let mut s = Session::new();
    let get = |s: &Session, n: &str| sysvars::get(s, n);
    for (name, value) in [
        ("SAVETIME", json!(0)),
        ("ISAVEBAK", json!(0)),
        ("FONTALT", json!("/etc/hosts")),
        ("FONTFALLBACK", json!("/etc/hosts")),
        ("MAXARRAY", json!(100)),
        ("SAVEFILEPATH", json!("/tmp")),
        ("QNEWTEMPLATE", json!("/etc/hosts")),
        ("OSMODE", json!(0)),
        ("ORTHOMODE", json!(1)),
        ("ATTDIA", json!(0)),
        ("AUDITCTL", json!(1)),
        ("UNDOCTL", json!(0)),
        ("CMDECHO", json!(0)),
    ] {
        assert!(sysvars::is_app_wide(name), "{name} is not marked application-wide");
        let before = get(&s, name);
        let refused = file_access::agent(None, || sysvars::set(&mut s, name, &value));
        assert!(refused.is_err(), "{name} was set by an agent");
        assert_eq!(get(&s, name), before, "{name} changed");
        // Typed as a command or as a bare word, the same refusal.
        file_access::agent(None, || {
            let _ = s.cmdline(&format!("setvar {name} {value}"));
            s.cancel();
            let _ = s.cmdline(&format!("{name} {value}"));
            s.cancel();
        });
        assert_eq!(get(&s, name), before, "{name} changed through the command line");
    }
    // The person's own request still can (not in agent mode).
    sysvars::set(&mut s, "MAXARRAY", &json!(5000)).unwrap();
    assert_eq!(get(&s, "MAXARRAY"), Some(json!(5000)));
    // What is saved in the drawing is open to an agent.
    assert!(!sysvars::is_app_wide("CIRCLERAD") && !sysvars::is_app_wide("LTSCALE") && !sysvars::is_app_wide("CLAYER"));
    assert!(file_access::agent(None, || sysvars::set(&mut s, "CIRCLERAD", &json!(2))).is_ok());
    assert_eq!(get(&s, "CIRCLERAD"), Some(json!(2.0)));
    // Where the person keeps the drawing is not told.
    assert_eq!(file_access::agent(None, || get(&s, "DWGPREFIX")), Some(json!("")));
}

/// m1: an agent is told a drawing's file name, never the folders the person keeps it in.
#[test]
fn an_agent_is_not_told_where_the_persons_drawing_lives() {
    let mut s = Session::empty();
    s.open_drawing(cadcraft_engine::doc::Drawing::new_metric(), "Mine", Some("/Users/someone/private folder/Mine.dxf".into()));
    let person = s.execute("drawing.inspect", &json!({})).unwrap();
    assert_eq!(person["path"], json!("/Users/someone/private folder/Mine.dxf"));
    let agent = file_access::agent(None, || s.execute("drawing.inspect", &json!({})).unwrap());
    assert_eq!(agent["path"], json!("Mine.dxf"));
    assert!(!agent.to_string().contains("private folder") && !agent.to_string().contains("someone"), "{agent}");
    let prefix = file_access::agent(None, || s.execute("getvar", &json!({"name": "DWGPREFIX"})).unwrap());
    assert!(!prefix.to_string().contains("someone"), "{prefix}");
}

/// m4: a thread an engine command starts is held as its starter is: the agent mode and the roots go
/// along, and nothing is added for a thread started by the person's own request.
#[test]
fn helper_threads_inherit_the_agent_mode() {
    let seen = |inherit: file_access::Inherit| {
        std::thread::spawn(move || inherit.run(|| (file_access::is_agent(), file_access::current().is_some()))).join().unwrap()
    };
    let dir = std::env::temp_dir().join(format!("craneye-inherit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let roots = AutomationRoots::new(Some(&dir), None).unwrap();
    assert_eq!(file_access::agent(roots.as_ref(), || seen(file_access::inherit())), (true, true));
    assert_eq!(file_access::agent(None, || seen(file_access::inherit())), (true, false));
    assert_eq!(seen(file_access::inherit()), (false, false));
    assert_eq!(file_access::confine(roots.as_ref(), || seen(file_access::inherit())), (false, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Asking whether a file is there is not writing it: it never raises the question.
#[test]
fn an_existence_probe_does_not_ask_for_approval() {
    use file_access::Approval;
    let dir = std::env::temp_dir().join(format!("craneye-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let roots = AutomationRoots::new(None, Some(&dir)).unwrap();
    let target = std::fs::canonicalize(&dir).unwrap().join("a.dxf");
    let (inside, wanted) =
        file_access::agent_with(roots.as_ref(), Approval::Ask, || (file_access::may_write(&target), file_access::take_wanted_write()));
    assert!(inside && wanted.is_none());
    assert!(!file_access::agent_with(roots.as_ref(), Approval::Ask, || file_access::may_write(std::env::temp_dir().join("elsewhere.dxf"))));
    assert!(!file_access::agent(None, || file_access::may_write(&target)), "no folder: no write");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The headless server (roots, no agent mode) may not change the application-wide variables either:
/// FONTALT would hand a file outside the folders to the font loader.
#[test]
fn a_session_held_to_folders_cannot_set_application_wide_variables() {
    let dir = std::env::temp_dir().join(format!("craneye-headless-sysvar-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let roots = AutomationRoots::new(Some(&dir), Some(&dir)).unwrap();
    let mut s = Session::new();
    let before = cadcraft_engine::sysvars::get(&s, "FONTALT");
    let e = file_access::confine(roots.as_ref(), || cadcraft_engine::sysvars::set(&mut s, "FONTALT", &json!("/etc/hosts")));
    assert!(e.is_err());
    assert_eq!(cadcraft_engine::sysvars::get(&s, "FONTALT"), before);
    let _ = std::fs::remove_dir_all(&dir);
}
