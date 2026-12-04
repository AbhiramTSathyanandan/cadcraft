//! A coding agent's place in the editor (Craneye's own files).
//!
//! Requests from a coding agent ([`crate::Source::Agent`]) are not the person's: each one goes
//! through [`policy`] (switch, method list, read-only, folders, ask before saving, one undo step,
//! no UI input), is shown in the [`activity`] log, and can be taken back all at once. The settings
//! live here and nowhere else in this crate; the host (desktop or web page) decides what they are
//! and keeps them, and nothing an agent can send changes them (no UI input reaches the agent).

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::CadApp;

pub mod activity;
pub mod ask;
pub mod connect;
pub mod policy;

/// What the person allows the agent. Not persisted here: the host keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentSettings {
    /// The agent switch: off, every request but `agent.hello` is refused (`not-run`).
    pub enabled: bool,
    /// Only commands that change nothing, and no file written.
    pub read_only: bool,
    /// A modal asks before any file is written (on by default).
    pub ask_before_save: bool,
    /// A folder the agent may read from (it may also read the write folder).
    pub read_folder: Option<PathBuf>,
    /// The one folder the agent may write in.
    pub write_folder: Option<PathBuf>,
}

impl Default for AgentSettings {
    fn default() -> Self {
        AgentSettings { enabled: false, read_only: false, ask_before_save: true, read_folder: None, write_folder: None }
    }
}

/// Who is signed in, as the host knows it (shown by `agent.hello`).
#[derive(Clone, Debug, Default)]
pub struct Identity {
    /// `dev` or `prod`, as the build was made.
    pub stage: String,
    pub email: Option<String>,
    pub workspace: Option<String>,
    /// `None` on the web, where the host page vouches for the person.
    pub role: Option<String>,
}

/// The agent's state in one app.
#[derive(Default)]
pub struct Agent {
    pub settings: AgentSettings,
    /// The agent-side lock: nothing runs, whoever asks. The desktop's sign-in lock (`input_locked`)
    /// is the same lock; read both through `CadApp::is_locked`.
    pub locked: bool,
    pub identity: Identity,
    pub activity: activity::Log,
    pub ask: ask::State,
    pub panel: activity::Panel,
    /// The Connect a coding agent panel, and what the host tells it ([`connect`]).
    pub connect: connect::Panel,
    pub host: connect::HostInfo,
    /// The command running now is one the agent started: the session's `commands_started` at that
    /// moment. The agent never types into, or cancels, a command that is not its own.
    pub owned_command: Option<u64>,
}

/// Whether the person is signed in as far as the app knows: always true where the page vouches for
/// them (the web); on the desktop only with an account.
fn signed_in(app: &CadApp) -> bool {
    !(app.agent.host.available && !app.agent.host.web) || app.agent.identity.email.is_some()
}

/// `agent.hello`: what answers, and what an agent may do.
pub fn hello(app: &CadApp) -> Value {
    let a = &app.agent;
    // While the agent switch is off, who is signed in and where the folders are is not told.
    if !a.settings.enabled {
        return json!({
            "product": "Craneye CAD",
            "version": env!("CARGO_PKG_VERSION"),
            "stage": a.identity.stage,
            "signedIn": signed_in(app),
            "locked": app.is_locked(),
            "agentEnabled": false,
        });
    }
    let folder = |p: &Option<PathBuf>| p.as_ref().map(|p| p.display().to_string());
    json!({
        "product": "Craneye CAD",
        "version": env!("CARGO_PKG_VERSION"),
        "stage": a.identity.stage,
        "signedIn": signed_in(app),
        "account": {"email": a.identity.email, "workspace": a.identity.workspace, "role": a.identity.role},
        "locked": app.is_locked(),
        "agentEnabled": a.settings.enabled,
        "readOnly": a.settings.read_only,
        "askBeforeSave": a.settings.ask_before_save,
        "folders": {"read": a.settings.read_folder.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(), "write": folder(&a.settings.write_folder)},
        "documents": app.session.docs.len(),
    })
}

/// `agent.state`: the switches and what is waiting or can be undone.
pub fn state(app: &CadApp) -> Value {
    let a = &app.agent;
    json!({
        "enabled": a.settings.enabled,
        "readOnly": a.settings.read_only,
        "askBeforeSave": a.settings.ask_before_save,
        "locked": app.is_locked(),
        "askPending": a.ask.pending.is_some(),
        "activityEntries": a.activity.len(),
        "canUndoAll": activity::plan_undo_all(app).is_some(),
    })
}

/// The agent's windows, drawn every frame: the ask-before-save question and the activity panel.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    ask::show(app, ctx);
    activity::show(app, ctx);
    connect::show(app, ctx);
}

/// Once per frame: answer held requests whose time ran out or that can run now.
pub fn tick(app: &mut CadApp, ctx: &egui::Context) {
    ask::tick(app, ctx);
}

/// The UI commands of this module: the Agent Activity panel and Undo everything the agent did.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    activity::route(app, id, params).or_else(|| connect::route(app, id, params))
}
