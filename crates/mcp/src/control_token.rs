//! A per-session credential for the loopback control channel.
//!
//! The control server listens on `127.0.0.1`, but loopback TCP does not distinguish operating
//! system users: any local account can connect and drive the desktop user's command and file
//! authority (CWE-306). To authenticate the peer without changing the transport, the app issues an
//! unguessable token at startup and writes it to a file only the desktop user can read. A client
//! (the MCP bridge) reads the token from that file — which requires the same user's filesystem
//! access — and sends it with every request. A different local user cannot read the token, so
//! cannot authenticate.

use std::io;
use std::path::PathBuf;

/// Length of the token in bytes (256 bits), rendered as lowercase hex.
const TOKEN_BYTES: usize = 32;

/// Longest request line in bytes (newline excluded) the control server reads on a connection
/// before a request on it has carried the right token. The token is checked only once the whole
/// line is read (a client that sorts keys sends it last), so this bounds what a peer without the
/// token can make the app buffer (#1925). A client sends a longer request only after a shorter one
/// with the token has been answered on the same connection.
pub const MAX_UNAUTHENTICATED_LINE: usize = 64 * 1024;

/// The file holding the control token for `port`, inside a per-user private directory.
///
/// On Unix the runtime dir (`XDG_RUNTIME_DIR`, already `0700` and per-user) is preferred, else the
/// user's home; on Windows the local app-data directory. The file itself is created with
/// owner-only permissions regardless.
pub fn token_path(port: u16) -> io::Result<PathBuf> {
    Ok(private_dir()?.join(format!("cadcraft-control-{port}.token")))
}

/// Choose the Unix runtime directory, home cache, or temporary directory for an owner-only token file.
#[cfg(unix)]
fn private_dir() -> io::Result<PathBuf> {
    if let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(d));
    }
    if let Some(h) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(h).join(".cache"));
    }
    // The shared temporary directory would put the credential at a path any local account can
    // predict and plant a link at: refuse instead.
    Err(io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR or HOME is required for a private control token"))
}

/// Require the Windows per-user local app-data directory for session token storage.
#[cfg(windows)]
fn private_dir() -> io::Result<PathBuf> {
    windows_private_dir(std::env::var_os("LOCALAPPDATA"))
}

/// Validate that Windows supplied a nonempty local app-data path instead of using a shared fallback.
#[cfg(any(windows, test))]
fn windows_private_dir(local: Option<std::ffi::OsString>) -> io::Result<PathBuf> {
    local
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "LOCALAPPDATA is required for a private control token"))
}

/// Reject token storage on platforms without a supported private-directory convention.
#[cfg(not(any(unix, windows)))]
fn private_dir() -> io::Result<PathBuf> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "no private control token directory on this platform"))
}

/// Generate a fresh token and write it to [`token_path`] with owner-only permissions, returning
/// the token. The file is replaced if it already exists.
pub fn issue(port: u16) -> io::Result<String> {
    let token = random_hex()?;
    let path = token_path(port)?;
    issue_at(&path, token.as_bytes())?;
    Ok(token)
}

/// Write a token file for `port` holding `token` (tests of what an app that died leaves behind).
#[doc(hidden)]
pub fn write_token_for_test(port: u16, token: &str) -> io::Result<()> {
    issue_at(&token_path(port)?, token.as_bytes())
}

/// Create missing parent directories, then write the session token through the platform privacy helper.
fn issue_at(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write_private(path, bytes)
}

/// Read the token for `port`, trimming trailing whitespace. Used by clients (the MCP bridge).
pub fn read(port: u16) -> io::Result<String> {
    read_at(&token_path(port)?)
}

/// Read a token file the issuer wrote: not through a link, a plain file, and (Unix) readable by
/// its owner only, so a file another account planted or left open is not taken as the credential.
fn read_at(path: &std::path::Path) -> io::Result<String> {
    use std::io::Read;
    let file = open_private(path)?;
    let mut raw = String::new();
    file.take(1024).read_to_string(&mut raw)?;
    let token = raw.trim().to_string();
    if token.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty control token"));
    }
    Ok(token)
}

