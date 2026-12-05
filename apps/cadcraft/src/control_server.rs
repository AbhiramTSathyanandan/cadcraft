//! Loopback JSON-lines control server: one request per line, one reply per line.
//! This is the transport the MCP server (`cadcraft-cli mcp --connect`) wraps.
//!
//! The server only reads requests: a line that is not a JSON object with a string `method` (an
//! HTTP request line, a stray `nc`, binary data) gets one error reply and the connection is
//! closed, so nothing sent after it runs. Every resource a client can hold is bounded
//! ([`Limits`]): simultaneous connections, request line length (shorter until a request on the
//! connection has carried the token), queued requests, and how long a socket may sit idle or
//! blocked on a write.

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cadcraft_ui_egui::{ControlRequest, Source};
use serde_json::{Value, json};

/// Resource bounds for the control server.
#[derive(Clone, Copy, Debug)]
struct Limits {
    /// Connections served at once; more get an error line and are closed.
    max_clients: usize,
    /// Longest request line in bytes (newline excluded); a longer one closes the connection.
    max_line: usize,
    /// Longest request line until a request on the connection has carried the right token; a
    /// longer one closes the connection (#1925).
    preauth_line: usize,
    /// Request-line bytes buffered at once across all connections; a request that would pass it
    /// is refused with an error reply.
    total_bytes: usize,
    /// Requests waiting for the app at once; more are answered `busy`.
    queue: usize,
    /// How long a connection may go without sending a byte before it is closed.
    idle_timeout: Duration,
    /// How long a reply write may block before the connection is closed.
    write_timeout: Duration,
    /// How long a request waits for the app's answer.
    reply_timeout: Duration,
    // craneye: how long a connection may be silent before its first request with the token, and how
    // many may be in that state at once: a program that cannot authenticate must not be able to hold
    // the agent's slots (the agent server uses 10 s and 6; the person's own server keeps its limits).
    preauth_idle: Duration,
    /// The most a connection may take, from accept, to send its first request with the token: an
    /// absolute deadline (a peer that sends a byte now and then is not "idle"), enforced by a watchdog.
    preauth_total: Duration,
    max_unauth: usize,
    // craneye: who the requests of this server are from: the person's own tools (the default) or a
    // coding agent, whose requests the app holds to its agent policy.
    source: Source,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_clients: 16,
            // Generous, so requests that carry whole drawings or images as base64 still fit.
            max_line: 256 * 1024 * 1024,
            preauth_line: cadcraft_mcp::control_token::MAX_UNAUTHENTICATED_LINE,
            // Room for one maximal request plus smaller ones, not `max_clients` maximal ones.
            total_bytes: 512 * 1024 * 1024,
            queue: 64,
            idle_timeout: Duration::from_secs(600),
            write_timeout: Duration::from_secs(30),
            reply_timeout: Duration::from_secs(60),
            preauth_idle: Duration::from_secs(600),
            preauth_total: Duration::from_secs(600),
            max_unauth: 16,
            source: Source::Local,
        }
    }
}

/// Start the loopback server with a fresh session token and a bounded request queue.
/// Binding or token-issuance failure returns a disconnected receiver.
pub fn start(port: u16, ctx: egui::Context) -> Receiver<ControlRequest> {
    start_as(port, ctx, Source::Local)
}

// craneye: the same server for any source: a server made for a coding agent passes
// `Source::Agent`, and every request it queues is the agent's.
fn start_as(port: u16, ctx: egui::Context, source: Source) -> Receiver<ControlRequest> {
    match listen(port, ctx, source, None) {
        Ok((_, requests)) => requests,
        Err(e) => {
            log::error!("control server not started: {e}");
            sync_channel::<ControlRequest>(0).1
        }
    }
}

/// A running control server that can be stopped (craneye: the coding-agent server comes and goes
/// with its switch; the person's own `--control` server never stops).
pub struct Started {
    /// The port it listens on (`127.0.0.1` only): the bound one when asked for port 0.
    pub port: u16,
    /// The address it is bound to: always loopback.
    pub addr: SocketAddr,
    stop: Arc<Stop>,
}

impl Started {
    /// How many clients are connected now.
    pub fn clients(&self) -> usize {
        self.stop.conns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).len()
    }

    /// Stop accepting, close every connected client, and drop the request queue's sender.
    pub fn stop(&self) {
        self.stop.trigger();
    }
}

/// What stopping a server needs: a flag the accept loop reads, the connections to close, and the
/// address to touch so a blocked accept wakes up.
struct Stop {
    stopped: AtomicBool,
    conns: Mutex<Vec<(u64, TcpStream)>>,
    next: AtomicUsize,
    wake: Option<SocketAddr>,
}

impl Stop {
    fn new(wake: Option<SocketAddr>) -> Arc<Self> {
        Arc::new(Self { stopped: AtomicBool::new(false), conns: Mutex::new(Vec::new()), next: AtomicUsize::new(0), wake })
    }
    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
    fn trigger(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let conns = std::mem::take(&mut *self.conns.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        for (_, c) in conns {
            let _ = c.shutdown(std::net::Shutdown::Both);
        }
        if let Some(addr) = self.wake {
            let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(500));
        }
    }
    /// Remember `stream` so a stop can close it; the id is given back to [`Stop::forget`].
    fn track(&self, stream: &TcpStream) -> Option<u64> {
        let id = self.next.fetch_add(1, Ordering::SeqCst) as u64;
        let clone = stream.try_clone().ok()?;
        self.conns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, clone));
        Some(id)
    }
    fn forget(&self, id: u64) {
        self.conns.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(i, _)| *i != id);
    }
}

