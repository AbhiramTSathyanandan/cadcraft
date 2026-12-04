//! Finding the app, and deciding whether this session may use it.

use cadcraft_mcp::{Backend, Remote, control_token};
use serde_json::{Value, json};

/// The stage this launcher was built for (`dev` or `prod`): the only discovery file it reads, and
/// the only stage of app it accepts.
pub const STAGE: &str = env!("CRANEYE_STAGE");

/// Why a session cannot use the app. The `Display` text is what the agent (and so the person)
/// reads in the tool's error result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotRunning,
    Locked,
    SignedOut,
    SwitchOff,
    FieldCrew,
    NoWorkspace,
    OtherStage(String),
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::NotRunning => f.write_str("Craneye CAD is not running. Open Craneye CAD, sign in, and switch on Connect a coding agent."),
            Refusal::Locked => f.write_str("Craneye CAD is locked until someone signs in."),
            Refusal::SignedOut => f.write_str("Nobody is signed in to Craneye CAD. Sign in, then switch on Connect a coding agent."),
            Refusal::SwitchOff => {
                f.write_str("Coding agents are switched off in Craneye CAD. Switch on Connect a coding agent in the app, then try again.")
            }
            Refusal::FieldCrew => f.write_str("Field crew accounts cannot use Craneye CAD."),
            Refusal::NoWorkspace => f.write_str("The account signed in to Craneye CAD has no workspace, so a coding agent cannot work in it."),
            Refusal::OtherStage(s) => {
                write!(f, "The Craneye CAD that answered is the {s} app, not this launcher's ({STAGE}). Use the launcher that came with that app.")
            }
        }
    }
}

/// Text a peer supplied, made safe to show: no control or escape characters (a terminal would act
/// on them), no line breaks, at most `max` characters.
pub fn clean(s: &str, max: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}') {
                '?'
            } else {
                c
            }
        })
        .take(max)
        .collect();
    if s.chars().count() > max {
        out.push('…');
    }
    out
}

/// What is said to an agent about a failure: the product's name, and no address.
pub fn scrub(s: &str) -> String {
    let mut out = s.replace("CADCraft", "Craneye CAD");
    while let Some(i) = out.find("127.0.0.1") {
        let rest = &out[i + 9..];
        let digits = rest.strip_prefix(':').map_or(0, |r| r.bytes().take_while(u8::is_ascii_digit).count() + 1);
        out.replace_range(i..i + 9 + digits, "this computer");
    }
    out
}

/// What `agent.hello` says, or why not. The app itself never says "signed out" or "switched off"
/// while its server runs (it stops the server and removes the discovery file first, and the launcher
/// then says "not running"); those answers are for a peer that does say so, and for what a person
/// reads when they do come up.
pub fn judge(hello: &Value) -> Result<(), Refusal> {
    let stage = hello.get("stage").and_then(Value::as_str).unwrap_or_default();
    if stage != STAGE {
        return Err(Refusal::OtherStage(if stage.is_empty() { "unknown".into() } else { clean(stage, 16) }));
    }
    if hello.get("signedIn").and_then(Value::as_bool) == Some(false) {
        return Err(Refusal::SignedOut);
    }
    if hello.get("locked").and_then(Value::as_bool) != Some(false) {
        return Err(Refusal::Locked);
    }
    if hello.get("agentEnabled").and_then(Value::as_bool) != Some(true) {
        return Err(Refusal::SwitchOff);
    }
    let role = hello.get("account").and_then(|a| a.get("role")).and_then(Value::as_str).unwrap_or_default();
    match role {
        "field" => Err(Refusal::FieldCrew),
        "" => Err(Refusal::NoWorkspace),
        _ => Ok(()),
    }
}

/// The backend the MCP server calls: the app of this stage, checked before every call.
pub struct Launcher {
    stage: &'static str,
    remote: Option<(u16, Remote)>,
}

impl Launcher {
    pub fn new(stage: &'static str) -> Self {
        Self { stage, remote: None }
    }

    /// A connection to the app the discovery file names, kept while the file names the same port.
    fn connect(&mut self) -> Result<(&mut Remote, control_token::Discovery), Refusal> {
        let d = control_token::read_discovery(self.stage).map_err(|_| Refusal::NotRunning)?;
        if self.remote.as_ref().is_none_or(|(port, _)| *port != d.port) {
            // Only ever the loopback address of the file's own port.
            // The app proves itself (HMAC of a fresh nonce, keyed by the token in its own file) before
            // the token or any request is sent to whatever listens at this port.
            let remote = Remote::connect(&format!("127.0.0.1:{}", d.port)).map_err(|_| Refusal::NotRunning)?.require_proof(self.stage, &d.instance);
            self.remote = Some((d.port, remote));
        }
        match self.remote.as_mut() {
            Some((_, r)) => Ok((r, d)),
            None => Err(Refusal::NotRunning),
        }
    }

