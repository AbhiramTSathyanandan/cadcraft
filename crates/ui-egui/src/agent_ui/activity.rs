//! What a coding agent did, and taking all of it back (Craneye's own file).
//!
//! The log keeps the last 500 requests of the session, in memory only: when, which drawing, which
//! tool and command, whether it worked, a short summary (counts and ids, never a file's contents
//! or a figure) and the undo depth after it. Per drawing it also keeps where the agent's first
//! step began, so "Undo everything the agent did" can go back there in one action, and one redo
//! brings it all back.

use std::collections::{HashMap, VecDeque};

use serde_json::{Value, json};

use crate::CadApp;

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
    /// Per drawing: the undo depth before the agent's first step in it.
    first: HashMap<u64, usize>,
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

    /// The agent's first step in drawing `uid` began at undo depth `depth` (kept if there is one).
    pub fn note_first_step(&mut self, uid: u64, depth: usize) {
        self.first.entry(uid).or_insert(depth);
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

/// What undoing everything would do in the active drawing; `None` when the agent has no step left.
pub fn plan_undo_all(app: &CadApp) -> Option<UndoAll> {
    let st = app.session.state().ok()?;
    let first = (*app.agent.activity.first.get(&st.uid)?).min(st.undo.len());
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
    app.agent.activity.first.remove(&uid);
    super::policy::log(app, "undo everything", None, true, format!("undid {} steps", plan.steps));
    Ok(plan.steps)
}