/// Bind `127.0.0.1:port` (0 picks a free port), issue a fresh token for the bound port, and serve.
///
/// With `proof` (the agent server) a peer that sends `agent.proof {nonce}` before any token gets the
/// HMAC of the nonce keyed by the token, so the launcher can tell the app from a program that merely
/// listens on the port; nothing else is answered without the token.
pub fn listen(port: u16, ctx: egui::Context, source: Source, proof: Option<ProofSpec>) -> std::io::Result<(Started, Receiver<ControlRequest>)> {
    let listener =
        TcpListener::bind(("127.0.0.1", port)).map_err(|e| std::io::Error::new(e.kind(), format!("failed to bind 127.0.0.1:{port}: {e}")))?;
    let addr = listener.local_addr()?;
    let port = addr.port();
    // Loopback TCP cannot tell local users apart, so issue an unguessable per-session
    // token in an owner-only file and require it on every request (CWE-306). A client
    // (the MCP bridge) reads it from the file, which needs the desktop user's filesystem
    // access; another local account cannot.
    let token =
        cadcraft_mcp::control_token::issue(port).map_err(|e| std::io::Error::new(e.kind(), format!("could not write the control token: {e}")))?;
    if let Ok(path) = cadcraft_mcp::control_token::token_path(port) {
        log::info!("control server listening on 127.0.0.1:{port} (token in {})", path.display());
    }
    let stop = Stop::new(Some(addr));
    let mut limits = Limits { source, ..Limits::default() };
    if matches!(source, Source::Agent) {
        limits.preauth_idle = Duration::from_secs(10);
        limits.preauth_total = Duration::from_secs(10);
        limits.max_unauth = 6;
    }
    let proof = proof.map(|p| Proof { stage: p.stage, port, instance: p.instance });
    let requests = serve_listener_with(listener, limits, ctx, Arc::new(token), Arc::clone(&stop), proof);
    Ok((Started { port, addr, stop }, requests))
}

/// What the agent server proves itself with: the stage of this build and the id of this start.
pub struct ProofSpec {
    pub stage: &'static str,
    pub instance: String,
}

/// [`ProofSpec`] with the port it is bound to.
struct Proof {
    stage: &'static str,
    port: u16,
    instance: String,
}

/// What every connection of one server shares.
struct Shared {
    token: Arc<String>,
    proof: Option<Proof>,
    budget: Budget,
    /// Connections that have not yet sent a request with the token (counted when accepted).
    unauth: AtomicUsize,
    /// Those connections, with the moment each must have authenticated by: the watchdog closes the late ones.
    watch: Mutex<Vec<(u64, Instant, TcpStream)>>,
    next_watch: AtomicU64,
}

impl Shared {
    /// Count a connection as unauthenticated and put it under the watchdog; its id.
    fn watch(&self, stream: &TcpStream, total: Duration) -> u64 {
        self.unauth.fetch_add(1, Ordering::SeqCst);
        let id = self.next_watch.fetch_add(1, Ordering::SeqCst);
        if let Ok(clone) = stream.try_clone() {
            self.watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, Instant::now() + total, clone));
        }
        id
    }

    /// The connection `id` authenticated or ended: its place is given back.
    fn release(&self, id: u64) {
        let mut w = self.watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        w.retain(|(i, ..)| *i != id);
        drop(w);
        self.unauth.fetch_sub(1, Ordering::SeqCst);
    }

    /// Close every unauthenticated connection whose deadline has passed.
    fn close_late(&self) {
        let now = Instant::now();
        let mut w = self.watch.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        w.retain(|(_, deadline, s)| {
            let late = *deadline <= now;
            if late {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            !late
        });
    }
}

/// A connection's place among the ones still to authenticate, given back when it does or ends.
struct Unauth<'a> {
    shared: &'a Shared,
    id: u64,
    live: bool,
}

impl Unauth<'_> {
    fn done(&mut self) {
        if self.live {
            self.live = false;
            self.shared.release(self.id);
        }
    }
}

impl Drop for Unauth<'_> {
    fn drop(&mut self) {
        self.done();
    }
}

/// How long the accepting thread waits after a failed accept. Accepting can keep failing, for
/// example while the process has no file descriptors left, and retrying at once would keep a
/// core busy until it recovers.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// The connections `incoming` accepts, calling `wait` after each failed accept.
fn accepted<T>(incoming: impl Iterator<Item = std::io::Result<T>>, mut wait: impl FnMut()) -> impl Iterator<Item = T> {
    incoming.filter_map(move |stream| stream.map_err(|_| wait()).ok())
}

/// Accept connections on `listener` under `limits`; requests arrive on the returned receiver.
#[cfg(test)]
fn serve_listener(listener: TcpListener, limits: Limits, ctx: egui::Context, token: Arc<String>) -> Receiver<ControlRequest> {
    serve_listener_with(listener, limits, ctx, token, Stop::new(None), None)
}

// craneye: the same, stoppable through `stop`.
fn serve_listener_with(
    listener: TcpListener,
    limits: Limits,
    ctx: egui::Context,
    token: Arc<String>,
    stop: Arc<Stop>,
    proof: Option<Proof>,
) -> Receiver<ControlRequest> {
    let (tx, rx) = sync_channel::<ControlRequest>(limits.queue.max(1));
    let shared = Arc::new(Shared {
        token,
        proof,
        budget: Budget::new(limits.total_bytes),
        unauth: AtomicUsize::new(0),
        watch: Mutex::new(Vec::new()),
        next_watch: AtomicU64::new(0),
    });
    // The watchdog: a connection that has not authenticated by its deadline is closed, whatever it is sending.
    let (dog, dog_stop) = (Arc::clone(&shared), Arc::clone(&stop));
    std::thread::spawn(move || {
        while !dog_stop.is_stopped() {
            std::thread::sleep(Duration::from_millis(100));
            dog.close_late();
        }
    });
    std::thread::spawn(move || accept_loop(listener, tx, ctx, limits, shared, stop));
    rx
}

