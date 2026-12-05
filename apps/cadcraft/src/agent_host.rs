//! The host side of the coding-agent connection (plan D4). Craneye's own file.
//!
//! While the agent switch is on, the app listens on a random loopback port for requests that
//! carry the session token, every one of them a coding agent's (`Source::Agent`, held to the agent
//! policy), and says where in the discovery file `craneye-cad-<stage>-agent.json`, which the
//! `craneye-cad-mcp` launcher reads. Turning the switch off, "Reset access" and leaving the app
//! stop the server, close every connected client and delete both files.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cadcraft_mcp::control_token;
use cadcraft_ui_egui::agent_ui::AgentSettings;
use cadcraft_ui_egui::{CadApp, Source};

use crate::agent_settings;
use crate::control_server::{self, Started};

/// How long after a failure to start the server the next try waits.
const RETRY: Duration = Duration::from_secs(10);

/// The agent server of one app.
pub(crate) struct AgentHost {
    stage: &'static str,
    running: Option<Started>,
    /// A failed start is tried again after a while, not every frame.
    retry_at: Option<Instant>,
    /// Why the connection could not start, for the panel.
    failed: Option<String>,
    /// The launcher of this install.
    launcher: Option<String>,
    /// Where the person's modes and folders are kept, and what is kept now.
    dir: Option<PathBuf>,
    saved: AgentSettings,
    /// This start's id (what its discovery file and its proof carry): files are removed only when
    /// they are still this instance's.
    instance: Option<String>,
    /// Whom the switch was turned on for: it never outlives them.
    enabled_for: Option<String>,
}

/// Remove the discovery and token files an app that is gone left behind: a discovery file whose port
/// accepts no connection. A live instance's files are left alone.
pub(crate) fn sweep_stale(stage: &str) {
    let Ok(d) = control_token::read_discovery(stage) else { return };
    if !is_the_app(stage, &d) {
        remove_if_still(stage, &d);
    }
}

/// Take away the discovery file and the token file `d` named, unless the discovery file has been
/// written again since (by a window that started meanwhile): its instance is read again first.
pub(crate) fn remove_if_still(stage: &str, d: &control_token::Discovery) {
    if control_token::read_discovery(stage).is_ok_and(|now| now.instance != d.instance) {
        return;
    }
    control_token::revoke(d.port);
    control_token::remove_discovery(stage);
}

/// Whether what listens at `d`'s port is the app that wrote the discovery file: it answers a proof with
/// the HMAC the token in the file gives. A program that merely holds the port (or a full backlog) is not it.
pub(crate) fn is_the_app(stage: &str, d: &control_token::Discovery) -> bool {
    use std::io::{BufRead, Write};
    let Ok(token) = control_token::read(d.port) else { return false };
    let Ok(nonce) = control_token::new_nonce() else { return false };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], d.port));
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let line = serde_json::json!({"id": 1, "method": "agent.proof", "params": {"nonce": nonce}}).to_string();
    if writeln!(stream, "{line}").is_err() {
        return false;
    }
    let mut reply = String::new();
    if std::io::BufReader::new(std::io::Read::take(&stream, 4096)).read_line(&mut reply).is_err() {
        return false;
    }
    let given =
        serde_json::from_str::<serde_json::Value>(&reply).ok().and_then(|v| v["result"]["proof"].as_str().map(str::to_string)).unwrap_or_default();
    let want = control_token::proof(&token, stage, d.port, &d.instance, &nonce);
    given.len() == want.len() && control_token::matches(&want, &given)
}

