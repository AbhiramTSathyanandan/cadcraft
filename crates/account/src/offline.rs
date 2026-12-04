//! What allows offline use: the access token Supabase issued at the last successful online check,
//! verified on this computer against the project's public signing keys baked into the build.
//!
//! The keychain item is only a place to keep that token. Nothing it says on its own (a time, an
//! account, a workspace) is trusted: a hand-made item has no valid signature, and a token's issue
//! time cannot be moved without breaking it. Keys are never fetched or cached at run time; a token
//! signed with a key the build does not know asks the person to connect once.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Utc};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde_json::Value;

/// The longest token looked at; a real one is around a kilobyte.
const MAX_TOKEN: usize = 8 * 1024;

/// Roles that may use Craneye CAD: every workspace role except field crew (backend
/// `packages/shared/src/enums.ts` `TENANT_ROLES`).
pub const DESKTOP_ROLES: [&str; 8] = ["owner", "management", "accounts", "operations", "engineering", "sales", "workshop", "auditor"];

/// The audience Supabase gives a signed-in user's access token.
const AUDIENCE: &str = "authenticated";

/// The project's public ES256 keys, by key id.
pub struct Keys(Vec<(String, VerifyingKey)>);

impl Keys {
    /// The ES256 (P-256) keys in a JWKS document; anything else in it is left out.
    pub fn parse(jwks: &str) -> Keys {
        let doc: Value = serde_json::from_str(jwks).unwrap_or(Value::Null);
        let keys = doc.get("keys").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        Keys(keys.iter().filter_map(es256_key).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn get(&self, kid: &str) -> Option<&VerifyingKey> {
        self.0.iter().find(|(k, _)| k == kid).map(|(_, key)| key)
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn coordinate(v: &Value, key: &str) -> Option<[u8; 32]> {
    URL_SAFE_NO_PAD.decode(text(v, key)?).ok()?.try_into().ok()
}

fn es256_key(jwk: &Value) -> Option<(String, VerifyingKey)> {
    if text(jwk, "kty")? != "EC" || text(jwk, "crv")? != "P-256" || text(jwk, "alg").is_some_and(|a| a != "ES256") {
        return None;
    }
    let (x, y) = (coordinate(jwk, "x")?, coordinate(jwk, "y")?);
    let point = p256::EncodedPoint::from_affine_coordinates(&x.into(), &y.into(), false);
    Some((text(jwk, "kid")?.to_string(), VerifyingKey::from_encoded_point(&point).ok()?))
}

/// The verdict on a saved access token.
#[derive(Clone, Debug, PartialEq)]
pub enum Offline {
    /// Signed by the project, for this project, for a desktop role in a workspace.
    Valid { issued_at: DateTime<Utc>, role: String },
    /// Signed with a key this build does not know (the project rotated its keys).
    UnknownKey,
    /// Not a token the project signed for this stage (forged, damaged, wrong issuer or audience).
    Invalid,
    /// A field-crew account.
    FieldCrew,
    /// No workspace in the token.
    NoWorkspace,
    /// A role Craneye CAD does not know.
    RoleNotAllowed,
}

fn part(segment: &str) -> Option<Value> {
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(segment).ok()?).ok()
}

/// Checks `token` against `keys` for the project whose auth issuer is `issuer`
/// (`<supabase url>/auth/v1`). Time is the caller's to judge, from `issued_at`.
pub fn check(token: &str, keys: &Keys, issuer: &str) -> Offline {
    if token.len() > MAX_TOKEN {
        return Offline::Invalid;
    }
    let mut segments = token.split('.');
    let (Some(head), Some(body), Some(sig), None) = (segments.next(), segments.next(), segments.next(), segments.next()) else {
        return Offline::Invalid;
    };
    let Some(header) = part(head) else { return Offline::Invalid };
    // ES256 only: the projects sign with P-256 keys, and nothing else is accepted (no `none`, no
    // symmetric algorithm). An RS256 token would need a key this build does not have.
    match text(&header, "alg") {
        Some("ES256") => {}
        Some("RS256") => return Offline::UnknownKey,
        _ => return Offline::Invalid,
    }
    let Some(key) = text(&header, "kid").and_then(|kid| keys.get(kid)) else { return Offline::UnknownKey };
    let Some(signature) = URL_SAFE_NO_PAD.decode(sig).ok().and_then(|b| Signature::from_slice(&b).ok()) else {
        return Offline::Invalid;
    };
    let Some(signed) = token.get(..head.len() + 1 + body.len()) else { return Offline::Invalid };
    if key.verify(signed.as_bytes(), &signature).is_err() {
        return Offline::Invalid;
    }
    let Some(claims) = part(body) else { return Offline::Invalid };
    let audience_ok = match claims.get("aud") {
        Some(Value::String(a)) => a == AUDIENCE,
        Some(Value::Array(list)) => list.iter().any(|a| a.as_str() == Some(AUDIENCE)),
        _ => false,
    };
    if text(&claims, "iss") != Some(issuer) || !audience_ok || text(&claims, "sub").is_none_or(str::is_empty) {
        return Offline::Invalid;
    }
    let Some(issued_at) = claims.get("iat").and_then(Value::as_i64).and_then(|s| DateTime::from_timestamp(s, 0)) else {
        return Offline::Invalid;
    };
    let meta = claims.get("app_metadata").unwrap_or(&Value::Null);
    if text(meta, "tenant_id").is_none_or(str::is_empty) {
        return Offline::NoWorkspace;
    }
    match text(meta, "role") {
        Some("field") => Offline::FieldCrew,
        Some(role) if DESKTOP_ROLES.contains(&role) => Offline::Valid { issued_at, role: role.to_string() },
        _ => Offline::RoleNotAllowed,
    }
}
