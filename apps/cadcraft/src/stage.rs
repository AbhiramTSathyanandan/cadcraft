//! The Craneye stack this build talks to, fixed at build time (see `stage_manifest`). Craneye's own file.

/// `dev` or `prod`.
pub(crate) const STAGE: &str = env!("CRANEYE_STAGE");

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
    fn about_shows_stage_unless_prod() {
        assert_eq!(about_label("dev"), Some("dev"));
        assert_eq!(about_label("prod"), None);
    }
}
