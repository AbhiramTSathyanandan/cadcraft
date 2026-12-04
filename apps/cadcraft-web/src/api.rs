//! `window.cadcraft`: the page command API (`craft-web-api`, storytold/craft-libs#413) over the app's
//! own control channel, the one the desktop control server drives (`docs/control-protocol.md`).
//!
//! The crate owns the JavaScript side (`request`, `execute`, `commands`, `docInspect`, `uiInspect`,
//! `screenshot`, as promises with a timeout). This module is CADCraft's part: a [`Request`] that
//! queues a [`ControlRequest`] for the app, which answers it on its next frame, and waits for the
//! reply. A call the page gave up on drops its [`PendingReply`], which cancels a request the app has
//! not started, so the app skips it instead of running it late.

use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};

use cadcraft_ui_egui::{ControlRequest, PendingReply, Source};
use craft_web_api::methods::Methods;
use craft_web_api::page::{PageApi, Request};
use serde_json::{Value, json};
use wasm_bindgen_futures::JsFuture;

/// The app id in `window.<app>`.
const APP: &str = "cadcraft";

/// How often a waiting call looks for the app's reply, in milliseconds (about a frame).
const POLL_MS: i32 = 16;

/// Put `window.cadcraft` on the page and return the queue the app drains each frame (hand it to
/// `CadApp::with_control`). An existing `window.cadcraft` keeps the functions it already has.
pub fn install(ctx: egui::Context) -> Receiver<ControlRequest> {
    let (queue, requests) = channel::<ControlRequest>();
    let (agent_queue, agent_ctx) = (queue.clone(), ctx.clone());
    let request: Request = Rc::new(move |method, params| queue_request(&queue, &ctx, Source::Local, method, params));
    if let Err(e) = Rc::new(PageApi::new(APP, Methods::default(), request)).install() {
        log::warn!("couldn't install window.{APP}: {e:?}");
    }
    if let Err(e) = install_agent_request(agent_queue, agent_ctx) {
        log::warn!("couldn't install window.{APP}.agentRequest: {e:?}");
    }
    requests
}

/// Queue `method` for the app as a request from `source` and wait for its reply. The page's own
/// calls are `Source::Local`; a coding agent's, through `agentRequest`, are `Source::Agent`, which
/// the app holds to its agent policy.
fn queue_request(
    queue: &Sender<ControlRequest>,
    ctx: &egui::Context,
    source: Source,
    method: String,
    params: Value,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Value>>> {
    let (control, reply) = ControlRequest::with_source(source, method, params);
    if queue.send(control).is_err() {
        return Box::pin(async { json!({"ok": false, "error": "the app is not running"}) });
    }
    ctx.request_repaint();
    Box::pin(wait(reply))
}

// craneye: `window.cadcraft.agentRequest(method, params)`: a request from a coding agent (through
// the relay or any script the page runs on its behalf). It resolves with the whole reply object,
// `{ok, result | error, state?}`, so a refusal (`state: "not-run"`) reaches the agent as it is. The
// tab's agent policy (`agent_ui::policy`) is the only confinement a browser tab has.
fn install_agent_request(queue: Sender<ControlRequest>, ctx: egui::Context) -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or("no window")?;
    let app = js_sys::Reflect::get(&window, &wasm_bindgen::JsValue::from_str(APP))?;
    let target: js_sys::Object = app.dyn_into().map_err(|_| "window.cadcraft is not an object")?;
    let f = wasm_bindgen::closure::Closure::<dyn FnMut(String, wasm_bindgen::JsValue) -> js_sys::Promise>::new(
        move |method: String, params: wasm_bindgen::JsValue| {
            let params: Value =
                js_sys::JSON::stringify(&params).ok().and_then(|s| s.as_string()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}));
            let work = queue_request(&queue, &ctx, Source::Agent, method, params);
            wasm_bindgen_futures::future_to_promise(async move {
                let reply = work.await;
                js_sys::JSON::parse(&reply.to_string())
            })
        },
    );
    js_sys::Reflect::set(&target, &wasm_bindgen::JsValue::from_str("agentRequest"), &f.into_js_value())?;
    Ok(())
}

/// The app's reply, polled about once a frame. Dropping this future (the page's timeout) drops
/// `reply`, which cancels the request if the app has not started it.
async fn wait(reply: PendingReply) -> Value {
    loop {
        if let Some(reply) = reply.try_reply() {
            return reply;
        }
        sleep(POLL_MS).await;
    }
}

async fn sleep(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = JsFuture::from(promise).await;
}