/// A connection's place among [`Limits::max_clients`], given back when the connection ends (also
/// when its thread can't be started, or panics).
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Accept clients within the connection limit and give each worker the same session token.
fn accept_loop(listener: TcpListener, tx: SyncSender<ControlRequest>, ctx: egui::Context, limits: Limits, shared: Arc<Shared>, stop: Arc<Stop>) {
    let open = Arc::new(AtomicUsize::new(0));
    for mut stream in accepted(listener.incoming(), || std::thread::sleep(ACCEPT_RETRY)) {
        // craneye: stopped (the wake-up connection, or a client that raced the stop): leave.
        if stop.is_stopped() {
            break;
        }
        let _ = stream.set_write_timeout(Some(limits.write_timeout));
        if open.fetch_add(1, Ordering::SeqCst) >= limits.max_clients {
            open.fetch_sub(1, Ordering::SeqCst);
            let _ = writeln!(stream, "{}", json!({"ok": false, "error": "too many control connections"}));
            continue;
        }
        // craneye: only so many connections may sit unauthenticated; the rest are turned away at
        // once, so a program that cannot authenticate leaves slots for the launcher.
        if shared.unauth.load(Ordering::SeqCst) >= limits.max_unauth {
            open.fetch_sub(1, Ordering::SeqCst);
            let _ = writeln!(stream, "{}", json!({"ok": false, "error": "too many connections that have not authenticated", "state": "not-run"}));
            continue;
        }
        let slot = Slot(Arc::clone(&open));
        let tx = tx.clone();
        let ctx = ctx.clone();
        // Counted here, in the accept loop, so a burst of connects cannot pass the limit together.
        let watch_id = shared.watch(&stream, limits.preauth_total);
        let shared = Arc::clone(&shared);
        let for_failure = Arc::clone(&shared);
        let tracked = stop.track(&stream);
        let stop = Arc::clone(&stop);
        let started = std::thread::Builder::new().spawn(move || {
            let _slot = slot;
            let mut unauth = Unauth { shared: &shared, id: watch_id, live: true };
            // A stop that came between the accept and the tracking closes this one too.
            if stop.is_stopped() {
                return;
            }
            serve(stream, &tx, &ctx, limits, &shared, &mut unauth);
            if let Some(id) = tracked {
                stop.forget(id);
            }
        });
        if started.is_err() {
            for_failure.release(watch_id);
        }
    }
}

/// A total-bytes budget for request lines buffered across all connections, so
/// [`Limits::max_clients`] peers can't each hold a [`Limits::max_line`] line at once (#1925).
#[derive(Clone, Debug)]
struct Budget {
    used: Arc<AtomicUsize>,
    total: usize,
}

impl Budget {
    fn new(total: usize) -> Self {
        Self { used: Arc::new(AtomicUsize::new(0)), total }
    }

    /// Reserve `n` more bytes, or `false` (nothing reserved) when that would pass the total.
    fn reserve(&self, n: usize) -> bool {
        self.used.try_update(Ordering::SeqCst, Ordering::SeqCst, |u| u.checked_add(n).filter(|&t| t <= self.total)).is_ok()
    }
}

/// Bytes a connection holds from the [`Budget`] for its current request line; given back when the
/// next line starts or the connection ends.
struct Held {
    budget: Budget,
    bytes: usize,
}

impl Held {
    fn new(budget: Budget) -> Self {
        Self { budget, bytes: 0 }
    }

    fn release(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Ordering::SeqCst);
        self.bytes = 0;
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.release();
    }
}

/// Read one `\n`-terminated line of at most `max` bytes into `buf` (newline stripped), charging
/// the bytes buffered to `held`. `Ok(false)` at end of stream; `Err` when the line is too long,
/// the shared budget is used up, or the read fails.
fn read_bounded_line(reader: &mut impl BufRead, buf: &mut Vec<u8>, max: usize, held: &mut Held) -> Result<bool, String> {
    buf.clear();
    held.release();
    // A line is at most `max` bytes plus its newline; never buffer more than that.
    let cap = max.saturating_add(1);
    loop {
        let chunk = match reader.fill_buf() {
            Ok(c) => c,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(match e.kind() {
                    // The idle timeout ran out (Windows reports it as TimedOut, Unix as WouldBlock).
                    ErrorKind::TimedOut | ErrorKind::WouldBlock => "request line not completed in time; closing the connection".to_string(),
                    _ => e.to_string(),
                });
            }
        };
        if chunk.is_empty() {
            // End of stream: nothing read, or a last line without a newline.
            return Ok(!buf.is_empty());
        }
        let line_end = chunk.iter().position(|&b| b == b'\n').map(|i| i + 1);
        let n = line_end.unwrap_or(chunk.len()).min(cap.saturating_sub(buf.len()));
        buf.extend_from_slice(chunk.get(..n).unwrap_or(chunk));
        reader.consume(n);
        // The chunk is already buffered (a few KiB), so it is added before it is charged: a
        // refusal still leaves `buf` non-empty and the connection gets an error reply.
        if !held.budget.reserve(n) {
            return Err("too many large requests in flight; try again later".to_string());
        }
        held.bytes += n;
        if buf.last() == Some(&b'\n') {
            buf.pop();
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            return Ok(true);
        }
        if buf.len() > max {
            return Err(format!("request line longer than {max} bytes; closing the connection"));
        }
    }
}

/// Longest request `id` (it is copied into the reply).
const MAX_ID_BYTES: usize = 4096;

/// One request line, parsed.
enum Line<'a> {
    Request {
        id: Value,
        method: String,
        /// Left as text until the token is checked: decoding it first would let an unauthenticated
        /// peer turn a flat array into many owned JSON values.
        params: Option<&'a serde_json::value::RawValue>,
        token: Option<String>,
    },
    Blank,
    /// Not a request: reply with this error and close the connection.
    Reject(String),
}

/// Parse a UTF-8 JSON request and its optional token, distinguishing blank lines from rejected input.
fn parse_line(bytes: &[u8]) -> Line<'_> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Line::Reject("not a control request (invalid UTF-8); closing the connection".into());
    };
    let text = text.trim();
    if text.is_empty() {
        return Line::Blank;
    }
    if is_http_request_line(text) {
        return Line::Reject("HTTP is not served here: this port takes JSON lines; closing the connection".into());
    }
    // Checked without building values; then only the object's own keys are read, each value kept as text.
    if let Err(e) = serde_json::from_str::<&serde_json::value::RawValue>(text) {
        return Line::Reject(format!("bad JSON ({e}); expected one JSON request object per line; closing the connection"));
    }
    let Ok(obj) = serde_json::from_str::<Fields<'_>>(text) else {
        return Line::Reject("not a control request (expected a JSON object); closing the connection".into());
    };
    // `method` and `token` are decoded as strings only (anything else is no string); `id` is echoed back
    // in replies, so it is decoded but bounded.
    let string = |v: Option<&serde_json::value::RawValue>| v.and_then(|r| serde_json::from_str::<String>(r.get()).ok());
    let Some(method) = string(obj.method) else {
        return Line::Reject("not a control request (missing string `method`); closing the connection".into());
    };
    let id = match obj.id {
        None => Value::Null,
        Some(r) if r.get().len() <= MAX_ID_BYTES => match serde_json::from_str(r.get()) {
            Ok(v) => v,
            Err(e) => return Line::Reject(format!("bad `id` ({e}); closing the connection")),
        },
        Some(_) => return Line::Reject(format!("`id` is longer than {MAX_ID_BYTES} bytes; closing the connection")),
    };
    Line::Request { id, method, params: obj.params, token: string(obj.token) }
}