    /// The app's own `agent.hello`, judged.
    fn checked_hello(&mut self) -> Result<(Value, control_token::Discovery), Refusal> {
        let (remote, d) = self.connect()?;
        let hello = match remote.call("agent.hello", json!({})) {
            Ok(h) => h,
            Err(e) => {
                let refusal = if e.to_lowercase().contains("locked") { Refusal::Locked } else { Refusal::NotRunning };
                self.remote = None;
                return Err(refusal);
            }
        };
        judge(&hello)?;
        Ok((hello, d))
    }

    /// A line for a person: whether the app can be used, and what is known of it.
    pub fn status(&mut self) -> (bool, String) {
        let stage = self.stage;
        match self.checked_hello() {
            Ok((hello, d)) => {
                let who = clean(hello.get("account").and_then(|a| a.get("email")).and_then(Value::as_str).unwrap_or("someone"), 80);
                (
                    true,
                    format!(
                        "Craneye CAD ({stage}) is running (version {}, process {}) and {who} has switched on Connect a coding agent.",
                        clean(&d.version, 24),
                        d.pid
                    ),
                )
            }
            Err(r) => (false, format!("Craneye CAD ({stage}): {r}")),
        }
    }
}

impl Backend for Launcher {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let (hello, _) = self.checked_hello().map_err(|r| scrub(&r.to_string()))?;
        if method == "agent.hello" {
            return Ok(hello);
        }
        let Some((_, remote)) = self.remote.as_mut() else { return Err(Refusal::NotRunning.to_string()) };
        let answer = remote.call(method, params).map_err(|e| scrub(&e));
        if answer.is_err() {
            // The app may have been restarted or reset: the next call reads the file again.
            self.remote = None;
        }
        answer
    }

    fn has_ui(&self) -> bool {
        true
    }

    fn describe(&self) -> String {
        format!("connected to Craneye CAD ({})", self.stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(patch: Value) -> Value {
        let mut h = json!({"stage": STAGE, "signedIn": true, "locked": false, "agentEnabled": true, "account": {"email": "a@b", "workspace": "W", "role": "operations"}});
        if let (Some(o), Some(p)) = (h.as_object_mut(), patch.as_object()) {
            for (k, v) in p {
                o.insert(k.clone(), v.clone());
            }
        }
        h
    }

    #[test]
    fn launcher_refuses_without_a_signed_in_app() {
        assert_eq!(judge(&hello(json!({}))), Ok(()));
        assert_eq!(judge(&hello(json!({"locked": true}))), Err(Refusal::Locked));
        assert_eq!(judge(&hello(json!({"locked": null}))), Err(Refusal::Locked));
        assert_eq!(judge(&hello(json!({"signedIn": false}))), Err(Refusal::SignedOut));
        assert_eq!(judge(&hello(json!({"agentEnabled": false}))), Err(Refusal::SwitchOff));
        assert_eq!(judge(&hello(json!({"account": {"role": "field"}}))), Err(Refusal::FieldCrew));
        assert_eq!(judge(&hello(json!({"account": {"role": ""}}))), Err(Refusal::NoWorkspace));
        assert_eq!(judge(&hello(json!({"account": null}))), Err(Refusal::NoWorkspace));
        assert!(judge(&json!("garbage")).is_err() && judge(&json!(null)).is_err() && judge(&json!([])).is_err());
    }

    #[test]
    fn dev_launcher_ignores_a_prod_app() {
        let other = if STAGE == "dev" { "prod" } else { "dev" };
        assert_eq!(judge(&hello(json!({"stage": other}))), Err(Refusal::OtherStage(other.into())));
        assert!(matches!(judge(&hello(json!({"stage": ""}))), Err(Refusal::OtherStage(_))));
        // A long stage name is cut, not echoed whole.
        let long = "x".repeat(500);
        let s = match judge(&hello(json!({"stage": long}))) {
            Err(Refusal::OtherStage(s)) => s,
            _ => String::new(),
        };
        assert!(!s.is_empty() && s.chars().count() <= 17, "{s}");
    }

    #[test]
    fn every_refusal_says_what_to_do() {
        for r in [Refusal::NotRunning, Refusal::Locked, Refusal::SignedOut, Refusal::SwitchOff, Refusal::FieldCrew, Refusal::NoWorkspace] {
            let t = r.to_string();
            assert!(
                t.starts_with("Craneye CAD")
                    || t.starts_with("Nobody")
                    || t.starts_with("Coding")
                    || t.starts_with("Field")
                    || t.starts_with("The account"),
                "{t}"
            );
            assert!(t.ends_with('.'));
        }
    }
}
