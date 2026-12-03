//! Which Craneye stack a build talks to. The app fills [`StageConfig`] from the values baked in at
//! build time (`deploy/envs/<stage>.env`); tests make their own.

/// The Craneye stage: development or production. They never share a keychain entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Dev,
    Prod,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::Dev => "dev",
            Stage::Prod => "prod",
        }
    }

    /// The keychain service the session is stored under.
    pub fn keychain_service(self) -> &'static str {
        match self {
            Stage::Dev => "com.craneye.cad.dev",
            Stage::Prod => "com.craneye.cad.prod",
        }
    }
}

/// The public client values of one stage. No secret: the anon key is the public client key the
/// web and mobile apps also ship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageConfig {
    pub stage: Stage,
    pub api_url: String,
    pub supabase_url: String,
    pub supabase_anon_key: String,
    pub web_url: String,
    /// The Supabase project's public signing keys (JWKS JSON), baked into the build. Offline use
    /// is allowed only on an access token one of these signed; keys are never fetched at run time.
    pub supabase_jwks: String,
}

impl StageConfig {
    /// `path` (starting with `/`) on the Supabase project.
    pub(crate) fn supabase(&self, path: &str) -> String {
        format!("{}{path}", self.supabase_url.trim_end_matches('/'))
    }

    /// `path` (starting with `/`) on the Craneye API.
    pub(crate) fn api(&self, path: &str) -> String {
        format!("{}{path}", self.api_url.trim_end_matches('/'))
    }
}
