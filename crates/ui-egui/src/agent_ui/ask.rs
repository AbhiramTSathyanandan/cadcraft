//! The ask-before-save question (Craneye's own file).
//!
//! With ask-before-save on, a request that would write a file is held: a modal says what the
//! coding agent wants to save and where, and the reply waits for the person's Allow or Deny. No
//! answer in time refuses it ("not approved in time", `state: "not-run"`). Requests that arrive
//! meanwhile wait behind it, in order, up to [`MAX_WAITING`] of them (more are refused at once),
//! and none waits longer than [`DEADLINE_MS`] altogether. A locked app, or the agent switch turned
//! off, answers the whole queue at once. Deny is the button with the keyboard focus, and Escape
//! denies.

use std::collections::VecDeque;

use egui::RichText;

use super::policy::{self, Plan};
use crate::CadApp;
use crate::control::ControlRequest;
use crate::theme::Tokens;

/// How long the person has to answer, and how long a request may wait for its turn, in
/// milliseconds: inside the 30 seconds a page's call waits and the 60 of the control server.
pub const DEADLINE_MS: f64 = 25_000.0;
/// The most requests held behind the one being asked about.
pub const MAX_WAITING: usize = 8;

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
    /// Requests that came while one was waiting, in order, with when each came (`crate::now_ms`).
    pub waiting: VecDeque<(f64, ControlRequest)>,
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
    // From its arrival, not from when its turn came: its caller gave up on its own schedule.
    let deadline = req.arrived_ms + app.agent.ask.deadline_ms;
    app.agent.ask.pending = Some(Held { req, plan, deadline, focus: true });
}

/// What the person answered, or why it did not come.
enum Answer {
    Allow,
    Deny,
    Late,
    Locked,
    SwitchedOff,
}

/// What a held save was to write, in plain words: the files and where. The names are already made
/// safe to show; the request's internal method name is never part of it.
pub(crate) fn what(plan: &Plan) -> String {
    match &plan.write {
        Some(w) if !w.folder.is_empty() => format!("saving {} in {}", w.names, w.folder),
        Some(w) => format!("saving {}", w.names),
        None => "saving the file".to_string(),
    }
}

/// The refusal for a save the person declined.
pub(crate) fn declined(plan: &Plan) -> String {
    format!("the person declined {}", what(plan))
}

fn finish(app: &mut CadApp, ctx: &egui::Context, answer: Answer) {
    let Some(held) = app.agent.ask.pending.take() else { return };
    // A locked app runs nothing, Allow or not, and a switched-off agent has no request left.
    if let Some(reply) = policy::locked_reply(app) {
        let _ = held.req.reply.send(reply);
        return;
    }
    match answer {
        Answer::Allow => match policy::prepare(app, &held.req) {
            Ok((plan, roots)) => policy::run(app, ctx, held.req, plan, roots, true),
            Err(why) => policy::refuse(app, &held.req, why),
        },
        Answer::Deny => policy::refuse(app, &held.req, declined(&held.plan)),
        Answer::Late => {
            policy::refuse(app, &held.req, format!("not approved in time: the person did not answer the question about {}", what(&held.plan)))
        }
        Answer::Locked => policy::refuse(app, &held.req, policy::LOCKED.to_string()),
        Answer::SwitchedOff => policy::refuse(app, &held.req, policy::SWITCHED_OFF.to_string()),
    }
}

/// Answer every request waiting behind the question with `why`.
fn drain(app: &mut CadApp, why: &str) {
    while let Some((_, req)) = app.agent.ask.waiting.pop_front() {
        if why == policy::LOCKED {
            let _ = req.reply.send(policy::not_run(why));
        } else {
            policy::refuse(app, &req, why.to_string());
        }
    }
}

/// What requests are told when their connection was stopped or reset under them.
pub const CONNECTION_ENDED: &str = "the connection to the coding agent was ended in Craneye CAD";

/// Answer the request being asked about and every one waiting behind it as not run, and forget
/// them: they came over a connection that is gone, and nothing it handed over may run later.
pub fn revoke(app: &mut CadApp, why: &str) {
    if let Some(held) = app.agent.ask.pending.take() {
        policy::refuse(app, &held.req, why.to_string());
    }
    drain(app, why);
}

/// Once per frame: refuse a held request whose time ran out, answer the whole queue when the app
/// locks or the agent is switched off, and go on to the requests behind the question.
pub fn tick(app: &mut CadApp, ctx: &egui::Context) {
    if app.is_locked() {
        finish(app, ctx, Answer::Locked);
        drain(app, policy::LOCKED);
    } else if !app.agent.settings.enabled {
        finish(app, ctx, Answer::SwitchedOff);
        drain(app, policy::SWITCHED_OFF);
    } else if app.agent.ask.pending.as_ref().is_some_and(|h| crate::now_ms() >= h.deadline) {
        finish(app, ctx, Answer::Late);
    }
    while app.agent.ask.pending.is_none() {
        let Some((arrived, next)) = app.agent.ask.waiting.pop_front() else { break };
        // One that waited past what its caller waits for is not run late: its caller was told.
        if crate::now_ms() - arrived.min(next.arrived_ms) > app.agent.ask.deadline_ms {
            policy::refuse(app, &next, policy::WAITED.to_string());
        } else {
            policy::dispatch(app, ctx, next);
        }
    }
    if app.agent.ask.pending.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

/// Answer the question with Allow, as the button does, without the frame's own checks first (a test
/// reaches the lock check of [`finish`] this way, with nothing else in the way).
#[doc(hidden)]
pub fn answer_allow(app: &mut CadApp, ctx: &egui::Context) {
    finish(app, ctx, Answer::Allow);
}

/// The question, while a request waits.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    let Some(held) = app.agent.ask.pending.as_mut() else { return };
    let (names, folder) = held.plan.write.as_ref().map(|w| (w.names.clone(), w.folder.clone())).unwrap_or_default();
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
            let question = ui.label(format!("{} {names} {} {folder}.", crate::tl!("The coding agent wants to save"), crate::tl!("in")));
            // Announced when it appears (rule 21): the question is what the person must answer.
            ui.ctx().accesskit_node_builder(question.id, |node| node.set_live(egui::accesskit::Live::Assertive));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_ui::policy::Write;

    /// A declined save says which file and where, in plain words, and never the method's name.
    #[test]
    fn a_declined_save_names_the_file_not_the_method() {
        let plan =
            Plan { tool: "engine.execute".into(), write: Some(Write { names: "bracket.dxf".into(), folder: "Documents".into() }), ..Plan::default() };
        let text = declined(&plan);
        assert!(text.contains("bracket.dxf") && text.contains("Documents"), "{text}");
        assert!(!text.contains("engine.execute"), "{text}");
        assert!(!what(&plan).contains("engine.execute"));
        assert_eq!(declined(&Plan::default()), "the person declined saving the file");
    }
}
