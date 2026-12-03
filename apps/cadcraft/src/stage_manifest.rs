//! The Craneye stage (dev or prod) a build talks to, read at build time from `CRANEYE_STAGE` and the
//! committed manifest `deploy/envs/<stage>.env`. Shared by `build.rs` (through `#[path]`) and, for its
//! tests, the app. Craneye's own file; no secrets: the manifests hold public client values only.

use std::path::Path;

/// The keys every manifest must define, in the order they are emitted.
/// `CRANEYE_SUPABASE_JWKS` is the project's public signing keys (one-line JSON), which offline use
/// is checked against.
pub const REQUIRED_KEYS: [&str; 5] =
    ["CRANEYE_API_URL", "CRANEYE_SUPABASE_URL", "CRANEYE_SUPABASE_ANON_KEY", "CRANEYE_WEB_URL", "CRANEYE_SUPABASE_JWKS"];

/// A plausible public JWKS: a key list with ids and an asymmetric algorithm, and no private part.
/// (The account crate parses it fully; build scripts have no JSON parser.)
fn jwks_ok(value: &str) -> bool {
    let asymmetric = value.contains("\"alg\":\"ES256\"") || value.contains("\"alg\":\"RS256\"");
    value.starts_with("{\"keys\":[{") && value.contains("\"kid\":\"") && asymmetric && !value.contains("\"alg\":\"HS") && !value.contains("\"d\":")
}

/// The exact refusal for a missing or empty `CRANEYE_STAGE`.
const MISSING: &str = "CRANEYE_STAGE is required: set it to dev or prod (test builds use dev), e.g. CRANEYE_STAGE=dev cargo build -p cadcraft";

/// `dev` or `prod`, exactly; anything else (including a missing or blank value) is refused.
pub fn parse_stage(value: Option<&str>) -> Result<&'static str, String> {
    match value.map(str::trim) {
        None | Some("") => Err(MISSING.to_string()),
        Some("dev") => Ok("dev"),
        Some("prod") => Ok("prod"),
        Some(other) => Err(format!("CRANEYE_STAGE must be dev or prod, not {other:?}")),
    }
}

/// The stage for a build: a release-profile build must name its stage (so a packaged build can never
/// pick a stack by accident); a debug build and the tests default to `dev` when none is given.
pub fn resolve_stage(value: Option<&str>, release: bool) -> Result<&'static str, String> {
    let blank = value.is_none_or(|v| v.trim().is_empty());
    if blank && !release { Ok("dev") } else { parse_stage(value) }
}

/// The required values of a manifest, in `REQUIRED_KEYS` order. `KEY=value` lines, `#` comments, no
/// quotes and no interpolation. A missing or empty key or a URL that is not https is refused, naming
/// the stage and the key.
pub fn parse_manifest(stage: &str, text: &str) -> Result<Vec<(String, String)>, String> {
    let mut found: Vec<(&str, &str)> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some((key, value)) = line.split_once('=') {
            found.push((key.trim(), value.trim()));
        }
    }
    let mut out = Vec::new();
    for key in REQUIRED_KEYS {
        let value = found.iter().rev().find(|(k, _)| *k == key).map(|(_, v)| *v).unwrap_or_default();
        if value.is_empty() {
            return Err(format!("the {stage} manifest deploy/envs/{stage}.env has no {key}"));
        }
        if key.ends_with("_URL") && !value.starts_with("https://") {
            return Err(format!("{key} in deploy/envs/{stage}.env must be an https URL"));
        }
        if key == "CRANEYE_SUPABASE_JWKS" && !jwks_ok(value) {
            return Err(format!("{key} in deploy/envs/{stage}.env must be the project's public ES256 or RS256 JWKS on one line"));
        }
        out.push((key.to_string(), value.to_string()));
    }
    Ok(out)
}

