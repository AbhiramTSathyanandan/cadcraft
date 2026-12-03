//! What the window shows around the sign-in gate, and the text for each reason. Pure: no egui, no
//! network. Craneye's own file.

use cadcraft_account::{BlockReason, Gate, NeedReason, SignInError};
use cadcraft_ui_egui::{tf, tl};

/// Why the sign-in screen or the lock panel is shown.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Notice {
    /// The account check could not start (no thread); it is tried again shortly.
    CheckFailed,
    Need(NeedReason),
    Blocked(BlockReason),
    SignInFailed(SignInError),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Phase {
    /// The first check is running; nothing is shown but "Checking your Craneye account…".
    Checking,
    /// No editor yet: the full-window sign-in screen.
    SignIn(Notice),
    /// The editor is open and usable.
    Editor,
    /// The editor is open behind a sign-in panel: drawings stay open and autosave keeps running.
    Locked(Notice),
    /// The editor could not be built; the message and a Quit button.
    Failed(String),
}

/// The phase after a gate answer: the editor when allowed, else the sign-in screen (before the
/// editor exists) or the lock panel over it (never closing drawings).
pub(crate) fn after_gate(has_editor: bool, gate: &Gate) -> Phase {
    let notice = match gate {
        Gate::Allow(_) => return Phase::Editor,
        Gate::NeedSignIn(reason) => Notice::Need(reason.clone()),
        Gate::Blocked(reason) => Notice::Blocked(reason.clone()),
    };
    if has_editor { Phase::Locked(notice) } else { Phase::SignIn(notice) }
}

fn keychain(detail: &str) -> String {
    tf!("Craneye CAD could not use this computer's keychain to keep you signed in: {detail}", detail = detail)
}

/// The translated text shown for `notice`; none for a plain "not signed in".
pub(crate) fn message(notice: &Notice) -> Option<String> {
    let text = match notice {
        Notice::Need(NeedReason::NotSignedIn) => return None,
        Notice::CheckFailed => tl!("Craneye CAD could not check your account. It will try again in a moment.").to_string(),
        Notice::Need(NeedReason::Revoked) => tl!("You were signed out. Sign in again to continue.").to_string(),
        Notice::Need(NeedReason::OfflineTooLong) => {
            tl!("Craneye CAD has been offline for more than 30 days. Connect to the internet and sign in to continue.").to_string()
        }
        Notice::Need(NeedReason::ClockMovedBack) => {
            tl!("Your computer's clock is earlier than your last sign-in. Check the date and time, then sign in again.").to_string()
        }
        Notice::Need(NeedReason::KeysChanged) => {
            tl!("Craneye CAD needs to connect to the internet once to check your sign-in. Connect, then sign in again.").to_string()
        }
        Notice::Need(NeedReason::KeychainUnavailable(detail)) | Notice::SignInFailed(SignInError::Keychain(detail)) => keychain(detail),
        Notice::Blocked(reason) | Notice::SignInFailed(SignInError::Blocked(reason)) => match reason {
            // The app's own words: the server's text is for the log (it is written for the web app).
            BlockReason::MemberSuspended(_) => tl!("Your access to this workspace is suspended. Contact the workspace owner.").to_string(),
            BlockReason::FieldCrew => tl!("This account is a field-crew account and cannot use Craneye CAD.").to_string(),
            BlockReason::NoWorkspace => tl!("This account has no Craneye workspace.").to_string(),
            BlockReason::NotAllowed(_) => tl!("This account cannot use Craneye CAD.").to_string(),
        },
        Notice::SignInFailed(SignInError::NoNetwork) => tl!("Craneye CAD needs an internet connection to sign in.").to_string(),
        Notice::SignInFailed(SignInError::Rejected(m)) => m.clone(),
    };
    Some(text)
}

/// How often an open window checks the account again.
pub(crate) const RECHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The re-check interval: [`RECHECK_EVERY`], or `CRANEYE_RECHECK_SECS` in a debug build (for
/// trying the lock panel by hand).
pub(crate) fn recheck_every() -> std::time::Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("CRANEYE_RECHECK_SECS").ok().and_then(|s| s.trim().parse::<u64>().ok()) {
        return std::time::Duration::from_secs(secs.max(5));
    }
    RECHECK_EVERY
}

