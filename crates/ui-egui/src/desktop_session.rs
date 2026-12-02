//! What the desktop app tells About: the build's stage and the signed-in account. Craneye's own file.
//! Nothing is set on the web, so About draws nothing extra there. State is process-wide; a poisoned
//! lock counts as unset.

use std::sync::{Mutex, OnceLock};

/// The signed-in account as About shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionLine {
    pub email: String,
    pub workspace: String,
    /// Days of offline use left, when the last online check is not recent.
    pub offline_days_left: Option<i64>,
}

#[derive(Default)]
struct State {
    stage: Option<&'static str>,
    session: Option<SessionLine>,
    sign_out: bool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default)
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    state().lock().ok().map(|mut s| f(&mut s))
}

/// The stage to show (`None` for production, which shows nothing).
pub fn set_stage(stage: Option<&'static str>) {
    with(|s| s.stage = stage);
}

pub fn set_session(line: Option<SessionLine>) {
    with(|s| s.session = line);
}

/// About's Sign out button, or the menu item, asks the app to sign out.
pub fn request_sign_out() {
    with(|s| s.sign_out = true);
}

/// Whether a sign-out was asked for since the last call.
pub fn take_sign_out_request() -> bool {
    with(|s| std::mem::take(&mut s.sign_out)).unwrap_or(false)
}

/// The translated lines About shows.
pub fn about_lines() -> Vec<String> {
    let Some((stage, session)) = with(|s| (s.stage, s.session.clone())) else { return Vec::new() };
    let mut lines = Vec::new();
    if let Some(stage) = stage {
        lines.push(crate::tf!("Stage: {stage}", stage = stage));
    }
    if let Some(session) = session {
        lines.push(crate::tf!("Signed in as {email} ({workspace})", email = session.email, workspace = session.workspace));
        if let Some(days) = session.offline_days_left {
            lines.push(crate::tf!("Offline: {n} days left", n = days));
        }
    }
    lines
}

/// `about_lines` as labels, plus a Sign out button while a session is set.
pub fn about_ui(ui: &mut egui::Ui) {
    for line in about_lines() {
        ui.label(line);
    }
    if with(|s| s.session.is_some()).unwrap_or(false) && ui.button(crate::tl!("Sign out")).clicked() {
        request_sign_out();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_lines_are_empty_until_the_desktop_sets_them() {
        set_stage(None);
        set_session(None);
        assert!(about_lines().is_empty());
        set_stage(Some("dev"));
        let lines = about_lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("dev"), "{lines:?}");
        set_session(Some(SessionLine { email: "a@b.example".into(), workspace: "Acme".into(), offline_days_left: None }));
        let lines = about_lines();
        assert!(lines.iter().any(|l| l.contains("a@b.example") && l.contains("Acme")), "{lines:?}");
        set_stage(None);
        set_session(None);
    }
}
