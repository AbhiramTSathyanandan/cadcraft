# web-package — package the web build for a 25 MiB-per-file host

Cloudflare Pages rejects any file over 26,214,400 bytes and the optimised `.wasm` is about
51.8 MiB. This step ships the module gzip-compressed as a static file and inflates it in the
browser, so no other hosting is needed.

```
node tools/web-package/package.mjs <trunk-dist-dir> <out-dir>     # e.g. dist/web  dist/web-pkg
node --test tools/web-package/*.test.mjs
```

What it does to a copy of the trunk output (the input is never modified):

- replaces `<name>_bg.wasm` with `<name>_bg.wasm.gz` (gzip level 9);
- rewrites `index.html`: the init call becomes
  `init({ module_or_path: wasmResponse('./<name>_bg.wasm.gz') })` with `loader.js` imported, and
  the `<link rel="preload">` of the raw wasm (and its `integrity` hash) is removed. The generated
  JS and its modulepreload tags are untouched;
- adds `loader.js`, `embed.html`, `embed.js` (from `tools/web-embed`) and `_headers`;
- exits non-zero if the dist does not have exactly one `*_bg.wasm` and one init script, or if any
  output file is over 26,214,400 bytes.

`loader.js` fetches the `.gz`, pipes it through `DecompressionStream('gzip')` and returns a
`Response` with `content-type: application/wasm`, so streaming compilation still works. If the
browser lacks `DecompressionStream` or the fetch fails it writes the reason into the
`#cadcraft_loading` label and, with `?host=parent`, posts `{type:'cadcraft:failed', error}` to the
parent. `_headers` must not set `Content-Encoding` on the `.gz`.