/// The request object's own keys, each value kept as JSON text. Other keys are skipped without
/// being stored: collecting them (in a map) would let an unauthenticated peer turn a line of many
/// short distinct keys into many owned strings and map nodes. A repeated key takes the last value.
#[derive(Default)]
struct Fields<'a> {
    id: Option<&'a serde_json::value::RawValue>,
    method: Option<&'a serde_json::value::RawValue>,
    params: Option<&'a serde_json::value::RawValue>,
    token: Option<&'a serde_json::value::RawValue>,
}

impl<'de> serde::Deserialize<'de> for Fields<'de> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(field_identifier, rename_all = "lowercase")]
        enum Key {
            Id,
            Method,
            Params,
            Token,
            #[serde(other)]
            Other,
        }
        struct Object;
        impl<'de> serde::de::Visitor<'de> for Object {
            type Value = Fields<'de>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut fields = Fields::default();
                while let Some(key) = map.next_key::<Key>()? {
                    let slot = match key {
                        Key::Id => &mut fields.id,
                        Key::Method => &mut fields.method,
                        Key::Params => &mut fields.params,
                        Key::Token => &mut fields.token,
                        Key::Other => {
                            map.next_value::<serde::de::IgnoredAny>()?;
                            continue;
                        }
                    };
                    *slot = Some(map.next_value()?);
                }
                Ok(fields)
            }
        }
        d.deserialize_map(Object)
    }
}

/// An HTTP/1 request line (`POST / HTTP/1.1`) or the HTTP/2 preface (`PRI * HTTP/2.0`).
fn is_http_request_line(text: &str) -> bool {
    const METHODS: [&str; 10] = ["GET", "HEAD", "POST", "PUT", "DELETE", "CONNECT", "OPTIONS", "TRACE", "PATCH", "PRI"];
    text.split_once(' ').is_some_and(|(method, _)| METHODS.contains(&method))
        || text.rsplit_once(' ').is_some_and(|(_, version)| version.starts_with("HTTP/"))
}