/// Whether the account is due another check, `every` after the last one.
pub(crate) fn recheck_due_after(last: std::time::Instant, now: std::time::Instant, every: std::time::Duration) -> bool {
    now.checked_duration_since(last).is_some_and(|d| d >= every)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_account::Account;
    use std::time::{Duration, Instant};

    fn account() -> Account {
        Account::new("a@b.test".into(), "Acme".into(), chrono::DateTime::UNIX_EPOCH, true, None)
    }

    #[test]
    fn allow_before_start_opens_editor() {
        assert_eq!(after_gate(false, &Gate::Allow(account())), Phase::Editor);
    }

    #[test]
    fn need_sign_in_before_start_shows_screen() {
        for reason in [
            NeedReason::NotSignedIn,
            NeedReason::Revoked,
            NeedReason::OfflineTooLong,
            NeedReason::ClockMovedBack,
            NeedReason::KeychainUnavailable("x".into()),
        ] {
            assert_eq!(after_gate(false, &Gate::NeedSignIn(reason.clone())), Phase::SignIn(Notice::Need(reason)));
        }
    }

    #[test]
    fn blocked_before_start_shows_the_suspension_message() {
        let gate = Gate::Blocked(BlockReason::MemberSuspended(String::new()));
        let phase = after_gate(false, &gate);
        let Phase::SignIn(notice) = &phase else { panic!("{phase:?}") };
        let m = message(notice).unwrap_or_default();
        assert!(m.contains("suspended") && m.contains("owner"), "{m}");
    }

    #[test]
    fn every_reason_has_its_own_message() {
        let notices = [
            Notice::Need(NeedReason::Revoked),
            Notice::Need(NeedReason::OfflineTooLong),
            Notice::Need(NeedReason::ClockMovedBack),
            Notice::Need(NeedReason::KeychainUnavailable("x".into())),
            Notice::Blocked(BlockReason::MemberSuspended(String::new())),
            Notice::Blocked(BlockReason::NotAllowed(String::new())),
            Notice::SignInFailed(SignInError::NoNetwork),
            Notice::Blocked(BlockReason::FieldCrew),
            Notice::Blocked(BlockReason::NoWorkspace),
            Notice::CheckFailed,
            Notice::Need(NeedReason::KeysChanged),
        ];
        let texts: Vec<String> = notices.iter().map(|n| message(n).unwrap_or_default()).collect();
        for (i, t) in texts.iter().enumerate() {
            assert!(!t.is_empty(), "{:?}", notices[i]);
            for other in &texts[i + 1..] {
                assert_ne!(t, other);
            }
        }
        assert!(texts[2].contains("clock"));
        assert!(texts[6].contains("internet"));
    }

    #[test]
    fn refusals_use_the_apps_own_words() {
        let server = "Field accounts can only use the field app API.";
        let shown = message(&Notice::Blocked(BlockReason::NotAllowed(server.into()))).unwrap_or_default();
        assert!(!shown.contains("field app API"), "{shown}");
        let shown = message(&Notice::Blocked(BlockReason::MemberSuspended("server words".into()))).unwrap_or_default();
        assert!(!shown.contains("server words") && shown.contains("suspended"), "{shown}");
        assert!(message(&Notice::Blocked(BlockReason::FieldCrew)).unwrap_or_default().contains("field-crew"));
        assert!(message(&Notice::Blocked(BlockReason::NoWorkspace)).unwrap_or_default().contains("no Craneye workspace"));
    }

    #[test]
    fn gate_failure_after_start_locks_instead_of_closing() {
        assert_eq!(after_gate(true, &Gate::NeedSignIn(NeedReason::Revoked)), Phase::Locked(Notice::Need(NeedReason::Revoked)));
        let suspended = BlockReason::MemberSuspended("m".into());
        assert_eq!(after_gate(true, &Gate::Blocked(suspended.clone())), Phase::Locked(Notice::Blocked(suspended)));
        assert_eq!(after_gate(true, &Gate::Allow(account())), Phase::Editor);
    }

    #[test]
    fn recheck_runs_once_a_day() {
        let t = Instant::now();
        assert!(!recheck_due_after(t, t + Duration::from_secs(23 * 3600), RECHECK_EVERY));
        assert!(recheck_due_after(t, t + Duration::from_secs(24 * 3600), RECHECK_EVERY));
    }
}