/// The launcher next to the app `exe`, when it is there.
pub(crate) fn launcher_beside(exe: &Path) -> Option<String> {
    let name = format!("craneye-cad-mcp{}", std::env::consts::EXE_SUFFIX);
    let path = exe.parent()?.join(name);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

impl AgentHost {
    pub(crate) fn new(stage: &'static str, dir: Option<PathBuf>) -> Self {
        let launcher = std::env::current_exe().ok().and_then(|exe| launcher_beside(&exe));
        let saved = agent_settings::load(dir.as_deref());
        // A crash or a kill leaves the files of the app that is gone: they must not stay to be believed.
        sweep_stale(stage);
        Self { stage, running: None, retry_at: None, failed: None, launcher, dir, saved, instance: None, enabled_for: None }
    }

    /// Where the launcher is when it is not next to the running app (tests).
    #[cfg(test)]
    pub(crate) fn with_launcher(mut self, launcher: Option<String>) -> Self {
        self.launcher = launcher;
        self
    }

    /// How many agents are connected now.
    pub(crate) fn clients(&self) -> usize {
        self.running.as_ref().map_or(0, Started::clients)
    }

    /// Once per frame: carry out what the person asked of the connection (Reset access, the
    /// switch), tell the Connect panel how it stands, and keep the person's modes and folders.
    pub(crate) fn sync(&mut self, cad: &mut CadApp, ctx: &egui::Context) {
        if std::mem::take(&mut cad.agent.host.reset_requested) {
            self.reset_access(cad, ctx);
        }
        // The switch is for the person who turned it on: signing out, or in as someone else, turns it off.
        let who = cad.agent.identity.email.clone();
        if cad.agent.settings.enabled {
            match (&self.enabled_for, &who) {
                (_, None) => cad.agent.settings.enabled = false,
                (None, Some(_)) => self.enabled_for = who.clone(),
                (Some(was), Some(now)) if was != now => cad.agent.settings.enabled = false,
                _ => {}
            }
        }
        if !cad.agent.settings.enabled {
            self.enabled_for = None;
        }
        let on = cad.agent.settings.enabled;
        self.apply(cad, ctx, on);
        let info = &mut cad.agent.host;
        info.available = true;
        info.running = self.port().is_some();
        info.clients = self.clients();
        info.launcher_path = self.launcher.clone();
        info.failed = self.failed.clone();
        if let Some(dir) = &self.dir
            && !agent_settings::same(&cad.agent.settings, &self.saved)
        {
            match agent_settings::save(dir, &cad.agent.settings) {
                Ok(()) => self.saved = cad.agent.settings.clone(),
                Err(e) => {
                    log::warn!("the coding agent's settings were not kept: {e}");
                    // Not again every frame: the next change tries once more.
                    self.saved = cad.agent.settings.clone();
                }
            }
        }
    }

    /// The port the agent server listens on, while it runs.
    pub(crate) fn port(&self) -> Option<u16> {
        self.running.as_ref().map(|s| s.port)
    }

    /// Make the server match `on`: start it (a new random port, a new token, a new discovery
    /// file) or stop it. Called every frame; cheap when nothing changes.
    pub(crate) fn apply(&mut self, cad: &mut CadApp, ctx: &egui::Context, on: bool) {
        match (on, self.running.is_some()) {
            (true, false) => {
                if self.retry_at.is_some_and(|at| Instant::now() < at) {
                    return;
                }
                match self.start(cad, ctx) {
                    Ok(()) => {
                        self.retry_at = None;
                        self.failed = None;
                        log::info!("the coding-agent connection is on (port {})", self.port().unwrap_or(0));
                    }
                    Err(e) => {
                        log::error!("the coding-agent connection could not start: {e}");
                        self.failed = Some(e.to_string());
                        self.retry_at = Some(Instant::now() + RETRY);
                    }
                }
            }
            (false, true) => self.stop(cad),
            (false, false) => {
                self.retry_at = None;
                self.failed = None;
            }
            (true, true) => {}
        }
    }

    /// "Reset access": every connected agent is dropped and the token is replaced (the new
    /// server is on a new port, so an old token is good for nothing).
    pub(crate) fn reset_access(&mut self, cad: &mut CadApp, ctx: &egui::Context) {
        if self.running.is_none() {
            return;
        }
        self.stop(cad);
        if let Err(e) = self.start(cad, ctx) {
            log::error!("the coding-agent connection did not come back after a reset: {e}");
            self.retry_at = Some(Instant::now() + RETRY);
        }
    }

    fn start(&mut self, cad: &mut CadApp, ctx: &egui::Context) -> io::Result<()> {
        // Another window of this stage that is serving agents owns the discovery file: it is not
        // overwritten, so its agents keep finding it (and this window's stopping never takes it away).
        if let Ok(other) = control_token::read_discovery(self.stage)
            && is_the_app(self.stage, &other)
        {
            return Err(io::Error::other("another Craneye CAD window already has coding agents switched on; switch them off there first"));
        }
        let instance = control_token::new_instance()?;
        let proof = control_server::ProofSpec { stage: self.stage, instance: instance.clone() };
        let (started, requests) = control_server::listen(0, ctx.clone(), Source::Agent, Some(proof))?;
        let port = started.port;
        // The agent server is for this computer only: a socket bound anywhere else is never announced.
        if !started.addr.ip().is_loopback() {
            started.stop();
            control_token::revoke(port);
            return Err(io::Error::other("the agent server is not bound to a loopback address"));
        }
        let written = control_token::Discovery::for_port(port, env!("CARGO_PKG_VERSION"), &instance)
            .and_then(|d| control_token::write_discovery(self.stage, &d));
        if let Err(e) = written {
            started.stop();
            control_token::revoke(port);
            return Err(e);
        }
        cad.set_agent_control(Some(requests));
        self.running = Some(started);
        self.instance = Some(instance);
        Ok(())
    }

    /// Stop the server: no new client, the connected ones closed, both files deleted, and the app
    /// stops reading its queue.
    pub(crate) fn stop(&mut self, cad: &mut CadApp) {
        cad.set_agent_control(None);
        self.shut();
    }

    fn shut(&mut self) {
        if let Some(started) = self.running.take() {
            started.stop();
            control_token::revoke(started.port);
            // The discovery file is shared by every window of this stage: take it away only if it
            // is still this instance's (another window may have written its own since).
            let ours = control_token::read_discovery(self.stage).ok().map(|d| Some(d.instance) == self.instance);
            if ours != Some(false) {
                control_token::remove_discovery(self.stage);
            }
            self.instance = None;
        }
    }
}

impl Drop for AgentHost {
    /// Leaving the app (the window's exit hook, or the end of the process where it runs) takes
    /// the files with it.
    fn drop(&mut self) {
        self.shut();
    }
}

/// The control port a launch really uses. `--control` and `CADCRAFT_CONTROL_PORT` open an
/// unauthenticated-by-sign-in door that exists for debug builds and tests; a shipped (release)
/// build ignores them, so the only way in on a shipped app is the agent switch.
pub(crate) fn effective_control_port(requested: Option<u16>, release: bool) -> (Option<u16>, Option<&'static str>) {
    match (requested, release) {
        (Some(_), true) => (None, Some("the control port option is ignored in this build; coding agents connect through the agent switch")),
        (port, _) => (port, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::sync::Mutex;

    use cadcraft_engine::Session;
    use cadcraft_ui_egui::Services;

    /// The tests share the real per-stage files, so they run one at a time and put back what was
    /// there.
    static FILES: Mutex<()> = Mutex::new(());

    struct Guard {
        _lock: std::sync::MutexGuard<'static, ()>,
        saved: Option<Vec<u8>>,
    }

    fn guard() -> Guard {
        let lock = FILES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let saved = control_token::discovery_path("dev").ok().and_then(|p| std::fs::read(p).ok());
        control_token::remove_discovery("dev");
        Guard { _lock: lock, saved }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            control_token::remove_discovery("dev");
            if let (Some(bytes), Ok(path)) = (self.saved.take(), control_token::discovery_path("dev")) {
                let _ = std::fs::write(path, bytes);
            }
        }
    }

    fn cad() -> CadApp {
        CadApp::new(Session::empty(), Services::default())
    }

    #[test]
    fn agent_server_binds_an_ephemeral_loopback_port() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let (mut a, mut b) = (AgentHost::new("dev", None), AgentHost::new("dev", None));
        a.apply(&mut cad, &ctx, true);
        let port = a.port().expect("it started");
        assert_ne!(port, 0);
        // Loopback only: the listener's own address.
        assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());
        let d = control_token::read_discovery("dev").unwrap();
        assert_eq!(d.port, port);
        // A second window of the same stage does not take the discovery file over: it says why.
        b.apply(&mut cad, &ctx, true);
        assert_eq!(b.port(), None);
        assert!(b.failed.as_deref().is_some_and(|f| f.contains("another Craneye CAD window")), "{:?}", b.failed);
        assert_eq!(control_token::read_discovery("dev").unwrap().port, port);
        a.stop(&mut cad);
    }

    #[test]
    fn discovery_file_is_private_and_removed_on_switch_off_and_exit() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut host = AgentHost::new("dev", None);
        host.apply(&mut cad, &ctx, true);
        let path = control_token::discovery_path("dev").unwrap();
        let port = host.port().unwrap();
        assert!(path.exists() && control_token::token_path(port).unwrap().exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for p in [&path, &control_token::token_path(port).unwrap()] {
                assert_eq!(std::fs::metadata(p).unwrap().permissions().mode() & 0o077, 0, "{}", p.display());
            }
        }
        // The switch goes off: both files go, and nothing listens.
        host.apply(&mut cad, &ctx, false);
        assert!(!path.exists() && !control_token::token_path(port).unwrap().exists());
        assert!(host.port().is_none());
        // On again, then the app exits (the host is dropped): the files go with it.
        host.apply(&mut cad, &ctx, true);
        let port = host.port().unwrap();
        assert!(path.exists());
        drop(host);
        assert!(!path.exists() && !control_token::token_path(port).unwrap().exists());
    }

    #[test]
    fn reset_access_rotates_the_token_and_drops_clients() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut host = AgentHost::new("dev", None);
        host.apply(&mut cad, &ctx, true);
        let (old_port, old_token) = (host.port().unwrap(), control_token::read(host.port().unwrap()).unwrap());
        let mut client = TcpStream::connect(("127.0.0.1", old_port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        // The client is connected and past the check: its request waits in the app's queue.
        writeln!(client, "{}", serde_json::json!({"id": 1, "method": "ping", "token": old_token})).unwrap();
        std::thread::sleep(Duration::from_millis(200));

        host.reset_access(&mut cad, &ctx);
        let new_port = host.port().expect("it came back");
        let new_token = control_token::read(new_port).unwrap();
        assert_ne!(new_token, old_token, "the token was not replaced");
        assert_eq!(control_token::read_discovery("dev").unwrap().port, new_port);
        // The old client was dropped: its connection ends.
        let mut rest = Vec::new();
        let ended = BufReader::new(&client).read_until(0, &mut rest).map(|_| true).or_else(|e| match e.kind() {
            std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::BrokenPipe => Ok::<bool, std::io::Error>(true),
            _ => Ok(false),
        });
        assert!(ended.unwrap(), "the old client stayed connected");
        let mut byte = [0u8; 1];
        assert!(matches!(client.read(&mut byte), Ok(0) | Err(_)));
        // The old token file is gone (it belonged to the old port), and the old token opens nothing.
        if new_port != old_port {
            assert!(control_token::read(old_port).is_err());
            assert!(TcpStream::connect(("127.0.0.1", old_port)).is_err(), "the old port still listens");
        }
        host.stop(&mut cad);
    }

    fn one_line(port: u16, line: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        writeln!(c, "{line}").unwrap();
        let mut r = String::new();
        let _ = BufReader::new(&c).read_line(&mut r);
        r
    }

    /// The machine's own non-loopback address, if it has one (found without sending anything).
    fn other_address() -> Option<std::net::IpAddr> {
        let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect("192.0.2.1:9").ok()?;
        let ip = s.local_addr().ok()?.ip();
        (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
    }

    #[test]
    fn the_agent_server_listens_on_loopback_only_and_wants_the_token() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut a = AgentHost::new("dev", None);
        a.apply(&mut cad, &ctx, true);
        let port = a.port().unwrap();
        // Whatever the machine's addresses, the socket itself is bound to loopback only.
        assert!(a.running.as_ref().is_some_and(|s| s.addr.ip().is_loopback() && s.addr.is_ipv4()), "not bound to a loopback address");
        assert!(TcpStream::connect(("::1", port)).is_err(), "it listens on ::1");
        // Not on the machine's other addresses either: a listener bound to 0.0.0.0 answers there.
        if let Some(ip) = other_address() {
            assert!(
                TcpStream::connect_timeout(&std::net::SocketAddr::new(ip, port), Duration::from_millis(800)).is_err(),
                "the agent server is reachable on {ip}, not only on loopback"
            );
        }
        let tok = control_token::read(port).unwrap();
        // No token, a wrong one, one flipped character, a case change: all unauthorized.
        for line in [
            r#"{"id":1,"method":"agent.hello"}"#.to_string(),
            r#"{"id":1,"method":"agent.hello","token":"x"}"#.to_string(),
            format!(r#"{{"id":1,"method":"agent.hello","token":"{}0"}}"#, &tok[..tok.len() - 1]),
            format!(r#"{{"id":1,"method":"agent.hello","token":"{}"}}"#, tok.to_uppercase()),
        ] {
            let r = one_line(port, &line);
            assert!(r.contains("unauthorized"), "{line} -> {r}");
        }
        // A browser's request (an HTTP line first, the right token in the body, a rebinding Host) runs nothing.
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = format!(r#"{{"id":1,"method":"ping","token":"{tok}"}}"#);
        write!(c, "POST / HTTP/1.1\r\nHost: rebind.evil.example:{port}\r\nContent-Length: {}\r\n\r\n{body}\n", body.len()).unwrap();
        let mut rd = BufReader::new(&c);
        let (mut first, mut rest) = (String::new(), String::new());
        let _ = rd.read_line(&mut first);
        let _ = rd.read_line(&mut rest);
        assert!(!first.contains("pong") && !rest.contains("pong"), "an HTTP request ran a command");
        a.stop(&mut cad);
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "it still listens after it was stopped");
    }

    #[test]
    fn a_second_window_never_takes_away_the_first_ones_files() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let (mut a, mut b) = (AgentHost::new("dev", None), AgentHost::new("dev", None));
        a.apply(&mut cad, &ctx, true);
        let port = a.port().unwrap();
        let instance = control_token::read_discovery("dev").unwrap().instance;
        b.apply(&mut cad, &ctx, true);
        b.apply(&mut cad, &ctx, false);
        b.stop(&mut cad);
        drop(b);
        // A is still announced, with its own instance, and its token is still there.
        let d = control_token::read_discovery("dev").expect("the first window's discovery file is gone");
        assert_eq!((d.port, d.instance), (port, instance));
        assert!(control_token::read(port).is_ok());
        a.stop(&mut cad);
        assert!(control_token::read_discovery("dev").is_err());
    }

    #[test]
    fn files_a_crash_left_are_swept_when_nothing_answers_and_kept_when_something_does() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut a = AgentHost::new("dev", None);
        a.apply(&mut cad, &ctx, true);
        let port = a.port().unwrap();
        // A live app's files are not touched by a new one starting.
        let b = AgentHost::new("dev", None);
        assert!(control_token::read_discovery("dev").is_ok() && control_token::read(port).is_ok());
        drop(b);
        // The process dies: its server is gone and no cleanup ran, so its files are left behind.
        let dead = a.running.take().expect("it was running");
        dead.stop();
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            control_token::read_discovery("dev").is_ok() && control_token::read(port).is_ok(),
            "a crash leaves its files, as it must for this test"
        );
        // The next app to start finds nothing answering at that port and sweeps both files.
        let _fresh = AgentHost::new("dev", None);
        assert!(control_token::read_discovery("dev").is_err(), "the discovery file of a dead app was left to be believed");
        assert!(control_token::read(port).is_err(), "the token file of a dead app was left behind");
    }

    #[test]
    fn the_switch_turns_off_when_the_account_changes_or_signs_out() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut host = AgentHost::new("dev", None);
        let identity = |email: Option<&str>| cadcraft_ui_egui::agent_ui::Identity {
            stage: "dev".into(),
            email: email.map(str::to_string),
            workspace: Some("Acme".into()),
            role: Some("owner".into()),
        };
        cad.agent.identity = identity(Some("a@b.test"));
        cad.agent.settings.enabled = true;
        host.sync(&mut cad, &ctx);
        assert!(cad.agent.settings.enabled && host.port().is_some());
        // The same person: stays on. Someone else signs in: off, and the connection is gone.
        host.sync(&mut cad, &ctx);
        assert!(cad.agent.settings.enabled);
        cad.agent.identity = identity(Some("c@d.test"));
        host.sync(&mut cad, &ctx);
        assert!(!cad.agent.settings.enabled, "the switch survived to a different account");
        assert!(host.port().is_none() && control_token::read_discovery("dev").is_err());
        // Turned on again for the new person; then signing out turns it off.
        cad.agent.settings.enabled = true;
        host.sync(&mut cad, &ctx);
        assert!(cad.agent.settings.enabled);
        cad.agent.identity = identity(None);
        host.sync(&mut cad, &ctx);
        assert!(!cad.agent.settings.enabled && host.port().is_none());
        // Nobody signed in at all: it cannot be turned on.
        cad.agent.settings.enabled = true;
        host.sync(&mut cad, &ctx);
        assert!(!cad.agent.settings.enabled);
    }

    #[test]
    fn release_build_ignores_the_control_flag() {
        assert_eq!(effective_control_port(Some(5000), true).0, None);
        assert!(effective_control_port(Some(5000), true).1.is_some());
        assert_eq!(effective_control_port(Some(5000), false), (Some(5000), None));
        assert_eq!(effective_control_port(None, true), (None, None));
    }

    #[test]
    fn launcher_path_is_beside_the_app_and_only_if_there() {
        let dir = std::env::temp_dir().join(format!("craneye-launcher-beside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join(format!("cadcraft{}", std::env::consts::EXE_SUFFIX));
        assert_eq!(launcher_beside(&exe), None, "no launcher there");
        let launcher = dir.join(format!("craneye-cad-mcp{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&launcher, b"x").unwrap();
        assert_eq!(launcher_beside(&exe).as_deref(), Some(launcher.to_string_lossy().as_ref()));
        // A folder of that name is not a launcher.
        std::fs::remove_file(&launcher).unwrap();
        std::fs::create_dir(&launcher).unwrap();
        assert_eq!(launcher_beside(&exe), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_follows_the_switch_and_reset_tells_the_panel_and_keeps_the_settings() {
        let _g = guard();
        let dir = std::env::temp_dir().join(format!("craneye-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut cad, ctx) = (cad(), egui::Context::default());
        cad.agent.settings.enabled = false;
        cad.agent.identity = cadcraft_ui_egui::agent_ui::Identity {
            stage: "dev".into(),
            email: Some("a@b.test".into()),
            workspace: Some("Acme".into()),
            role: Some("owner".into()),
        };
        let mut host = AgentHost::new("dev", Some(dir.clone())).with_launcher(Some("/x/craneye-cad-mcp".into()));
        host.sync(&mut cad, &ctx);
        let info = cad.agent.host.clone();
        assert!(info.available && !info.running && info.clients == 0 && info.launcher_path.as_deref() == Some("/x/craneye-cad-mcp"));
        // The switch on: the server comes up and the panel is told. One agent connects.
        cad.agent.settings.enabled = true;
        host.sync(&mut cad, &ctx);
        assert!(cad.agent.host.running && host.port().is_some());
        let port = host.port().unwrap();
        let _client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        for _ in 0..50 {
            if host.clients() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        host.sync(&mut cad, &ctx);
        assert_eq!(cad.agent.host.clients, 1);
        // Reset access asked for by the panel: a new connection, the request answered (cleared).
        let old_token = control_token::read(port).unwrap();
        cad.agent.host.reset_requested = true;
        host.sync(&mut cad, &ctx);
        assert!(!cad.agent.host.reset_requested && cad.agent.host.running);
        let new_port = host.port().unwrap();
        assert_ne!(control_token::read(new_port).unwrap(), old_token);
        // Modes and folders are kept when they change, and the switch is not.
        cad.agent.settings.read_only = true;
        cad.agent.settings.read_folder = Some(std::env::temp_dir().canonicalize().unwrap());
        host.sync(&mut cad, &ctx);
        let kept = agent_settings::load(Some(&dir));
        assert!(kept.read_only && kept.read_folder.is_some() && !kept.enabled);
        // The switch off: the server goes and the panel is told.
        cad.agent.settings.enabled = false;
        host.sync(&mut cad, &ctx);
        assert!(!cad.agent.host.running && host.port().is_none());
        assert!(control_token::read_discovery("dev").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_that_only_holds_the_port_is_not_the_app_and_a_rewritten_file_is_not_swept() {
        let _g = guard();
        let (mut cad, ctx) = (cad(), egui::Context::default());
        let mut a = AgentHost::new("dev", None);
        a.apply(&mut cad, &ctx, true);
        let d = control_token::read_discovery("dev").unwrap();
        assert!(is_the_app("dev", &d), "the app does not answer its own proof");
        // The stage is part of the proof: asked as the other stage, the same app is not "it".
        assert!(!is_the_app("prod", &d));
        // A newer window rewrote the discovery file meanwhile: a sweep that read the old one leaves it.
        let mut newer = d.clone();
        newer.instance = "ffffffffffffffffffffffffffffffff".to_string();
        control_token::write_discovery("dev", &newer).unwrap();
        remove_if_still("dev", &d);
        assert_eq!(control_token::read_discovery("dev").unwrap().instance, newer.instance, "a newer window's file was swept");
        control_token::write_discovery("dev", &d).unwrap();
        a.stop(&mut cad);
        // A program that holds a dead app's port and never proves anything: its files are swept.
        let squatter = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = squatter.local_addr().unwrap().port();
        let token_file = control_token::token_path(port).unwrap();
        control_token::write_discovery("dev", &control_token::Discovery::for_port(port, "1", "0123456789abcdef").unwrap()).unwrap();
        control_token::write_token_for_test(port, "left-by-a-dead-app").unwrap();
        std::thread::spawn(move || {
            for s in squatter.incoming().flatten() {
                drop(s);
            }
        });
        let _fresh = AgentHost::new("dev", None);
        assert!(control_token::read_discovery("dev").is_err(), "a squatter's port kept a dead app's discovery file alive");
        assert!(!token_file.exists());
    }
}