/// Serve bounded JSON lines, authenticating each request before enqueueing it for the UI.
/// Invalid credentials close the connection; queue and reply limits report whether a request ran.
fn serve(stream: TcpStream, tx: &SyncSender<ControlRequest>, ctx: &egui::Context, limits: Limits, shared: &Shared, unauth: &mut Unauth) {
    // craneye: silent until the first request with the token, a connection is closed after `preauth_idle`
    // (and, however busy it keeps itself, at `preauth_total` from accept: the watchdog).
    let mut pre_token_lines = 0usize;
    let token = shared.token.as_str();
    if stream.set_read_timeout(Some(limits.preauth_idle)).is_err() || stream.set_write_timeout(Some(limits.write_timeout)).is_err() {
        return;
    }
    let Ok(read) = stream.try_clone() else { return };
    let mut out = stream;
    let mut reader = BufReader::new(read);
    let mut buf = Vec::new();
    let mut held = Held::new(shared.budget.clone());
    // The token is checked only after the whole line is read, so until a request here has carried
    // it a line is kept short: a peer without it can't make the app buffer `max_line` (#1925).
    let mut authenticated = false;
    loop {
        let max = if authenticated { limits.max_line } else { limits.preauth_line.min(limits.max_line) };
        let reject = match read_bounded_line(&mut reader, &mut buf, max, &mut held) {
            Ok(false) => break,
            // Nothing of a line arrived (idle timeout, or the peer is gone): close without a word.
            // A line nobody asked for would be read as the reply to the client's next request.
            Err(_) if buf.is_empty() => break,
            // Only an overlong line leaves more than `max` bytes buffered.
            Err(_) if !authenticated && buf.len() > max => format!(
                "request line longer than {max} bytes before a request with the control token on this connection; \
                 send a short request with the token (such as `ping`) first; closing the connection"
            ),
            Err(e) => e,
            Ok(true) => match parse_line(&buf) {
                Line::Blank => {
                    // Blank lines do not make a connection busy: a few, then it is closed.
                    pre_token_lines += 1;
                    if !authenticated && pre_token_lines > 8 {
                        break;
                    }
                    continue;
                }
                Line::Reject(e) => e,
                Line::Request { id, method, params, token: given } => {
                    // craneye: the agent server proves itself to a peer that asks, before that peer
                    // sends the token: `agent.proof {nonce}` answers the HMAC of the nonce keyed by
                    // the token, for this stage, port and instance. It says nothing else and runs
                    // nothing.
                    if method == "agent.proof"
                        && let Some(p) = &shared.proof
                    {
                        let nonce = params
                            .and_then(|r| serde_json::from_str::<Value>(r.get()).ok())
                            .and_then(|v| v.get("nonce").and_then(Value::as_str).map(str::to_string))
                            .filter(|n| cadcraft_mcp::control_token::plausible_hex(n));
                        let r = match nonce {
                            Some(n) => json!({"ok": true, "id": id, "result": {
                                "proof": cadcraft_mcp::control_token::proof(token, p.stage, p.port, &p.instance, &n),
                                "instance": p.instance,
                            }}),
                            None => {
                                json!({"ok": false, "id": id, "error": "agent.proof needs a nonce of 8 to 64 hex characters", "state": "not-run"})
                            }
                        };
                        if writeln!(out, "{r}").is_err() {
                            break;
                        }
                        pre_token_lines += 1;
                        if pre_token_lines > 8 {
                            break;
                        }
                        continue;
                    }
                    // Authenticate the peer before dispatching: loopback TCP does not identify the
                    // OS user, so only a client holding the owner-only session token may drive the
                    // desktop user's commands (CWE-306).
                    if !given.map(|g| cadcraft_mcp::control_token::matches(token, &g)).unwrap_or(false) {
                        let mut r = json!({"ok": false, "error": "unauthorized: missing or invalid control token", "state": "not-run"});
                        if let Some(o) = r.as_object_mut() {
                            o.insert("id".into(), id);
                        }
                        let _ = writeln!(out, "{r}");
                        break;
                    }
                    authenticated = true;
                    unauth.done();
                    let _ = out.set_read_timeout(Some(limits.idle_timeout));
                    // Absent `params` is `{}`; ones that cannot be decoded (an unpaired surrogate escape) are an
                    // error, not a request run with defaults.
                    let params = match params.map(|r| serde_json::from_str::<Value>(r.get())) {
                        None => json!({}),
                        Some(Ok(v)) => v,
                        Some(Err(e)) => {
                            let _ = writeln!(out, "{}", json!({"ok": false, "error": format!("bad params ({e}); closing the connection"), "id": id}));
                            break;
                        }
                    };
                    let (req, pending) = ControlRequest::with_source(limits.source, method, params); // craneye: the server's source
                    let mut r = match tx.try_send(req) {
                        Ok(()) => {
                            ctx.request_repaint();
                            // On timeout the request is cancelled if the app hasn't started it, and
                            // the reply's `state` says whether it can still have run.
                            pending.wait(limits.reply_timeout)
                        }
                        Err(TrySendError::Full(_)) => json!({"ok": false, "error": "busy: too many queued requests", "state": "not-run"}),
                        Err(TrySendError::Disconnected(_)) => break,
                    };
                    if let Some(o) = r.as_object_mut() {
                        o.insert("id".into(), id);
                    }
                    if writeln!(out, "{r}").is_err() {
                        break;
                    }
                    continue;
                }
            },
        };
        // The connection closes either way; a peer that can't read the reason loses nothing.
        let _ = writeln!(out, "{}", json!({"ok": false, "error": reject}));
        break;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// A failed accept is followed by a wait before the next one, so a listener that keeps
    /// failing does not spin, and the connections around the failures still come through.
    #[test]
    fn a_failed_accept_waits_before_the_next() {
        let failed = || Err(std::io::Error::other("no file descriptors left"));
        let incoming = vec![failed(), Ok(1), failed(), failed(), Ok(2)];
        let mut waits = 0;
        let connections: Vec<i32> = super::accepted(incoming.into_iter(), || waits += 1).collect();
        assert_eq!(connections, [1, 2]);
        assert_eq!(waits, 3, "one wait per failed accept");
    }

    #[test]
    fn lines_are_read_up_to_the_limit() {
        let mut buf = Vec::new();
        let mut input: &[u8] = b"aaaaaaaaaa\nbb\r\ncc";
        assert_eq!(read_bounded_line(&mut input, &mut buf, 10, &mut held()), Ok(true));
        assert_eq!(buf, b"aaaaaaaaaa", "a line exactly at the limit is accepted");
        assert_eq!(read_bounded_line(&mut input, &mut buf, 10, &mut held()), Ok(true));
        assert_eq!(buf, b"bb", "CRLF is stripped");
        assert_eq!(read_bounded_line(&mut input, &mut buf, 10, &mut held()), Ok(true));
        assert_eq!(buf, b"cc", "a last line without a newline is still read");
        assert_eq!(read_bounded_line(&mut input, &mut buf, 10, &mut held()), Ok(false), "then end of stream");
    }

    #[test]
    fn an_overlong_line_is_refused_without_reading_the_rest() {
        let mut buf = Vec::new();
        let long = [b'x'; 100];
        let mut input: &[u8] = &long;
        assert!(read_bounded_line(&mut input, &mut buf, 10, &mut held()).is_err());
        assert!(buf.len() <= 11, "at most limit + 1 bytes are buffered, got {}", buf.len());
        assert_eq!(input.len(), 100 - 11, "the rest of the line is left unread");
    }

    /// The parameters stay text until the token is checked, and a request decodes as before.
    #[test]
    fn params_are_decoded_only_as_text_by_the_parser() {
        let line = br#"{"id":7,"method":"m","token":"t","params":[1,2,{"a":[3]}],"extra":null}"#;
        let Line::Request { id, method, params, token } = parse_line(line) else { panic!("a request") };
        assert_eq!((id, method.as_str(), token.as_deref()), (json!(7), "m", Some("t")));
        assert_eq!(params.map(|p| p.get()), Some(r#"[1,2,{"a":[3]}]"#));
        assert!(matches!(parse_line(b"[1,2,3]"), Line::Reject(e) if e.contains("expected a JSON object")));
        assert!(matches!(parse_line(b"{\"method\":"), Line::Reject(e) if e.contains("bad JSON")));
        assert!(matches!(parse_line(br#"{"id":[1],"method":5}"#), Line::Reject(e) if e.contains("missing string `method`")));
        let long_id = format!(r#"{{"id":"{}","method":"m"}}"#, "x".repeat(MAX_ID_BYTES));
        assert!(matches!(parse_line(long_id.as_bytes()), Line::Reject(e) if e.contains("`id` is longer")));
        assert!(matches!(parse_line(br#"{"id":"\ud800","method":"m"}"#), Line::Reject(e) if e.contains("bad `id`")));
        assert!(matches!(parse_line(br#"{"id":1}"#), Line::Reject(e) if e.contains("missing string `method`")));
    }

    /// Keys other than the request's own are skipped, not kept, however many there are; a repeated
    /// key still takes the last value, and an escaped key name is the same key.
    #[test]
    fn unknown_keys_are_skipped_and_the_last_repeated_key_wins() {
        let mut line = String::from(r#"{"method":"first","#);
        for i in 0..100_000 {
            line.push_str(&format!(r#""k{i}":{i},"#));
        }
        line.push_str(r#""method":"m","params":{"a":1},"params":[2],"token":"t"}"#);
        let Line::Request { id, method, params, token } = parse_line(line.as_bytes()) else { panic!("a request") };
        assert_eq!((id, method.as_str(), token.as_deref()), (Value::Null, "m", Some("t")));
        assert_eq!(params.map(|p| p.get()), Some("[2]"));
    }

    fn held() -> Held {
        Held::new(Budget::new(usize::MAX))
    }

    fn short() -> Limits {
        Limits {
            queue: 1,
            idle_timeout: Duration::from_millis(300),
            preauth_idle: Duration::from_millis(300),
            write_timeout: Duration::from_millis(300),
            reply_timeout: Duration::from_millis(300),
            ..Limits::default()
        }
    }

    /// A fixed token for tests; real tokens are random (see `cadcraft_mcp::control_token`).
    const TEST_TOKEN: &str = "test-control-token";

    /// The control server on a loopback port under `limits`; requests arrive on the receiver.
    fn serve_with(limits: Limits) -> (std::net::SocketAddr, Receiver<ControlRequest>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        (addr, serve_listener(listener, limits, egui::Context::default(), Arc::new(TEST_TOKEN.to_string())))
    }

    /// The control server on a loopback port, with a stand-in UI that echoes each method.
    fn serve_echo() -> std::net::SocketAddr {
        serve_echo_with(Limits::default())
    }

    /// [`serve_echo`] under `limits`.
    fn serve_echo_with(limits: Limits) -> std::net::SocketAddr {
        let (addr, rx) = serve_with(limits);
        std::thread::spawn(move || {
            for req in rx {
                let _ = req.reply.send(json!({"ok": true, "method": req.method}));
            }
        });
        addr
    }

    /// A request line carrying the test token, so it authenticates.
    fn req_line(id: i64, method: &str) -> String {
        json!({"id": id, "method": method, "token": TEST_TOKEN}).to_string() + "\n"
    }

    /// Send `input` on a new connection and read reply lines until the server closes it.
    fn exchange(addr: std::net::SocketAddr, input: &[u8]) -> Vec<Value> {
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(input).unwrap();
        let mut replies = Vec::new();
        for line in BufReader::new(c).lines() {
            // A read timeout here means the server kept the connection open.
            let line = line.unwrap();
            replies.push(serde_json::from_str(&line).unwrap());
        }
        replies
    }

    /// A browser can POST to the port: its request line closes the connection before the JSON
    /// line in its body is read, so nothing is dispatched.
    #[test]
    fn an_http_request_closes_the_connection_before_its_body_is_dispatched() {
        let (addr, rx) = serve_with(short());
        let http = b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: text/plain\r\n\r\n\
            {\"id\":1,\"method\":\"cmdline.input\",\"params\":{\"text\":\"circle 0,0 5\"}}\n";
        let replies = exchange(addr, http);
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0]["ok"], false);
        assert!(replies[0]["error"].as_str().unwrap().contains("closing the connection"), "{replies:?}");
        assert!(rx.try_recv().is_err(), "the body was dispatched");
    }

    #[test]
    fn a_line_that_is_not_a_request_closes_the_connection() {
        for junk in [&b"hello\n"[..], b"[1,2]\n", b"{\"id\":1}\n", b"{\"method\":5}\n", b"\xff\xfe\n", b"GET /x HTTP/1.1\n"] {
            let addr = serve_echo();
            let mut input = junk.to_vec();
            input.extend_from_slice(b"{\"id\":2,\"method\":\"ping\"}\n");
            let replies = exchange(addr, &input);
            assert_eq!(replies.len(), 1, "{replies:?}");
            assert_eq!(replies[0]["ok"], false);
        }
        assert!(is_http_request_line("OPTIONS * HTTP/1.1"));
        assert!(is_http_request_line("PRI * HTTP/2.0"));
        assert!(!is_http_request_line("{\"method\":\"GET /\"}"));
    }

    #[test]
    fn an_idle_connection_is_closed() {
        let (addr, _rx) = serve_with(short());
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let t = std::time::Instant::now();
        let mut got = Vec::new();
        c.read_to_end(&mut got).unwrap();
        assert!(got.is_empty(), "{}", String::from_utf8_lossy(&got));
        assert!(t.elapsed() < Duration::from_secs(4));
    }

    /// Authenticated requests rejected by a full queue retain their IDs and report that they did not run.
    #[test]
    fn a_full_queue_answers_busy() {
        let (addr, rx) = serve_with(short());
        // No UI drains the one-place queue: the first request fills it, the second finds it full.
        let first = std::thread::spawn(move || exchange(addr, req_line(1, "m").as_bytes()));
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let busy = loop {
            let mut c = TcpStream::connect(addr).unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            c.write_all(req_line(2, "m").as_bytes()).unwrap();
            let mut line = String::new();
            BufReader::new(c).read_line(&mut line).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["error"].as_str().is_some_and(|e| e.starts_with("busy")) || std::time::Instant::now() > deadline {
                break v;
            }
        };
        assert_eq!((busy["id"].as_i64(), busy["state"].as_str()), (Some(2), Some("not-run")), "{busy}");
        assert_eq!(first.join().unwrap()[0]["state"], "not-run");
        drop(rx);
    }

    /// A server made for a coding agent marks every request it queues as the agent's; the
    /// ordinary server marks them as local ones.
    #[test]
    fn a_server_for_an_agent_queues_agent_requests() {
        for source in [Source::Local, Source::Agent] {
            let (addr, rx) = serve_with(Limits { source, ..short() });
            let client = std::thread::spawn(move || exchange(addr, req_line(1, "ping").as_bytes()));
            let got = rx.recv_timeout(Duration::from_secs(4)).expect("the request was queued");
            assert_eq!(got.source, source);
            drop(got);
            let _ = client.join();
        }
    }

    /// Connections can't together buffer more request-line bytes than the budget: a second large
    /// request is refused with an error reply while the first still holds its bytes (#1925).
    #[test]
    fn requests_past_the_total_budget_are_refused() {
        let (addr, _rx) = serve_with(Limits { max_line: 1000, total_bytes: 300, idle_timeout: Duration::from_secs(5), ..short() });
        // The first peer sends 200 bytes of an unfinished line and keeps the connection open.
        let mut first = TcpStream::connect(addr).unwrap();
        first.write_all(&[b'a'; 200]).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        // The second would take 200 more, past the 300 byte total.
        let mut second = TcpStream::connect(addr).unwrap();
        second.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        second.write_all(&[b'b'; 200]).unwrap();
        let mut line = String::new();
        BufReader::new(second).read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["ok"], json!(false));
        assert!(v["error"].as_str().unwrap_or("").contains("too many large requests"), "{line}");
        drop(first);
    }

    /// Small bounds for the pre-authentication tests: lines up to 1000 bytes until the connection
    /// has shown the token, up to 100 000 after.
    fn preauth() -> Limits {
        Limits { max_line: 100_000, preauth_line: 1000, idle_timeout: Duration::from_secs(5), ..short() }
    }

    /// A request line carrying the test token whose parameters make it `len` bytes or longer.
    fn long_req_line(id: i64, len: usize) -> String {
        json!({"id": id, "method": "long", "params": {"text": "x".repeat(len)}, "token": TEST_TOKEN}).to_string() + "\n"
    }

    /// A peer without the token is refused once its line passes the pre-authentication bound,
    /// while it is still sending: the app doesn't buffer the rest of the line to find the token
    /// at its end (#1925).
    #[test]
    fn an_unauthenticated_long_line_is_refused_at_the_preauth_bound() {
        let (addr, rx) = serve_with(preauth());
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        // Well under `max_line`, and unfinished: without the pre-authentication bound the server
        // keeps reading and waiting for the rest of it. One write, so it all reaches the server's
        // buffer at once and the close after the refusal leaves nothing unread to reset the reply.
        let unfinished = format!(r#"{{"id":1,"method":"m","params":"{}"#, "x".repeat(5000));
        c.write_all(unfinished.as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(&mut c).read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(v["ok"], json!(false));
        assert!(v["error"].as_str().unwrap_or("").contains("longer than 1000 bytes before a request with the control token"), "{line}");
        assert!(rx.try_recv().is_err(), "nothing was dispatched");
    }

    /// A long request with the token is taken once a shorter request with the token has been
    /// answered on the same connection; as a connection's first line it is refused, since its
    /// token comes only at the end.
    #[test]
    fn a_long_request_is_taken_once_the_connection_has_shown_the_token() {
        let addr = serve_echo_with(preauth());
        let long = long_req_line(2, 5000);
        let first = exchange(addr, long.as_bytes());
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0]["error"].as_str().unwrap_or("").contains("before a request with the control token"), "{first:?}");
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(format!("{}{long}", req_line(1, "ping")).as_bytes()).unwrap();
        let mut r = BufReader::new(c);
        for (id, method) in [(1, "ping"), (2, "long")] {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_eq!((v["id"].as_i64(), v["ok"].as_bool(), v["method"].as_str()), (Some(id), Some(true), Some(method)), "{line}");
        }
    }

    #[test]
    fn the_budget_is_given_back_when_the_connection_ends() {
        let budget = Budget::new(100);
        {
            let mut h = Held::new(budget.clone());
            let mut buf = Vec::new();
            let mut input: &[u8] = &[b'x'; 80];
            assert_eq!(read_bounded_line(&mut input, &mut buf, 1000, &mut h), Ok(true));
            assert!(!budget.reserve(30), "80 of 100 bytes are held");
        }
        assert!(budget.reserve(100), "all given back on drop");
    }

    /// Replies on one authenticated connection preserve the ID of each request.
    #[test]
    fn requests_are_answered_with_their_ids() {
        let addr = serve_echo();
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let input = format!("{}\n{}", req_line(3, "ping").trim_end(), req_line(4, "pong"));
        c.write_all(input.as_bytes()).unwrap();
        let mut r = BufReader::new(c);
        for (id, method) in [(3, "ping"), (4, "pong")] {
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let v: Value = serde_json::from_str(&line).unwrap();
            assert_eq!((v["id"].as_i64(), v["method"].as_str()), (Some(id), Some(method)), "{line}");
        }
    }

    /// Missing and incorrect session tokens are rejected before dispatch.
    #[test]
    fn a_request_without_the_token_is_unauthorized() {
        // A local peer that does not hold the session token cannot drive the app (CWE-306).
        let addr = serve_echo();
        let replies = exchange(addr, b"{\"id\":9,\"method\":\"ping\"}\n");
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0]["ok"], false);
        assert!(replies[0]["error"].as_str().unwrap().contains("unauthorized"), "{replies:?}");
        // A wrong token is also refused.
        let wrong = exchange(addr, b"{\"id\":9,\"method\":\"ping\",\"token\":\"nope\"}\n");
        assert_eq!(wrong[0]["ok"], false);
        assert!(wrong[0]["error"].as_str().unwrap().contains("unauthorized"), "{wrong:?}");
    }

    /// A request carrying the session token reaches the control dispatcher.
    #[test]
    fn a_request_with_the_token_is_dispatched() {
        let addr = serve_echo();
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c.write_all(req_line(10, "ping").as_bytes()).unwrap();
        let mut line = String::new();
        BufReader::new(c).read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        assert_eq!((v["ok"].as_bool(), v["method"].as_str()), (Some(true), Some("ping")), "{line}");
    }

    #[test]
    fn extra_connections_are_refused() {
        let addr = serve_echo();
        // Idle connections are accepted in order and held open.
        let held: Vec<TcpStream> = (0..Limits::default().max_clients).map(|_| TcpStream::connect(addr).unwrap()).collect();
        let mut extra = TcpStream::connect(addr).unwrap();
        extra.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut line = String::new();
        BufReader::new(&mut extra).read_line(&mut line).unwrap();
        assert!(line.contains("too many control connections"), "{line}");
        drop(held);
    }

    /// The agent server's answer to `agent.proof`: before any token, and nothing else without one.
    fn serve_proving(limits: Limits) -> (std::net::SocketAddr, Receiver<ControlRequest>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let proof = Proof { stage: "dev", port: addr.port(), instance: "0123456789abcdef".to_string() };
        let rx = serve_listener_with(listener, limits, egui::Context::default(), Arc::new(TEST_TOKEN.to_string()), Stop::new(None), Some(proof));
        (addr, rx)
    }

    fn proof_line(id: i64, nonce: &str) -> String {
        json!({"id": id, "method": "agent.proof", "params": {"nonce": nonce}}).to_string() + "\n"
    }

    #[test]
    fn the_agent_server_proves_itself_before_any_token_and_runs_nothing_for_it() {
        let (addr, rx) = serve_proving(Limits { source: Source::Agent, ..short() });
        let nonce = "00112233445566778899aabbccddeeff";
        let replies = exchange(addr, (proof_line(1, nonce) + &proof_line(2, "short") + &req_line(3, "ping")).as_bytes());
        // The proof is the HMAC of the nonce keyed by the token, for this stage, port and instance.
        assert_eq!(replies[0]["ok"], true, "{replies:?}");
        let want = cadcraft_mcp::control_token::proof(TEST_TOKEN, "dev", addr.port(), "0123456789abcdef", nonce);
        assert_eq!(replies[0]["result"]["proof"], json!(want));
        assert_eq!(replies[0]["result"]["instance"], json!("0123456789abcdef"));
        // A nonce that is not hex is refused; and a proof request is not a request: nothing was queued.
        assert_eq!(replies[1]["ok"], false, "{replies:?}");
        assert!(rx.try_recv().is_ok(), "the request with the token after the proofs was queued");
        // Without the token nothing but the proof is answered, and a proof does not authenticate.
        let (addr, rx) = serve_proving(Limits { source: Source::Agent, ..short() });
        let replies = exchange(addr, (proof_line(1, nonce) + &json!({"id": 2, "method": "ping"}).to_string() + "\n").as_bytes());
        assert_eq!(replies[0]["ok"], true);
        assert!(replies[1]["error"].as_str().unwrap().contains("unauthorized"), "{replies:?}");
        assert!(rx.try_recv().is_err());
        // The person's own server has no proof: `agent.proof` is just a request without the token.
        let (addr, _rx) = serve_with(short());
        let replies = exchange(addr, proof_line(1, nonce).as_bytes());
        assert!(replies[0]["error"].as_str().unwrap().contains("unauthorized"), "{replies:?}");
    }

    #[test]
    fn connections_that_never_authenticate_are_closed_quickly_and_cannot_take_every_slot() {
        let limits = Limits { preauth_idle: Duration::from_millis(250), max_unauth: 2, source: Source::Agent, ..Limits::default() };
        let (addr, rx) = serve_proving(limits);
        let silent: Vec<TcpStream> = (0..2).map(|_| TcpStream::connect(addr).unwrap()).collect();
        std::thread::sleep(Duration::from_millis(100));
        // A third one is turned away at once with the reason; it did not take a slot.
        let third = TcpStream::connect(addr).unwrap();
        third.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut line = String::new();
        let _ = BufReader::new(&third).read_line(&mut line);
        assert!(line.contains("have not authenticated"), "{line:?}");
        // The silent ones are closed after their short idle time ...
        for mut s in silent {
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut buf = [0u8; 8];
            assert_eq!(std::io::Read::read(&mut s, &mut buf).unwrap_or(0), 0, "a silent connection was kept");
        }
        // ... and then the launcher gets in, and a connection that authenticates is no longer silent.
        let mut launcher = TcpStream::connect(addr).unwrap();
        launcher.write_all(req_line(1, "ping").as_bytes()).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok(), "the launcher could not get in after the silent ones left");
    }

    /// Trickling bytes does not make a connection busy: the deadline is from accept, so a program that
    /// sends a byte now and then (or a blank line) cannot keep an unauthenticated slot, or the agent out.
    #[test]
    fn a_trickle_of_bytes_does_not_hold_an_unauthenticated_slot() {
        let limits = Limits {
            preauth_idle: Duration::from_secs(5),
            preauth_total: Duration::from_millis(500),
            max_unauth: 1,
            source: Source::Agent,
            ..Limits::default()
        };
        let (addr, rx) = serve_proving(limits);
        let mut dripper = TcpStream::connect(addr).unwrap();
        let drip = std::thread::spawn(move || {
            // One byte of a line that never ends, well inside the idle time, for much longer than the deadline.
            for _ in 0..30 {
                if dripper.write_all(b"{").is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        });
        std::thread::sleep(Duration::from_millis(150));
        // The one slot is held: the launcher is turned away for now ...
        let mut second = TcpStream::connect(addr).unwrap();
        second.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut line = String::new();
        let _ = BufReader::new(&second).read_line(&mut line);
        assert!(line.contains("have not authenticated"), "{line:?}");
        // ... but after the deadline the dripper is cut off, and the launcher gets in while it is still dripping.
        std::thread::sleep(Duration::from_millis(700));
        let mut launcher = TcpStream::connect(addr).unwrap();
        launcher.write_all(req_line(1, "ping").as_bytes()).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok(), "a trickle held the slot past its deadline");
        let _ = drip.join();
    }

    /// Blank lines and proof requests without a token are not activity either: a few, then the connection closes.
    #[test]
    fn blank_lines_and_proofs_without_a_token_end_the_connection() {
        let (addr, _rx) = serve_proving(Limits { source: Source::Agent, preauth_idle: Duration::from_secs(5), ..short() });
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        for _ in 0..20 {
            if c.write_all(b"\n").is_err() {
                break;
            }
        }
        let mut buf = [0u8; 8];
        assert_eq!(std::io::Read::read(&mut c, &mut buf).unwrap_or(0), 0, "the connection was kept open for blank lines");
        let mut c = TcpStream::connect(addr).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        for i in 0..20 {
            if c.write_all(proof_line(i, "00112233445566778899aabbccddeeff").as_bytes()).is_err() {
                break;
            }
        }
        let replies = BufReader::new(&c).lines().map_while(Result::ok).count();
        assert!(replies <= 9, "{replies} proofs were answered on one connection that never sent the token");
    }
}
