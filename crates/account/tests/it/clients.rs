//! The Supabase and whoami clients against a scripted transport.

use cadcraft_account::api::whoami;
use cadcraft_account::supabase::{logout, password_grant, refresh};
use cadcraft_account::{ApiError, AuthError, Method, Secret};
use serde_json::Value;

use crate::fake::{FakeHttp, api_error, cfg, offline, reply, tokens_body, whoami_body};

#[test]
fn password_grant_posts_email_and_password_with_apikey() {
    let http = FakeHttp::new(vec![reply(200, &tokens_body("at", "rt"))]);
    let t = password_grant(&http, &cfg(), "a@b.test", &Secret::new("pw".into())).unwrap();
    assert_eq!(t.user_id, "u-1");
    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let (method, url, headers, body) = &sent[0];
    assert_eq!(*method, Method::Post);
    assert_eq!(url, "https://supabase.test/auth/v1/token?grant_type=password");
    assert!(headers.iter().any(|h| h == "apikey") && headers.iter().any(|h| h == "Content-Type"), "{headers:?}");
    let body: Value = serde_json::from_str(body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "a@b.test");
    assert_eq!(body["password"], "pw");
}

#[test]
fn wrong_password_is_a_rejection_with_the_server_message() {
    for answer in [
        r#"{"code":400,"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#,
        r#"{"error":"invalid_grant","error_description":"Invalid login credentials"}"#,
    ] {
        let http = FakeHttp::new(vec![reply(400, answer)]);
        match password_grant(&http, &cfg(), "a@b.test", &Secret::new("wrong".into())) {
            Err(AuthError::Rejected { message, .. }) => assert!(message.contains("Invalid login credentials"), "{message}"),
            other => panic!("{answer}: {other:?}"),
        }
    }
}

#[test]
fn refresh_rotates_the_refresh_token() {
    let http = FakeHttp::new(vec![reply(200, &tokens_body("at2", "r2"))]);
    let t = refresh(&http, &cfg(), &Secret::new("r1".into())).unwrap();
    assert_eq!(t.refresh.expose(), "r2");
    let sent = http.sent();
    assert_eq!(sent[0].1, "https://supabase.test/auth/v1/token?grant_type=refresh_token");
    assert!(sent[0].3.as_deref().unwrap().contains("r1"));
}

#[test]
fn gateway_errors_and_transport_failures_are_unreachable() {
    let answers = || [429, 500, 502, 503, 504, 520, 530].map(|s| reply(s, "<html>busy</html>")).into_iter().chain([offline()]);
    for answer in answers() {
        let http = FakeHttp::new(vec![answer]);
        assert_eq!(refresh(&http, &cfg(), &Secret::new("r".into())).err(), Some(AuthError::Unreachable));
    }
    for answer in answers() {
        let http = FakeHttp::new(vec![answer]);
        assert_eq!(whoami(&http, &cfg(), &Secret::new("a".into())).err(), Some(ApiError::Unreachable));
    }
}

#[test]
fn whoami_parses_user_and_tenant() {
    let http = FakeHttp::new(vec![reply(200, &whoami_body())]);
    let who = whoami(&http, &cfg(), &Secret::new("at".into())).unwrap();
    assert_eq!(who.email, "a@b.test");
    assert_eq!(who.tenant_name, "Acme Lifting");
    assert_eq!(who.role, "operations");
    assert_eq!(who.plan, None);
    let sent = http.sent();
    assert_eq!((sent[0].0, sent[0].1.as_str()), (Method::Get, "https://api.test/v1/auth/whoami"));
    assert_eq!(http.header("Authorization").as_deref(), Some("Bearer at"));
}

#[test]
fn whoami_maps_error_codes() {
    let ask = |status, body: &str| whoami(&FakeHttp::new(vec![reply(status, body)]), &cfg(), &Secret::new("at".into())).err();
    assert_eq!(
        ask(401, &api_error("session_revoked", "Your session was ended.")),
        Some(ApiError::Unauthenticated { code: "session_revoked".into() })
    );
    assert!(matches!(ask(401, &api_error("unauthenticated", "Your session has expired.")), Some(ApiError::Unauthenticated { .. })));
    let suspended = "Your access to this workspace is suspended. Contact the workspace owner.";
    assert_eq!(ask(403, &api_error("member_suspended", suspended)), Some(ApiError::Suspended { message: suspended.into() }));
    let no_workspace = "No active workspace on this account. Sign in again.";
    assert_eq!(ask(403, &api_error("forbidden", no_workspace)), Some(ApiError::Forbidden { message: no_workspace.into() }));
    assert!(matches!(ask(200, r#"{"user":null,"tenant":null,"role":null,"flags":{}}"#), Some(ApiError::Forbidden { .. })));
}

#[test]
fn only_400_and_401_from_the_token_endpoint_are_refusals() {
    // A proxy's block page, a missing route or an HTML 200 says nothing about the session.
    for (status, body) in [(403, "<html>blocked by policy</html>"), (404, "not found"), (200, "<html>portal</html>"), (200, "{}")] {
        let http = FakeHttp::new(vec![reply(status, body), reply(status, body)]);
        assert_eq!(refresh(&http, &cfg(), &Secret::new("r".into())).err(), Some(AuthError::Unreachable), "{status} {body}");
        assert_eq!(password_grant(&http, &cfg(), "a@b.test", &Secret::new("pw".into())).err(), Some(AuthError::Unreachable), "{status} {body}");
    }
    for status in [400, 401] {
        let http = FakeHttp::new(vec![reply(status, r#"{"error":"invalid_grant","error_description":"Refresh Token Not Found"}"#)]);
        assert!(matches!(refresh(&http, &cfg(), &Secret::new("r".into())), Err(AuthError::Rejected { .. })), "{status}");
    }
}

#[test]
fn hostile_bodies_never_panic() {
    let big = format!("\"{}\"", "a".repeat(2 << 20));
    let bodies = ["", "<html>502</html>", "{", "null", "[]", "{\"error\":42}", "{\"access_token\":7}", big.as_str()];
    for body in bodies {
        for status in [200, 400, 403] {
            let http = FakeHttp::new(vec![reply(status, body), reply(status, body), reply(status, body), reply(status, body)]);
            let secret = Secret::new("x".into());
            let _ = password_grant(&http, &cfg(), "a@b.test", &secret);
            let _ = refresh(&http, &cfg(), &secret);
            let _ = whoami(&http, &cfg(), &secret);
            logout(&http, &cfg(), &secret);
        }
    }
}

/// A local server that answers one request with 200 and a token body, over plain HTTP.
fn plain_http_server() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = tokens_body("at", "rt");
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    format!("http://{addr}/auth/v1/token?grant_type=password")
}

#[test]
fn the_real_transport_never_speaks_plain_http() {
    use cadcraft_account::{Http, Request, UreqHttp};
    let req = Request { method: Method::Post, url: plain_http_server(), headers: Vec::new(), body: Some(Secret::new("{}".into())) };
    assert!(UreqHttp::new().send(req).is_err(), "a password or token could go out unencrypted");
}
