//! Craneye CAD's product identity. This file is Craneye's own; the few upstream files that read
//! it carry a `craneye:` comment and are listed in `CRANEYE-PATCHES.md`.

/// The product name every user-visible surface shows.
pub const APP_NAME: &str = "Craneye CAD";
/// The macOS bundle identifier (never upstream's, so the two can be installed side by side).
pub const BUNDLE_ID: &str = "com.craneye.cad";
/// Craneye CAD's own version, shown in About. The upstream CADCraft version it is built on is shown beneath it.
pub const VERSION: &str = "0.1.0";
/// The Start page's actions: (English label, action `start_page` understands). "New" is metric
/// (MEASUREINIT); imperial drawings and the sample drawing stay in the menus and OPTIONS.
pub const START_ACTIONS: &[(&str, &str)] = &[("New blank drawing", "new"), ("Open...", "open")];
/// The credit line the About dialog carries; the only place the upstream team is named in the UI.
pub const BASED_ON: &str = "Based on CADCraft by the ArtCraft team";
/// Whether the update check, its menu item, its dialog and its preference exist. Off: this fork is
/// distributed by Craneye, and CADCraft's releases must never be offered to it.
pub const UPDATES_ENABLED: bool = false;

/// The upstream product name as it appears in the English source strings.
const UPSTREAM_NAME: &str = "CADCraft";

/// About's second line: the upstream version Craneye CAD is built on (ruling 5). The one place the
/// UI names the upstream product on purpose, besides the credit line.
pub fn upstream_version_line() -> String {
    format!("{UPSTREAM_NAME} {}", env!("CARGO_PKG_VERSION"))
}

/// `text` with the upstream product name shown as [`APP_NAME`]. Every UI string goes through
/// `i18n::tr`, so this one hook rebrands the English strings and every translated catalogue
/// without editing them (the catalogue keys stay upstream's, so merges stay clean). Strings that
/// name the product are a small fixed set, so the rebranded copies are made once and kept.
pub fn rebrand(text: &str) -> &str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    if !text.contains(UPSTREAM_NAME) {
        return text;
    }
    static SEEN: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let Ok(mut seen) = SEEN.get_or_init(Mutex::default).lock() else { return text };
    if let Some(done) = seen.get(text) {
        return done;
    }
    let done: &'static str = Box::leak(text.replace(UPSTREAM_NAME, APP_NAME).into_boxed_str());
    seen.insert(text.to_string(), done);
    done
}

/// Names of things that carry the upstream name as an identifier (plot devices and the drafting
/// font stored in drawings), left as they are wherever text is rebranded.
const IDENTIFIERS: [&str; 5] = ["CADCraft PDF", "CADCraft PNG", "CADCraft SVG", "CADCraft Stroke", "CADCraft Nightly"];

