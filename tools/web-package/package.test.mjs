// Tests for package.mjs and loader.js. Run: node --test tools/web-package/*.test.mjs
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import crypto from 'node:crypto';
import { rewriteIndexHtml, packageDist, LIMIT_BYTES } from './package.mjs';
import { wasmResponse, reportFailure } from './loader.js';

const JS = 'cadcraft-web-abc123.js';
const WASM = 'cadcraft-web-abc123_bg.wasm';
const TRUNK_HTML = `<!DOCTYPE html>
<html lang="en">
<head>
<script type="module">
import init, * as bindings from './${JS}';
const wasm = await init({ module_or_path: './${WASM}' });


window.wasmBindings = bindings;

dispatchEvent(new CustomEvent("TrunkApplicationStarted", {detail: {wasm}}));

</script>
<style>body{margin:0}</style>
<link rel="modulepreload" href="./${JS}" crossorigin="anonymous" integrity="sha384-AAAA"><link rel="modulepreload" href="./snippets/x/inline0.js" crossorigin="anonymous" integrity="sha384-BBBB"><link rel="preload" href="./${WASM}" crossorigin="anonymous" integrity="sha384-CCCC" as="fetch" type="application/wasm"></head>
<body><canvas id="cadcraft_canvas"></canvas><div id="cadcraft_loading">Loading</div></body>
</html>`;
const names = { js: JS, wasmGz: WASM + '.gz' };

const made = [];
const tmp = () => {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), 'webpkg-'));
  made.push(d);
  return d;
};
after(() => made.forEach((d) => fs.rmSync(d, { recursive: true, force: true })));
function fixture({ wasm = Buffer.from('\0asm\x01\0\0\0'.repeat(5000)), extra = {} } = {}) {
  const dir = tmp();
  fs.writeFileSync(path.join(dir, 'index.html'), TRUNK_HTML);
  fs.writeFileSync(path.join(dir, JS), 'export default function init(){}');
  if (wasm) fs.writeFileSync(path.join(dir, WASM), wasm);
  fs.mkdirSync(path.join(dir, 'snippets/x'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'snippets/x/inline0.js'), 'export {}');
  for (const [k, v] of Object.entries(extra)) fs.writeFileSync(path.join(dir, k), v);
  return dir;
}

test('rewrite replaces the trunk init with the loader and keeps every other tag', () => {
  const out = rewriteIndexHtml(TRUNK_HTML, names);
  assert.match(out, /import \{ wasmResponse, reportFailure \} from '\.\/loader\.js';/);
  assert.match(out, /catch \(e\) \{ reportFailure\(e\); throw e; \}/);
  assert.ok(out.includes(`await init({ module_or_path: wasmResponse('./${WASM}.gz') })`));
  assert.ok(!out.includes(`'./${WASM}'`), 'raw wasm url gone');
  // wasm preload removed, js preloads (with their integrity) untouched
  assert.ok(!out.includes('as="fetch"'));
  assert.ok(!out.includes('sha384-CCCC'));
  assert.ok(out.includes(`<link rel="modulepreload" href="./${JS}" crossorigin="anonymous" integrity="sha384-AAAA">`));
  assert.ok(out.includes('integrity="sha384-BBBB"'));
  for (const keep of ['<canvas id="cadcraft_canvas">', 'cadcraft_loading', '<style>body{margin:0}</style>', 'window.wasmBindings = bindings;', 'TrunkApplicationStarted', `import init, * as bindings from './${JS}';`]) {
    assert.ok(out.includes(keep), keep);
  }
});

test('rewrite refuses html it does not recognise', () => {
  assert.throws(() => rewriteIndexHtml('<html></html>', names), /init/);
});

test('package gzips the wasm and removes the raw one', async () => {
  const dist = fixture(), out = tmp();
  const { files } = await packageDist(dist, out);
  assert.ok(fs.existsSync(path.join(out, WASM + '.gz')));
  assert.ok(!fs.existsSync(path.join(out, WASM)));
  assert.ok(fs.existsSync(path.join(out, 'loader.js')));
  assert.ok(fs.existsSync(path.join(out, '_headers')));
  assert.ok(fs.existsSync(path.join(out, 'snippets/x/inline0.js')));
  assert.ok(!fs.readFileSync(path.join(out, 'index.html'), 'utf8').includes(`'./${WASM}'`));
  assert.ok(files.some((f) => f.path === WASM + '.gz' && f.bytes === fs.statSync(path.join(out, WASM + '.gz')).size));
  assert.ok(fs.existsSync(path.join(dist, WASM)), 'input dist untouched');
});

