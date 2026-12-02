# Craneye patches

This file lists every edit Craneye has made to a file that also exists upstream
(CADCraft), with the reason, so upstream merges stay cheap. New files and crates
that Craneye adds are not listed here. Each patched line in source carries a
`craneye:` comment.

## Upstream-file edits

Task 1.1 (brand). Hooks read `crates/ui-egui/src/brand.rs` (new file).

| File | What | Why |
|---|---|---|
| `crates/ui-egui/src/lib.rs` | `pub mod brand;` | Register the brand module. |
| `crates/ui-egui/src/i18n.rs` | `tr` and `tr_menu` pass their result through `brand::rebrand` | Show "Craneye CAD" in English and every translated catalogue without editing the catalogues. |
| `crates/ui-egui/src/chrome.rs` | Drawn title row built by `brand::title_row` | Product name in the title bar. |
| `crates/ui-egui/src/os_window.rs` | `name_for(Stable)` returns `brand::APP_NAME` (and its test) | Window title. |
| `crates/ui-egui/src/dialogs.rs` | About: ArtCraft team credit, site and Discord links replaced by `brand::BASED_ON` | Remove ArtCraft marks; keep the credit the licence asks for. |
| `crates/ui-egui/src/fault.rs` | Two un-translated strings pass through `brand::rebrand` | Product name. |
| `crates/ui-egui/src/menus.rs` | `ui.updates.check` command and its Help item removed | Updates are off (`brand::UPDATES_ENABLED`). |
| `crates/ui-egui/src/options/dialog.rs` | "Check for updates" preference gated on `UPDATES_ENABLED` | Same. |
| `crates/ui-egui/src/updates_ui.rs` | `enable_update_check` follows `UPDATES_ENABLED`; new test; two existing tests set the flag directly | Same. |
| `apps/cadcraft/src/main.rs` | Self-update helper only when `UPDATES_ENABLED` | Same. |
| `apps/cadcraft/src/native_menu.rs` | macOS app menu named from `APP_NAME`; Discord item removed | Product name; ArtCraft link. |
| `apps/cadcraft/src/profile_root.rs` | Forbidden install root `Craneye\CAD` (and its test) | Matches the new MSI install folder. The settings/profile directory itself is unchanged. |
| `apps/cadcraft/build.rs` | Windows version resource: product, description, company, copyright | Product name. Nightly strings untouched. |
| `apps/cadcraft-web/index.html`, `apps/cadcraft-web/src/main.rs` | Page title, loading text, tab title from `APP_NAME` (and tests) | Product name. |
| `packaging/macos/Info.plist.in` | Display name, bundle id `com.craneye.cad`, UTI ids | Never replaces an installed CADCraft. |
| `packaging/windows/cadcraft.wxs`, `install-policy.json`, `install-policy.wxi`, `check-install-policy.ps1`, `INSTALLATION.md` | New UpgradeCode and component GUIDs, product name, manufacturer, `Craneye\CAD` folder, registry keys and ProgId; ArtCraft links removed | Never upgrades or shares state with an installed CADCraft; the policy check must agree with the wxs. |
| `ATTRIBUTION.md` | Rows for `assets/brand-craneye/` and the replaced icons | `cargo xtask assets` requires them. |
| `assets/app-icon/*` | Regenerated from the Craneye hexagon C with `packaging/icons.sh` | App icon. Nightly icons not regenerated. |
| `docs/brand/artcraft-*` | Deleted (LICENSE-brand.txt kept) | Remove ArtCraft artwork. |
| `packaging/linux/nfpm.yaml`, `packaging/linux/ai.storyteller.cadcraft.metainfo.xml.in`, `packaging/linux/ai.storyteller.cadcraft.desktop`, `packaging/linux/flatpak/ai.storyteller.cadcraft.yml`, `packaging/linux/flatpak/ai.storyteller.cadcraft.bundle.yml` | Vendor/developer Craneye, name Craneye CAD, ArtCraft homepage and Discord links and the ArtCraft Launcher folder permission removed. The Linux app id `ai.storyteller.cadcraft` is kept (file names, flatpak id, window class). | Remove ArtCraft marks (round 1). |
| `packaging/linux/nightly-launch.sh`, `packaging/nightly-launcher-tests.py` | Comment no longer names the ArtCraft Launcher | Remove ArtCraft name. |
| `packaging/windows/check-install-policy.ps1` | Install-dir registry key checked as `Software\Craneye<name>` | The MSI writes `Software\CraneyeCAD`; the check would have failed on `Software\CAD`. |

Task 1.2 (theme and typeface). New files: `crates/ui-egui/src/typeface.rs`, `assets/fonts/zalando-sans/`.

