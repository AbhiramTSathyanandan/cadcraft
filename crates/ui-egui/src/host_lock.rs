//! The host's lock (Craneye CAD's sign-in panel over the editor). Craneye's own file.
//!
//! While locked, nothing reaches the drawings: the command line and keyboard shortcuts take no
//! keys, control requests are refused, and files handed to the app wait until the unlock.
//! Autosave and everything else in `logic` keep running, and the drawings stay open.

use std::path::{Path, PathBuf};

use crate::CadApp;

/// The commands the unsaved-changes question runs (its Save and Don't Save, and Save As when QSAVE
/// warns that the format would lose data), which a quit from the lock panel needs: nothing else
/// runs while it is open.
const QUIT_QUESTION: [&str; 5] = ["document.switch", "bsave", "qsave", "close", "ui.saveas"];

/// The answer a control request gets while the window is locked.
pub const LOCKED: &str = "Craneye CAD is locked until someone signs in.";

impl CadApp {
    /// Locks or unlocks the window. Unlocking opens the files that arrived while locked.
    pub fn set_input_locked(&mut self, locked: bool) {
        self.input_locked = locked;
        if !locked {
            for path in std::mem::take(&mut self.locked_opens) {
                self.open_path(&path);
            }
        }
    }

    /// Whether anything is locked: the host's lock or the agent's. The one question every
    /// layer asks (`agent_ui::policy::locked_reply`).
    pub fn is_locked(&self) -> bool {
        self.input_locked || self.agent.locked
    }

    pub fn input_locked(&self) -> bool {
        self.input_locked
    }

    /// Files handed to the app while locked, in arrival order.
    pub fn locked_opens(&self) -> Vec<PathBuf> {
        self.locked_opens.clone()
    }

    /// Whether `id` must not run now: the window is locked, unless it is About or a command of the
    /// unsaved-changes question a quit from the lock panel opened (its Save runs QSAVE).
    pub(crate) fn refuses(&self, id: &str) -> bool {
        let quit_question = self.closing.is_some() && QUIT_QUESTION.contains(&id);
        self.input_locked && !quit_question && id != "ui.dialog.about"
    }

    /// While locked, keeps `path` for the unlock; `true` when it was kept.
    pub(crate) fn hold_open(&mut self, path: &Path) -> bool {
        if self.input_locked {
            self.locked_opens.push(path.to_path_buf());
        }
        self.input_locked
    }
}
