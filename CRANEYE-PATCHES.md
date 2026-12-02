# Craneye patches

This file lists every edit Craneye has made to a file that also exists upstream
(CADCraft), with the reason, so upstream merges stay cheap. New files and crates
that Craneye adds are not listed here. Each patched line in source carries a
`craneye:` comment.

## Upstream-file edits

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

## Build facts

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
