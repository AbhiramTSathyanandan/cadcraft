//! The one door to the network, as a trait so the clients run against a fake in tests.

use std::time::Duration;

use crate::secret::Secret;

/// The most of a response body that is read. Anything longer is treated as no answer.
pub const MAX_BODY: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// A request. Header values and the body are [`Secret`]s, so a `Debug` of a request never shows a
/// token or a password.
#[derive(Debug)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, Secret)>,
    pub body: Option<Secret>,
}

/// A response with its body (at most [`MAX_BODY`] bytes).
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("no connection: {0}")]
    Unreachable(String),
}

pub trait Http: Send + Sync {
    fn send(&self, req: Request) -> Result<Response, NetError>;
}

/// The real transport: https only, no redirects (a 307/308 would resend a password body; none of
/// these endpoints redirect), the operating system checks each certificate chain, every request
/// is over within 15 seconds, and an HTTP error status is an answer, not an error.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl Default for UreqHttp {
    fn default() -> Self {
        UreqHttp::new()
    }
}

impl UreqHttp {
    pub fn new() -> UreqHttp {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .user_agent(concat!("CraneyeCAD/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        UreqHttp { agent }
    }
}

/// The URL without its query, for a log line.
fn path_for_log(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default()
}

impl Http for UreqHttp {
    fn send(&self, req: Request) -> Result<Response, NetError> {
        let unreachable = |e: ureq::Error| NetError::Unreachable(e.to_string());
        let answer = match req.method {
            Method::Get => {
                let mut builder = self.agent.get(&req.url);
                for (name, value) in &req.headers {
                    builder = builder.header(name.as_str(), value.expose());
                }
                builder.call()
            }
            Method::Post => {
                let mut builder = self.agent.post(&req.url);
                for (name, value) in &req.headers {
                    builder = builder.header(name.as_str(), value.expose());
                }
                match &req.body {
                    Some(body) => builder.send(body.expose()),
                    None => builder.send_empty(),
                }
            }
        };
        let mut answer = answer.map_err(unreachable)?;
        let status = answer.status().as_u16();
        log::debug!("{:?} {} -> {status}", req.method, path_for_log(&req.url));
        let body = answer.body_mut().with_config().limit(MAX_BODY).read_to_string().map_err(unreachable)?;
        Ok(Response { status, body })
    }
}

/// The crates that carry tokens or passwords: HTTP and TLS (they hex-dump raw request and response
/// bytes at trace level) and the keychain stores (they handle the stored session).
const QUIET: [&str; 10] = [
    "ureq",
    "rustls",
    "webpki",
    "http",
    "keyring",
    "apple_native_keyring_store",
    "windows_native_keyring_store",
    "security_framework",
    "zbus",
    "secret_service",
];

/// Whether a log record may be kept: records of the crates in [`QUIET`] below Info are dropped.
/// Any logger in a process that signs in must apply this (the app's does, in `logging.rs`).
pub fn log_allowed(target: &str, level: log::Level) -> bool {
    let quiet = QUIET.iter().any(|t| target.strip_prefix(t).is_some_and(|rest| rest.is_empty() || rest.starts_with('_') || rest.starts_with("::")));
    !quiet || level <= log::Level::Info
}

/// Statuses that mean "the server could not answer now": a gateway or overload error is never
/// taken as a verdict on the account.
pub(crate) fn is_unavailable(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504 | 520..=524 | 530)
}
