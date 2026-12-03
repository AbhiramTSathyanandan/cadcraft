//! Supabase auth over REST: password sign-in, refresh, sign-out. The bodies are what
//! `@supabase/auth-js` sends; every request carries the project's public `apikey`.

use serde_json::Value;

use crate::config::StageConfig;
use crate::http::{Http, Method, Request, is_unavailable};
use crate::secret::Secret;

/// A signed-in session. The refresh token rotates: each refresh answers a new one.
#[derive(Debug)]
pub struct Tokens {
    pub access: Secret,
    pub refresh: Secret,
    pub user_id: String,
    pub email: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum AuthError {
    /// No usable answer: no connection, a "try later" status, or anything that is not Supabase's
    /// own verdict (a proxy's block page, a missing route, a 2xx without tokens).
    Unreachable,
    /// Supabase refused (400 or 401): a wrong password, a revoked or reused refresh token.
    Rejected { code: Option<String>, message: String },
}

const GENERIC: &str = "The Craneye sign-in server refused the request.";

fn headers(cfg: &StageConfig) -> Vec<(String, Secret)> {
    vec![
        ("apikey".to_string(), Secret::new(cfg.supabase_anon_key.clone())),
        ("Content-Type".to_string(), Secret::new("application/json".to_string())),
    ]
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

fn token_grant(http: &dyn Http, cfg: &StageConfig, grant: &str, body: Secret) -> Result<Tokens, AuthError> {
    let req =
        Request { method: Method::Post, url: cfg.supabase(&format!("/auth/v1/token?grant_type={grant}")), headers: headers(cfg), body: Some(body) };
    let res = http.send(req).map_err(|_| AuthError::Unreachable)?;
    // Only Supabase's own refusals sign anyone out: anything else could be a proxy in the way.
    if is_unavailable(res.status) || !(res.status == 400 || res.status == 401 || (200..300).contains(&res.status)) {
        return Err(AuthError::Unreachable);
    }
    let v: Value = serde_json::from_str(&res.body).unwrap_or(Value::Null);
    if !(200..300).contains(&res.status) {
        let code = text(&v, "error_code").or_else(|| text(&v, "error"));
        let message = text(&v, "msg").or_else(|| text(&v, "error_description")).or_else(|| text(&v, "error")).unwrap_or_else(|| GENERIC.to_string());
        return Err(AuthError::Rejected { code, message });
    }
    let user = v.get("user");
    match (text(&v, "access_token"), text(&v, "refresh_token"), user.and_then(|u| text(u, "id"))) {
        (Some(access), Some(refresh), Some(user_id)) if !access.is_empty() && !refresh.is_empty() => {
            Ok(Tokens { access: Secret::new(access), refresh: Secret::new(refresh), user_id, email: user.and_then(|u| text(u, "email")) })
        }
        _ => Err(AuthError::Unreachable),
    }
}

/// Signs in with email and password.
pub fn password_grant(http: &dyn Http, cfg: &StageConfig, email: &str, password: &Secret) -> Result<Tokens, AuthError> {
    let body = Secret::new(serde_json::json!({ "email": email, "password": password.expose() }).to_string());
    token_grant(http, cfg, "password", body)
}

/// Trades a refresh token for a new session (and a new refresh token).
pub fn refresh(http: &dyn Http, cfg: &StageConfig, refresh_token: &Secret) -> Result<Tokens, AuthError> {
    let body = Secret::new(serde_json::json!({ "refresh_token": refresh_token.expose() }).to_string());
    token_grant(http, cfg, "refresh_token", body)
}

/// Ends this session on the server, best effort: the answer is ignored.
pub fn logout(http: &dyn Http, cfg: &StageConfig, access: &Secret) {
    let mut headers = headers(cfg);
    headers.push(("Authorization".to_string(), Secret::new(format!("Bearer {}", access.expose()))));
    let req = Request { method: Method::Post, url: cfg.supabase("/auth/v1/logout?scope=local"), headers, body: None };
    let _ = http.send(req);
}
