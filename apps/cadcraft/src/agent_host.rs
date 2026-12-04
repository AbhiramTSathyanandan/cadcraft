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
        Self { stage, running: None, retry_at: None, failed: None, launcher, dir, saved }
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
        let (started, requests) = control_server::listen(0, ctx.clone(), Source::Agent)?;
        let port = started.port;
        let written =
            control_token::Discovery::for_port(port, env!("CARGO_PKG_VERSION")).and_then(|d| control_token::write_discovery(self.stage, &d));
        if let Err(e) = written {
            started.stop();
            control_token::revoke(port);
            return Err(e);
        }
        cad.set_agent_control(Some(requests));
        self.running = Some(started);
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
            control_token::remove_discovery(self.stage);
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
        // A second one gets another port, not a fixed one.
        b.apply(&mut cad, &ctx, true);
        assert_ne!(b.port(), Some(port));
        b.stop(&mut cad);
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
}
