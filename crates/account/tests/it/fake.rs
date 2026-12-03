//! A scripted transport: answers are handed out in order, and every request is recorded (method,
//! URL, header names, body).

use std::collections::VecDeque;
use std::sync::Mutex;

use cadcraft_account::{Http, Method, NetError, Request, Response, Stage, StageConfig};

/// One recorded request: method, URL, header names, body.
pub type Sent = (Method, String, Vec<String>, Option<String>);

#[derive(Default)]
pub struct FakeHttp {
    answers: Mutex<VecDeque<Result<Response, NetError>>>,
    pub sent: Mutex<Vec<Sent>>,
    /// Header values as sent, for the few tests that check one.
    pub header_values: Mutex<Vec<(String, String)>>,
}

impl FakeHttp {
    pub fn new(answers: Vec<Result<Response, NetError>>) -> FakeHttp {
        FakeHttp { answers: Mutex::new(answers.into()), ..FakeHttp::default() }
    }

    pub fn sent(&self) -> Vec<Sent> {
        self.sent.lock().unwrap().clone()
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.header_values.lock().unwrap().iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.clone())
    }
}

impl Http for FakeHttp {
    fn send(&self, req: Request) -> Result<Response, NetError> {
        let names = req.headers.iter().map(|(n, _)| n.clone()).collect();
        self.header_values.lock().unwrap().extend(req.headers.iter().map(|(n, v)| (n.clone(), v.expose().to_string())));
        self.sent.lock().unwrap().push((req.method, req.url.clone(), names, req.body.as_ref().map(|b| b.expose().to_string())));
        // An unscripted request finds no network.
        self.answers.lock().unwrap().pop_front().unwrap_or_else(offline)
    }
}

pub fn reply(status: u16, body: &str) -> Result<Response, NetError> {
    Ok(Response { status, body: body.to_string() })
}

pub fn offline() -> Result<Response, NetError> {
    Err(NetError::Unreachable("offline".into()))
}

pub fn cfg() -> StageConfig {
    StageConfig {
        stage: Stage::Dev,
        api_url: "https://api.test".into(),
        supabase_url: "https://supabase.test".into(),
        supabase_anon_key: "anon-key".into(),
        web_url: "https://web.test".into(),
        supabase_jwks: jwks_for(&signing_key(), KID),
    }
}

/// A token answer from Supabase.
pub fn tokens_body(access: &str, refresh: &str) -> String {
    format!(
        r#"{{"access_token":"{access}","token_type":"bearer","expires_in":3600,"refresh_token":"{refresh}","user":{{"id":"u-1","email":"a@b.test"}}}}"#
    )
}

/// A whoami answer (the shape of the Craneye API, plan hidden as for a non-owner).
pub fn whoami_body() -> String {
    r#"{"user":{"id":"u-1","email":"a@b.test","displayName":"A","avatarUrl":null,"locale":"en","digits":"latn"},
        "tenant":{"id":"t-1","name":"Acme Lifting","slug":"acme","country":"AE","baseCurrency":"AED","plan":null},
        "role":"operations","flags":{"canViewContractValues":false,"canViewCrewLocation":true,"canExport":true,"canViewCosts":false}}"#
        .to_string()
}

pub fn api_error(code: &str, message: &str) -> String {
    format!(r#"{{"error":{{"code":"{code}","message":"{message}"}}}}"#)
}

/// The key id of the test project's signing key.
pub const KID: &str = "test-kid";

/// The test project's signing key: made here, never a real one.
pub fn signing_key() -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).unwrap()
}

/// Another key, as a forger would have.
pub fn other_key() -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_slice(&[9u8; 32]).unwrap()
}

fn b64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A JWKS publishing `key`'s public half under `kid`, as the Supabase endpoint does.
pub fn jwks_for(key: &p256::ecdsa::SigningKey, kid: &str) -> String {
    let point = key.verifying_key().to_encoded_point(false);
    let (x, y) = (b64(point.x().unwrap()), b64(point.y().unwrap()));
    format!(r#"{{"keys":[{{"alg":"ES256","crv":"P-256","kid":"{kid}","kty":"EC","use":"sig","x":"{x}","y":"{y}"}}]}}"#)
}

/// An office account's claims: a workspace and a desktop role.
pub fn office() -> serde_json::Value {
    serde_json::json!({ "tenant_id": "t-1", "role": "operations" })
}

/// An access token as the test project would issue it, at `iat` (seconds), with `meta` as
/// `app_metadata`. `claims` may override any claim.
pub fn token_with(key: &p256::ecdsa::SigningKey, header: serde_json::Value, claims: serde_json::Value) -> String {
    use p256::ecdsa::signature::Signer;
    let input = format!("{}.{}", b64(header.to_string().as_bytes()), b64(claims.to_string().as_bytes()));
    let signature: p256::ecdsa::Signature = key.sign(input.as_bytes());
    format!("{input}.{}", b64(&signature.to_bytes()))
}

pub fn claims(iat: i64, meta: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "iss": "https://supabase.test/auth/v1", "aud": "authenticated", "sub": "u-1", "iat": iat, "exp": iat + 3600,
        "role": "authenticated", "app_metadata": meta
    })
}

pub fn token(key: &p256::ecdsa::SigningKey, iat: i64, meta: serde_json::Value) -> String {
    token_with(key, serde_json::json!({ "alg": "ES256", "typ": "JWT", "kid": KID }), claims(iat, meta))
}
