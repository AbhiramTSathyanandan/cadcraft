//! "Connect a coding agent": the panel where the person switches coding agents on, sets one up
//! (Craneye's own file).
//!
//! Everything here is the person's: no request from an agent can open, read or change it (the
//! command id is refused by the policy, and the agent has no UI input). The panel shows who the
//! agent works as, what it may touch (one folder to read from, one to save into), and the safety
//! modes; the setup text for each agent names the launcher and nothing else. Neither the
//! connection's token nor its port is ever shown or copied.
//!
//! The host (the desktop app) fills [`HostInfo`] each frame (is the server running, how many
//! agents are connected, where the launcher is) and acts on what the panel asks for: the switch
//! (`AgentSettings::enabled`) and [`HostInfo::reset_requested`]. Where there is no host (the web)
//! the panel says where to connect instead.

use egui::RichText;
use serde_json::{Value, json};

use super::policy;
use crate::CadApp;
use crate::theme::Tokens;

pub const SHOW: &str = "agent.connect.show";

/// The coding agents the panel has setup text for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    ClaudeCode,
    Cursor,
    VsCode,
    Codex,
    Windsurf,
    Other,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::ClaudeCode, Tab::Cursor, Tab::VsCode, Tab::Codex, Tab::Windsurf, Tab::Other];

    pub fn label(self) -> &'static str {
        match self {
            Tab::ClaudeCode => "Claude Code",
            Tab::Cursor => "Cursor",
            Tab::VsCode => "VS Code",
            Tab::Codex => "Codex",
            Tab::Windsurf => "Windsurf",
            Tab::Other => "Other",
        }
    }

    /// Where the text goes, in the agent's own words.
    fn where_to(self) -> &'static str {
        match self {
            Tab::ClaudeCode => "Run this in a terminal:",
            Tab::Cursor => "Add this to ~/.cursor/mcp.json:",
            Tab::VsCode => "Add this to .vscode/mcp.json in your project:",
            Tab::Codex => "Add this to ~/.codex/config.toml:",
            Tab::Windsurf => "Add this to ~/.codeium/windsurf/mcp_config.json:",
            Tab::Other => "Add this to the agent's MCP servers:",
        }
    }
}

/// The panel's own state.
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub tab: Tab,
    /// "Reset access" is waiting for the person's yes.
    pub confirm_reset: bool,
    /// Cancel takes the keyboard focus when the question first shows.
    pub focus_cancel: bool,
    /// Something the person should see about their last action (a folder that is not one).
    pub note: Option<String>,
}

/// What the host tells the panel, and asks of the host.
#[derive(Clone, Debug, Default)]
pub struct HostInfo {
    /// There is a host that can run the agent connection (the desktop app). On the web this is
    /// true only while the embedding page has a coding agent connected.
    pub available: bool,
    /// The connection is the embedding web page's (a relay the person allowed in their own
    /// signed-in tab), not this app's: the panel only reports it.
    pub web: bool,
    /// The connection is up.
    pub running: bool,
    /// How many agents are connected.
    pub clients: usize,
    /// Where the launcher is in this install.
    pub launcher_path: Option<String>,
    /// Why the connection could not start, if it could not.
    pub failed: Option<String>,
    /// The person pressed Reset access: the host drops every agent and makes a new connection.
    pub reset_requested: bool,
}

/// The UI command that opens the panel.
pub fn route(app: &mut CadApp, id: &str, _params: &Value) -> Option<Result<Value, String>> {
    (id == SHOW).then(|| {
        app.agent.connect.open = true;
        Ok(json!({"available": app.agent.host.available}))
    })
}

/// The embedding web page's word on whether the person allowed a coding agent in this tab:
/// `{allowed, connected}`. It switches the agent on or off here (the page's consent strip is the
/// person's click) and tells the panel and the status-bar pill. Only a page that stores an agent's
/// saves is believed; nothing else on the web (and no agent) can reach this.
pub fn consent(app: &mut CadApp, params: &Value) -> Result<Value, String> {
    if !app.services.agent_save {
        return Err("agent.consent: this copy of Craneye CAD is not embedded in a page that connects coding agents".to_string());
    }
    let flag = |k: &str| params.get(k).and_then(Value::as_bool).ok_or_else(|| format!("agent.consent: `{k}` must be true or false"));
    let (allowed, connected) = (flag("allowed")?, flag("connected")?);
    // Allowed means allowed on a live connection: `allowed` alone switches nothing on.
    let on = allowed && connected;
    app.agent.settings.enabled = on;
    if !on {
        // What the page's last agent had already handed over (a question being asked, the requests behind it) is answered "not run".
        super::ask::revoke(app, super::ask::CONNECTION_ENDED);
    }
    let h = &mut app.agent.host;
    h.available = connected || allowed;
    h.web = true;
    h.running = connected;
    h.clients = usize::from(on);
    h.failed = None;
    Ok(json!({"allowed": allowed, "connected": connected}))
}

