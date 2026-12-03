//! The window's root: the sign-in gate first, the editor once it allows. winit runs one event loop
//! per process, so the sign-in screen is not a window of its own but this `eframe::App`, which
//! builds the editor (the old app creator's body, see main.rs) only after a successful check.
//! Craneye's own file.

use std::sync::Arc;
use std::time::Instant;

use cadcraft_account::{Account, Deps};
use cadcraft_ui_egui::desktop_session::{self, SessionLine};
use cadcraft_ui_egui::theme::{self, ThemePref, Tokens};
use cadcraft_ui_egui::tl;

use crate::editor_seed::EditorSeed;
use crate::gate_phase::{Notice, Phase, after_gate, recheck_due_after, recheck_every};
use crate::gate_worker::{self, GateWorker, Job, Outcome};
use crate::signin::{LockAction, ScreenAction, SignInScreen, lock_ui};

pub(crate) type DynError = Box<dyn std::error::Error + Send + Sync>;
/// Builds the editor from what the window captured (the old app creator's body).
pub(crate) type BuildEditor<'a> = Box<dyn FnOnce(EditorSeed) -> Result<crate::App, DynError> + 'a>;

/// What the window must do after an answer.
#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    Nothing,
    BuildEditor,
}

/// The gate's state, without egui or the editor, so it can be tested.
pub(crate) struct Gatekeeper {
    phase: Phase,
    account: Option<Account>,
    last_check: Option<Instant>,
    /// The person chose Quit on the lock panel: the unsaved-changes question runs without the
    /// panel over it, input stays locked, and the panel (with this notice) comes back if the quit
    /// is cancelled.
    quitting: Option<Notice>,
}

impl Gatekeeper {
    pub(crate) fn new() -> Gatekeeper {
        Gatekeeper { phase: Phase::Checking, account: None, last_check: None, quitting: None }
    }

    #[cfg(test)]
    pub(crate) fn phase(&self) -> &Phase {
        &self.phase
    }

    /// The line About shows for the signed-in account.
    fn session_line(&self) -> Option<SessionLine> {
        self.account.as_ref().map(|a| SessionLine {
            email: a.email.clone(),
            workspace: a.tenant_name.clone(),
            offline_days_left: a.offline_days_left,
        })
    }

    fn signed_in(&mut self, account: Account, has_editor: bool, now: Instant) -> Next {
        self.account = Some(account);
        self.last_check = Some(now);
        self.phase = Phase::Editor;
        if has_editor { Next::Nothing } else { Next::BuildEditor }
    }

    fn refused(&mut self, notice: Notice, has_editor: bool) {
        self.phase = match (has_editor, self.quitting.is_some()) {
            (true, true) => Phase::Editor,
            (true, false) => Phase::Locked(notice),
            (false, _) => Phase::SignIn(notice),
        };
    }

    /// The open window's daily check is due (never while locked or before the editor).
    pub(crate) fn recheck_due(&self, now: Instant, every: std::time::Duration) -> bool {
        self.phase == Phase::Editor && self.quitting.is_none() && self.last_check.is_some_and(|last| recheck_due_after(last, now, every))
    }

    /// About's Sign out: lock the window at once and end the session in the background.
    pub(crate) fn sign_out(&mut self) -> Job {
        self.phase = Phase::Locked(Notice::Need(cadcraft_account::NeedReason::NotSignedIn));
        Job::SignOut(self.account.take())
    }

    /// Quit from the lock panel: the panel steps aside for the editor's unsaved-changes question;
    /// input stays locked.
    pub(crate) fn quit_from_lock(&mut self) {
        if let Phase::Locked(notice) = &self.phase {
            self.quitting = Some(notice.clone());
        }
        self.phase = Phase::Editor;
    }

    /// The person cancelled that quit: the lock panel comes back.
    pub(crate) fn quit_cancelled(&mut self) {
        if let Some(notice) = self.quitting.take() {
            self.phase = Phase::Locked(notice);
        }
    }

    pub(crate) fn quitting(&self) -> bool {
        self.quitting.is_some()
    }

    /// Whether the editor must take no input: the lock panel is up, or a quit from it is running.
    pub(crate) fn input_locked(&self) -> bool {
        matches!(self.phase, Phase::Locked(_)) || self.quitting.is_some()
    }

