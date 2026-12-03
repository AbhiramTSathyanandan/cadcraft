//! The Craneye stack this build talks to, fixed at build time (see `stage_manifest`). Craneye's own file.
//!
//! Debug builds read `CRANEYE_RECHECK_SECS` (see `gate_phase::recheck_every`) to try the daily
//! account re-check by hand.

use std::sync::Arc;

use cadcraft_account::{Deps, Keychain, Stage, StageConfig, UreqHttp};
use chrono::{DateTime, Utc};

/// `dev` or `prod`.
pub(crate) const STAGE: &str = env!("CRANEYE_STAGE");

/// The public values of this build's stage.
pub(crate) fn config() -> StageConfig {
    StageConfig {
        stage: if STAGE == "prod" { Stage::Prod } else { Stage::Dev },
        api_url: env!("CRANEYE_API_URL").to_string(),
        supabase_url: env!("CRANEYE_SUPABASE_URL").to_string(),
        supabase_anon_key: env!("CRANEYE_SUPABASE_ANON_KEY").to_string(),
        web_url: env!("CRANEYE_WEB_URL").to_string(),
        supabase_jwks: env!("CRANEYE_SUPABASE_JWKS").to_string(),
    }
}

/// The real network and keychain for the sign-in gate.
pub(crate) fn auth_deps() -> Arc<Deps> {
    let cfg = config();
    let store = Arc::new(Keychain::new(cfg.stage));
    Arc::new(Deps { cfg, http: Arc::new(UreqHttp::new()), store })
}

/// The time now, for the gate (the workspace's chrono has no clock feature).
pub(crate) fn now() -> DateTime<Utc> {
    DateTime::<Utc>::from(std::time::SystemTime::now())
}

/// What About shows for a stage: the stage name unless it is the production one.
pub(crate) fn about_label(stage: &str) -> Option<&'static str> {
    match stage {
        "dev" => Some("dev"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_matches_the_dev_manifest() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../deploy/envs/dev.env")).unwrap_or_default();
        let manifest = crate::stage_manifest::parse_manifest("dev", &text).unwrap_or_default();
        let supabase = manifest.iter().find(|(k, _)| k == "CRANEYE_SUPABASE_URL").map(|(_, v)| v.clone());
        assert_eq!(STAGE, "dev", "tests are built for dev");
        assert_eq!(config().stage, Stage::Dev);
        assert_eq!(Some(config().supabase_url), supabase);
    }

    #[test]
    fn about_shows_stage_unless_prod() {
        assert_eq!(about_label("dev"), Some("dev"));
        assert_eq!(about_label("prod"), None);
    }
}
