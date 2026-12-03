//! Offline use rests on a token the project signed, checked against the stage's baked keys; a
//! hand-made or edited keychain item never opens the editor.

use std::sync::Arc;

use cadcraft_account::store::{MemoryStore, Saved, TokenStore};
use cadcraft_account::{BlockReason, Deps, Gate, NeedReason, Secret, gate};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::json;

use crate::fake::{FakeHttp, KID, cfg, claims, jwks_for, office, offline, other_key, signing_key, token, token_with};

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-01T10:00:00Z").unwrap().with_timezone(&Utc)
}

/// The gate with no network, over a store holding a session whose keychain item claims it was
/// checked at `claimed` and whose saved access token is `access`.
fn offline_gate(claimed: DateTime<Utc>, access: Option<String>) -> (Gate, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::new());
    let saved = Saved {
        refresh: Secret::new("r".into()),
        user_id: "u-1".into(),
        email: "a@b.test".into(),
        tenant_name: "Acme".into(),
        verified_at: claimed,
        access: access.map(Secret::new),
    };
    store.save(&saved).unwrap();
    let deps = Deps { cfg: cfg(), http: Arc::new(FakeHttp::new(vec![offline()])), store: store.clone() };
    (gate(now(), &deps), store)
}

fn ago(days: i64) -> i64 {
    (now() - TimeDelta::days(days)).timestamp()
}

#[test]
fn a_valid_token_opens_offline_and_dates_the_check() {
    let (g, _) = offline_gate(now(), Some(token(&signing_key(), ago(3), office())));
    match g {
        Gate::Allow(a) => {
            assert!(!a.online);
            assert_eq!(a.verified_at.timestamp(), ago(3), "the date comes from the token");
            assert_eq!(a.offline_days_left, Some(27));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_forged_keychain_item_with_a_made_up_time_asks_for_sign_in() {
    for access in [None, Some("x.y.z".to_string()), Some(String::new())] {
        let (g, store) = offline_gate(now(), access.clone());
        assert_eq!(g, Gate::NeedSignIn(NeedReason::NotSignedIn), "{access:?}");
        if access.is_some() {
            assert_eq!(store.load().unwrap(), None, "the forged item was removed");
        }
    }
}

#[test]
fn the_keychain_items_own_time_is_never_trusted() {
    // The item says "checked a minute ago", the token says 40 days.
    let (g, _) = offline_gate(now(), Some(token(&signing_key(), ago(40), office())));
    assert_eq!(g, Gate::NeedSignIn(NeedReason::OfflineTooLong));
    // The item says 100 days ago, the token says yesterday.
    let (g, _) = offline_gate(now() - TimeDelta::days(100), Some(token(&signing_key(), ago(1), office())));
    assert!(matches!(g, Gate::Allow(_)), "{g:?}");
}

#[test]
fn a_token_signed_by_another_key_asks_for_sign_in() {
    let (g, store) = offline_gate(now(), Some(token(&other_key(), ago(1), office())));
    assert_eq!(g, Gate::NeedSignIn(NeedReason::NotSignedIn));
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn an_unknown_key_id_asks_to_connect_once() {
    let header = json!({ "alg": "ES256", "typ": "JWT", "kid": "rotated-key" });
    let (g, store) = offline_gate(now(), Some(token_with(&signing_key(), header, claims(ago(1), office()))));
    assert_eq!(g, Gate::NeedSignIn(NeedReason::KeysChanged));
    assert!(store.load().unwrap().is_some(), "kept: a connection will renew it");
}

#[test]
fn only_es256_tokens_for_this_project_count() {
    let cases = [
        token_with(&signing_key(), json!({ "alg": "none", "kid": KID }), claims(ago(1), office())),
        token_with(&signing_key(), json!({ "alg": "HS256", "kid": KID }), claims(ago(1), office())),
        token_with(
            &signing_key(),
            json!({ "alg": "ES256", "kid": KID }),
            json!({ "iss": "https://other.test/auth/v1", "aud": "authenticated", "sub": "u", "iat": ago(1), "app_metadata": office() }),
        ),
        token_with(
            &signing_key(),
            json!({ "alg": "ES256", "kid": KID }),
            json!({ "iss": "https://supabase.test/auth/v1", "aud": "anon", "sub": "u", "iat": ago(1), "app_metadata": office() }),
        ),
        token_with(
            &signing_key(),
            json!({ "alg": "ES256", "kid": KID }),
            json!({ "iss": "https://supabase.test/auth/v1", "aud": "authenticated", "sub": "u", "app_metadata": office() }),
        ),
    ];
    for t in cases {
        let (g, _) = offline_gate(now(), Some(t.clone()));
        assert_eq!(g, Gate::NeedSignIn(NeedReason::NotSignedIn), "{t}");
    }
}

#[test]
fn field_crew_and_workspace_less_tokens_are_refused_offline() {
    let (g, store) = offline_gate(now(), Some(token(&signing_key(), ago(1), json!({ "tenant_id": "t-1", "role": "field" }))));
    assert_eq!(g, Gate::Blocked(BlockReason::FieldCrew));
    assert_eq!(store.load().unwrap(), None);
    let (g, _) = offline_gate(now(), Some(token(&signing_key(), ago(1), json!({ "role": "owner" }))));
    assert_eq!(g, Gate::Blocked(BlockReason::NoWorkspace));
    let (g, _) = offline_gate(now(), Some(token(&signing_key(), ago(1), json!({ "tenant_id": "t-1", "role": "customer" }))));
    assert!(matches!(g, Gate::Blocked(BlockReason::NotAllowed(_))), "{g:?}");
}

#[test]
fn the_allowance_is_counted_from_the_tokens_issue_time() {
    let at = |seconds: i64| offline_gate(now(), Some(token(&signing_key(), (now() - TimeDelta::seconds(seconds)).timestamp(), office()))).0;
    assert!(matches!(at(30 * 86_400), Gate::Allow(_)), "exactly 30 days still opens");
    assert_eq!(at(30 * 86_400 + 1), Gate::NeedSignIn(NeedReason::OfflineTooLong));
    assert_eq!(at(-3600), Gate::NeedSignIn(NeedReason::ClockMovedBack), "a clock earlier than the token's issue time");
}

#[test]
fn the_baked_keys_of_both_stages_are_usable() {
    for stage in ["dev", "prod"] {
        let text = std::fs::read_to_string(format!("{}/../../deploy/envs/{stage}.env", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let jwks = text.lines().find_map(|l| l.strip_prefix("CRANEYE_SUPABASE_JWKS=")).unwrap();
        assert!(!cadcraft_account::offline::Keys::parse(jwks).is_empty(), "{stage}: no ES256 key");
    }
    assert!(!cadcraft_account::offline::Keys::parse(&jwks_for(&signing_key(), KID)).is_empty());
}