test('gz round-trips to the original bytes', async () => {
  const wasm = Buffer.from('\0asm\x01\0\0\0'.repeat(5000));
  const dist = fixture({ wasm }), out = tmp();
  await packageDist(dist, out);
  const back = zlib.gunzipSync(fs.readFileSync(path.join(out, WASM + '.gz')));
  assert.ok(back.equals(wasm));
});

test('package fails when a file is over 26,214,400 bytes', async () => {
  assert.equal(LIMIT_BYTES, 26214400);
  const dist = fixture({ extra: { 'big.bin': crypto.randomBytes(LIMIT_BYTES + 1) } });
  await assert.rejects(packageDist(dist, tmp()), /big\.bin.*26,?214,?400/);
});

test('package fails when the compressed wasm is itself over the limit', async () => {
  const dist = fixture({ wasm: crypto.randomBytes(LIMIT_BYTES + 1) });
  await assert.rejects(packageDist(dist, tmp()), /\.wasm\.gz/);
});

test('package fails on a dist with no wasm', async () => {
  const dist = fixture({ wasm: null });
  await assert.rejects(packageDist(dist, tmp()), /exactly one/);
});

test('package fails on a dist with two wasm files', async () => {
  const dist = fixture({ extra: { 'other_bg.wasm': 'x' } });
  await assert.rejects(packageDist(dist, tmp()), /exactly one/);
});

test('embed files are copied', async () => {
  const out = tmp();
  await packageDist(fixture(), out);
  for (const f of ['embed.html', 'embed.js']) {
    const src = fs.readFileSync(new URL(`../web-embed/${f}`, import.meta.url));
    assert.ok(fs.readFileSync(path.join(out, f)).equals(src), f);
  }
});

test('loader inflates the gz into an application/wasm Response', async () => {
  const wasm = Buffer.from('\0asm\x01\0\0\0'.repeat(1000));
  const gz = zlib.gzipSync(wasm);
  const fetchFn = async () => new Response(gz, { status: 200, headers: { 'content-type': 'application/gzip' } });
  const res = await wasmResponse('./x.wasm.gz', { fetch: fetchFn, document: undefined, parent: undefined });
  assert.equal(res.headers.get('content-type'), 'application/wasm');
  assert.ok(Buffer.from(await res.arrayBuffer()).equals(wasm));
});

test('loader shows a message and tells a framing host when the fetch fails', async () => {
  const shown = [], posted = [];
  const doc = { getElementById: () => ({ set textContent(v) { shown.push(v); } }) };
  const parent = { postMessage: (m, o) => posted.push([m, o]) };
  const fetchFn = async () => new Response('nope', { status: 404 });
  await assert.rejects(
    wasmResponse('./x.wasm.gz', { fetch: fetchFn, document: doc, parent, search: '?host=parent', origin: 'https://h' }),
    /404/,
  );
  assert.match(shown[0], /404/);
  assert.equal(posted[0][0].type, 'cadcraft:failed');
  assert.equal(posted[0][1], 'https://h');
});

test('loader reports a missing DecompressionStream and stays quiet without ?host=parent', async () => {
  const shown = [], posted = [];
  const doc = { getElementById: () => ({ set textContent(v) { shown.push(v); } }) };
  const parent = { postMessage: (m) => posted.push(m) };
  await assert.rejects(
    wasmResponse('./x.wasm.gz', { fetch: async () => new Response(zlib.gzipSync('x')), document: doc, parent, search: '', DecompressionStream: undefined }),
    /DecompressionStream/,
  );
  assert.match(shown[0], /DecompressionStream|browser/i);
  assert.equal(posted.length, 0);
});

const gzBytes = (b) => zlib.gzipSync(b);
const RAW = Buffer.from('\0asm\x01\0\0\0'.repeat(1000));
const respOf = (b) => async () => new Response(b, { status: 200 });
const quiet = { document: undefined, parent: undefined };

