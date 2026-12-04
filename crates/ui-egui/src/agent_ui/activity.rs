//! What a coding agent did, and taking all of it back (Craneye's own file).
//!
//! The log keeps the last 500 requests of the session, in memory only: when, which drawing, which
//! tool and command, whether it worked, a short summary (counts and ids, never a file's contents
//! or a figure) and the undo depth after it. Where the agent's first step in a drawing stands is
//! read from the drawing's undo list (the steps carry its label), so the person's own undo and redo
//! cannot make it stale; "Undo everything the agent did" goes back there in one action.
//! One redo brings it all back.

use std::collections::VecDeque;

use egui::RichText;
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The most entries kept.
pub const MAX_ENTRIES: usize = 500;
/// The longest summary.
pub const MAX_SUMMARY: usize = 200;
/// The label every agent step carries in the undo list.
pub const STEP_PREFIX: &str = "Agent: ";

/// One request.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Unix milliseconds.
    pub time: u64,
    /// The drawing's uid, and its name then.
    pub uid: u64,
    pub document: String,
    pub tool: String,
    pub command: Option<String>,
    pub ok: bool,
    pub summary: String,
    pub undo_depth_after: usize,
}

impl Entry {
    pub fn new(uid: u64, document: String, tool: &str, command: Option<String>, ok: bool, summary: String, undo_depth_after: usize) -> Entry {
        let time = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let summary: String = summary.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_SUMMARY).collect();
        Entry { time, uid, document, tool: tool.to_string(), command, ok, summary, undo_depth_after }
    }

    pub fn to_json(&self) -> Value {
        json!({"time": self.time, "document": self.document, "tool": self.tool, "command": self.command, "ok": self.ok, "summary": self.summary, "undoDepthAfter": self.undo_depth_after})
    }
}

/// The session's log.
#[derive(Default)]
pub struct Log {
    entries: VecDeque<Entry>,
}

