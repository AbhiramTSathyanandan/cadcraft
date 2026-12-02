//! Tokens and passwords never reach a log line or a `Debug` print, and the crate cannot reach
//! eframe's preference storage.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, OnceLock};

use cadcraft_account::store::{MemoryStore, TokenStore};
use cadcraft_account::{Deps, Gate, Http, Method, Request, Secret, UreqHttp, gate, sign_in_password, sign_out};
use chrono::{DateTime, TimeDelta, Utc};

use crate::fake::{FakeHttp, cfg, offline, reply, tokens_body, whoami_body};

const ACCESS: &str = "AT-SECRET-123";
const REFRESH: &str = "RT-SECRET-456";
const PASSWORD: &str = "PW-SECRET-789";

struct Capture(Mutex<Vec<String>>);

impl log::Log for Capture {
    /// Everything, at every level, except what `log_allowed` drops (as the app's logger does).
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        cadcraft_account::log_allowed(m.target(), m.level())
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            self.0.lock().unwrap().push(format!("{} {}", record.target(), record.args()));
        }
    }
    fn flush(&self) {}
}

fn captured() -> &'static Capture {
    static CAPTURE: OnceLock<&'static Capture> = OnceLock::new();
    CAPTURE.get_or_init(|| {
        let capture: &'static Capture = Box::leak(Box::new(Capture(Mutex::new(Vec::new()))));
        let _ = log::set_logger(capture);
        log::set_max_level(log::LevelFilter::Trace);
        capture
    })
}

fn assert_clean(what: &str, text: &str) {
    for secret in [ACCESS, REFRESH, PASSWORD] {
        assert!(!text.contains(secret), "{what} shows {secret}: {text}");
    }
}

/// One HTTP/1.1 answer from a local socket, carrying a token body.
fn local_stub() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = tokens_body(ACCESS, REFRESH);
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    format!("http://{addr}/auth/v1/token?grant_type=password")
}

#[test]
fn tokens_never_written_to_prefs_or_logs() {
    let capture = captured();
    let now = DateTime::parse_from_rfc3339("2026-12-01T10:00:00Z").unwrap().with_timezone(&Utc);
    let store = Arc::new(MemoryStore::new());
    let answers = vec![
        reply(200, &tokens_body(ACCESS, REFRESH)), // password
        reply(200, &whoami_body()),
        reply(200, &tokens_body(ACCESS, REFRESH)), // gate, online
        reply(200, &whoami_body()),
        offline(), // gate, offline
        reply(204, ""), // sign-out
        reply(204, ""),
    ];
    let deps = Deps { cfg: cfg(), http: Arc::new(FakeHttp::new(answers)), store: store.clone() };
    let account = sign_in_password(now, &deps, "a@b.test", &Secret::new(PASSWORD.into())).unwrap();
    let online = gate(now, &deps);
    let offline_gate = gate(now + TimeDelta::hours(1), &deps);
    let saved = store.load().unwrap().unwrap();
    for (what, text) in [
        ("Account", format!("{account:?}")),
        ("Gate", format!("{online:?} {offline_gate:?}")),
        ("Saved", format!("{saved:?}")),
    ] {
        assert_clean(what, &text);
    }
    let Gate::Allow(signed_in) = online else { panic!("{online:?}") };
    sign_out(&deps, Some(&signed_in));

    // The real transport, against a local socket.
    let req = Request {
        method: Method::Post,
        url: local_stub(),
        headers: vec![("Authorization".into(), Secret::new(format!("Bearer {ACCESS}")))],
        body: Some(Secret::new(format!(r#"{{"email":"a@b.test","password":"{PASSWORD}"}}"#))),
    };
    assert_clean("Request", &format!("{req:?}"));
    let res = UreqHttp::new().send(req).unwrap();
    assert_eq!(res.status, 200);

    let lines = capture.0.lock().unwrap().join("\n");
    // The transport's trace hex dump is what `log_allowed` keeps out.
    assert!(!cadcraft_account::log_allowed("ureq_proto::util", log::Level::Trace));
    assert!(lines.contains("/auth/v1/token"), "the transport logged its request line: {lines}");
    assert_clean("the log", &lines);

    // No eframe: the crate cannot write to the app's preference storage.
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    let deps_section = manifest.split("[dependencies]").nth(1).unwrap_or_default();
    assert!(!deps_section.contains("eframe") && !deps_section.contains("egui"), "the account crate depends on the UI");
}