test('loader: truncated gzip surfaces as a rejection when init reads the body', async () => {
  const gz = gzBytes(RAW);
  const res = await wasmResponse('./x.wasm.gz', { ...quiet, fetch: respOf(gz.subarray(0, gz.length - 20)) });
  await assert.rejects(res.arrayBuffer());
});

test('reportFailure writes the label, falls back to body, posts once with ?host=parent', () => {
  const shown = [], posted = [];
  const doc = { getElementById: () => null, body: { set textContent(v) { shown.push(v); } } };
  const parent = { postMessage: (m, o) => posted.push([m, o]) };
  const env = { document: doc, parent, search: '?host=parent', origin: 'https://h' };
  const err = new Error('boom');
  reportFailure(err, env);
  reportFailure(err, env); // already reported: no duplicate
  assert.deepEqual(shown, ['boom']);
  assert.equal(posted.length, 1);
  assert.deepEqual(posted[0][0], { type: 'cadcraft:failed', error: 'boom' });
});

test('loader: init rejection is reported by the rewritten script path (reportFailure on a bare error)', () => {
  const shown = [];
  const doc = { getElementById: () => ({ set textContent(v) { shown.push(v); } }) };
  reportFailure(new Error('CompileError: bad wasm'), { document: doc, parent: undefined, search: '' });
  assert.match(shown[0], /CompileError/);
});

test('loader: wasmResponse falls back to document.body when #cadcraft_loading is missing', async () => {
  const shown = [];
  const doc = { getElementById: () => null, body: { set textContent(v) { shown.push(v); } } };
  await assert.rejects(wasmResponse('./x', { fetch: async () => new Response('', { status: 500 }), document: doc, parent: undefined }));
  assert.match(shown[0], /500/);
});

test('loader: a body already inflated by the host (raw wasm) passes through untouched', async () => {
  const res = await wasmResponse('./x.wasm.gz', { ...quiet, fetch: respOf(RAW) });
  assert.equal(res.headers.get('content-type'), 'application/wasm');
  assert.ok(Buffer.from(await res.arrayBuffer()).equals(RAW));
});

test('loader: raw wasm arriving in tiny chunks is still recognised', async () => {
  const chunks = [...RAW.subarray(0, 8)].map((b) => Uint8Array.of(b));
  const body = new ReadableStream({ start(c) { chunks.forEach((x) => c.enqueue(x)); c.enqueue(new Uint8Array(RAW.subarray(8))); c.close(); } });
  const res = await wasmResponse('./x.wasm.gz', { ...quiet, fetch: async () => new Response(body) });
  assert.ok(Buffer.from(await res.arrayBuffer()).equals(RAW));
});

test('loader: a body that is neither gzip nor wasm gives a clear error', async () => {
  await assert.rejects(wasmResponse('./x.wasm.gz', { ...quiet, fetch: respOf(Buffer.from('<html>oops</html>')) }), /neither gzip nor WebAssembly/);
});

test('package refuses outDir equal to, inside, or an ancestor of distDir, and leaves the input alone', async () => {
  const dist = fixture();
  for (const out of [dist, path.join(dist, 'sub'), path.dirname(dist)]) {
    await assert.rejects(packageDist(dist, out), /overlap|inside|ancestor|same/i, out);
  }
  assert.ok(fs.existsSync(path.join(dist, WASM)), 'dist intact');
  assert.ok(fs.existsSync(path.join(dist, 'index.html')));
});

test('package refuses a non-empty outDir without the marker, accepts one a previous run wrote', async () => {
  const dist = fixture(), out = tmp();
  fs.writeFileSync(path.join(out, 'precious.txt'), 'keep');
  await assert.rejects(packageDist(dist, out), /not empty|marker/i);
  assert.equal(fs.readFileSync(path.join(out, 'precious.txt'), 'utf8'), 'keep');
  const fresh = tmp();
  await packageDist(dist, fresh);
  await packageDist(dist, fresh); // second run over its own output is fine
});

test('package removes outDir when the size check fails', async () => {
  const dist = fixture({ extra: { 'big.bin': crypto.randomBytes(LIMIT_BYTES + 1) } });
  const out = path.join(tmp(), 'out');
  await assert.rejects(packageDist(dist, out), /big\.bin/);
  assert.ok(!fs.existsSync(out));
});