/// For `build.rs` only: reads the environment and the manifest and prints the cargo lines that bake
/// the stage and its public values into the build.
/// The values `stage` bakes into a build: the stage's committed manifest, parsed and checked.
pub fn stage_values(stage: &str, manifest_dir: &Path) -> Result<Vec<(String, String)>, String> {
    let path = manifest_dir.join("../../deploy/envs").join(format!("{stage}.env"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse_manifest(stage, &text)
}

pub fn emit(manifest_dir: &Path) -> Result<(), String> {
    println!("cargo:rerun-if-env-changed=CRANEYE_STAGE");
    println!("cargo:rerun-if-changed=../../deploy/envs/dev.env");
    println!("cargo:rerun-if-changed=../../deploy/envs/prod.env");
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let stage = resolve_stage(std::env::var("CRANEYE_STAGE").ok().as_deref(), release)?;
    let values = stage_values(stage, manifest_dir)?;
    println!("cargo:rustc-env=CRANEYE_STAGE={stage}");
    for (key, value) in values {
        println!("cargo:rustc-env={key}={value}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "# c\nCRANEYE_API_URL=https://a.example\nCRANEYE_SUPABASE_URL=https://s.example\nCRANEYE_SUPABASE_ANON_KEY=k\nCRANEYE_WEB_URL=https://w.example\nCRANEYE_SUPABASE_JWKS={\"keys\":[{\"alg\":\"ES256\",\"kid\":\"k1\",\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"a\",\"y\":\"b\"}]}\n";

    #[test]
    fn manifest_needs_the_projects_public_signing_keys() {
        let without = GOOD.lines().filter(|l| !l.starts_with("CRANEYE_SUPABASE_JWKS")).collect::<Vec<_>>().join("\n");
        let m = parse_manifest("dev", &without).expect_err("refused");
        assert!(m.contains("CRANEYE_SUPABASE_JWKS"), "{m}");
        for bad in ["[]", "{\"keys\":[]}", "{\"keys\":[{\"alg\":\"HS256\",\"kid\":\"k\"}]}"] {
            let text = GOOD
                .replace(GOOD.lines().find(|l| l.starts_with("CRANEYE_SUPABASE_JWKS")).unwrap_or_default(), &format!("CRANEYE_SUPABASE_JWKS={bad}"));
            assert!(parse_manifest("dev", &text).is_err(), "{bad}");
        }
    }

    #[test]
    fn build_without_stage_fails_with_a_clear_message() {
        for value in [None, Some(""), Some("  ")] {
            let m = parse_stage(value).expect_err("refused");
            assert!(m.contains("CRANEYE_STAGE") && m.contains("dev or prod"), "{m}");
            // A release build refuses it too; only a debug build falls back.
            assert!(resolve_stage(value, true).is_err(), "{value:?}");
        }
    }

    #[test]
    fn debug_build_defaults_to_dev() {
        for value in [None, Some(""), Some(" ")] {
            assert_eq!(resolve_stage(value, false), Ok("dev"));
        }
        assert_eq!(resolve_stage(Some("prod"), false), Ok("prod"));
        assert!(resolve_stage(Some("staging"), false).is_err(), "a wrong value is never defaulted");
        assert_eq!(resolve_stage(Some("prod"), true), Ok("prod"));
    }

    #[test]
    fn unknown_stage_is_refused() {
        for bad in ["staging", "Dev", "production"] {
            assert!(parse_stage(Some(bad)).is_err(), "{bad}");
        }
        assert_eq!(parse_stage(Some("dev")), Ok("dev"));
        assert_eq!(parse_stage(Some("prod")), Ok("prod"));
    }

    #[test]
    fn manifest_missing_a_key_is_refused() {
        let text = GOOD.replace("CRANEYE_SUPABASE_ANON_KEY=k\n", "");
        let m = parse_manifest("dev", &text).expect_err("refused");
        assert!(m.contains("CRANEYE_SUPABASE_ANON_KEY") && m.contains("dev"), "{m}");
        assert_eq!(parse_manifest("dev", GOOD).map(|v| v.len()), Ok(REQUIRED_KEYS.len()));
    }

    #[test]
    fn manifest_urls_must_be_https() {
        assert!(parse_manifest("dev", &GOOD.replace("https://a.example", "http://a.example")).is_err());
        assert!(parse_manifest("dev", &GOOD.replace("https://w.example", "w.example")).is_err());
    }

    #[test]
    fn prod_stage_bakes_only_prod_values() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let joined =
            |stage: &str| stage_values(stage, dir).unwrap_or_default().iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n");
        let (prod, dev) = (joined("prod"), joined("dev"));
        for wanted in [
            "CRANEYE_API_URL=https://ird6axvisl.execute-api.ap-south-1.amazonaws.com",
            "CRANEYE_SUPABASE_URL=https://njpcscutqyibwiafnswr.supabase.co",
            "CRANEYE_WEB_URL=https://app.craneye.com",
            "0247f8a1-904f-4e93-aeb7-00cfe839a141",
        ] {
            assert!(prod.contains(wanted), "prod lacks {wanted}");
            assert!(!dev.contains(wanted), "dev has the prod value {wanted}");
        }
        for dev_only in ["hs345272ei", "isumdtgrkacggmrumdxl", "devapp.craneye.com", "2966f25b-12f7-4497-97a5-cd4a3b2ed5d7"] {
            assert!(dev.contains(dev_only), "dev lacks {dev_only}");
            assert!(!prod.contains(dev_only), "prod has the dev value {dev_only}");
        }
        assert!(resolve_stage(None, true).is_err(), "a release build without a stage still fails");
    }

    #[test]
    fn build_script_finds_the_committed_manifest() {
        // The test runner is not a release build, so an unset stage falls back to dev here.
        assert_eq!(emit(Path::new(env!("CARGO_MANIFEST_DIR"))), Ok(()));
        assert!(emit(Path::new("/nonexistent")).is_err(), "a missing manifest is refused, not skipped");
    }

    #[test]
    fn dev_and_prod_manifests_point_at_different_projects() {
        let read = |stage: &str| {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/envs").join(format!("{stage}.env"));
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            parse_manifest(stage, &text).unwrap_or_default()
        };
        let (dev, prod) = (read("dev"), read("prod"));
        assert_eq!(dev.len(), REQUIRED_KEYS.len());
        assert_eq!(prod.len(), REQUIRED_KEYS.len());
        for key in ["CRANEYE_SUPABASE_URL", "CRANEYE_API_URL", "CRANEYE_SUPABASE_ANON_KEY", "CRANEYE_WEB_URL", "CRANEYE_SUPABASE_JWKS"] {
            let get = |m: &Vec<(String, String)>| m.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            assert_ne!(get(&dev), get(&prod), "{key}");
        }
        let web = dev.iter().find(|(k, _)| k == "CRANEYE_WEB_URL").map(|(_, v)| v.as_str()).unwrap_or_default();
        assert!(web.trim_start_matches("https://").starts_with("devapp."), "{web}");
    }
}
