//! The sign-in gate: may this launch open the editor? This module is the policy; the app only
//! shows its answers.
//!
//! - Online, the saved refresh token is traded for a new one (saved at once, before any other
//!   call: Supabase rotates it, and losing the new one would sign the person out), then whoami
//!   says who and which workspace.
//! - Offline (no answer, or a "try later" status), a session checked online within the last 30
//!   days still opens. A clock earlier than that check asks for sign-in.
//! - A refused refresh token or a 401 (for example after "sign out everywhere") asks for sign-in;
//!   a suspended membership or a refused account blocks with the server's message. Both remove
//!   the stored session, so the account cannot be reopened offline afterwards.

use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};

use crate::api::{self, ApiError, WhoAmI};
use crate::config::StageConfig;
use crate::http::{Http, Method, Request};
use crate::plan;
use crate::secret::Secret;
use crate::store::{Saved, TokenStore};
use crate::supabase::{self, AuthError, Tokens};

/// How long the app may be used without an online check.
pub const OFFLINE_ALLOWANCE: TimeDelta = TimeDelta::days(30);

/// A signed-in account, as the app shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub email: String,
    pub tenant_name: String,
    pub verified_at: DateTime<Utc>,
    /// Whether this check reached the server.
    pub online: bool,
    /// Whole days of offline use left, when offline.
    pub offline_days_left: Option<i64>,
    access: Option<Secret>,
}

impl Account {
    /// An account without an access token (the app's own tests build these).
    pub fn new(email: String, tenant_name: String, verified_at: DateTime<Utc>, online: bool, offline_days_left: Option<i64>) -> Account {
        Account { email, tenant_name, verified_at, online, offline_days_left, access: None }
    }