/// `text` built at run time (an engine or file message, a formatted label) with the upstream
/// product name shown as [`APP_NAME`]; identifiers ([`IDENTIFIERS`]) are kept. Not cached, unlike
/// [`rebrand`], since such text varies without bound.
pub fn shown(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(UPSTREAM_NAME) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    let mut rest = text;
    while let Some(at) = rest.find(UPSTREAM_NAME) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if IDENTIFIERS.iter().any(|id| tail.starts_with(id)) {
            out.push_str(UPSTREAM_NAME);
        } else {
            out.push_str(APP_NAME);
        }
        rest = &tail[UPSTREAM_NAME.len()..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// The caption the drawn title row shows: the product name, then the open drawing (or Start).
pub fn title_row(subtitle: &str) -> String {
    format!("{APP_NAME}      {subtitle}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if [".git", "target", "node_modules", "dist", ".superpowers", ".worktrees", ".wrangler"].contains(&name.as_str()) {
                continue;
            }
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    #[test]
    fn product_name_is_rebranded_in_every_language_and_the_title_row() {
        assert_eq!(rebrand("Quit CADCraft"), "Quit Craneye CAD");
        assert_eq!(rebrand("Nothing to change"), "Nothing to change");
        // Every catalogue row whose source string names the product shows the new name, in every language.
        let mut checked = 0;
        for language in crate::i18n::LANGUAGES.iter() {
            for line in language.source.lines().filter(|l| !l.starts_with('#')) {
                let mut cols = line.split('\t');
                let (Some(context), Some(key)) = (cols.next(), cols.next()) else { continue };
                if !key.contains(UPSTREAM_NAME) {
                    continue;
                }
                let shown = if context == "menu" { crate::i18n::tr_menu(language.code, key) } else { crate::i18n::tr(language.code, key) };
                assert!(!shown.contains(UPSTREAM_NAME), "{}: {key:?} shows {shown:?}", language.code);
                checked += 1;
            }
        }
        assert!(checked > 100, "the catalogues were not scanned ({checked} rows)");
        assert!(crate::i18n::tr("en", "About CADCraft").contains(APP_NAME));
        assert!(title_row("drawing.dwg").starts_with(APP_NAME));
    }

    /// Every string literal the app's UI sources hold that names the upstream product reaches the
    /// screen through the rebranding (`tl!`, `tr`, `rebrand`, `shown`, or the status and command
    /// line, which rebrand what they show), or is one of the kept names: identifiers stored in
    /// drawings and profiles, the Nightly channel's own name, the credit line, log output, ids.
    #[test]
    fn every_product_name_the_ui_shows_is_rebranded() {
        let root = repo_root();
        let mut files = Vec::new();
        for dir in ["crates/ui-egui/src", "apps/cadcraft/src", "apps/cadcraft-web/src"] {
            walk(&root.join(dir), &mut files);
        }
        // Text on the line, or the line before (a call split over lines), that shows the literal rebranded.
        let routed = ["tl!(", "tr(", "tr_menu(", "rebrand(", "shown(", "set_status(", "echo(", "open_failed(", "refuse("];
        // Kept as they are, and why.
        let kept = [
            "eprintln!(",          // the terminal, not the UI
            "log::",               // the log file
            "Id::unique(",         // an egui id, never shown
            "items.insert(",       // native menu labels, set through i18n::tr when shown
            "(\"ui.",              // UI_COMMANDS labels, shown through i18n::tr
            "CADCraftData",        // the portable profile folder's name
            "Application Support", // profile folders
            "display_name",        // the profile spec's folder identity
            "STABLE_DIR_NAMES",    // profile folders
            "CADCraft.app",        // the upstream bundle the profile code must not touch
            "LocalAppData",        // profile folders
            "join(\"CADCraft\")",  // profile folders
            "// craneye: was",     // a note of what a line said before the fork changed it
        ];
        let mut offences = Vec::new();
        for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "rs")) {
            let rel = file.strip_prefix(&root).unwrap_or(file).to_string_lossy().replace('\\', "/");
            if rel.ends_with("brand.rs") || rel.ends_with("/tests.rs") || rel.contains("/tests/") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(file) else { continue };
            let mut previous = "";
            for (n, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("#[cfg(test)]") {
                    break;
                }
                let code = line.trim_start();
                let named =
                    code.split('"').skip(1).step_by(2).any(|lit| lit.contains(UPSTREAM_NAME) && !IDENTIFIERS.iter().any(|id| lit.contains(id)));
                if !code.starts_with("//") && named && !routed.iter().chain(kept.iter()).any(|r| line.contains(r) || previous.contains(r)) {
                    offences.push(format!("{rel}:{}: {}", n + 1, code));
                }
                previous = line;
            }
        }
        assert!(offences.is_empty(), "UI text that would show CADCraft:\n{}", offences.join("\n"));
        // Messages from below the UI are shown rebranded, identifiers kept.
        assert_eq!(shown("CADCraft can't change this yet; plot to CADCraft PDF"), "Craneye CAD can't change this yet; plot to CADCraft PDF");
        let mut app = crate::CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        app.set_status("This is a dynamic block; CADCraft keeps it");
        assert!(app.status.as_ref().is_some_and(|(s, _)| s.contains(APP_NAME) && !s.contains(UPSTREAM_NAME)));
    }

    #[test]
    fn updates_are_off_and_unreachable() {
        assert!(!crate::menus::UI_COMMANDS.iter().any(|c| c.0.starts_with("ui.updates")), "no update menu item");
        let mut app = crate::CadApp::new(cadcraft_engine::Session::new(), crate::Services::default());
        assert!(crate::menus::run_ui_command(&mut app, "ui.updates.check", &serde_json::Value::Null).is_none(), "no command");
    }

    #[test]
    fn bundle_id_is_the_macos_identifier() {
        let plist = std::fs::read_to_string(repo_root().join("packaging/macos/Info.plist.in")).unwrap_or_default();
        assert!(plist.contains(&format!("<string>{BUNDLE_ID}</string>")), "Info.plist.in lacks {BUNDLE_ID}");
        assert!(!plist.contains("ai.storyteller.cadcraft<"), "the upstream bundle id is still declared");
    }

    #[test]
    fn window_title_uses_brand_name() {
        assert_eq!(crate::os_window::name_for(crate::os_window::LaunchIdentity::Stable), APP_NAME);
        assert_eq!(crate::os_window::drawn_name(), APP_NAME);
        assert!(crate::i18n::t("About CADCraft").contains(APP_NAME));
    }

    /// Exempt, and why: `BASED_ON` (this file) is the credit upstream's licence asks for; NOTICE,
    /// ATTRIBUTION.md, LICENSE-* and docs/brand/LICENSE-brand.txt are licence text; CRANEYE-PATCHES.md
    /// records the fork's edits; the contributor credits are attribution, not marks; docs/ is upstream
    /// prose that is not shipped UI; the translation catalogues (`i18n/*.tsv`) are checked separately
    /// below, because only rows the UI can still reach matter.
    #[test]
    fn no_artcraft_marks_remain() {
        let root = repo_root();
        let mut files = Vec::new();
        for dir in ["assets", "apps", "crates", "packaging", "docs/brand", "tools"] {
            walk(&root.join(dir), &mut files);
        }
        let mut offences = Vec::new();
        for file in &files {
            let rel = file.strip_prefix(&root).unwrap_or(file).to_string_lossy().replace('\\', "/");
            if rel.to_lowercase().contains("artcraft") && rel != "docs/brand/LICENSE-brand.txt" {
                offences.push(format!("file name: {rel}"));
            }
        }
        // UI sources: the strings and links the app shows or ships.
        let shipped = [
            "crates/ui-egui/src",
            "apps/cadcraft/src",
            "apps/cadcraft/build.rs",
            "apps/cadcraft-web/src",
            "apps/cadcraft-web/index.html",
            "packaging",
        ];
        let mut sources = Vec::new();
        let mut tsv: Vec<(String, String)> = Vec::new();
        for file in &files {
            let rel = file.strip_prefix(&root).unwrap_or(file).to_string_lossy().replace('\\', "/");
            let Ok(text) = std::fs::read_to_string(file) else { continue };
            if rel.ends_with(".tsv") {
                tsv.push((rel, text));
                continue;
            }
            if rel == "crates/ui-egui/src/brand.rs" || !shipped.iter().any(|s| rel.starts_with(s)) {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                if line.to_lowercase().contains("artcraft") {
                    offences.push(format!("{rel}:{}: {}", n + 1, line.trim()));
                }
            }
            sources.push(text);
        }
        // A catalogue row naming ArtCraft is fine only while no code can ask for it.
        for (rel, text) in &tsv {
            for line in text.lines().filter(|l| !l.starts_with('#')) {
                let mut cols = line.split('\t');
                let (Some(_), Some(key)) = (cols.next(), cols.next()) else { continue };
                if key.to_lowercase().contains("artcraft") && sources.iter().any(|s| s.contains(&format!("\"{key}\""))) {
                    offences.push(format!("{rel}: live key {key}"));
                }
            }
        }
        assert!(offences.is_empty(), "ArtCraft marks remain:\n{}", offences.join("\n"));
    }
}