/// Open a file the issuer wrote: not through a link, a plain file, and (Unix) readable by its
/// owner only.
fn open_private(path: &std::path::Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    // craneye: open a link itself (FILE_FLAG_OPEN_REPARSE_POINT), not what it points to, so the
    // attribute check below can see it.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the control token is not a plain file"));
    }
    #[cfg(unix)]
    if std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o077 != 0 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "the control token file is readable by other users"));
    }
    // craneye: a reparse point (a link or junction) is not the file the app wrote. Windows keeps the
    // user's own folder ACL on the file; there is no owner check here (Unix has none either: its mode and
    // O_NOFOLLOW checks are what is enforced).
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the control token is a link"));
    }
    Ok(file)
}

/// Remove the token file (best effort), called when the server stops.
pub fn revoke(port: u16) {
    if let Ok(path) = token_path(port) {
        let _ = std::fs::remove_file(path);
    }
}

// craneye: proof that the program at a port is the app that wrote the token file. The launcher sends a
// fresh nonce before it sends the token or any request, and the app answers with an HMAC of it
// keyed by the token, so a program that merely listens on a dead app's port can neither learn the
// token nor be taken for the app. The answer covers the stage, port and instance too.

/// The label that keeps this proof from being any other HMAC of the token.
const PROOF_LABEL: &str = "craneye-agent-proof";

/// A fresh instance id for one start of the app's agent server (16 random bytes, hex).
pub fn new_instance() -> io::Result<String> {
    random_hex_of::<16>()
}

/// A fresh nonce for one proof (16 random bytes, hex).
pub fn new_nonce() -> io::Result<String> {
    random_hex_of::<16>()
}

/// Whether `s` is a plausible nonce or instance: 8 to 64 hex characters.
pub fn plausible_hex(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `HMAC-SHA256(token, label NUL stage NUL port NUL instance NUL nonce)` as lowercase hex.
pub fn proof(token: &str, stage: &str, port: u16, instance: &str, nonce: &str) -> String {
    use hmac::{Hmac, Mac};
    let mut mac = match Hmac::<sha2::Sha256>::new_from_slice(token.as_bytes()) {
        Ok(m) => m,
        // HMAC takes a key of any length; this arm is not reachable, and answers nothing useful.
        Err(_) => return String::new(),
    };
    mac.update(format!("{PROOF_LABEL}\0{stage}\0{port}\0{instance}\0{nonce}").as_bytes());
    mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison of two tokens, so a wrong token cannot be guessed byte by byte.
pub fn matches(expected: &str, given: &str) -> bool {
    let (a, b) = (expected.as_bytes(), given.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Encode 256 bits of operating-system randomness as lowercase hexadecimal, propagating entropy failures.
fn random_hex() -> io::Result<String> {
    random_hex_of::<TOKEN_BYTES>()
}

/// `N` bytes of operating-system randomness as lowercase hex.
fn random_hex_of<const N: usize>() -> io::Result<String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(format!("no secure randomness: {e}")))?;
    let mut s = String::with_capacity(N * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    Ok(s)
}

/// Replace a stale token with an exclusively created file using Unix mode `0600`, then flush its bytes.
#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    // Replace any stale file, then create fresh with mode 0600 so no other user can read the token.
    let _ = std::fs::remove_file(path);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(bytes)?;
    f.flush()
}

/// Exclusively create and flush a replacement token within the per-user directory selected by the caller.
#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    // On Windows the per-user LOCALAPPDATA directory is already ACL-protected to the user.
    let _ = std::fs::remove_file(path);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes)?;
    f.flush()
}

// craneye: the discovery file of the coding-agent connection (D4). The desktop app writes it
// beside the token when the agent switch turns on and deletes it when it turns off or the app
// exits; the `craneye-cad-mcp` launcher reads it. Same directory, same owner-only (0600), no-link
// rules as the token.

/// The most the launcher reads of a discovery file: a real one is about a hundred bytes.
pub const MAX_DISCOVERY: usize = 4096;