    pub(crate) fn on_outcome(&mut self, outcome: Outcome, has_editor: bool, now: Instant) -> Next {
        match outcome {
            Outcome::Gate(cadcraft_account::Gate::Allow(account)) => self.signed_in(account, has_editor, now),
            Outcome::Gate(gate) => {
                self.last_check = Some(now);
                self.account = None;
                self.phase = if has_editor && self.quitting.is_some() { Phase::Editor } else { after_gate(has_editor, &gate) };
                Next::Nothing
            }
            Outcome::SignedIn(Ok(account)) => self.signed_in(account, has_editor, now),
            Outcome::SignedIn(Err(e)) => {
                self.refused(Notice::SignInFailed(e), has_editor);
                Next::Nothing
            }
            Outcome::SignedOut => {
                self.account = None;
                self.refused(Notice::Need(cadcraft_account::NeedReason::NotSignedIn), has_editor);
                Next::Nothing
            }
        }
    }
}

pub(crate) struct Root<'a> {
    gk: Gatekeeper,
    seed: Option<EditorSeed>,
    build: Option<BuildEditor<'a>>,
    editor: Option<crate::App>,
    deps: Arc<Deps>,
    worker: Option<GateWorker>,
    /// A sign-out waiting for the running job: a check finishing after it could save the session
    /// again, so the sign-out runs only once that job is over, and the check's answer is dropped.
    pending_sign_out: Option<Job>,
    screen: SignInScreen,
    fonts_installed: bool,
    /// The interface theme the editor will show (`pre_editor_theme`).
    theme: ThemePref,
    /// Whether the lock panel was up last frame (its email field takes the focus when it opens).
    lock_shown: bool,
    /// The editor's unsaved-changes question appeared during a quit from the lock panel.
    saw_close_prompt: bool,
}

impl<'a> Root<'a> {
    /// The window's root; the first account check starts at once.
    /// `workspace_theme`: the theme of the workspace the editor will restore.
    pub(crate) fn new(seed: EditorSeed, build: BuildEditor<'a>, deps: Arc<Deps>, workspace_theme: Option<ThemePref>) -> Root<'a> {
        let ctx = seed.ctx.clone();
        let theme = pre_editor_theme(seed.prefs.as_deref(), workspace_theme);
        let screen = SignInScreen::new(&deps.cfg.web_url);
        let mut root = Root {
            gk: Gatekeeper::new(),
            seed: Some(seed),
            build: Some(build),
            editor: None,
            deps,
            worker: None,
            pending_sign_out: None,
            screen,
            fonts_installed: false,
            theme,
            lock_shown: false,
            saw_close_prompt: false,
        };
        root.start(&ctx, Job::Check);
        root
    }

    fn start(&mut self, ctx: &egui::Context, job: Job) {
        if self.worker.is_some() {
            return;
        }
        match gate_worker::start(ctx.clone(), Arc::clone(&self.deps), job) {
            Some(worker) => self.worker = Some(worker),
            None => self.gk.phase = Phase::Failed(tl!("Could not start the sign-in check.").to_string()),
        }
    }

    fn poll(&mut self) {
        let Some(outcome) = self.worker.as_ref().and_then(GateWorker::poll) else { return };
        self.worker = None;
        if self.pending_sign_out.is_some() && !matches!(outcome, Outcome::SignedOut) {
            return;
        }
        let next = self.gk.on_outcome(outcome, self.editor.is_some(), Instant::now());
        desktop_session::set_session(self.gk.session_line());
        if next == Next::BuildEditor {
            self.build_editor();
        }
    }

    fn build_editor(&mut self) {
        let (Some(seed), Some(build)) = (self.seed.take(), self.build.take()) else { return };
        match build(seed) {
            Ok(app) => self.editor = Some(app),
            Err(e) => self.gk.phase = Phase::Failed(e.to_string()),
        }
    }

    fn act(&mut self, ctx: &egui::Context, action: ScreenAction) {
        match action {
            ScreenAction::None => {}
            ScreenAction::SubmitPassword { email, password } => self.start(ctx, Job::Password { email, password }),
            ScreenAction::OpenUrl(url) => ctx.open_url(egui::OpenUrl::new_tab(url)),
            ScreenAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// The screens shown before the editor exists, in the Craneye theme.
    fn pre_editor_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.fonts_installed {
            theme::install_fonts(&ctx, "en");
            self.fonts_installed = true;
        }
        theme::apply(&ctx, self.theme.resolve(ctx.system_theme()), self.theme == ThemePref::System);
        let busy = self.worker.is_some();
        match self.gk.phase.clone() {
            Phase::Checking => SignInScreen::checking_ui(ui),
            Phase::SignIn(notice) | Phase::Locked(notice) => {
                let action = self.screen.ui(ui, &notice, busy);
                self.act(&ctx, action);
            }
            Phase::Failed(message) => failed_ui(ui, &message, &ctx),
            // Built in this frame's logic; drawn from the next.
            Phase::Editor => SignInScreen::checking_ui(ui),
        }
    }
}

/// The interface theme the editor will choose, so the sign-in screen matches it: the saved
/// preferences' choice, else the restored workspace's, else the default (the editor applies the
/// workspace first and the preferences over it).
pub(crate) fn pre_editor_theme(prefs: Option<&str>, workspace: Option<ThemePref>) -> ThemePref {
    let saved = prefs
        .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
        .and_then(|v| v.get("theme").and_then(serde_json::Value::as_str).and_then(ThemePref::parse));
    saved.or(workspace).unwrap_or_default()
}

/// The editor could not be built: say why, and offer Quit.
fn failed_ui(ui: &mut egui::Ui, message: &str, ctx: &egui::Context) {
    let t = Tokens::get();
    ui.painter().rect_filled(ui.max_rect(), 0.0, t.chrome);
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.3).max(16.0));
        ui.label(egui::RichText::new(tl!("Craneye CAD could not start.")).color(t.text));
        ui.label(egui::RichText::new(message).color(t.text_dim));
        if ui.button(tl!("Quit")).clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    });
}