// ---------- setup text ----------

/// `s` as a JSON string (quotes and backslashes escaped).
fn json_str(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// `s` as a TOML basic string: quotes and backslashes escaped, every control character (the DEL
/// character too) as `\u00XX`, so no byte of a path can end the string or be taken as markup.
fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `path` for a shell command line.
///
/// A Unix path is in double quotes, or in single quotes when it holds a character the shell would
/// read inside double quotes. A Windows path (a backslash and no slash) is in double quotes, which
/// cmd.exe and PowerShell both take; but PowerShell expands `$name` and the backtick inside them, so a
/// Windows path with either, or with a single quote, is given as a PowerShell literal (single quotes,
/// a quote doubled).
fn shell_quote(path: &str) -> String {
    let windows = path.contains('\\') && !path.contains('/');
    if windows {
        if path.contains(['$', '`', '\'', '"']) {
            return format!("'{}'", path.replace('\'', "''"));
        }
        return format!("\"{path}\"");
    }
    if !path.chars().any(|c| matches!(c, '"' | '$' | '`' | '\\' | '!')) {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// The text to give agent `tab` so it starts the launcher at `path`. Only the launcher: no token,
/// no port, no account.
pub fn snippet(tab: Tab, path: &str) -> String {
    match tab {
        Tab::ClaudeCode => format!("claude mcp add craneye-cad -- {}", shell_quote(path)),
        Tab::VsCode => format!("{{\"servers\":{{\"craneye-cad\":{{\"type\":\"stdio\",\"command\":{}}}}}}}", json_str(path)),
        Tab::Codex => format!("[mcp_servers.craneye-cad]\ncommand = {}", toml_str(path)),
        Tab::Cursor | Tab::Windsurf | Tab::Other => {
            format!("{{\"mcpServers\":{{\"craneye-cad\":{{\"command\":{},\"args\":[]}}}}}}", json_str(path))
        }
    }
}

// ---------- what the person may do now ----------

/// Why the agent switch cannot be turned on now, in words; `None` when it can.
pub fn blocked(app: &CadApp) -> Option<String> {
    if policy::locked_reply(app).is_some() {
        return Some(policy::LOCKED.to_string());
    }
    if !app.agent.host.available {
        return None;
    }
    let who = &app.agent.identity;
    if who.email.is_none() {
        return Some(crate::tl!("Nobody is signed in to Craneye CAD.").to_string());
    }
    if who.role.as_deref() == Some("field") {
        return Some(crate::tl!("Field crew accounts cannot use Craneye CAD.").to_string());
    }
    if who.workspace.as_deref().is_none_or(str::is_empty) || who.role.as_deref().is_none_or(str::is_empty) {
        return Some(crate::tl!("This account has no workspace, so a coding agent cannot work in it.").to_string());
    }
    None
}

/// The status line under the switch.
fn status_line(app: &CadApp) -> String {
    let h = &app.agent.host;
    if !app.agent.settings.enabled {
        return crate::tl!("Off. No coding agent can reach Craneye CAD.").to_string();
    }
    if let Some(why) = &h.failed {
        return format!("{} {why}", crate::tl!("The connection could not start:"));
    }
    if !h.running {
        return crate::tl!("Starting…").to_string();
    }
    match h.clients {
        0 => crate::tl!("On. Waiting for a coding agent to connect.").to_string(),
        1 => crate::tl!("On. 1 coding agent is connected.").to_string(),
        n => format!("{} {n} {}", crate::tl!("On."), crate::tl!("coding agents are connected.")),
    }
}

/// Who the agent works as: "email · workspace · role (stage)".
pub fn connected_as(app: &CadApp) -> Option<String> {
    let who = &app.agent.identity;
    let email = who.email.as_deref()?;
    let mut parts = vec![email.to_string()];
    parts.extend(who.workspace.clone().filter(|w| !w.is_empty()));
    parts.extend(who.role.clone().filter(|r| !r.is_empty()));
    Some(format!("{} ({})", parts.join(" · "), who.stage))
}

/// The folder a dialog should start in.
fn start_of(folder: &Option<std::path::PathBuf>) -> String {
    folder.as_ref().map(|p| p.display().to_string()).unwrap_or_default()
}

/// A folder the person chose, kept only if it is one.
fn chosen(app: &mut CadApp, path: &str, write: bool) -> Result<Value, String> {
    let p = std::path::PathBuf::from(path);
    if !p.is_dir() {
        let why = format!("{path} {}", crate::tl!("is not a folder."));
        app.agent.connect.note = Some(why.clone());
        return Err(why);
    }
    app.agent.connect.note = None;
    if write {
        app.agent.settings.write_folder = Some(p);
    } else {
        app.agent.settings.read_folder = Some(p);
    }
    Ok(Value::Null)
}

// ---------- the panel ----------

/// The panel, and its question.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    if app.agent.connect.open {
        panel(app, ctx);
    }
    confirm_reset(app, ctx);
}

fn panel(app: &mut CadApp, ctx: &egui::Context) {
    let t = Tokens::get();
    let mut open = true;
    let blocked = blocked(app);
    egui::Window::new(crate::tl!("Connect a coding agent"))
        .id(egui::Id::unique("agent-connect"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(560.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            if app.agent.host.web {
                // The connection belongs to the page that embeds the editor: it is allowed and
                // stopped there. Here only what it is doing.
                let line = if app.agent.settings.enabled {
                    crate::tl!("A coding agent is connected to this tab. Stop it with the Stop button above the editor.")
                } else {
                    crate::tl!("A coding agent is paired with this tab but not allowed. Nothing it sends runs.")
                };
                ui.label(line);
                if ui.button(crate::tl!("Activity…")).clicked() {
                    let _ = app.run(super::activity::SHOW, json!({}));
                }
                return;
            }
            if !app.agent.host.available {
                ui.label(crate::tl!(
                    "Coding agents connect to Craneye CAD in your browser through the Connect button in Craneye, beside the editor."
                ));
                ui.label(RichText::new(crate::tl!("This copy of Craneye CAD has no connection of its own.")).color(t.text_dim));
                return;
            }
            // The switch. A reason it cannot be turned on is said in words; a running connection can
            // always be turned off.
            let enabled = app.agent.settings.enabled;
            ui.add_enabled_ui(blocked.is_none() || enabled, |ui| {
                ui.checkbox(&mut app.agent.settings.enabled, crate::tl!("Let coding agents use Craneye CAD"));
            });
            if let Some(why) = &blocked {
                ui.label(RichText::new(why).color(t.warn));
            }
            ui.label(status_line(app));
            if let Some(who) = connected_as(app) {
                ui.label(format!("{} {who}", crate::tl!("An agent works as")));
            }
            ui.separator();
            setup(app, ui);
            ui.separator();
            folders(app, ui);
            ui.separator();
            safety(app, ui);
            ui.separator();
            ui.horizontal(|ui| {
                let on = app.agent.settings.enabled && app.agent.host.running;
                if ui.add_enabled(on, egui::Button::new(crate::tl!("Reset access"))).clicked() {
                    app.agent.connect.confirm_reset = true;
                    app.agent.connect.focus_cancel = true;
                }
                if ui.button(crate::tl!("Activity…")).clicked() {
                    let _ = app.run(super::activity::SHOW, json!({}));
                }
            });
        });
    app.agent.connect.open = open;
}

/// The setup text for each agent, and its Copy button.
fn setup(app: &mut CadApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    ui.label(RichText::new(crate::tl!("Set up your coding agent")).strong());
    ui.horizontal_wrapped(|ui| {
        for tab in Tab::ALL {
            if ui.selectable_label(app.agent.connect.tab == tab, tab.label()).clicked() {
                app.agent.connect.tab = tab;
            }
        }
    });
    let tab = app.agent.connect.tab;
    ui.label(crate::i18n::t(tab.where_to()));
    match app.agent.host.launcher_path.clone() {
        Some(path) => {
            let text = snippet(tab, &path);
            ui.add(egui::TextEdit::multiline(&mut text.as_str()).code_editor().desired_rows(3).desired_width(f32::INFINITY));
            if ui.button(crate::tl!("Copy setup")).clicked() {
                ui.ctx().copy_text(text);
            }
        }
        None => {
            ui.label(RichText::new(crate::tl!("The launcher was not found next to this app, so there is no setup text.")).color(t.warn));
        }
    }
}

/// One folder to read from, one to save into.
fn folders(app: &mut CadApp, ui: &mut egui::Ui) {
    let t = Tokens::get();
    ui.label(RichText::new(crate::tl!("Folders")).strong());
    for write in [false, true] {
        let (label, folder) = if write {
            (crate::tl!("The agent saves into"), app.agent.settings.write_folder.clone())
        } else {
            (crate::tl!("The agent may read from"), app.agent.settings.read_folder.clone())
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            let shown = folder.as_ref().map_or_else(|| crate::tl!("no folder").to_string(), |p| p.display().to_string());
            let shown = RichText::new(shown);
            ui.label(if folder.is_some() { shown } else { shown.color(t.text_dim) });
            let can_pick = app.services.pick_folder.is_some();
            let choose = ui.add_enabled(can_pick, egui::Button::new(crate::tl!("Choose…")));
            if choose.clicked() {
                let start = start_of(&folder);
                let _ = app.pick_then_open(crate::Pick::Folder(start), move |app, path| chosen(app, &path, write));
            }
            if ui.add_enabled(folder.is_some(), egui::Button::new(crate::tl!("Clear"))).clicked() {
                if write {
                    app.agent.settings.write_folder = None;
                } else {
                    app.agent.settings.read_folder = None;
                }
            }
        });
    }
    if app.agent.settings.read_folder.is_none() && app.agent.settings.write_folder.is_none() {
        ui.label(RichText::new(crate::tl!("With no folder chosen the agent can draw, but cannot read or save any file.")).color(t.text_dim));
    }
    if let Some(note) = &app.agent.connect.note {
        ui.label(RichText::new(note).color(t.warn));
    }
}

/// Read-only, and ask before saving.
fn safety(app: &mut CadApp, ui: &mut egui::Ui) {
    ui.label(RichText::new(crate::tl!("Safety")).strong());
    ui.checkbox(&mut app.agent.settings.read_only, crate::tl!("Read-only (the agent can look but not change)"));
    ui.checkbox(&mut app.agent.settings.ask_before_save, crate::tl!("Ask me before the agent saves or overwrites a file"));
}

/// "Reset access?" with Cancel as the default button.
fn confirm_reset(app: &mut CadApp, ctx: &egui::Context) {
    if !app.agent.connect.confirm_reset {
        return;
    }
    let focus = std::mem::take(&mut app.agent.connect.focus_cancel);
    let mut answer = None;
    egui::Window::new(crate::tl!("Reset access?"))
        .id(egui::Id::unique("agent-reset-confirm"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            let question = ui.label(crate::tl!("Every connected coding agent is disconnected and the connection gets a new secret. The agents reconnect by themselves when they are used again."));
            // Announced when it appears (rule 21).
            ui.ctx().accesskit_node_builder(question.id, |node| node.set_live(egui::accesskit::Live::Assertive));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let cancel = ui.button(crate::tl!("Cancel"));
                if focus {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(false);
                }
                if ui.button(crate::tl!("Reset access")).clicked() {
                    answer = Some(true);
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    match answer {
        Some(true) => {
            app.agent.connect.confirm_reset = false;
            app.agent.host.reset_requested = true;
        }
        Some(false) => app.agent.connect.confirm_reset = false,
        None => {}
    }
}

// ---------- the status bar ----------

/// The pill in the status bar while the agent switch is on: "Agent connected" when an agent is
/// connected, "Agent on" otherwise. Clicking it opens the panel. Returns the new right edge.
pub fn status(app: &mut CadApp, ui: &mut egui::Ui, right: f32, cy: f32) -> f32 {
    if !app.agent.settings.enabled || !app.agent.host.available {
        return right;
    }
    let t = Tokens::get();
    let connected = app.agent.host.running && app.agent.host.clients > 0;
    let label = if connected { crate::tl!("Agent connected") } else { crate::tl!("Agent on") };
    let p = ui.painter().clone();
    let ink = ui.visuals().text_color();
    let galley = p.layout_no_wrap(label.to_string(), crate::theme::small(), ink);
    let r = egui::Rect::from_min_max(egui::pos2(right - galley.size().x - 16.0, cy - 9.0), egui::pos2(right, cy + 9.0));
    let resp = ui.interact(r, ui.scope_id().with("agent_pill"), egui::Sense::click());
    // Connected: the accent with its own text colour; on: the plain control.
    let (fill, text) = if connected { (t.accent, t.accent_fg) } else { (t.control, ink) };
    p.rect_filled(r, 9.0, if resp.hovered() { t.control_hover } else { fill });
    p.text(r.center(), egui::Align2::CENTER_CENTER, label, crate::theme::small(), if resp.hovered() { ink } else { text });
    crate::icons::describe_control(ui, &resp, label, None, false);
    if resp.on_hover_text(crate::tl!("Connect a coding agent")).clicked() {
        app.agent.connect.open = true;
    }
    r.left() - 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippets_use_the_running_launcher_path_and_quote_spaces() {
        let mac = "/Applications/Craneye CAD.app/Contents/MacOS/craneye-cad-mcp";
        assert_eq!(snippet(Tab::ClaudeCode, mac), format!("claude mcp add craneye-cad -- \"{mac}\""));
        let win = r"C:\Program Files\Craneye\CAD\craneye-cad-mcp.exe";
        assert_eq!(snippet(Tab::ClaudeCode, win), format!("claude mcp add craneye-cad -- \"{win}\""));
        // JSON and TOML escape the backslashes of a Windows path, and read back as the path.
        let cursor: Value = serde_json::from_str(&snippet(Tab::Cursor, win)).unwrap();
        assert_eq!(cursor["mcpServers"]["craneye-cad"]["command"], json!(win));
        let vs: Value = serde_json::from_str(&snippet(Tab::VsCode, mac)).unwrap();
        assert_eq!(vs["servers"]["craneye-cad"]["type"], json!("stdio"));
        assert_eq!(vs["servers"]["craneye-cad"]["command"], json!(mac));
        assert_eq!(snippet(Tab::Codex, mac), format!("[mcp_servers.craneye-cad]\ncommand = \"{mac}\""));
        assert!(snippet(Tab::Codex, win).contains(r#"command = "C:\\Program Files\\Craneye\\CAD\\craneye-cad-mcp.exe""#));
        for tab in Tab::ALL {
            let s = snippet(tab, mac);
            assert!(s.contains(mac) && !s.contains("token") && !s.contains("port"), "{s}");
        }
        // A path the shell would read into something else is quoted so it is not.
        assert_eq!(shell_quote("/tmp/a$b/x"), "'/tmp/a$b/x'");
        assert_eq!(shell_quote("/tmp/it's/x"), "\"/tmp/it's/x\"");
        assert_eq!(shell_quote("/tmp/a\"b/x"), "'/tmp/a\"b/x'");
    }

    #[test]
    fn weird_paths_are_quoted_for_each_shell_and_escaped_for_toml() {
        // PowerShell reads `$name` and the backtick inside double quotes: such a Windows path is a literal.
        assert_eq!(shell_quote(r"C:\Users\x\$tools\craneye-cad-mcp.exe"), r"'C:\Users\x\$tools\craneye-cad-mcp.exe'");
        assert_eq!(shell_quote(r"C:\Users\x\`b\a.exe"), r"'C:\Users\x\`b\a.exe'");
        assert_eq!(shell_quote(r"C:\it's\a.exe"), r"'C:\it''s\a.exe'");
        // An ordinary Windows path, with spaces, is double-quoted (cmd.exe takes it too).
        assert_eq!(shell_quote(r"C:\Program Files\Craneye\CAD\craneye-cad-mcp.exe"), r#""C:\Program Files\Craneye\CAD\craneye-cad-mcp.exe""#);
        // TOML: every control character, DEL included, is escaped; quotes and backslashes too.
        assert_eq!(toml_str("a\u{7f}b\"c\\d\n\t\u{1b}"), r#""a\u007Fb\"c\\d\u000A\u0009\u001B""#);
        assert_eq!(toml_str("plain ünï"), "\"plain ünï\"");
        let codex = snippet(Tab::Codex, "/tmp/a\u{7f}b\"c$d`e\\f");
        assert!(!codex.contains('\u{7f}'), "a DEL reached the Codex setup text");
    }
}
