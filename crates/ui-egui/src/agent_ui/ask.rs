//! The ask-before-save question (Craneye's own file).
//!
//! With ask-before-save on, a request that would write a file is held: a modal says what the
//! coding agent wants to save and where, and the reply waits for the person's Allow or Deny. No
//! answer in time refuses it ("not approved in time", `state: "not-run"`). Requests that arrive
//! meanwhile wait behind it, in order. Deny is the button with the keyboard focus, and Escape
//! denies.

use std::collections::VecDeque;

use egui::RichText;

use super::policy::{self, Plan};
use crate::CadApp;
use crate::control::ControlRequest;
use crate::theme::Tokens;

/// How long the person has to answer, in milliseconds: inside the transport's own 60 seconds.
pub const DEADLINE_MS: f64 = 50_000.0;

/// A request waiting for the answer.
pub struct Held {
    pub req: ControlRequest,
    pub plan: Plan,
    /// When it is refused for want of an answer (`crate::now_ms`).
    pub deadline: f64,
    /// Deny takes the keyboard focus on the first frame.
    pub focus: bool,
}

pub struct State {
    pub pending: Option<Held>,
    /// Requests that came while one was waiting, in order.
    pub waiting: VecDeque<ControlRequest>,
    /// The time allowed; tests shorten it.
    pub deadline_ms: f64,
}

impl Default for State {
    fn default() -> Self {
        State { pending: None, waiting: VecDeque::new(), deadline_ms: DEADLINE_MS }
    }
}

/// Hold `req` for the person's answer.
pub fn hold(app: &mut CadApp, req: ControlRequest, plan: Plan) {
    let deadline = crate::now_ms() + app.agent.ask.deadline_ms;
    app.agent.ask.pending = Some(Held { req, plan, deadline, focus: true });
}

/// What the person answered, or that the time ran out.
enum Answer {
    Allow,
    Deny,
    Late,
    Locked,
}

fn finish(app: &mut CadApp, ctx: &egui::Context, answer: Answer) {
    let Some(held) = app.agent.ask.pending.take() else { return };
    match answer {
        Answer::Allow => match policy::prepare(app, &held.req) {
            Ok((plan, roots)) => policy::run(app, ctx, held.req, plan, roots),
            Err(why) => policy::refuse(app, &held.req, why),
        },
        Answer::Deny => policy::refuse(app, &held.req, "the person denied saving the file".to_string()),
        Answer::Late => policy::refuse(app, &held.req, "not approved in time".to_string()),
        Answer::Locked => policy::refuse(app, &held.req, policy::LOCKED.to_string()),
    }
}

/// Once per frame: refuse a held request whose time ran out, and go on to the requests behind it.
pub fn tick(app: &mut CadApp, ctx: &egui::Context) {
    if app.agent.ask.pending.is_some() {
        if app.agent.locked {
            finish(app, ctx, Answer::Locked);
        } else if app.agent.ask.pending.as_ref().is_some_and(|h| crate::now_ms() >= h.deadline) {
            finish(app, ctx, Answer::Late);
        }
    }
    while app.agent.ask.pending.is_none() {
        let Some(next) = app.agent.ask.waiting.pop_front() else { break };
        policy::dispatch(app, ctx, next);
    }
    if app.agent.ask.pending.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// The question, while a request waits.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    let Some(held) = app.agent.ask.pending.as_mut() else { return };
    let (name, folder) = held.plan.write.as_ref().map(|w| (w.name.clone(), w.folder.clone())).unwrap_or_default();
    let focus = std::mem::take(&mut held.focus);
    let t = Tokens::get();
    let mut answer = None;
    egui::Window::new(crate::tl!("Coding agent: save a file?"))
        .id(egui::Id::unique("agent-ask-before-save"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            ui.label(format!("{} {name} {} {folder}.", crate::tl!("The coding agent wants to save"), crate::tl!("in")));
            ui.label(RichText::new(crate::tl!("Nothing is written unless you allow it.")).color(t.text_dim));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(crate::skin::primary(crate::tl!("Allow"))).clicked() {
                    answer = Some(Answer::Allow);
                }
                let deny = ui.button(crate::tl!("Deny"));
                if focus {
                    deny.request_focus();
                }
                if deny.clicked() {
                    answer = Some(Answer::Deny);
                }
            });
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                answer = Some(Answer::Deny);
            }
        });
    if let Some(a) = answer {
        finish(app, ctx, a);
    }
}