impl eframe::App for Root<'_> {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.poll();
        let Some(editor) = &mut self.editor else { return };
        // While locked nothing reaches the drawings (typed commands, shortcuts, menus, the control
        // channel, files handed over); autosave and the rest of `logic` keep running.
        let locked = self.gk.input_locked();
        if editor.cad.input_locked() != locked {
            editor.cad.set_input_locked(locked);
        }
        editor.logic(ctx, frame);
        // A quit from the lock panel that the person cancelled at the unsaved-changes question.
        if self.gk.quitting() {
            if editor.cad.closing.is_some() {
                self.saw_close_prompt = true;
            } else if self.saw_close_prompt && !editor.cad.quit_requested {
                self.saw_close_prompt = false;
                self.gk.quit_cancelled();
            }
        }
        if desktop_session::take_sign_out_request() {
            self.pending_sign_out = Some(self.gk.sign_out());
            desktop_session::set_session(None);
        }
        if self.worker.is_none() {
            if let Some(job) = self.pending_sign_out.take() {
                self.start(ctx, job);
            } else if self.gk.recheck_due(Instant::now(), recheck_every()) {
                self.start(ctx, Job::Check);
            }
        }
        if let Some(wait) = self.gk.last_check.map(|last| (last + recheck_every()).saturating_duration_since(Instant::now())) {
            ctx.request_repaint_after(wait);
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(editor) = &mut self.editor {
            editor.raw_input_hook(ctx, raw);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let Some(editor) = &mut self.editor else { return self.pre_editor_ui(ui) };
        editor.ui(ui, frame);
        let Phase::Locked(notice) = self.gk.phase.clone() else {
            self.lock_shown = false;
            return;
        };
        if !std::mem::replace(&mut self.lock_shown, true) {
            self.screen.focus_email();
        }
        let ctx = ui.ctx().clone();
        match lock_ui(&ctx, &mut self.screen, &notice, self.worker.is_some()) {
            LockAction::None => {}
            LockAction::SubmitPassword { email, password } => self.start(&ctx, Job::Password { email, password }),
            LockAction::Quit => {
                self.gk.quit_from_lock();
                if let Some(editor) = &mut self.editor {
                    editor.cad.quit_requested = true;
                }
            }
        }
    }

    fn on_exit(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.on_exit();
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Some(editor) = &mut self.editor {
            editor.save(storage);
        }
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_account::{Http, MemoryStore, NeedReason, NetError, Request, Response, Saved, Secret, TokenStore};

    /// No network at all.
    struct Offline;

    impl Http for Offline {
        fn send(&self, _: Request) -> Result<Response, NetError> {
            Err(NetError::Unreachable("offline".into()))
        }
    }

    #[test]
    fn sign_out_request_locks_and_clears_the_session() {
        let now = crate::stage::now();
        let store = Arc::new(MemoryStore::new());
        let saved =
            Saved { refresh: Secret::new("r".into()), user_id: "u".into(), email: "a@b.test".into(), tenant_name: "Acme".into(), verified_at: now };
        store.save(&saved).unwrap();
        let deps = Deps { cfg: crate::stage::config(), http: Arc::new(Offline), store: store.clone() };
        let mut gk = Gatekeeper::new();
        let account = Account::new("a@b.test".into(), "Acme".into(), now, true, None);
        assert_eq!(gk.on_outcome(Outcome::Gate(cadcraft_account::Gate::Allow(account)), true, Instant::now()), Next::Nothing);
        assert_eq!(gk.phase(), &Phase::Editor);

        desktop_session::request_sign_out();
        assert!(desktop_session::take_sign_out_request(), "About's Sign out reached the window");
        let job = gk.sign_out();
        let locked = Phase::Locked(Notice::Need(NeedReason::NotSignedIn));
        assert_eq!(gk.phase(), &locked, "locked at once, before the server answers");
        gk.on_outcome(gate_worker::run(job, &deps), true, Instant::now());
        assert_eq!(store.load().unwrap(), None, "the stored session is gone");
        assert_eq!(gk.phase(), &locked);
    }

    #[test]
    fn sign_in_screen_uses_the_editors_theme_choice() {
        use cadcraft_ui_egui::theme::ThemePref;
        let cases: [(Option<&str>, Option<ThemePref>); 5] = [
            (None, None),
            (Some(r#"{"theme":"dark"}"#), None),
            (None, Some(ThemePref::Dark)),
            (Some(r#"{"theme":"system"}"#), Some(ThemePref::Dark)),
            (Some("not json"), Some(ThemePref::System)),
        ];
        for (prefs, workspace) in cases {
            // The editor: workspace state first, then the saved preferences (main.rs's order).
            let mut app = cadcraft_ui_egui::CadApp::new(cadcraft_engine::Session::empty(), cadcraft_ui_egui::Services::default());
            if let Some(theme) = workspace {
                app.ui.theme = theme;
            }
            if let Some(p) = prefs {
                app.load_prefs(p);
            }
            assert_eq!(pre_editor_theme(prefs, workspace), app.ui.theme, "{prefs:?} {workspace:?}");
        }
        assert_eq!(pre_editor_theme(Some(r#"{"theme":"dark"}"#), None), ThemePref::Dark);
    }

    #[test]
    fn quit_from_the_lock_panel_is_not_locked_again() {
        let mut gk = Gatekeeper::new();
        gk.on_outcome(Outcome::Gate(cadcraft_account::Gate::NeedSignIn(NeedReason::Revoked)), true, Instant::now());
        assert!(matches!(gk.phase(), Phase::Locked(_)));
        assert!(gk.input_locked());
        gk.quit_from_lock();
        gk.on_outcome(Outcome::Gate(cadcraft_account::Gate::NeedSignIn(NeedReason::Revoked)), true, Instant::now());
        assert_eq!(gk.phase(), &Phase::Editor, "the unsaved-changes question stays reachable");
        assert!(gk.input_locked(), "the editor still takes no input while the quit runs");
        gk.quit_cancelled();
        assert_eq!(gk.phase(), &Phase::Locked(Notice::Need(NeedReason::Revoked)), "a cancelled quit brings the panel back");
        assert!(gk.input_locked());
    }

    #[test]
    fn an_open_editor_is_unlocked_only_when_signed_in() {
        let mut gk = Gatekeeper::new();
        let account = Account::new("a@b.test".into(), "Acme".into(), crate::stage::now(), true, None);
        gk.on_outcome(Outcome::Gate(cadcraft_account::Gate::Allow(account)), true, Instant::now());
        assert!(!gk.input_locked());
        let _ = gk.sign_out();
        assert!(gk.input_locked(), "Sign out locks the editor at once");
    }
}
