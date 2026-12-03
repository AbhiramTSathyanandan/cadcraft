//! Where the session lives between launches: the operating system's keychain (macOS Keychain,
//! Windows Credential Manager, the Secret Service elsewhere), one entry per stage. Never a file.
//!
//! ```text
//! service  com.craneye.cad.dev | com.craneye.cad.prod   (Stage::keychain_service)
//! user     session
//! secret   {"v":1,"refresh":…,"user_id":…,"email":…,"tenant_name":…,"verified_at":RFC 3339}
//! ```
//!
//! Modelled on craft-libs `crates/suite-account/src/store.rs`. On Windows the credential is
//! machine-local (`persistence = Local`), so a refresh token minted on this computer never roams.

use std::sync::Mutex;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Stage;
use crate::secret::Secret;

/// The keychain entry's user name.
const USER: &str = "session";
/// Longest tenant name and email kept, in characters, so the stored blob stays far below the
/// 2,560 bytes Windows Credential Manager accepts.
const MAX_TENANT: usize = 120;
const MAX_EMAIL: usize = 254;

/// A stored session.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub refresh: Secret,
    pub user_id: String,
    pub email: String,
    pub tenant_name: String,
    /// When the account was last checked online. Advisory only (shown, never trusted): offline
    /// use is decided by `access` alone (see `offline`).
    pub verified_at: DateTime<Utc>,
    /// The access token from the last successful online check, kept in a keychain entry of its own
    /// (`session-access`) so each entry stays under Windows Credential Manager's size limit.
    pub access: Option<Secret>,
}

pub trait TokenStore: Send + Sync {
    /// The stored session; `Ok(None)` when there is none (a value that does not decode is cleared
    /// and counts as none); `Err` when the keychain cannot be used.
    fn load(&self) -> Result<Option<Saved>, String>;
    fn save(&self, saved: &Saved) -> Result<(), String>;
    /// Removes the session. Already gone is success.
    fn clear(&self) -> Result<(), String>;
}

#[derive(Serialize, Deserialize)]
struct Stored {
    v: u32,
    refresh: String,
    user_id: String,
    email: String,
    tenant_name: String,
    verified_at: String,
}

fn truncated(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The text kept in the keychain.
pub fn encode(saved: &Saved) -> String {
    let mut stored = Stored {
        v: 1,
        refresh: saved.refresh.expose().to_string(),
        user_id: saved.user_id.clone(),
        email: truncated(&saved.email, MAX_EMAIL),
        tenant_name: truncated(&saved.tenant_name, MAX_TENANT),
        verified_at: saved.verified_at.to_rfc3339(),
    };
    let text = serde_json::to_string(&stored).unwrap_or_default();
    zeroize::Zeroize::zeroize(&mut stored.refresh);
    text
}

/// The session in `text`, or `None` for an unknown version, bad JSON or a bad date.
pub fn decode(text: &str) -> Option<Saved> {
    let stored: Stored = serde_json::from_str(text).ok()?;
    let refresh = Secret::new(stored.refresh);
    if stored.v != 1 || refresh.expose().is_empty() {
        return None;
    }
    let verified_at = DateTime::parse_from_rfc3339(&stored.verified_at).ok()?.with_timezone(&Utc);
    Some(Saved { refresh, user_id: stored.user_id, email: stored.email, tenant_name: stored.tenant_name, verified_at, access: None })
}

/// The platform keychain, one entry per stage.
pub struct Keychain {
    service: &'static str,
    user: &'static str,
}

impl Keychain {
    pub fn new(stage: Stage) -> Keychain {
        Keychain { service: stage.keychain_service(), user: USER }
    }

    /// An entry under another user name, for the by-hand keychain test only.
    #[doc(hidden)]
    pub fn with_user(stage: Stage, user: &'static str) -> Keychain {
        Keychain { service: stage.keychain_service(), user }
    }

    fn entry_for(&self, user: &str) -> Result<keyring_core::Entry, String> {
        // Installs the platform store on the first call, once per process.
        if let Err(e) = keyring::Entry::store_status() {
            return Err(e.to_string());
        }
        #[cfg(target_os = "windows")]
        {
            let modifiers = std::collections::HashMap::from([("persistence", "Local")]);
            keyring_core::Entry::new_with_modifiers(self.service, user, &modifiers).map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "windows"))]
        keyring_core::Entry::new(self.service, user).map_err(|e| e.to_string())
    }

    fn entry(&self) -> Result<keyring_core::Entry, String> {
        self.entry_for(self.user)
    }

    /// The entry holding the access token.
    fn access_entry(&self) -> Result<keyring_core::Entry, String> {
        self.entry_for(&format!("{}-access", self.user))
    }
}