/// What the discovery file says: where the app's agent server listens and which token file holds
/// its token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub port: u16,
    /// The app's process id. Informational (`--status`): the launcher relies on the connection and
    /// the token, since checking a process needs `unsafe` system calls the repo forbids.
    pub pid: u32,
    pub version: String,
    pub token_file: PathBuf,
    /// A random id of this start of the app's agent server: what a proof covers and what tells one
    /// app instance's files from another's.
    pub instance: String,
}

impl Discovery {
    /// The discovery of this process listening on `port`.
    pub fn for_port(port: u16, version: &str, instance: &str) -> io::Result<Self> {
        Ok(Self { port, pid: std::process::id(), version: version.to_string(), token_file: token_path(port)?, instance: instance.to_string() })
    }
}

/// The discovery file of `stage` (`dev` or `prod`; nothing else names a file).
pub fn discovery_path(stage: &str) -> io::Result<PathBuf> {
    if !matches!(stage, "dev" | "prod") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the stage is dev or prod"));
    }
    Ok(private_dir()?.join(format!("craneye-cad-{stage}-agent.json")))
}

/// Write the discovery file of `stage`, owner-only, replacing any old one.
pub fn write_discovery(stage: &str, d: &Discovery) -> io::Result<()> {
    let body = serde_json::json!({
        "v": 1,
        "port": d.port,
        "pid": d.pid,
        "version": d.version,
        "tokenFile": d.token_file.to_string_lossy(),
        "instance": d.instance,
    });
    issue_at(&discovery_path(stage)?, body.to_string().as_bytes())
}