    /// The access token from this check, when the refresh reached the server.
    pub fn access(&self) -> Option<&Secret> {
        self.access.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NeedReason {
    NotSignedIn,
    Revoked,
    OfflineTooLong,
    ClockMovedBack,
    KeychainUnavailable(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockReason {
    /// The membership is suspended (the server's text, for the log).
    MemberSuspended(String),
    /// A field-crew account: the field app only.
    FieldCrew,
    /// The account belongs to no Craneye workspace.
    NoWorkspace,
    /// Refused for another reason (the server's text, for the log).
    NotAllowed(String),
}

/// Why whoami refused, from its 403 text. The app shows its own words for each reason; the
/// server's text goes to the log.
fn refusal(message: String) -> BlockReason {
    log::info!("the Craneye API refused this account: {message}");
    let lower = message.to_lowercase();
    if lower.contains("field") {
        BlockReason::FieldCrew
    } else if lower.contains("no active workspace") || lower.contains("no workspace") {
        BlockReason::NoWorkspace
    } else {
        BlockReason::NotAllowed(message)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    Allow(Account),
    NeedSignIn(NeedReason),
    Blocked(BlockReason),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SignInError {
    NoNetwork,
    Rejected(String),
    Blocked(BlockReason),
    Keychain(String),
}

/// What the gate needs: the stage, the network and the keychain.
pub struct Deps {
    pub cfg: StageConfig,
    pub http: Arc<dyn Http>,
    pub store: Arc<dyn TokenStore>,
}

/// whoami's verdict, shared by the gate and sign-in.
enum Verdict {
    Ok(WhoAmI),
    Unreachable,
    Revoked,
    Blocked(BlockReason),
}

fn verdict(deps: &Deps, access: &Secret) -> Verdict {
    match api::whoami(deps.http.as_ref(), &deps.cfg, access) {
        Ok(who) if plan::cad_allowed(&who) => Verdict::Ok(who),
        Ok(_) => Verdict::Blocked(BlockReason::NotAllowed("This account's plan does not include Craneye CAD.".to_string())),
        Err(ApiError::Unreachable) => Verdict::Unreachable,
        Err(ApiError::Unauthenticated { .. }) => Verdict::Revoked,
        Err(ApiError::Suspended { message }) => Verdict::Blocked(BlockReason::MemberSuspended(message)),
        Err(ApiError::Forbidden { message }) => Verdict::Blocked(refusal(message)),
    }
}

fn clear(deps: &Deps) {
    if let Err(e) = deps.store.clear() {
        log::warn!("could not remove the stored Craneye session: {e}");
    }
}

fn saved_from(tokens: &Tokens, who: &WhoAmI, now: DateTime<Utc>) -> Saved {
    Saved {
        refresh: tokens.refresh.clone(),
        user_id: who.user_id.clone(),
        email: who.email.clone(),
        tenant_name: who.tenant_name.clone(),
        verified_at: now,
    }
}

fn online_account(who: &WhoAmI, now: DateTime<Utc>, tokens: Tokens) -> Account {
    Account {
        email: who.email.clone(),
        tenant_name: who.tenant_name.clone(),
        verified_at: now,
        online: true,
        offline_days_left: None,
        access: Some(tokens.access),
    }
}

/// The offline decision for a session last checked at `saved.verified_at`.
fn offline(now: DateTime<Utc>, saved: &Saved, access: Option<Secret>) -> Gate {
    let since = now.signed_duration_since(saved.verified_at);
    if since < TimeDelta::zero() {
        return Gate::NeedSignIn(NeedReason::ClockMovedBack);
    }
    if since > OFFLINE_ALLOWANCE {
        return Gate::NeedSignIn(NeedReason::OfflineTooLong);
    }
    let left = (OFFLINE_ALLOWANCE - since).num_days();
    Gate::Allow(Account {
        email: saved.email.clone(),
        tenant_name: saved.tenant_name.clone(),
        verified_at: saved.verified_at,
        online: false,
        offline_days_left: Some(left),
        access,
    })
}

/// Decides whether this launch may open the editor.
pub fn gate(now: DateTime<Utc>, deps: &Deps) -> Gate {
    let saved = match deps.store.load() {
        Err(e) => return Gate::NeedSignIn(NeedReason::KeychainUnavailable(e)),
        Ok(None) => return Gate::NeedSignIn(NeedReason::NotSignedIn),
        Ok(Some(saved)) => saved,
    };
    let tokens = match supabase::refresh(deps.http.as_ref(), &deps.cfg, &saved.refresh) {
        Ok(tokens) => tokens,
        Err(AuthError::Rejected { .. }) => {
            clear(deps);
            return Gate::NeedSignIn(NeedReason::Revoked);
        }
        Err(AuthError::Unreachable) => return offline(now, &saved, None),
    };
    // The old refresh token is spent: keep the new one before anything else can fail.
    let saved = Saved { refresh: tokens.refresh.clone(), ..saved };
    if let Err(e) = deps.store.save(&saved) {
        return Gate::NeedSignIn(NeedReason::KeychainUnavailable(e));
    }
    match verdict(deps, &tokens.access) {
        Verdict::Ok(who) => {
            if let Err(e) = deps.store.save(&saved_from(&tokens, &who, now)) {
                return Gate::NeedSignIn(NeedReason::KeychainUnavailable(e));
            }
            Gate::Allow(online_account(&who, now, tokens))
        }
        Verdict::Unreachable => offline(now, &saved, Some(tokens.access)),
        Verdict::Revoked => {
            clear(deps);
            Gate::NeedSignIn(NeedReason::Revoked)
        }
        Verdict::Blocked(reason) => {
            clear(deps);
            Gate::Blocked(reason)
        }
    }
}

/// Signs in with email and password; the session is saved only once whoami accepted it.
pub fn sign_in_password(now: DateTime<Utc>, deps: &Deps, email: &str, password: &Secret) -> Result<Account, SignInError> {
    let tokens = supabase::password_grant(deps.http.as_ref(), &deps.cfg, email.trim(), password).map_err(|e| match e {
        AuthError::Unreachable => SignInError::NoNetwork,
        AuthError::Rejected { message, .. } => SignInError::Rejected(message),
    })?;
    let who = match verdict(deps, &tokens.access) {
        Verdict::Ok(who) => who,
        Verdict::Unreachable => return Err(SignInError::NoNetwork),
        Verdict::Revoked => return Err(SignInError::Rejected("The Craneye server did not accept this sign-in. Try again.".to_string())),
        Verdict::Blocked(reason) => return Err(SignInError::Blocked(reason)),
    };
    deps.store.save(&saved_from(&tokens, &who, now)).map_err(SignInError::Keychain)?;
    Ok(online_account(&who, now, tokens))
}

/// Signs out: tells the API and Supabase (best effort, so it also works offline), then removes the
/// stored session.
pub fn sign_out(deps: &Deps, account: Option<&Account>) {
    if let Some(access) = account.and_then(Account::access) {
        let req = Request {
            method: Method::Post,
            url: deps.cfg.api("/v1/auth/logout"),
            headers: vec![("Authorization".to_string(), Secret::new(format!("Bearer {}", access.expose())))],
            body: None,
        };
        let _ = deps.http.send(req);
        supabase::logout(deps.http.as_ref(), &deps.cfg, access);
    }
    clear(deps);
}
