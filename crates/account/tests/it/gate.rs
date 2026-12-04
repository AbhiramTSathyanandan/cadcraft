//! The sign-in gate, one test per branch, with a scripted transport and a fixed clock.

use std::sync::Arc;

use cadcraft_account::store::{MemoryStore, Saved, TokenStore, decode, encode};
use cadcraft_account::{BlockReason, Deps, Gate, Method, NeedReason, Secret, SignInError, gate, sign_in_password, sign_out};
use chrono::{DateTime, TimeDelta, Utc};

use crate::fake::{FakeHttp, api_error, cfg, office, offline, reply, signing_key, token, tokens_body, whoami_body};

fn t0() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-01T10:00:00Z").unwrap().with_timezone(&Utc)
}

/// A session last checked online at `verified_at`: its access token was issued then.
fn saved(verified_at: DateTime<Utc>) -> Saved {
    Saved {
        refresh: Secret::new("r1".into()),
        user_id: "u-1".into(),
        email: "a@b.test".into(),
        tenant_name: "Acme Lifting".into(),
        verified_at,
        access: Some(Secret::new(token(&signing_key(), verified_at.timestamp(), office()))),
    }
}

/// A store holding `session` (or nothing), and the deps over `answers`.
fn setup(
    session: Option<Saved>,
    answers: Vec<Result<cadcraft_account::Response, cadcraft_account::NetError>>,
) -> (Deps, Arc<FakeHttp>, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::new());
    if let Some(s) = session {
        store.save(&s).unwrap();
    }
    let http = Arc::new(FakeHttp::new(answers));
    (Deps { cfg: cfg(), http: http.clone(), store: store.clone() }, http, store)
}

/// Supabase's answer to a refresh: a new refresh token and an access token issued at `t0`.
fn ok_refresh(refresh: &str) -> Result<cadcraft_account::Response, cadcraft_account::NetError> {
    reply(200, &tokens_body(&token(&signing_key(), t0().timestamp(), office()), refresh))
}

#[test]
fn online_ok_allows_and_records_verification() {
    let now = t0();
    let (deps, _, store) = setup(Some(saved(now - TimeDelta::days(3))), vec![ok_refresh("r2"), reply(200, &whoami_body())]);
    match gate(now, &deps) {
        Gate::Allow(a) => assert!(a.online && a.offline_days_left.is_none() && a.access().is_some(), "{a:?}"),
        other => panic!("{other:?}"),
    }
    let kept = store.load().unwrap().unwrap();
    assert_eq!(kept.verified_at, now);
    assert_eq!(kept.refresh.expose(), "r2");
}

#[test]
fn revoked_refresh_token_asks_for_sign_in() {
    let refused = r#"{"code":400,"error_code":"refresh_token_not_found","msg":"Invalid Refresh Token: Refresh Token Not Found"}"#;
    let (deps, http, store) = setup(Some(saved(t0())), vec![reply(400, refused)]);
    assert_eq!(gate(t0(), &deps), Gate::NeedSignIn(NeedReason::Revoked));
    assert_eq!(store.load().unwrap(), None);
    assert!(http.sent().iter().all(|s| !s.1.contains("/v1/auth/whoami")), "no whoami after a refused refresh");
}

#[test]
fn session_revoked_on_whoami_asks_for_sign_in() {
    let (deps, _, store) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(401, &api_error("session_revoked", "Signed out everywhere."))]);
    assert_eq!(gate(t0(), &deps), Gate::NeedSignIn(NeedReason::Revoked));
    assert_eq!(store.load().unwrap(), None);
}

fn suspended() -> String {
    api_error("member_suspended", "Your access to this workspace is suspended. Contact the workspace owner.")
}

#[test]
fn member_suspended_blocks_with_message() {
    let (deps, _, store) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(403, &suspended())]);
    match gate(t0(), &deps) {
        Gate::Blocked(BlockReason::MemberSuspended(m)) => assert!(m.contains("suspended"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn suspended_member_cannot_reopen_offline_afterwards() {
    let (deps, _, _) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(403, &suspended())]);
    assert!(matches!(gate(t0(), &deps), Gate::Blocked(_)));
    // The next launch has no network at all.
    assert_eq!(gate(t0() + TimeDelta::hours(1), &deps), Gate::NeedSignIn(NeedReason::NotSignedIn));
}

#[test]
fn refused_accounts_are_blocked_with_the_reason() {
    let cases = [
        (api_error("forbidden", "No active workspace on this account. Sign in again."), BlockReason::NoWorkspace),
        (api_error("forbidden", "Field accounts can only use the field app API."), BlockReason::FieldCrew),
        (api_error("forbidden", "Removed from this workspace."), BlockReason::NotAllowed("Removed from this workspace.".into())),
    ];
    for (body, reason) in cases {
        let (deps, _, store) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(403, &body)]);
        assert_eq!(gate(t0(), &deps), Gate::Blocked(reason));
        assert_eq!(store.load().unwrap(), None);
    }
    let (deps, _, _) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(200, r#"{"user":{"id":"u"},"tenant":null}"#)]);
    assert_eq!(gate(t0(), &deps), Gate::Blocked(BlockReason::NoWorkspace));
}