| File | What | Why |
|---|---|---|
| `crates/ui-egui/src/theme.rs` | `Tokens::DARK`/`LIGHT` chrome, text, accent and warning values from the ERP tokens; new `cta` and `accent_fg` tokens; pressed widgets use `toggle_on`; `ThemePref` default is `System`; Zalando Sans leads the Proportional family in `install_fonts`; three tests | Craneye colours and typeface. Canvas, grid, axes, grips, selection, snap and crosshair colours untouched. |
| `crates/ui-egui/src/lib.rs` | `pub mod typeface;`; one test assertion now expects the `System` default | Register the module; default theme follows the system. |
| `crates/ui-egui/tests/it/options_dialog.rs` | Reset expectation is `system` | Default theme follows the system. |
| `crates/ui-egui/src/save_loss.rs`, `crates/ui-egui/src/closing.rs` | Text colour of the accent-filled Save buttons is `accent_fg` | Readable on the accent fill in both themes. |
| `ATTRIBUTION.md` | Rows for the Zalando Sans files and for `tools/web-smoke/fixtures/sheet.dxf` | `cargo xtask assets`. |

## Phase 6 (desktop)

| File | What | Why |
|---|---|---|
| `apps/cadcraft/build.rs` | `#[path]` include of `stage_manifest.rs` and one call that bakes `CRANEYE_STAGE` and `deploy/envs/<stage>.env` into the build | Each build knows its Craneye stack. |
| `apps/cadcraft/src/main.rs` | `mod stage;`, test-only `mod stage_manifest;`, `desktop_session::set_stage(..)` before `run_native` | Stage reaches About. |
| `crates/ui-egui/src/lib.rs` | `pub mod desktop_session;` | Register the module. |
| `crates/ui-egui/src/dialogs.rs` | About: `desktop_session::about_ui(ui)`; version line shows `brand::VERSION` with `CADCraft <upstream version>` beneath | Stage and account line; Craneye CAD's own version. |
| `crates/ui-egui/src/chrome.rs` | Start page version line shows `brand::VERSION` | Same version everywhere. |

## Build facts

- Since Phase 6 every release build of `apps/cadcraft` needs `CRANEYE_STAGE=dev|prod` (no default). Debug builds and tests default to `dev`.

- rustc 1.99.0 (b940084d7 2026-09-28) was used for the baseline checks.
- `cargo check -p cadcraft-web --target wasm32-unknown-unknown` passes.
- `cargo check -p cadcraft` passes.

### Web build (Task 0.2, 2026-12-02)

Upstream `apps/cadcraft-web/index.html` sets `data-wasm-opt="z"`. To build at `-O1`
without editing upstream, a throwaway copy of the page with the level changed is
built instead (the copy is deleted afterwards and not committed):

```
cd apps/cadcraft-web
sed 's/data-wasm-opt="z"/data-wasm-opt="1"/' index.html > index.craneye-o1.html
CARGO_BUILD_JOBS=2 trunk build --release=true index.craneye-o1.html
rm index.craneye-o1.html
```

(`--release` must be given as `--release=true` when a target follows it.) Output goes
to `dist/web` (gitignored). The build took 13m 33s on first run.

Files over 1 MiB in `dist/web` (only one):

| File | Bytes | MiB |
|---|---|---|
| `cadcraft-web-981fd16f358948b7_bg.wasm` | 54,291,418 | 51.78 |

Cloudflare Pages limit is 26,214,400 bytes (25 MiB) per file, so the `.wasm` is
**over the limit by about 2.07x**. Gzip size is 17,779,682 bytes (16.96 MiB), but
Pages limits the stored file, not the transfer size.

Mitigations tried (nothing enabled or changed):

- `wasm-opt -O2 --all-features` run on the `-O1` output: 52,896,817 bytes (50.45 MiB),
  peak memory 2.4 GB, finished in under 3 minutes. No meaningful gain.
- Feature flags that drop DWG or PDF support from the web build: none exist.
  `apps/cadcraft-web` and `crates/io` declare no `[features]`; `craft-dwg` and
  `craft-pdf` (features `write`, `interpret`) are unconditional dependencies of
  `cadcraft-io`.

### Packaging for the 25 MiB limit (Task 0.2b, 2026-12-02)

`node tools/web-package/package.mjs dist/web <out-dir>` gzips the `.wasm` (loaded through
`tools/web-package/loader.js`), rewrites `index.html` and copies the embed relay and a
`_headers` file; see `tools/web-package/README.md`. Result for the Task 0.2 build:

| File | Bytes | MiB |
|---|---|---|
| `cadcraft-web-981fd16f358948b7_bg.wasm.gz` | 17,848,182 | 17.02 |

It is the only packaged file over 1 MiB (limit 26,214,400 bytes). Checked in headless Chrome
served from a local static server: the module instantiates and the canvas is sized.

### Smoke test (Task 0.4, 2026-12-02)

`node tools/web-smoke/smoke.mjs <packaged-dir>` runs the packaged build in headless Chrome and
checks everything the ERP's embed relies on (ready handshake, open, commands, DXF and PDF out,
control WebSocket, origin allow-list); see `tools/web-smoke/README.md`. Last run: 17/17. `SMOKE_DUMP_COMMANDS=<file>` also writes the live command catalogue that
`tools/command-reference/build.sh <file>` turns into `docs/assistant-reference.md`.
Re-run it after every change to the web build, the embed relay or the control protocol.