impl Log {
    pub fn push(&mut self, e: Entry) {
        self.entries.push_back(e);
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    /// The entries of one drawing.
    pub fn of(&self, uid: u64) -> Vec<&Entry> {
        self.entries.iter().filter(|e| e.uid == uid).collect()
    }

    /// The log as text for the clipboard.
    pub fn text(&self) -> String {
        self.entries
            .iter()
            .map(|e| format!("{}\t{}\t{}\t{}\t{}", e.time, e.document, e.tool, if e.ok { "ok" } else { "failed" }, e.summary))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What "Undo everything the agent did" would take back in the active drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct UndoAll {
    /// Undo steps from the agent's first one to now.
    pub steps: usize,
    /// The labels of the person's own steps among them.
    pub own: Vec<String>,
}

/// The panel and its question.
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    /// The question about the person's own later steps, while it is asked.
    pub confirm: Option<UndoAll>,
    pub focus_cancel: bool,
}

/// Where the agent's first undo step still in the active drawing stands: the first step of the
/// undo list that carries the agent's label. Found from the list itself, so the person's own
/// undo and redo, and a list that was cut short, cannot make it stale.
fn first_agent_step(st: &cadcraft_engine::DocState) -> Option<usize> {
    st.undo.iter().position(|s| s.label.starts_with(STEP_PREFIX))
}

/// What undoing everything would do in the active drawing; `None` when the agent has no step left.
pub fn plan_undo_all(app: &CadApp) -> Option<UndoAll> {
    let st = app.session.state().ok()?;
    let first = first_agent_step(st)?;
    let steps = st.undo.len().checked_sub(first).filter(|n| *n > 0)?;
    let own = st.undo.iter().skip(first).filter(|s| !s.label.starts_with(STEP_PREFIX)).map(|s| s.label.clone()).collect();
    Some(UndoAll { steps, own })
}

/// Take back everything the agent did in the active drawing, as one action: back to before its
/// first step, and one redo restores it all. Returns how many steps went.
pub fn undo_all(app: &mut CadApp) -> Result<usize, String> {
    let plan = plan_undo_all(app).ok_or("the agent has made no changes in this drawing")?;
    let (uid, pre_redo) = {
        let st = app.session.state().map_err(|e| e.to_string())?;
        (st.uid, st.redo.len())
    };
    for _ in 0..plan.steps {
        app.session.undo().map_err(|e| e.to_string())?;
    }
    if let Some(st) = app.session.docs.iter_mut().find(|d| d.uid == uid) {
        // The steps taken back are one redo: the drawing as it stood before them.
        let ours = st.redo.split_off(pre_redo.min(st.redo.len()));
        if let Some(mut first) = ours.into_iter().next() {
            first.label = format!("{STEP_PREFIX}everything");
            st.redo.push(first);
        }
    }
    super::policy::log(app, "undo everything", None, true, format!("undid {} steps", plan.steps));
    Ok(plan.steps)
}

pub const SHOW: &str = "agent.activity.show";
pub const UNDO: &str = "agent.activity.undo";

/// The UI commands: the panel, and Undo everything the agent did (which asks first when the
/// person's own steps would go with it; `{confirm: true}` is the answer Yes).
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    match id {
        SHOW => {
            app.agent.panel.open = true;
            Some(Ok(json!({"entries": app.agent.activity.len()})))
        }
        UNDO => Some(match plan_undo_all(app) {
            None => Err("the agent has made no changes in this drawing".into()),
            Some(plan) if !plan.own.is_empty() && params.get("confirm") != Some(&json!(true)) => {
                app.agent.panel.confirm = Some(plan.clone());
                app.agent.panel.focus_cancel = true;
                Ok(json!({"asking": true, "own": plan.own}))
            }
            Some(_) => undo_all(app).map(|n| json!({"undone": n})),
        }),
        _ => None,
    }
}

/// The activity panel and the question.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    let t = Tokens::get();
    let mut action: Option<&str> = None;
    if app.agent.panel.open {
        let mut open = true;
        let uid = app.session.state().map(|s| s.uid).unwrap_or(0);
        let can_undo = plan_undo_all(app).is_some();
        let log = &app.agent.activity;
        egui::Window::new(crate::tl!("Agent activity"))
            .id(egui::Id::unique("agent-activity"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| {
                if log.is_empty() {
                    ui.label(crate::tl!("The coding agent has not done anything yet."));
                }
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    for e in log.entries() {
                        let here = if e.uid == uid { "" } else { " *" };
                        let mark = if e.ok { crate::tl!("ok") } else { crate::tl!("failed") };
                        ui.label(RichText::new(format!("[{mark}] {}{here}", e.summary)).color(if e.ok { t.text } else { t.warn }));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(crate::tl!("Copy log")).clicked() {
                        action = Some("copy");
                    }
                    if ui.add_enabled(can_undo, egui::Button::new(crate::tl!("Undo everything the agent did"))).clicked() {
                        action = Some("undo");
                    }
                });
            });
        app.agent.panel.open = open;
    }
    match action {
        Some("copy") => ctx.copy_text(app.agent.activity.text()),
        Some("undo") => {
            let _ = app.run(UNDO, json!({}));
        }
        _ => {}
    }
    confirm(app, ctx);
}

/// "This also undoes N of your own changes made after the agent started: ..." with Cancel the
/// default button.
fn confirm(app: &mut CadApp, ctx: &egui::Context) {
    let Some(plan) = app.agent.panel.confirm.clone() else { return };
    let focus = std::mem::take(&mut app.agent.panel.focus_cancel);
    let mut answer = None;
    egui::Window::new(crate::tl!("Undo everything the agent did?"))
        .id(egui::Id::unique("agent-undo-all-confirm"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.label(format!(
                "{} {} {}: {}",
                crate::tl!("This also undoes"),
                plan.own.len(),
                crate::tl!("of your own changes made after the agent started"),
                plan.own.join(", ")
            ));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let cancel = ui.button(crate::tl!("Cancel"));
                if focus {
                    cancel.request_focus();
                }
                if cancel.clicked() {
                    answer = Some(false);
                }
                if ui.button(crate::tl!("Undo everything")).clicked() {
                    answer = Some(true);
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(false);
            }
        });
    match answer {
        Some(true) => {
            app.agent.panel.confirm = None;
            let _ = app.run(UNDO, json!({"confirm": true}));
        }
        Some(false) => app.agent.panel.confirm = None,
        None => {}
    }
}
