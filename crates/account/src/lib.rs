//! Craneye CAD's desktop sign-in. Craneye's own crate.
//!
//! Email and password against the Craneye account's Supabase project, then `GET /v1/auth/whoami`
//! on the Craneye API to learn the workspace. The session is kept in the operating system's
//! keychain; the app may be used offline for 30 days after the last successful online check.
//!
//! Native only: registered `Exempt` in `xtask/src/layers.rs`, so the web build never compiles it,
//! and nothing in `crates/ui-egui` or `apps/cadcraft-web` depends on it. Every network call goes
//! through the [`Http`] trait, so the tests drive it with a fake transport and a fixed clock.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod api;
pub mod config;
pub mod gate;
pub mod http;
pub mod offline;
pub mod plan;
pub mod secret;
pub mod store;
pub mod supabase;

pub use api::{ApiError, WhoAmI};
pub use config::{Stage, StageConfig};
pub use gate::{Account, BlockReason, Deps, Gate, NeedReason, OFFLINE_ALLOWANCE, SignInError, gate, sign_in_password, sign_out};
pub use http::{Http, Method, NetError, Request, Response, UreqHttp, log_allowed};
pub use secret::Secret;
pub use store::{Keychain, MemoryStore, Saved, TokenStore};
pub use supabase::{AuthError, Tokens};