fn remove(entry: &keyring_core::Entry) -> Result<(), String> {
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

impl TokenStore for Keychain {
    fn load(&self) -> Result<Option<Saved>, String> {
        let entry = self.entry()?;
        let text = match entry.get_password() {
            Ok(text) => Secret::new(text),
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        match decode(text.expose()) {
            Some(mut saved) => {
                saved.access = match self.access_entry()?.get_password() {
                    Ok(token) => Some(Secret::new(token)),
                    Err(keyring::Error::NoEntry) => None,
                    Err(e) => return Err(e.to_string()),
                };
                Ok(Some(saved))
            }
            None => {
                log::warn!("the stored Craneye session could not be read; it was removed");
                self.clear()?;
                Ok(None)
            }
        }
    }

    fn save(&self, saved: &Saved) -> Result<(), String> {
        // The token first: a session saved without its matching token would only ask for sign-in
        // offline, never allow more.
        match &saved.access {
            Some(token) => self.access_entry()?.set_password(token.expose()).map_err(|e| e.to_string())?,
            None => remove(&self.access_entry()?)?,
        }
        let text = Secret::new(encode(saved));
        self.entry()?.set_password(text.expose()).map_err(|e| e.to_string())
    }

    fn clear(&self) -> Result<(), String> {
        remove(&self.entry()?)?;
        remove(&self.access_entry()?)
    }
}

/// A keychain stand-in that keeps the same text in memory. For tests, and for "no keychain".
#[derive(Default)]
pub struct MemoryStore {
    text: Mutex<Option<String>>,
    access: Mutex<Option<String>>,
    unavailable: bool,
}

impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// A machine whose keychain cannot be used: every call fails.
    pub fn unavailable() -> MemoryStore {
        MemoryStore { unavailable: true, ..MemoryStore::default() }
    }

    /// Puts raw text in the store, as a damaged or foreign keychain item would hold.
    pub fn put_raw(&self, text: &str) {
        if let Ok(mut t) = self.text.lock() {
            *t = Some(text.to_string());
        }
    }

    fn check(&self) -> Result<(), String> {
        if self.unavailable { Err("no keychain on this computer".to_string()) } else { Ok(()) }
    }
}

impl TokenStore for MemoryStore {
    fn load(&self) -> Result<Option<Saved>, String> {
        self.check()?;
        let mut text = self.text.lock().map_err(|e| e.to_string())?;
        let mut saved = text.as_deref().and_then(decode);
        if saved.is_none() {
            *text = None;
        }
        if let Some(s) = &mut saved {
            s.access = self.access.lock().map_err(|e| e.to_string())?.clone().map(Secret::new);
        }
        Ok(saved)
    }

    fn save(&self, saved: &Saved) -> Result<(), String> {
        self.check()?;
        *self.access.lock().map_err(|e| e.to_string())? = saved.access.as_ref().map(|t| t.expose().to_string());
        *self.text.lock().map_err(|e| e.to_string())? = Some(encode(saved));
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        self.check()?;
        *self.text.lock().map_err(|e| e.to_string())? = None;
        *self.access.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }
}