#[test]
fn offline_within_30_days_allows() {
    let now = t0();
    let (deps, _, _) = setup(Some(saved(now - TimeDelta::days(29))), vec![offline()]);
    match gate(now, &deps) {
        Gate::Allow(a) => {
            assert!(!a.online);
            assert_eq!(a.offline_days_left, Some(1));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn offline_past_30_days_asks_for_sign_in() {
    let now = t0();
    let (deps, _, _) = setup(Some(saved(now - TimeDelta::days(30))), vec![offline()]);
    assert!(matches!(gate(now, &deps), Gate::Allow(_)), "exactly 30 days still opens");
    let (deps, _, store) = setup(Some(saved(now - TimeDelta::days(30) - TimeDelta::seconds(1))), vec![offline()]);
    assert_eq!(gate(now, &deps), Gate::NeedSignIn(NeedReason::OfflineTooLong));
    assert!(store.load().unwrap().is_some(), "the session is kept for when the network is back");
}

#[test]
fn clock_moved_back_asks_for_sign_in() {
    let now = t0();
    let (deps, _, store) = setup(Some(saved(now + TimeDelta::hours(1))), vec![offline()]);
    assert_eq!(gate(now, &deps), Gate::NeedSignIn(NeedReason::ClockMovedBack));
    assert!(store.load().unwrap().is_some());
}

#[test]
fn server_error_counts_as_offline() {
    let now = t0();
    let (deps, _, _) = setup(Some(saved(now - TimeDelta::days(1))), vec![ok_refresh("r2"), reply(503, "<html>503</html>")]);
    assert!(matches!(gate(now, &deps), Gate::Allow(a) if !a.online));
    let (deps, _, _) = setup(Some(saved(now - TimeDelta::days(1))), vec![reply(500, "")]);
    assert!(matches!(gate(now, &deps), Gate::Allow(a) if !a.online));
}

#[test]
fn no_network_on_first_launch_asks_to_connect() {
    let (deps, _, store) = setup(None, vec![offline(), offline()]);
    assert_eq!(gate(t0(), &deps), Gate::NeedSignIn(NeedReason::NotSignedIn));
    assert_eq!(sign_in_password(t0(), &deps, "a@b.test", &Secret::new("pw".into())), Err(SignInError::NoNetwork));
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn password_sign_in_saves_the_session() {
    let (deps, _, _) = setup(None, vec![ok_refresh("r1"), reply(200, &whoami_body()), ok_refresh("r2"), reply(200, &whoami_body())]);
    let account = sign_in_password(t0(), &deps, "a@b.test", &Secret::new("pw".into())).unwrap();
    assert_eq!(account.tenant_name, "Acme Lifting");
    assert!(matches!(gate(t0() + TimeDelta::hours(2), &deps), Gate::Allow(a) if a.online));
}

#[test]
fn wrong_password_saves_nothing() {
    let refused = r#"{"code":400,"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#;
    let (deps, _, store) = setup(None, vec![reply(400, refused)]);
    assert_eq!(sign_in_password(t0(), &deps, "a@b.test", &Secret::new("no".into())), Err(SignInError::Rejected("Invalid login credentials".into())));
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn keychain_unavailable_asks_for_sign_in_without_crashing() {
    let deps = Deps {
        cfg: cfg(),
        http: Arc::new(FakeHttp::new(vec![ok_refresh("r1"), reply(200, &whoami_body())])),
        store: Arc::new(MemoryStore::unavailable()),
    };
    assert!(matches!(gate(t0(), &deps), Gate::NeedSignIn(NeedReason::KeychainUnavailable(_))));
    assert!(matches!(sign_in_password(t0(), &deps, "a@b.test", &Secret::new("pw".into())), Err(SignInError::Keychain(_))));
}

#[test]
fn refreshed_token_is_saved_before_whoami() {
    let now = t0();
    let (deps, _, store) = setup(Some(saved(now - TimeDelta::days(1))), vec![ok_refresh("r2"), offline()]);
    assert!(matches!(gate(now, &deps), Gate::Allow(a) if !a.online));
    assert_eq!(store.load().unwrap().unwrap().refresh.expose(), "r2", "the rotated token was lost");
}

#[test]
fn blocking_only_the_craneye_api_does_not_renew_the_offline_allowance() {
    // The last whoami answer was 29 days ago. Supabase still refreshes, but the Craneye API is
    // blocked, so the account is never checked: the old token's issue time keeps counting.
    let now = t0();
    let refreshed_at = |at: DateTime<Utc>, refresh: &str| reply(200, &tokens_body(&token(&signing_key(), at.timestamp(), office()), refresh));
    let (deps, _, store) = setup(
        Some(saved(now - TimeDelta::days(29))),
        vec![refreshed_at(now, "r2"), offline(), refreshed_at(now + TimeDelta::days(2), "r3"), offline()],
    );
    match gate(now, &deps) {
        Gate::Allow(a) => assert_eq!((a.online, a.offline_days_left), (false, Some(1)), "judged on the 29-day-old token"),
        other => panic!("{other:?}"),
    }
    assert_eq!(store.load().unwrap().unwrap().refresh.expose(), "r2", "the rotated refresh token is kept");
    assert_eq!(gate(now + TimeDelta::days(2), &deps), Gate::NeedSignIn(NeedReason::OfflineTooLong));
}

#[test]
fn a_new_access_token_is_kept_only_after_whoami_accepts_the_account() {
    let now = t0();
    let (deps, _, store) = setup(Some(saved(now - TimeDelta::days(10))), vec![ok_refresh("r2"), reply(200, &whoami_body())]);
    assert!(matches!(gate(now, &deps), Gate::Allow(a) if a.online));
    // Offline now, the allowance counts from this online check.
    let deps = Deps { http: Arc::new(FakeHttp::new(vec![offline()])), ..deps };
    match gate(now + TimeDelta::days(25), &deps) {
        Gate::Allow(a) => assert_eq!(a.offline_days_left, Some(5)),
        other => panic!("{other:?}"),
    }
    assert!(store.load().unwrap().is_some());
}

#[test]
fn sign_out_clears_the_store_and_tells_the_server() {
    let (deps, http, store) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(200, &whoami_body()), reply(204, ""), reply(204, "")]);
    let Gate::Allow(account) = gate(t0(), &deps) else { panic!("signed in") };
    sign_out(&deps, Some(&account));
    assert_eq!(store.load().unwrap(), None);
    let posts: Vec<String> = http.sent().into_iter().filter(|s| s.0 == Method::Post).map(|s| s.1).collect();
    assert!(posts.iter().any(|u| u == "https://api.test/v1/auth/logout"), "{posts:?}");
    assert!(posts.iter().any(|u| u == "https://supabase.test/auth/v1/logout?scope=local"), "{posts:?}");
    // Offline, it still clears.
    let (deps, _, store) = setup(Some(saved(t0())), vec![ok_refresh("r2"), reply(200, &whoami_body())]);
    let Gate::Allow(account) = gate(t0(), &deps) else { panic!("signed in") };
    sign_out(&deps, Some(&account));
    assert_eq!(store.load().unwrap(), None);
}

#[test]
fn saved_session_fits_windows_credential_limit() {
    let s = Saved {
        refresh: Secret::new("r".repeat(200)),
        user_id: "0b5f8c1e-0000-4000-8000-000000000000".into(),
        email: format!("{}@b.test", "e".repeat(247)),
        tenant_name: "T".repeat(500),
        verified_at: t0(),
        access: None,
    };
    let text = encode(&s);
    assert!(text.len() < 2560, "{} bytes", text.len());
    let back = decode(&text).unwrap();
    assert_eq!(
        (back.refresh.clone(), back.user_id.clone(), back.email.clone(), back.verified_at),
        (s.refresh.clone(), s.user_id.clone(), s.email.clone(), s.verified_at)
    );
    assert!(back.tenant_name.len() < s.tenant_name.len() && s.tenant_name.starts_with(&back.tenant_name));
}

#[test]
fn a_damaged_stored_session_counts_as_signed_out() {
    let store = MemoryStore::new();
    store.put_raw("{\"v\":7}");
    assert_eq!(store.load().unwrap(), None);
    store.put_raw(&encode(&saved(t0())).replace("2026-12-01", "not a date"));
    assert_eq!(store.load().unwrap(), None);
}

/// The real login keychain on this computer. Run by hand:
/// `cargo test -p cadcraft-account -- --ignored keychain_round_trip_on_this_machine`.
#[test]
#[ignore = "touches the login keychain; run by hand"]
fn keychain_round_trip_on_this_machine() {
    let k = cadcraft_account::Keychain::with_user(cadcraft_account::Stage::Dev, "session-test");
    k.save(&saved(t0())).unwrap();
    assert_eq!(k.load().unwrap(), Some(saved(t0())));
    k.clear().unwrap();
    assert_eq!(k.load().unwrap(), None);
}

#[test]
fn account_role_is_reported() {
    // Online: the role whoami answered.
    let (deps, _, _) = setup(Some(saved(t0() - TimeDelta::days(1))), vec![ok_refresh("r2"), reply(200, &whoami_body())]);
    assert!(matches!(gate(t0(), &deps), Gate::Allow(a) if a.role == "operations"));
    // Offline: the role in the signed access token.
    let (deps, _, _) = setup(Some(saved(t0() - TimeDelta::days(1))), vec![ok_refresh("r2"), offline()]);
    assert!(matches!(gate(t0(), &deps), Gate::Allow(a) if !a.online && a.role == "operations"));
    // Signing in reports it too.
    let (deps, _, _) = setup(None, vec![ok_refresh("r1"), reply(200, &whoami_body())]);
    assert_eq!(sign_in_password(t0(), &deps, "a@b.test", &Secret::new("pw".into())).unwrap().role, "operations");
}
