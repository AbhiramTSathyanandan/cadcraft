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

Memory fix (system fonts shared between egui contexts).

| File | What | Why |
|---|---|---|
| `crates/ui-egui/src/theme.rs` | `install_fonts` takes system font files through a new `shared_font` (one `Arc` of each file's bytes per process, via `FontData::from_blob`) instead of `read_capped` + `from_owned` per call; Korean face shared instead of cloned; test `contexts_share_the_bytes_of_the_system_fonts` | Upstream bug: every context held its own copy of every system font (~70 MB on macOS with STHeiti), and craft-ui keeps an installed context alive, so `i18n::tests::dialogs_render_in_every_language_and_keep_their_source_ids` (207 contexts) grew to 10+ GB and panicked the Mac twice. |

Task 1.3 (the new Craneye design: dark chrome, white cards, pills). New files: `crates/ui-egui/src/skin.rs`, `assets/fonts/craneye-sans/`, `tools/craneye-fonts/instance.py`.

| File | What | Why |
|---|---|---|
| `crates/ui-egui/src/theme.rs` | New `Craneye` token group (`Tokens::craneye`: chrome, pills, workspace, cards, secondary, segment, cta text); `Surface` + `with_surface` + `Tokens::on`, read by `Tokens::get`; LIGHT and DARK content values from the Figma file (node ids in comments; green accent and neutral muted text per the owner); pill/card (12 px) radii and no widget outlines in `visuals`; button padding 10; `ThemePref` default `Light`; `install_fonts` registers the two weights; `pressed_fg` (text on a pressed fill, separate from `accent_fg`, text on the accent) and `bar_keyword` tokens; `with_surface` restores through a drop guard; `field_edge`/`focus_edge` tokens: 1 px edge on card controls (`visuals` bg_stroke, green when hovered/pressed, `selection.stroke` for the focused field), darker DARK `select_bg`; DARK/LIGHT muted greys made neutral; tests replaced/extended (`accent_is_craneye_green`, `muted_text_is_neutral_grey`, `a_panic_inside_with_surface_restores_the_surface`, `main_action_is_orange_and_warning_is_not`, `chrome_is_dark_and_cards_are_light_in_the_light_theme`, `text_contrast_meets_4_5`, `default_theme_is_the_craneye_light_look`, `controls_are_pills`, `canvas_colours_are_untouched`) | The design's palette and shapes in one place. Canvas colours unchanged (tested against upstream 0f7940a9). |
| `crates/ui-egui/src/typeface.rs` | `SEMIBOLD`, `BOLD` statics | Embed the static weights. |
| `crates/ui-egui/src/lib.rs` | `pub mod skin;`; title/tool bar, menu bar, status bar, file tabs and the Tool Sets strip drawn under `skin::on_bar`; `skin::sync_heading` each frame (semibold Heading style once the weight is installed); theme test starts from the Light default and checks a saved Dark is kept | Chrome is dark; default theme is Light. |
| `crates/ui-egui/src/chrome.rs` | `skin::bar_style` in the three chrome panels; round hover on toolbar buttons; file tabs and layout tabs painted by `skin::bar_tab` (white pill, green dot on the current drawing, semibold active name; tab separators dropped); close X on the white pill painted dark; status toggles by `skin::bar_toggle` | The design's pills and selected look. |
| `crates/ui-egui/src/menus.rs` | `skin::bar_style` in the menu bar; menu popups run under `skin::on_content` | Dark menu bar, menus stay cards. |
| `crates/ui-egui/src/palettes.rs` | `skin::field_edge` on the hand-painted layer and layer-state drop-downs and on `value_box`; Tool Sets tabs by `skin::bar_tab`; group headers and section headers semibold; Properties All/My by `skin::segment_track`/`segment`; Tool Sets strip `bar_style` | Pills, weights, segmented control. |
| `crates/ui-egui/src/docking.rs` | Tool Sets panel body under `skin::on_bar` + `bar_style` | Tool Sets is chrome (decision 1). |
| `crates/ui-egui/src/canvas.rs` | `cmdline::show` under `skin::on_bar` | Command line follows the header control look (decision 4). |
| `crates/ui-egui/src/cmdline.rs` | Bar and history radii `skin::PILL` / `skin::CARD` (were 3.0) | Pill command line. |
| `crates/ui-egui/src/icons.rs` | `button_bare` radius 6 (was 3) | Rounded-square icon holders. |
| `crates/ui-egui/src/framework.rs` | `RootEnv::library_theme(skin::craft_theme())` | The framework's dock, tabs and dialogs take the Craneye colours and pill buttons. |
| `crates/ui-egui/src/save_loss.rs`, `crates/ui-egui/src/closing.rs` | Save / Save As fill `cta` with `craneye.cta_fg` text | The one main action per dialog is the orange pill (decision 5). |
| `crates/ui-egui/tests/it/options_dialog.rs` | Reset expectation is `light`; `model_background_reaches_the_drawing_area_tokens` expects the Light tokens | Default theme is Light. |
| `ATTRIBUTION.md` | Rows for `assets/fonts/craneye-sans/*` | `cargo xtask assets`. |

Tasks 2.1–2.4 (lift objects).

- `Cargo.toml`: added `cadcraft-lift` to `[workspace.dependencies]` (Task 2.1; the new crate `crates/lift` needs a workspace entry).
- `crates/doc/Cargo.toml`: depends on `cadcraft-lift` (Task 2.3; the document keeps lift parameters and draws their recipes).
- `crates/doc/src/lib.rs`: `pub mod lift;` (Task 2.3; the lift object methods on `Drawing` and the re-exported parameter types live in the new `crates/doc/src/lift.rs`).
- `crates/doc/src/tables.rs`: `Block::lift: Option<LiftParams>`, beside `Block::array`, and `lift: None` in `Block::new` (Task 2.3; a lift block keeps its parameters where an array block keeps its own).
- `crates/io/src/dxf_ext.rs`: `mod lift;` and its re-export (Task 2.3; the lift xdata writer and reader live in the new `crates/io/src/dxf_ext/lift.rs`, beside `array_xdata`/`read_array`).
- `crates/io/src/dxf_write/sections.rs`: writes the `LIFT` xdata list on a lift block's BLOCK_RECORD, after the array's (Task 2.3; parameters survive a DXF save).
- `crates/io/src/dxf_read.rs`: `Rx::block_lifts` and `Rx::lifts_unread`, and one read note when lift parameters could not be read (Task 2.3; a damaged lift opens as a plain block with a warning).
- `crates/io/src/dxf_read/tables.rs`: reads the `LIFT` list from BLOCK_RECORDs, beside `read_array` (Task 2.3).
- `crates/io/src/dxf_read/document.rs`: puts the read parameters on the block, or counts them as unreadable, beside the array's (Task 2.3).
- `crates/io/tests/it/main.rs`: `mod lift_roundtrip;`, above the `#[cfg]` that gates `low_handseed` (Task 2.3; the DXF tests of lift objects, new file).
- `crates/engine/tests/it/main.rs`: `mod lift_copy;` (Task 2.3; the copy tests of lift objects, new file).
- `crates/io/tests/it/roundtrip/compare.rs`, `crates/engine/src/spatial.rs` (test), `crates/engine/tests/it/pick_text.rs`: the new `Block::lift` field in exhaustive `Block` literals and patterns (Task 2.3; they list every field).
- `crates/engine/src/cmd/modify/transform.rs`: `edit_entities` calls `Drawing::unshare_lift` on every copy it makes (Task 2.3; COPY, MIRROR, ROTATE, SCALE and grip copies give a copied lift object its own block; arrays share theirs).
- `xtask/src/layers.rs`: registers `lift` at L0 after `geom` (Task 2.3; `cadcraft-doc` now depends on it and the layer check needs the crate placed).
- `crates/io/src/dxf_ext.rs` (Task 2.3 fix round 1): the array's JSON-list xdata encoding is now `json_list_xdata(label, json)` and its reading `json_list_text(xdata, label)` (with `xdata_list_opt`, which tells a missing list from an empty one); `array_xdata`/`read_array`/`xdata_list` call them, and lift objects use the same helpers, so a fix to the encoding reaches both.
- `crates/engine/src/cmd/gripcmds.rs`: `stretch_grips` calls `Drawing::unshare_lift` on each copy it makes (Task 2.3 fix round 1; stretch-mode grip Copy builds its copies without `edit_entities`).
- `crates/doc/src/dynblock/apply.rs`: dynamic block variants reset `lift` as they reset `array` (Task 2.3 fix round 1; a variant is not a lift block).
- `crates/io/src/dxf_read/document.rs` (Task 2.3 fix round 1): the read parameters are kept only when the block's entities still match the saved-geometry fingerprint written with them (`lift::fingerprint_matches`; a record without one is trusted); otherwise a plain block and the same read note. Never compared with the current recipe, so recipe changes keep saved cranes adjustable.
- `crates/io/src/dxf_write/sections.rs` (Task 2.3 fix round 1): `lift_xdata` also takes the block's entities, to write the `LIFTGEOM` fingerprint list after `LIFT`.
- `crates/engine/src/cmd.rs`: `mod lift;` and `v.extend(lift::specs());` (Task 2.4; registers `lift.place`, `lift.set` and `lift.inspect`, which live in the new `crates/engine/src/cmd/lift.rs`).
- `crates/engine/src/file_access/commands.rs`: `lift.place`, `lift.set` and `lift.inspect` in `NO_FILES` (Task 2.4; every registered command must be classified for the automation roots, and these touch no file).
- `crates/ui-egui/src/i18n/zh.tsv`: Chinese labels for the three lift commands, at the end under a `# craneye:` line (Task 2.4; `chinese_menus_and_commands_are_fully_translated` requires every command label in the Chinese catalog).
- `crates/engine/tests/it/main.rs`: `mod lift_commands;` (Task 2.4; the command tests of lift objects and the DWG round trip, new file).
- `crates/engine/tests/panic_hunt.rs`: two lift-shaped entries in `adversarial()` (Task 2.4; the every-command hostile sweep reaches the lift commands' own fields; the sweep against a drawing that holds a lift object is `hostile_lift_params_never_panic` in the new test file).

Phase 3 (posing and the tool sections).

- `crates/engine/tests/it/main.rs`: `mod lift_tools;` (Task 3.1a; the tests of the `lift.place.<kind>` tool commands, new file).
- `crates/engine/src/file_access/commands.rs`: the 26 `lift.place.<kind>` ids in `NO_FILES` (Task 3.1a; every registered command must be classified, and these touch no file).
- `crates/engine/src/cmd/file/pgp.rs`: `MAX_COMMAND_ID_CHARS` 32 → 40 (Task 3.1a; `lift.place.load.vessel_horizontal` is 33 characters, and `every_command_id_fits_the_saved_alias_bound` keeps the bound above the longest id. It only widens the alias-profile size bound derived from it).
- `crates/ui-egui/src/i18n/zh.tsv`: Chinese labels for the 26 placement tools, at the end under a `# craneye:` line (Task 3.1a; `chinese_menus_and_commands_are_fully_translated` requires every command label in the Chinese catalog).
- `crates/ui-egui/src/lib.rs`: `pub mod lift_ui;` (Task 3.1c; the lift tool groups, new files under `crates/ui-egui/src/lift_ui/`).
- `crates/ui-egui/src/icons.rs`: the variant `Icon::Lift(lift_icons::LiftIcon)`, the child module `#[path = "lift_ui/icons.rs"] pub mod lift_icons;` and one `lift_icons::paint` call in `paint` (Task 3.1c; the lift icons are drawn in their own file with the private `Pen`, so upstream gains three lines instead of 26 variants and arms).
- `crates/ui-egui/src/palettes.rs` (Task 3.1c): the Drafting tool set lists `lift_ui::tools::LIFT`'s groups ahead of `DRAFTING`'s (Phase 3 ruling 1: Cranes, Rigging, Loads and Site above Draw, no new tab); a group with a `group_icon` draws it after the chevron and moves its name right; a group's large tools are laid out in rows of as many as fit the panel (the ten cranes take three rows; every upstream group still fits one row, so it looks as before).
- `crates/ui-egui/tests/it/main.rs`: `mod lift_ui;` (Task 3.1c; the tests of the lift tool groups, new file).
- `ATTRIBUTION.md`: one row per SVG snapshot in `crates/lift/tests/snapshots/` (Task 3.1c fix round 1; Phase 2's generated test snapshots had no rows, so `cargo xtask assets` failed).
- `crates/ui-egui/src/palettes.rs` (Task 3.1c fix round 1): the large-tool row count comes from `lift_ui::tools::large_per_row`, which counts n buttons with n − 1 gaps, so a group that fit one row upstream still does at exactly its width.
- `crates/engine/src/blockedit.rs`: `refusal` refuses a lift object's block with `cmd::lift_edit_refusal` before the anonymous-block check (Task 3.1b; the message names the lift object and what to use instead, and pins the refusal should upstream ever open anonymous blocks).
- `crates/engine/src/cmd/blocks/refedit.rs`: `run_refedit` refuses a lift object with the same message as soon as the reference is known (Task 3.1b; same reason).
- `crates/engine/src/cmd.rs`: `pub(crate) use lift::edit_refusal as lift_edit_refusal;` (Task 3.1b; the two guards above share one message from the private `lift` module).
- `crates/engine/src/file_access/commands.rs`: the 12 part commands (`lift.jib.*`, `lift.boom.*`, `lift.counterweight.*`, `lift.superlift.*`) in `NO_FILES` (Task 3.1b).
- `crates/ui-egui/src/i18n/zh.tsv`: Chinese labels for the 12 part commands, under a `# craneye:` line (Task 3.1b).
- `crates/engine/tests/it/main.rs`: `mod lift_grips;` (Task 3.2b; the grip edit tests, new file).
- `crates/engine/src/cmd.rs` and `crates/engine/src/lib.rs`: `pub use lift::lift_grips;` / `pub use cmd::lift_grips;` (Task 3.2b; the UI reads a lift object's grips from `cadcraft_engine::lift_grips`).
- `crates/engine/src/file_access/commands.rs`: `lift.grip` and `lift.grips` in `NO_FILES` (Task 3.2b).
- `crates/ui-egui/src/i18n/zh.tsv`: Chinese labels for `lift.grip` and `lift.grips` (Task 3.2b).
- `crates/engine/src/file_access/commands.rs` and `crates/ui-egui/src/i18n/zh.tsv`: `lift.radius` in `NO_FILES` and its Chinese label (Task 3.3a; registry-wide tests).
- `crates/engine/src/cmd.rs`: `mod lift;` → `pub(crate) mod lift;` on its existing marked line (Task 3.4; the session's post-command pass calls `cmd::lift::follow`).
- `crates/engine/src/session/interactive.rs`: one line in `Session::after_command`, after `assoc::after_command`: `cmd::lift::follow::after_command(self, before, uid);` (Task 3.4; loads and rigging follow their crane's hook in the same undo step as the command that moved the crane).
- `crates/engine/tests/it/main.rs`: `mod lift_attach;` (Task 3.4; the attachment tests, new file).
- `crates/engine/src/file_access/commands.rs` and `crates/ui-egui/src/i18n/zh.tsv`: `lift.attach`, `lift.detach` in `NO_FILES` and their Chinese labels (Task 3.4; registry-wide tests).
- `crates/ui-egui/src/canvas.rs` (Task 3.2c): `lift_grips` cache field beside `dyn_grips`; a click on a lift grip starts the lift grip edit, between the dynamic-grip and ordinary-grip branches, in both click paths; `press_takes` counts a lift grip as owned (so a press on one is not a selection pick).
- `crates/ui-egui/src/canvas/cycle.rs`: a lift grip under the press is not a selection-cycling pick (Task 3.2c).
- `crates/ui-egui/src/canvas/grips.rs`: `lift_ui::grips::draw` after `dyngrips::draw` (Task 3.2c; draws the selected cranes' lift grips and the hover tooltip).
- `crates/ui-egui/src/palettes.rs` (Task 3.3b): `prop_row` and `edit_field` made `pub(crate)`; `properties_section` calls `lift_ui::panel::section` right after reading the selection (the Lift section at the top of Properties when one lift object is selected).
- `crates/ui-egui/tests/accessibility_names.rs`: new test `lift_section_fields_are_labelled_and_reachable_by_keyboard` (Task 3.3b).
- `ATTRIBUTION.md`: rows for the four new truck-mounted snapshots (`truck_mounted_{elevation,plan}_pose{2,3}.svg`) (Task 4.2; `cargo xtask assets`).
- `ATTRIBUTION.md`: rows for the four new rough-terrain snapshots (`rough_terrain_{elevation,plan}_pose{2,3}.svg`) (Task 4.1; `cargo xtask assets`).
- `ATTRIBUTION.md`: rows for the four new mini crawler (spider) snapshots (`mini_spider_{elevation,plan}_pose{2,3}.svg`) (Task 4.5; `cargo xtask assets`).
- `ATTRIBUTION.md`: rows for the four new pick-and-carry snapshots (`pick_and_carry_{elevation,plan}_pose{2,3}.svg`) (Task 4.6; `cargo xtask assets`).
- `ATTRIBUTION.md`: rows for the four new tower snapshots (`tower_{elevation,plan}_pose{2,3}.svg`) (Task 4.3; `cargo xtask assets`).
- `ATTRIBUTION.md`: rows for the four new mobile tower snapshots and the third-pose snapshots of the four ported types (`{all_terrain,wheeled_lattice,crawler_lattice,crawler_telescopic}_{elevation,plan}_pose3.svg`, every type now has three poses) (Task 4.4; `cargo xtask assets`).
- `crates/ui-egui/src/i18n/zh.tsv`: the three jib labels re-keyed to "Fixed fly jib", "Luffing jib", "Swing-away jib", their translations without "（尚未绘制）" (Task 4.7: jibs are drawn).
- `crates/ui-egui/src/i18n/zh.tsv`: the two superlift labels re-keyed to "Superlift with tray", "Superlift with wagon", their translations without "（尚未绘制）" (Task 4.8: superlifts are drawn).

## Phase 6 (desktop)

| File | What | Why |
|---|---|---|
| `apps/cadcraft/build.rs` | `#[path]` include of `stage_manifest.rs` and one call that bakes `CRANEYE_STAGE` and `deploy/envs/<stage>.env` into the build | Each build knows its Craneye stack. |
| `apps/cadcraft/src/main.rs` | `mod stage;`, test-only `mod stage_manifest;`, `desktop_session::set_stage(..)` before `run_native` | Stage reaches About. |
| `crates/ui-egui/src/lib.rs` | `pub mod desktop_session;` | Register the module. |
| `crates/ui-egui/src/dialogs.rs` | About: `desktop_session::about_ui(ui)`; version line shows `brand::VERSION` with `CADCraft <upstream version>` beneath | Stage and account line; Craneye CAD's own version. |
| `crates/ui-egui/src/chrome.rs` | Start page version line shows `brand::VERSION` | Same version everywhere. |
| `crates/ui-egui/src/chrome.rs` | Start page buttons come from `brand::START_ACTIONS` (New blank drawing, Open...); the buttons and the Recent rows get accessible names (`widget_info`) | Craneye Start wording; New (imperial) and the sample drawing stay in the menus; buttons reachable by name (AGENTS.md rule 21). |
| `crates/ui-egui/tests/it/main.rs` | `mod start_page;` | Register the new test module. |
| `crates/engine/src/settings_dir.rs` | `platform` folders are `Craneye CAD` (macOS `~/Library/Application Support`, Windows `%APPDATA%`) and `craneye-cad` (XDG); the existing per-platform tests expect the new names; new test `settings_folder_is_craneyes_own` | Settings, logs, autosave and plotter files never shared with a CADCraft on the same machine. Earlier test builds' files are not migrated (ruling 6). |
| `apps/cadcraft/src/single_instance.rs` | Windows socket folder `%LOCALAPPDATA%\Craneye CAD` | A Craneye launch never hands files to a running CADCraft. |
| `apps/cadcraft/src/main.rs` | `persistence_path(&vars)`: eframe's `app.ron` (prefs, recent files, window) in the settings folder whenever there is one, for both `NativeOptions::persistence_path` and `restores_window`; test `prefs_are_stored_in_the_settings_folder` | Was eframe's `ai.storyteller.cadcraft` storage folder unless `CADCRAFT_CONFIG_DIR` was set. |
| `packaging/macos/package.sh` | Requires `CRANEYE_STAGE` (dev or prod) first; version from `brand::VERSION`; builds and ships `Craneye CAD.app` only (executable and icon `Craneye CAD`) on volume `Craneye CAD` as `craneye-cad-<version>-macos-<arch>.dmg` (`-prod` added for a prod build); the CLI is no longer built or zipped | Craneye names; ruling 3 (no CLI in packages); a package can never pick a stack by accident. |
| `packaging/macos/Info.plist.in` | `CFBundleExecutable`, `CFBundleIconFile` and the document-type icons are `Craneye CAD` | Matches the bundle package.sh assembles. |
| `packaging/macos/dmg/generate.py` | `VOLUME = "Craneye CAD"`, icon position key `Craneye CAD.app` | The DMG layout names the Craneye volume and app. |
| `packaging/macos/dmg/background.svg` | Colour field `#0D5065` (was `#14a3c7`); outlined CADCraft wordmark removed | Craneye colours, no upstream name. |
| `packaging/macos/dmg/background.tiff`, `dmg-layout.DS_Store` | Regenerated by generate.py (rsvg-convert standing in for resvg through a shim that inlines the linked icon; reproducible across two runs) | Follow the SVG and layout above. |
| `packaging/macos/dmg/README.md` | Names, colour, and a note on how the committed artwork was rendered | Keep the README true. |
| `packaging/windows/package.ps1` | Requires `CRANEYE_STAGE` (dev or prod) before anything is built; version from `brand::VERSION` (stable builds); outputs `craneye-cad-<version>-windows-<arch>.msi` and `…-portable.zip`; banner names Craneye CAD and the stage | Craneye names; a package can never pick a stack by accident. Builds, checks, signs and packages `cadcraft.exe` only; the CLI smoke test is removed (ruling 3); the portable zip's `portable.txt` names Craneye CAD; a prod package's file names end in `-prod`. |
| `packaging/windows/cadcraft.wxs` | The `CadcraftCli` component (`cadcraft-cli.exe`) is removed | Ruling 3: the CLI would be the product without the sign-in. |
| `packaging/windows/install-policy.json` | `cadcraft-cli.exe` removed from `payloads` | Matches the WXS; the policy fixtures build without it. |
| `xtask/src/layers.rs` | `("account", Class::Exempt)` | The new native-only sign-in crate `crates/account` (`cadcraft-account`, new files); exempt keeps it out of `cargo xtask wasm`. |
| `Cargo.toml` | `cadcraft-account = { path = "crates/account" }` under `# internal` | Register the crate for the desktop app. No new third-party crate: `ureq` (same features as craft-update) and `zeroize` were already in Cargo.lock. |
| `apps/cadcraft/src/main.rs` | Module lines for `editor_seed`, `gate_phase`, `gate_root`, `gate_worker`, `signin` (new files); the app creator keeps `framework::install`, captures an `EditorSeed`, and its former body (from `CadApp::new` to the final `App`) moved verbatim into a `BuildEditor` closure run once the sign-in gate allows, `cc.` read through the seed; the creator returns `gate_root::Root` | The editor, control server and launch files exist only after sign-in; winit allows one event loop, so the sign-in screen is the same window. |
| `crates/ui-egui/src/theme.rs` | `visuals`: `hyperlink_color` is the theme's `accent` (brand green); test `links_are_the_green_accent` | Links were egui's default blue in the editor and on the sign-in screen. |
| `apps/cadcraft/src/main.rs` | The creator reads the restored workspace's theme for `gate_root::Root::new` | The sign-in screen shows the theme the editor will show. |
| `crates/ui-egui/src/lib.rs` | `pub mod host_lock;` (new file); `CadApp` fields `input_locked`, `locked_opens`; `open_path` holds files while locked; `drain_control` refuses requests while locked; `run` and `start` refuse commands while locked (except About and the quit question's own) | The sign-in lock stops the editor from being used (review I1). |
| `crates/ui-egui/src/cmdline.rs` | `keyboard` takes no keys while `input_locked` | Typed commands do nothing behind the lock panel. |
| `crates/ui-egui/src/menus.rs` | `shortcuts` returns at once while `input_locked` | No shortcut, clipboard command or function key behind the lock panel. |
| `crates/ui-egui/tests/it/main.rs` | `mod host_lock;` | Register the lock test. |
| `apps/cadcraft/src/native_menu.rs` | While locked only About (and Quit, handled before) run from the macOS menu bar | Menu commands do nothing behind the lock panel. |
| `apps/cadcraft/src/renderer.rs` | `#[derive(Clone)]` on `Started` | The seed keeps it until the editor is built. |
| `apps/cadcraft/src/logging.rs` | `enabled` also requires `cadcraft_account::log_allowed` | The HTTP/TLS crates hex-dump request bytes (tokens, passwords) at trace level; never written to the log. |
| `apps/cadcraft/Cargo.toml` | `cadcraft-account` dependency; dev-dependency `egui_kittest` | The sign-in gate; the sign-in screen's tests. |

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

UI polish (2026-12-02): metric new drawings, placement in view, dialogs.

| File | What | Why |
|---|---|---|
| `crates/engine/src/settings.rs` | `Settings::default` `measureinit: true` (was false); doc line | Craneye CAD's new drawings are metric: lift objects are drawn in metres, and an inch drawing showed a default crane at ~1,600 units in a 12-unit view, so it could not be seen or picked. The one hook: NEW, QNEW, the native first drawing and (now) the web first drawing all read MEASUREINIT; `new {metric:false}` and MEASUREINIT 0 still give imperial, and an opened file keeps its own header. |
| `crates/engine/tests/measureinit.rs` | `imperial_by_default` → `metric_by_default` (also checks imperial on request); `an_opened_imperial_drawing_stays_imperial`; `only_zero_or_one` compares with the default; `kept_in_the_profile` saves 0 | Follow the new default without losing what each test guards. |
| `apps/cadcraft-web/src/main.rs` | Starts from `Session::empty()` and makes the first drawing after the profile is read, in MEASUREINIT's units (none when embedded) | `Session::new()` always made an imperial Drawing1; the desktop app already did this. |
| `crates/ui-egui/src/options.rs` | `profile_json` writes `"craneyeUnits": 1`; `load_profile` drops MEASUREINIT from a profile without it | A profile saved before the metric default carries upstream's default 0, which nobody chose; without this every existing browser profile turned new drawings imperial again. |
| `crates/ui-egui/src/chrome.rs` | Start page: "New (metric)" became "New (imperial)" (`new {metric:false}`) | "New" is metric now, so the other choice is imperial. |
| `crates/ui-egui/tests/it/main.rs` | `mod craneye_defaults;` | Tests of the Craneye defaults the interface keeps (new file). |
| `crates/ui-egui/src/lib.rs` | `draw`: `skin::note_windows` at the start, the drawing area's rect kept from the CentralPanel, `skin::centre_new_windows` at the end | Dialogs that name no position opened 16 px from the top left of the screen, over the title bar and toolbar (egui's automatic placement); they now open centred on the drawing area. Windows that name a position, follow an anchor or were placed before keep theirs. |
| `crates/ui-egui/src/{wblock,hatchdlg,bedit,arraydlg,mtext_editor,attedit,textdlg,attentry,dialogs,aliasdlg,managers}.rs`, `crates/ui-egui/src/managers/dimstyle.rs` | Each dialog's OK button is `skin::primary` (13 buttons) | OK was a grey pill like Cancel; it is now the green primary button (accent fill, `accent_fg` text). Orange stays for Save / Save As. |
| `crates/ui-egui/src/save_loss.rs`, `crates/ui-egui/src/closing.rs` | `.stroke(Stroke::NONE)` on the orange Save / Save As | The grey-green control edge (1.2:1 on the orange) looked like a mistake. |
| `apps/cadcraft-web/src/main.rs` | Start-failure text names `brand::APP_NAME` | Said "CADCraft failed to start". |
| `crates/ui-egui/src/dialogs.rs` | Drawing Units: `pick` names each drop-down by the label in its row (`labelled_by`) | Its five drop-downs had no accessible name (rule 21); egui_kittest's accessibility check refused the window in the new centring test. |
| `crates/ui-egui/src/theme.rs` | Dark: `window_stroke` (floating windows, menus, popups) is the controls' edge `craneye.field_edge` #5E7A83 instead of `border` #223A44 (review round 1: #3D7384 was 2.82:1 on the canvas); test `floating_edges_stand_out_in_dark` asserts 3:1 over the canvas, chrome and window fill. Shadows unchanged; docked panels and cards still have none | Over the dark canvas and chrome the black shadow is invisible and the old edge was about 1.3:1, so menus and dialogs melted into what was under them. Light keeps its edge and shadow (the white window already separates from the dark canvas; the shadow separates it from white cards). |
| `crates/ui-egui/src/save_loss.rs`, `crates/ui-egui/src/closing.rs` (review round 1) | Save / Save As built by `skin::main_action` | `skin::Filled` paints the focus ring egui does not draw on a button with its own fill and no stroke (keyboard focus was invisible). |
| `crates/ui-egui/src/dialogs.rs` (review round 1) | `pick` sets each Drawing Units drop-down's accessible name ("Type (length)", "Precision (length)", "Type (angle)", "Precision (angle)", "Units to scale inserted content": the visible label first) instead of `labelled_by` | The two Type and two Precision drop-downs had identical names. |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.0) | `mod lift_objects;` | The command tests of loads, rigging and site objects (saved outlines, the drawn label, hostile params), new file. |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.2) | `mod lift_rig;` | The tests of `lift.rig` and the hook → rigging → load chain, new file. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, Task 5.2) | "Rig a load" under a `# craneye:` line at the end | `chinese_menus_and_commands_are_fully_translated` requires every command label in the Chinese catalog. |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.4) | `mod lift_zone;` | The tests of `lift.zone`, new file. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, Task 5.4) | "Lift Zone", "Swing zone", "Exclusion zone" under a `# craneye:` line at the end | Every command label must be in the Chinese catalog. |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.5) | `mod lift_dim;` | The tests of `lift.dim`, new file. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, Task 5.5) | The seven lift dimension labels under a `# craneye:` line at the end | Every command label must be in the Chinese catalog. |
| `crates/ui-egui/src/dialogs.rs` (Phase 5) | `about`: the Contributors and Models tabs are hidden behind `SHOW_CREDIT_TABS = false`; only the About content shows. `credits.rs` and its `contributors_ui`/`models_ui` stay compiled | Owner's request: the About window shows what the application is, its version, the licence-required credit line and the licence. |
| `crates/ui-egui/src/palettes.rs` (Phase 5, Task 5.5) | The Drafting tool set appends `lift_ui::tools::LIFT_PLAN` after the drafting groups | The lift plan group (lift dimensions, Clearance) goes last so Draw and the other drafting tools stay within the first screen of the tool set (upstream tests click them there). |
| `crates/ui-egui/tests/it/workspace_focus.rs` (Phase 5, Task 5.5) | `tab_to_field` presses Tab up to 400 times (was 200) | The lift tool groups (Rig a load, the two zone tools, the lift plan group) add Tool Sets buttons before the Properties fields: Tab now takes 206 presses to reach the field, past the old bound. The behaviour tested (Tab reaches the field) is unchanged. |
| `crates/ui-egui/tests/it/options_dialog.rs` (Phase 5) | `model_background_reaches_the_drawing_area_tokens`: the default drawing area is the Light theme's | Light now has a light drawing area (owner ruling 2026-12-03); Dark keeps the dark one. |
| `crates/ui-egui/src/theme.rs`, `skin.rs`, `chrome.rs`, `menus.rs`, `palettes.rs`, `docking.rs`, `lib.rs` (Phase 5) | `Tokens::LIGHT`: light chrome (`craneye.bar*`), a white drawing area with its grid, axes, crosshair and ink; `on(Bar)` picks the amber and the text on the accent for a light chrome; comments that said the chrome is dark in both themes | Owner ruling 2026-12-03 (Figma light frames): Light is light all over; Dark is unchanged (fingerprint test). |
| `crates/ui-egui/src/viewcube.rs`, `crates/ui-egui/src/canvas/widgets.rs` (Phase 5) | The ViewCube ring, compass letters, Top face and the UCS pill take their colours from `viewcube::overlay(canvas)`: upstream's exact colours on a dark drawing area, a light set with dark letters on a light one | The Light theme's white drawing area (and a light user canvas) left N/E/S/W and the pill nearly unreadable; Dark is unchanged (equality test). |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.6) | `mod lift_titleblock;` | The tests of `lift.titleblock`, new file. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, Task 5.6) | "Title Block", "Title block A3", "Title block A1" under a `# craneye:` line at the end | Every command label must be in the Chinese catalog. |
| `crates/ui-egui/tests/cursor_contrast.rs` (Phase 5) | `model_cursor_keeps_following_live_background_preferences`: after resetting the model background with a light interface the cursor ink is the dark one, and the light one returns with a dark interface | The Light theme now has a white drawing area (owner ruling 2026-12-03), so a dark cursor is the contrasting one there; the behaviour tested (the cursor follows the live background) is unchanged and now checked both ways. |
| `crates/engine/tests/it/main.rs` (Phase 5, Task 5.7) | `mod lift_underlay;` | The tests of `lift.underlay.scale` and the sheet's PDF and DXF output, new file. |
| `crates/engine/tests/it/refedit_xref.rs` (Phase 5, Task 5.7) | Its `IoHooks` installs the real plotter (`plot: Some(cadcraft_io::plotter::plot …)`) instead of `None` | The hooks are set once per process; the lift tests export PDFs in the same binary, so every hook in it installs the same plotter, whichever runs first. |
| `crates/ui-egui/src/lib.rs` (Phase 5, Task 5.7) | `Services::pick_into: Option<Box<dyn Fn()>>` | Where there is no file system (the web), Site plan underlay asks the host to pick a PDF or DXF/DWG to bring into the current drawing. |
| `crates/ui-egui/src/menus.rs` (Phase 5, Task 5.7) | `UI_COMMANDS` gains `lift.underlay` ("Site Plan Underlay"); `route_ui_subsystems` routes it to `lift_ui::underlay::route` | Site plan underlay picks a file, so it is a UI command (the Tool Sets button is enabled only for known commands). |
| `apps/cadcraft-web/src/upload.rs` (Phase 5, Task 5.7) | `Inbox::pick_into` (a picker for `.pdf,.dxf,.dwg`, one file) and an `into` queue that `drain` hands to `lift_ui::underlay::bring_in_bytes` | A site plan is imported into the current drawing (PDFIMPORT or IMPORT), not opened, then scaled by two points. |
| `apps/cadcraft-web/src/main.rs` (Phase 5, Task 5.7) | Sets `app.services.pick_into` to the inbox's `pick_into` | Wires the web picker for Site plan underlay. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, Task 5.7) | "Scale by Two Points", "Site Plan Underlay" under a `# craneye:` line at the end | Every command label must be in the Chinese catalog. |
| `crates/ui-egui/src/canvas.rs`, `crates/ui-egui/src/canvas/widgets.rs`, `crates/ui-egui/src/theme.rs` (Phase 5, pair D r1) | A layout's surround is `theme::paper_surround()` (upstream's grey in Dark, a light grey in Light); `viewport_label` takes its ink, on a layout `theme::ink_on(surround)` | In Light the area around the sheet stayed dark grey and the "Top \| 2D Wireframe" label was dark on dark; Dark draws exactly as before (tested). |
| `crates/ui-egui/src/menus.rs` (Phase 5, pair D r1) | `UI_COMMANDS` gains `lift.underlay.image` ("Site Plan Image") and `lift.underlay.xref` ("Site Plan Reference") | The desktop attaches a site plan image or reference from the Site tools; the web refuses both with the reason. |
| `apps/cadcraft-web/src/upload.rs` (Phase 5, pair D r1) | A site plan pick's read and size failures say "Site plan underlay: …" and go to its own queue | They said "Open: …" though nothing was being opened. |
| `ATTRIBUTION.md` (Phase 5, pair D r1) | The brand exception also names `crates/engine/src/cmd/lift/brand_mark.rs` | The mark's path data is copied there for the title block; it is not covered by the repository's licence. |
| `crates/ui-egui/src/i18n/zh.tsv` (Phase 5, pair D r1) | "Site Plan Image", "Site Plan Reference" | Every command label must be in the Chinese catalog. |
| `apps/cadcraft-web/src/main.rs` (Phase 5, after Deploy D) | "Loading" is removed by the first drawn frame (`Shell::ui`), not when the runner starts | A press that arrives before the app's first layout has no widget to land on and was lost while the page already looked ready. |
| `apps/cadcraft/src/main.rs` (Phase 5, Task 5.7) | `services()` sets `pick_into: None` | The desktop picks a site plan by path; only the web has the into-this-drawing picker. Without the field the desktop app did not compile. |
| `crates/ui-egui/src/autosave.rs`, `fault.rs`, `lib.rs`, `framework.rs`, `cmdline.rs`, `apps/cadcraft-web/src/host.rs`, `apps/cadcraft/src/single_instance.rs` (Phase 5, owner's Mac test) | Literal UI text naming the product goes through `brand::rebrand` / `brand::shown` or `brand::APP_NAME` (Drawing Recovery, the graphics and autosave notices, the fault windows and crash report, the browser size limit, the framework's app name, the web host and single-instance errors); `set_status` and the command line history show engine and file messages through `brand::shown` | The owner saw "CADCraft did not close normally" in Drawing Recovery: these strings bypassed `i18n::tr`, where the rebranding lives. Identifiers (plot devices, the Stroke font, profile folders, the Nightly channel) and the credit line are kept; a source scan test guards it. |
| `crates/ui-egui/tests/open_bytes.rs`, `crates/ui-egui/tests/ui_faults.rs` (Phase 5, owner's Mac test) | The browser size-limit message and the crash report header are expected with `brand::APP_NAME` | They follow the rebranded strings (2cf0481c). |

## Agent MCP (2026-12-04)

| Path | What | Why |
|---|---|---|
| `Cargo.toml` (Task 1) | Workspace dependency `cadcraft-liftplan = { path = "crates/liftplan" }`, marked `# craneye:` | The new lift-plan file crate (Craneye's own, `crates/liftplan/**`) is used by the engine in later tasks. |
| `xtask/src/layers.rs` (Task 1) | `("liftplan", Class::Layer(0))` in `TABLE`; the intra-layer chain `geom` → `lift` → `liftplan` | The lift-plan crate sits on `lift` at L0 and is in the wasm set. |
| `ATTRIBUTION.md` (Task 1) | Rows for the lift-plan schema and the three example files | Craneye's own files; listed so their provenance is recorded. |
| `crates/engine/src/file_access/commands.rs` (Agent MCP, after pair A) | `lift.rig`, `lift.zone*`, `lift.dim*`, `lift.titleblock*`, `lift.underlay.scale` in `NO_FILES` | Phases 3-5 registered them without classifying them, so `every_command_is_classified` failed; none reads or writes a file. |
| `crates/engine/Cargo.toml` (Task 3) | Dependency `cadcraft-liftplan = { workspace = true }`, marked `# craneye:` | `lift.plan.validate` and `lift.plan.draw` read and check lift-plan files. |
| `crates/engine/tests/it/main.rs` (Task 3) | `mod lift_plan;` (the tests of the two commands, new file) | One integration binary per crate. |
| `crates/engine/src/file_access/commands.rs` (Task 3) | `lift.plan.validate`, `lift.plan.draw` in `NO_FILES` | A plan arrives as data, not as a path; every registered command must be classified. |
| `crates/ui-egui/src/i18n/zh.tsv` (Task 3) | Chinese labels for "Validate Lift Plan" and "Draw Lift Plan" | Every command label must be in the Chinese catalog. |
| `crates/ui-egui/src/docking.rs`, `chrome.rs`, `palettes.rs` (Light contrast) | A 1 px canvas edge and a Tool Sets edge line in `group_view` / `body`; a line under the toolbar and the tab strip; a tint band behind the Layers and Properties headers (all through `skin::separator`, `skin::section_band`, Light only, marked `// craneye:`) | Light was white everywhere: regions need visible edges and header bands. Dark is unchanged. |
| `crates/ui-egui/src/lib.rs`, `crates/ui-egui/src/dialogs.rs`, `crates/ui-egui/src/menus.rs` (Task 5) | `CadApp.lift_checks` (state of the Lift plan checks panel, marked `// craneye:`), its dialog id in `dialogs::show`, the UI command `lift.plan.checks.show` in `UI_COMMANDS` and its route in `route_ui_subsystems` | The panel lists the warnings of the last drawn lift plan; panels act through commands, and a UI-only command opens it. |
| `crates/ui-egui/src/i18n/zh.tsv` (Task 5) | Chinese labels for "Lift Plan Checks" and "Show Lift Plan Checks" | Every command label must be in the Chinese catalog. |
| `crates/engine/src/file_access/commands.rs` (Task 5) | `lift.plan.checks` in `NO_FILES` | It reads the drawing only. |
| `crates/ui-egui/src/lib.rs` (Task 6) | `Services.pick_plan` (the browser's picker for a `.json` lift-plan file) and `CadApp.lift_import` (the errors of the file last imported), both marked `// craneye:` | File ▸ Import Lift Plan reads a file by hand; the web has no file system, so the host reads it and hands over its bytes. |
| `crates/ui-egui/src/dialogs.rs`, `crates/ui-egui/src/menus.rs` (Task 6) | The import-errors dialog id in `dialogs::show`; the UI command `lift.plan.import` (File ▸ Import Lift Plan...) in `UI_COMMANDS` and its route in `route_ui_subsystems` | A UI-only command: it picks a file. |
| `crates/engine/src/file_access/commands.rs` (Task 6) | `lift.plan.export` in `FILES`, `lift.plan.read` in `NO_FILES` | Export writes through `export`/`exportpdf`, so the agent roots apply to it. |
| `crates/ui-egui/src/i18n/zh.tsv` (Task 6) | Chinese labels for Read, Export and Import Lift Plan | Every command label must be in the Chinese catalog. |
| `apps/cadcraft-web/src/upload.rs`, `apps/cadcraft-web/src/main.rs`, `apps/cadcraft/src/main.rs` (Task 6) | `ACCEPT_PLAN` and `Inbox::pick_plan` (a second picker for `.json` only; `show_picker` takes the accept list), the drain routes a `.json` to `lift_ui::plan_import`, `Services.pick_plan` set on the web and `None` on the desktop | Import Lift Plan on the web; the site-plan picker keeps its own accept list. |
| `crates/ui-egui/src/control.rs` (Task 7) | `Source {Local, Agent}`, `ControlRequest.source`, `ControlRequest::with_source`, the `agent.hello` and `agent.state` methods (in `METHODS` and `handle_request`), marked `// craneye:`; `docs/control-protocol.md` gains the two rows | A coding agent's requests are held to the agent policy; the methods tell a launcher what it may do. |
| `crates/ui-egui/src/lib.rs` (Task 7) | `pub mod agent_ui`, `CadApp.agent`, `Source` exported, `drain_control` answers a locked app `state: not-run` for every source and sends `Source::Agent` requests to `agent_ui::policy::dispatch`, `agent_ui::show` after `dialogs::show`, `agent_ui::tick` in `logic` | The policy lives in new files; the app only routes to it. On merge with the desktop branch, `host_lock::LOCKED` and `input_locked` feed `agent.locked`/`policy::locked_reply` (same text), and its own locked reply in `drain_control` goes away. |
| `crates/ui-egui/src/menus.rs`, `crates/ui-egui/src/i18n/zh.tsv` (Task 8) | The UI commands `agent.activity.show` (View) and `agent.activity.undo` (Edit) in `UI_COMMANDS`, their route, and Chinese labels | The activity panel and Undo everything the agent did. |
| `apps/cadcraft/src/control_server.rs` (Task 7) | `Limits.source`, `start_as` (the same loopback server for any source; a server for a coding agent passes `Source::Agent`); each queued request carries the server's source | A server instance made for an agent marks every request as the agent's. |
| `apps/cadcraft-web/src/api.rs` (Task 7) | `window.cadcraft.agentRequest(method, params)` queues a `Source::Agent` request and resolves with the whole reply; `queue_request` is shared with the page's own `request` | The relay's way in; the tab's agent policy is the only file confinement a browser tab has. |
| `crates/mcp/src/backend.rs` (Task 7) | A test only (`locked_reply_is_not_run`) | A locked app's `state: not-run` reply is not a lost reply. |
| `crates/engine/src/file_access.rs`, `crates/engine/src/file_access/commands.rs`, `crates/engine/src/lisp.rs`, `crates/engine/src/cmd.rs`, `crates/engine/src/cmd/lift.rs`, `crates/engine/src/cmd/lift/plan/{export,mod}.rs` (security review of Task 7) | `file_access::agent` / `is_agent` (the agent mode), `AGENT_NO_FILES`, agent-aware `check_read` / `check_write`, `commands::AGENT_REFUSED`, `AGENT_CHECKED_INSIDE` and `refusal` in agent mode; `lisp_start` refuses for an agent; `lift.plan.export` refuses a folder when an agent has no roots; `cmd::lift_plan_export_name_ok` | The engine enforces a coding agent's limits after it has resolved a name, so no way of typing or aliasing a command gets round them. Unchanged behaviour for everything that is not an agent. |
| `crates/ui-egui/src/menus.rs` (security review of Task 7) | `run_ui_command` refuses UI commands and the agent-refused names for an agent, however dressed | A typed `close`, `ui.quit`, `ui.sample` ... do nothing for an agent. |
| `crates/mcp/src/{lib,server,tools,backend}.rs`, `crates/mcp/Cargo.toml` (Task 9) | `Profile` (`Server::with_profile`; `Server::new` is the unchanged upstream profile), the server's name, title, capabilities, tool list, tool dispatch, resources and prompts come from it; `tools::check_args_for`, `text` and `err_text` are `pub(crate)`; the headless backend answers `agent.hello`/`agent.state` (read-only methods); `--launch` opens `Craneye CAD` (`launch_args`); the two backends describe themselves as Craneye CAD; dependency on `cadcraft-liftplan` | Craneye CAD's agent profile with the lift-plan tools. New files: `profile.rs`, `craneye_tools.rs`, `craneye_tests.rs`, `resources/{profile.json,workflow.md}`. |
| `crates/mcp/resources/profile.json` (Task 9) | A verbatim copy of the web relay's `apps/cad-relay/src/profile.json` (backend repo), the single source of the Craneye tool list; a test compares them when the relay's worktree is beside this one | The desktop and the relay lists stay in step: the relay drops `open`, every `path` and `overwrite` input and adds `select_tab`. |
| `apps/cadcraft-cli/src/{args,mcp}.rs` and its mcp tests (Task 9) | A headless `mcp` refuses to start without both `--automation-read-root` and `--automation-write-root` (AGENTS rule 18; usage error, exit 2); `mcp` serves the Craneye profile; the tests that ran with one root or none now pass both | Rule 18. |
| `crates/engine/src/cmd/lift/plan/mod.rs`, `crates/engine/src/file_access/commands.rs` (Task 9) | `lift.plan.validate` and `lift.plan.draw` accept `path` (read under the automation folders, 8 MiB cap, size looked at before reading) and are file-class commands; `lift.plan.checks` and `lift.plan.read` stay file-free | `validate_lift_plan {path}` and `draw_lift_plan {path}`; a plan inline needs no file. |
| `crates/ui-egui/src/agent_ui/policy.rs` (Task 9) | `lift.plan.validate` and `lift.plan.draw` are readers (never asked about saving) and, like an export with no folder, are allowed on the web when given no `path` | The agent can validate and draw an inline plan where no file can be reached. |
| `crates/ui-egui/src/{lib,host_lock}.rs`, `crates/ui-egui/src/agent_ui/{mod,policy,ask}.rs` (pair F merge) | The desktop's sign-in lock and the agent's lock are ONE lock: `CadApp::is_locked()` (`input_locked \|\| agent.locked`), asked by `policy::locked_reply`, the ask queue's tick and `agent.hello`/`agent.state`; `drain_control` has the single check (answer `state: "not-run"`), and `policy::LOCKED` is `host_lock::LOCKED`. | Two checks would answer the same lock two ways (the host's had no `state`, so an agent could not tell "safe to send again"). |
| `crates/account/src/{gate,offline}.rs` (Task 10) | `Account.role`: whoami's role online, the signed token's role offline (`Offline::Valid` carries it). | The coding-agent connection tells the launcher the role (`agent.hello`), which refuses field crew and accounts without a workspace. |
| `crates/mcp/src/control_token.rs` (Task 10) | Discovery file helpers beside the token (`craneye-cad-<stage>-agent.json`: same directory, same 0600/no-link rules, 4 KiB cap, `tokenFile` must be that port's own token path); the token reader's file checks became `open_private`. | The `craneye-cad-mcp` launcher finds the signed-in app of its own stage. |
| `apps/cadcraft/src/{control_server,main,gate_root}.rs`, `crates/ui-egui/src/lib.rs` (Task 10) | A stoppable server on port 0 (`listen`, `Started`, `Stop`); `agent_host.rs` (new) runs it with `Source::Agent` while the agent switch is on and writes/removes the discovery file; a second request queue (`agent_rx`) drained with the person's own; a release build ignores `--control`. | Coding agents come in only through the switch, on a random port, with a token that "Reset access" replaces. |
| `Cargo.toml` members, `xtask/src/layers.rs` (Task 10) | `apps/craneye-cad-mcp` (the launcher, exempt like the other apps). | The program an agent starts. |
| `crates/engine/src/file_access.rs`, `crates/engine/src/cmd/lift/plan/{export,mod}.rs`, `crates/engine/src/cmd/blocks/wblock.rs`, `crates/engine/src/cmd/image.rs` (review r2) | `Approval {NotAsked, Ask, Approved}`, `agent_with`, `NEEDS_APPROVAL`, `take_wanted_write`: a coding agent's write is refused at `check_write` until the person approves it; `may_write` is the question-only form the existence probes use; `inherit()`/`Inherit::run` give helper threads the agent mode and roots (the image loader); `lift.plan.validate/draw {path}` must be a regular file. | Ask-before-save is asked where a file is written, so no typed spelling skips it; a FIFO cannot hold the UI thread. |
| `crates/engine/src/sysvars.rs`, `crates/engine/src/sysvars/table.rs` (review r2) | `is_app_wide`: an agent (and a session held to folders) may not set the person's application-wide variables; `DWGPREFIX` is empty for an agent. | SAVETIME, ISAVEBAK, FONTALT, FONTFALLBACK, MAXARRAY ... outlast a request and cannot be undone. |
| `crates/engine/src/cmd/inquiry.rs` (review r2) | `drawing.inspect` gives an agent the drawing's file name, not its path. | The person's folders are not told to an agent. |
| `crates/ui-egui/src/control.rs`, `crates/ui-egui/src/agent_ui/{policy,ask}.rs` (review r2) | `ControlRequest.arrived_ms` (a held request's time counts from arrival); `policy::run(.., approved)` holds a request whose write needs approval and runs it again on Allow; any non-read request waits for the person's running command; `dist` is not read-only; a failed request moves the revision only if it had moved. | Security review r2: I1, I3, m2, m3, m6. |
| `crates/ui-egui/src/lib.rs` (Task 11) | `Pick::Folder(start)` and `Services.pick_folder` (a folder dialog), answered through `pick_then_open` like the other dialogs. | The folders a coding agent may use are chosen in the Connect panel. |
| `crates/ui-egui/src/{menus,chrome}.rs`, `crates/ui-egui/src/i18n/zh.tsv` (Task 11) | Help ▸ "Connect a Coding Agent..." (`agent.connect.show`, refused to an agent by id, like every `agent.*` command); the status-bar pill "Agent on" / "Agent connected" while the switch is on (`agent_ui::connect::status`); the menu label's zh row. | The panel's entry and the visible sign that coding agents can reach the app. |
| `apps/cadcraft/src/{main,sheet,gate_root,agent_host,control_server}.rs`, `apps/cadcraft/src/agent_settings.rs` (Task 11) | The desktop side of the Connect panel: `Services.pick_folder` and `Pick::Folder` in the dialogs and macOS sheets; `AgentHost::sync` each frame (the switch, Reset access, what the panel is told: running, clients, launcher beside the app, why it failed); `agent.json` keeps the two safety modes and two folders (never the switch, a token or an account) and is loaded into the editor at its start; `Started::clients`. | The person turns coding agents on, sets them up and limits them in one panel; the switch starts off at every launch. |
| `packaging/macos/package.sh`, `packaging/windows/{package.ps1,cadcraft.wxs,install-policy.json}`, `packaging/macos/craneye_package_tests.py`, `packaging/windows/craneye_windows_tests.py`, `packaging/craneye/README.md` (Task 12) | The coding agent launcher (`craneye-cad-mcp`) ships beside the app: built in the same cargo build (same stage); in the Mac bundle's `Contents/MacOS`, signed before the bundle; in the MSI (own component) and the portable zip, PE-checked as a console program; the CLI is still not packaged. README section "Connect a coding agent". | A coding agent can find and start the launcher from the installed app. |
| `crates/ui-egui/src/{lib,control}.rs`, `crates/ui-egui/src/agent_ui/{connect,policy}.rs` (Task 15) | `Services.agent_save` (the embedding page stores what an agent saves); `agent.consent {allowed, connected}` (a control method for the embedding page, believed only where `agent_save` is set, never on an agent's method list); on the web `app.save` with no path is a host save: the person is asked, then the DXF goes to the page through the delivery hook, nowhere else; the Connect panel and pill report a connection the page owns (`HostInfo.web`). | A browser tab accepts a coding agent only with the person's consent click in the page, under the same policy as the desktop. |
| `apps/cadcraft-web/src/{host,download,main}.rs` (Task 15) | In an agent request the delivery hook posts `cadcraft:agent-file` to the relay frame (never the person's `cadcraft:save`); the browser-download hook refuses an agent; `agent_save` is on only when the editor is framed by a page. | The only way a file leaves the tab for an agent. |
| `tools/web-embed/{embed.js,embed.test.mjs,README.md}`, `tools/web-smoke/smoke.mjs` (Task 15) | The relay answers the `cadcraft:agent-*` protocol of the ERP page: probe, state, request (id/method/params/size checks, 8 waiting, one at a time, not-run before consent or after Disconnect), the save of a drawing an agent saved, replies capped; only the ERP web origins and only the framing window; nothing of it reaches the editor frame or the page from the editor frame. | The page pairs a coding agent with the tab through the Craneye relay. |
| `apps/cadcraft/src/{main,cfg_audit}.rs` (security review F1, C1) | `mod agent_host` is declared with no gate and `apple_events` has its macOS gate back; `cfg_audit` (test only) fails when a gated module list changes unseen or a gated module is used without a gate. | The Windows and Linux builds broke when the gate moved onto the wrong module. |
| `crates/mcp/src/{control_token,backend}.rs`, `apps/cadcraft/src/{control_server,agent_host}.rs`, `apps/craneye-cad-mcp/src/discovery.rs` (F1, I1/I3/m1-m6) | `agent.proof {nonce}`: the agent server answers HMAC-SHA256(token, label/stage/port/instance/nonce) before any token, and the launcher (`Remote::require_proof`) verifies it against the token in its own file before sending the token or any request; the discovery file carries a per-start `instance`; stale discovery/token files are swept at app start when nothing answers; a second window does not take over a live discovery file and removes it only if it is its own; the agent server's pre-auth idle is 10 s with 6 unauthenticated connections at most; launcher messages say "Craneye CAD" and never the address, and peer text in `--status` is cleaned. Windows: reparse points are refused (no owner ACL or `SO_EXCLUSIVEADDRUSE`: documented in the packaging README). | The launcher never talks to a program that merely listens on a dead app's port. |
| `crates/ui-egui/src/{lib,agent_ui/{ask,connect,policy,mod}}.rs` (F1, I2/m5/m7/m8) | `set_agent_control` revokes the held question and the queue behind it (`ask::revoke`); the agent works only as a signed-in account with a workspace and a role other than field (`NO_ACCOUNT`; `agent.hello` `signedIn`); the switch turns off at sign-out or when the account changes; setup text is quoted per shell (PowerShell literals) and TOML-escaped to the control characters; the ask and reset questions are live regions. | Reset access really revokes; the switch never outlives its person. |

## Pre-production DMG: Finder information on the bundle's files (open, not fixed)
`hdiutil makehybrid -hfs` writes a `com.apple.FinderInfo` attribute on every file it puts in the image. `codesign --verify --strict --deep` passes on the staged bundle and on a `ditto` copy of it, but fails ("resource fork, Finder information, or similar detritus not allowed") on a copy taken out of the mounted DMG, naming `Contents/MacOS/craneye-cad-mcp` first (the same holds for the main binary and the resources). Clearing the attributes on the staged bundle before `hdiutil` does NOT help (tried: the image adds them again). Running `xattr -cr` on the installed copy does make the strict check pass. Gatekeeper's ordinary check is not `--strict`, and the signature itself is intact, so this is a release-hygiene item, not a security one. Before the production DMG: try an image built another way (`hdiutil create -fs HFS+ -srcfolder`, or an APFS image) and re-run the strict check on a copy taken out of the mounted result, and notarize only a DMG whose contents pass it.
