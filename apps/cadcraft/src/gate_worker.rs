//! Account calls run off the UI thread: one job per thread, one answer back. Craneye's own file.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use cadcraft_account::{Account, Deps, Gate, Secret, SignInError, gate, sign_in_password, sign_out};

pub(crate) enum Job {
    Check,
    Password { email: String, password: Secret },
    SignOut(Option<Account>),
}

#[derive(Debug)]
pub(crate) enum Outcome {
    Gate(Gate),
    SignedIn(Result<Account, SignInError>),
    SignedOut,
}

/// The job itself, as the worker thread runs it (tests call it directly).
pub(crate) fn run(job: Job, deps: &Deps) -> Outcome {
    let now = crate::stage::now();
    match job {
        Job::Check => Outcome::Gate(gate(now, deps)),
        Job::Password { email, password } => Outcome::SignedIn(sign_in_password(now, deps, &email, &password)),
        Job::SignOut(account) => {
            sign_out(deps, account.as_ref());
            Outcome::SignedOut
        }
    }
}

/// A job running on its own thread.
pub(crate) struct GateWorker {
    rx: Receiver<Outcome>,
}

/// Starts `job` on a thread named `account`; the window repaints when it answers. `None` when no
/// thread could be started.
pub(crate) fn start(ctx: egui::Context, deps: Arc<Deps>, job: Job) -> Option<GateWorker> {
    let (tx, rx) = channel();
    let spawned = std::thread::Builder::new().name("account".into()).spawn(move || {
        let _ = tx.send(run(job, &deps));
        ctx.request_repaint();
    });
    match spawned {
        Ok(_) => Some(GateWorker { rx }),
        Err(e) => {
            log::error!("could not start the account thread: {e}");
            None
        }
    }
}

impl GateWorker {
    /// The answer, once there is one. A thread that ended without answering counts as offline.
    pub(crate) fn poll(&self) -> Option<Outcome> {
        match self.rx.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome::SignedIn(Err(SignInError::NoNetwork))),
        }
    }
}
