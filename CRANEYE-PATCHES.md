# Craneye patches

This file lists every edit Craneye has made to a file that also exists upstream
(CADCraft), with the reason, so upstream merges stay cheap. New files and crates
that Craneye adds are not listed here. Each patched line in source carries a
`craneye:` comment.

## Upstream-file edits

None so far.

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