/// Read the discovery file of `stage`: a plain, owner-only file of at most [`MAX_DISCOVERY`]
/// bytes that names a loopback port and that port's own token file, and nothing else.
pub fn read_discovery(stage: &str) -> io::Result<Discovery> {
    use std::io::Read;
    let file = open_private(&discovery_path(stage)?)?;
    let mut raw = String::new();
    file.take(MAX_DISCOVERY as u64 + 1).read_to_string(&mut raw)?;
    if raw.len() > MAX_DISCOVERY {
        return Err(bad("the discovery file is too large"));
    }
    parse_discovery(&raw)
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// The discovery in `text`, or why it is not one. Never trusts a path it names: the token file
/// must be exactly the one `port` has.
pub fn parse_discovery(text: &str) -> io::Result<Discovery> {
    let v: serde_json::Value = serde_json::from_str(text).map_err(|_| bad("the discovery file is not JSON"))?;
    let o = v.as_object().ok_or_else(|| bad("the discovery file is not an object"))?;
    if o.get("v").and_then(serde_json::Value::as_u64) != Some(1) {
        return Err(bad("the discovery file has an unknown version"));
    }
    let port = o
        .get("port")
        .and_then(serde_json::Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .ok_or_else(|| bad("the discovery file has no valid port"))?;
    let pid = o
        .get("pid")
        .and_then(serde_json::Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
        .ok_or_else(|| bad("the discovery file has no valid process id"))?;
    let version = o
        .get("version")
        .and_then(serde_json::Value::as_str)
        .filter(|s| s.len() <= 64)
        .ok_or_else(|| bad("the discovery file has no valid version"))?;
    let named = o.get("tokenFile").and_then(serde_json::Value::as_str).ok_or_else(|| bad("the discovery file names no token file"))?;
    if std::path::Path::new(named) != token_path(port)? {
        return Err(bad("the discovery file names a token file that is not this port's"));
    }
    let instance = o
        .get("instance")
        .and_then(serde_json::Value::as_str)
        .filter(|s| plausible_hex(s))
        .ok_or_else(|| bad("the discovery file has no valid instance"))?;
    Ok(Discovery { port, pid, version: version.to_string(), token_file: PathBuf::from(named), instance: instance.to_string() })
}

/// Remove the discovery file of `stage` (best effort).
pub fn remove_discovery(stage: &str) {
    if let Ok(path) = discovery_path(stage) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An issued token has the expected size, can be read back, and disappears after revocation.
    #[test]
    fn issue_then_read_round_trips() {
        let port = 50000 + (std::process::id() % 10000) as u16;
        let token = issue(port).unwrap();
        assert_eq!(token.len(), TOKEN_BYTES * 2);
        assert_eq!(read(port).unwrap(), token);
        revoke(port);
        assert!(read(port).is_err());
    }

    /// Token comparison rejects different bytes and lengths while accepting identical tokens.
    #[test]
    fn matches_is_exact() {
        assert!(matches("abc", "abc"));
        assert!(!matches("abc", "abd"));
        assert!(!matches("abc", "ab"));
        assert!(!matches("", "x"));
    }

    /// A token issued on Unix grants no file permission bits to group or other users.
    #[cfg(unix)]
    #[test]
    fn token_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let port = 40000 + (std::process::id() % 10000) as u16;
        issue(port).unwrap();
        let mode = std::fs::metadata(token_path(port).unwrap()).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "token file is readable by group/other: {:o}", mode);
        revoke(port);
    }
    /// Windows token storage rejects absent or empty app-data paths and preserves a supplied path.
    #[test]
    fn windows_requires_local_app_data() {
        assert!(windows_private_dir(None).is_err());
        assert!(windows_private_dir(Some("".into())).is_err());
        assert_eq!(windows_private_dir(Some("private-app-data".into())).unwrap(), PathBuf::from("private-app-data"));
    }

    /// A link, or a file other users can read, is not accepted as the token.
    #[cfg(unix)]
    #[test]
    fn read_refuses_links_and_shared_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("cadcraft-token-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let secret = dir.join("secret");
        issue_at(&secret, b"abc").unwrap();
        assert_eq!(read_at(&secret).unwrap(), "abc");
        let link = dir.join("link");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        assert!(read_at(&link).is_err());
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_at(&secret).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Token issuance creates its missing directory hierarchy before writing the credential.
    #[test]
    fn issuance_creates_missing_parent() {
        let dir = std::env::temp_dir().join(format!("cadcraft-token-parent-{}", std::process::id()));
        let path = dir.join("missing/cache/session.token");
        issue_at(&path, b"secret").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"secret");
        std::fs::remove_dir_all(dir).unwrap();
    }

    // craneye: discovery file tests.

    #[test]
    fn discovery_round_trips_and_is_private() {
        let d = Discovery::for_port(41234, "0.21.0", "0123456789abcdef0123456789abcdef").unwrap();
        let path = discovery_path("dev").unwrap();
        let had = std::fs::read(&path).ok();
        write_discovery("dev", &d).unwrap();
        assert_eq!(read_discovery("dev").unwrap(), d);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
        remove_discovery("dev");
        assert!(read_discovery("dev").is_err());
        if let Some(b) = had {
            std::fs::write(&path, b).unwrap();
        }
    }

    #[test]
    fn only_dev_and_prod_name_a_discovery_file() {
        for stage in ["", "staging", "../dev", "dev/../prod", "DEV"] {
            assert!(discovery_path(stage).is_err(), "{stage:?}");
        }
        assert_ne!(discovery_path("dev").unwrap(), discovery_path("prod").unwrap());
    }

    #[test]
    fn hostile_discovery_files_are_refused_not_trusted() {
        let good_token = token_path(41234).unwrap();
        let ok = |port: &str, token: &str| {
            format!(r#"{{"v":1,"port":{port},"pid":7,"version":"1","tokenFile":{},"instance":"0123456789abcdef"}}"#, serde_json::json!(token))
        };
        assert!(parse_discovery(&ok("41234", &good_token.to_string_lossy())).is_ok());
        let huge_version = "x".repeat(100);
        let cases = [
            String::new(),
            "garbage".into(),
            "[]".into(),
            "null".into(),
            "{}".into(),
            r#"{"v":2,"port":1,"pid":1,"version":"1","tokenFile":"x"}"#.into(),
            ok("0", &good_token.to_string_lossy()),
            ok("65536", &good_token.to_string_lossy()),
            ok("-1", &good_token.to_string_lossy()),
            ok("\"41234\"", &good_token.to_string_lossy()),
            ok("41234", "../../etc/passwd"),
            ok("41234", "/etc/passwd"),
            ok("41234", ""),
            ok("41234", &format!("{}/../x", good_token.display())),
            format!(r#"{{"v":1,"port":41234,"pid":7,"version":"{huge_version}","tokenFile":{}}}"#, serde_json::json!(good_token.to_string_lossy())),
            format!(r#"{{"v":1,"port":41234,"pid":-3,"version":"1","tokenFile":{}}}"#, serde_json::json!(good_token.to_string_lossy())),
            format!(r#"{{"v":1,"port":41234,"pid":7,"version":5,"tokenFile":{}}}"#, serde_json::json!(good_token.to_string_lossy())),
            r#"{"v":1,"port":41234,"pid":7,"version":"1","tokenFile":5}"#.to_string(),
        ];
        for c in cases {
            assert!(parse_discovery(&c).is_err(), "{c}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_open_or_huge_discovery_file_is_not_read() {
        use std::os::unix::fs::PermissionsExt;
        let had = std::fs::read(discovery_path("prod").unwrap()).ok();
        let d = Discovery::for_port(41235, "1", "0123456789abcdef0123456789abcdef").unwrap();
        let path = discovery_path("prod").unwrap();
        write_discovery("prod", &d).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_discovery("prod").is_err(), "a group/other readable file was read");
        std::fs::remove_file(&path).unwrap();
        let elsewhere = std::env::temp_dir().join(format!("cadcraft-disc-{}", std::process::id()));
        write_discovery("prod", &d).unwrap();
        std::fs::rename(&path, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
        assert!(read_discovery("prod").is_err(), "a link was followed");
        std::fs::remove_file(&path).unwrap();
        std::fs::write(&elsewhere, vec![b' '; MAX_DISCOVERY + 10]).unwrap();
        std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::rename(&elsewhere, &path).unwrap();
        assert!(read_discovery("prod").is_err(), "an oversized file was read");
        remove_discovery("prod");
        if let Some(b) = had {
            std::fs::write(&path, b).unwrap();
        }
    }

    #[test]
    fn the_proof_is_an_hmac_of_everything_it_covers() {
        let base = proof("secret-token", "dev", 41234, "0123456789abcdef", "fedcba9876543210");
        // A known answer (HMAC-SHA256, computed independently), so the label and field order are fixed.
        assert_eq!(base, "b6b43781407e862550fc269cf8db35df50b3b20c410926a0e3112a3374edb601");
        for other in [
            proof("other-token", "dev", 41234, "0123456789abcdef", "fedcba9876543210"),
            proof("secret-token", "prod", 41234, "0123456789abcdef", "fedcba9876543210"),
            proof("secret-token", "dev", 41235, "0123456789abcdef", "fedcba9876543210"),
            proof("secret-token", "dev", 41234, "0123456789abcdee", "fedcba9876543210"),
            proof("secret-token", "dev", 41234, "0123456789abcdef", "fedcba9876543211"),
        ] {
            assert!(!matches(&base, &other));
        }
        // Fields cannot be shifted into one another.
        assert!(!matches(&proof("t", "dev", 1, "ab", "cd"), &proof("t", "dev1", 0, "ab", "cd")));
        assert!(plausible_hex(&new_nonce().unwrap()) && plausible_hex(&new_instance().unwrap()));
        assert_ne!(new_nonce().unwrap(), new_nonce().unwrap());
        for bad in ["", "short", "zzzzzzzzzzzz", &"a".repeat(65), "ab cd ef gh"] {
            assert!(!plausible_hex(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_discovery_without_an_instance_is_not_trusted() {
        let token = token_path(41234).unwrap();
        let text = format!(r#"{{"v":1,"port":41234,"pid":7,"version":"1","tokenFile":{}}}"#, serde_json::json!(token.to_string_lossy()));
        assert!(parse_discovery(&text).is_err());
        let bad = format!(
            r#"{{"v":1,"port":41234,"pid":7,"version":"1","tokenFile":{},"instance":"not hex!"}}"#,
            serde_json::json!(token.to_string_lossy())
        );
        assert!(parse_discovery(&bad).is_err());
    }
}
