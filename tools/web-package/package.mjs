#!/usr/bin/env node
// Package a trunk web build for a static host with a 25 MiB per-file limit:
//   node tools/web-package/package.mjs <trunk-dist-dir> <out-dir>
// Replaces `*_bg.wasm` with a gzip copy that loader.js inflates in the browser, rewrites
// index.html to start through the loader, and adds the embed relay and a `_headers` file.
import fs from 'node:fs/promises';
import path from 'node:path';
import zlib from 'node:zlib';
import { promisify } from 'node:util';
import { fileURLToPath } from 'node:url';

const gzip = promisify(zlib.gzip);
const HERE = path.dirname(fileURLToPath(import.meta.url));
export const LIMIT_BYTES = 26_214_400;

// Trunk's inline module script. Group 1 = generated js, group 2 = the init call's wasm URL.
const INIT_RE =
  /^import init, \* as bindings from '\.\/([^']+\.js)';\nconst wasm = await init\(\{ module_or_path: '\.\/([^']+_bg\.wasm)' \}\);$/m;
const MARKER = '.craneye-web-package';

/** Rewrite trunk's index.html so the module is fetched as `.wasm.gz` through loader.js. */
export function rewriteIndexHtml(html, names) {
  const m = INIT_RE.exec(html);
  if (!m) throw new Error('index.html: could not find trunk\'s `init({ module_or_path: ... })` script');
  if (m[1] !== names.js) throw new Error(`index.html imports ${m[1]} but the dist has ${names.js}`);
  const wasm = m[2];
  if (names.wasmGz !== wasm + '.gz') throw new Error(`index.html loads ${wasm} but the dist has ${names.wasmGz}`);
  let out = html.replace(
    INIT_RE,
    `import { wasmResponse, reportFailure } from './loader.js';\n` +
      `import init, * as bindings from './${names.js}';\n` +
      // A corrupt gzip or a compile error rejects init after wasmResponse has returned.
      `let wasm;\n` +
      `try { wasm = await init({ module_or_path: wasmResponse('./${names.wasmGz}') }); }\n` +
      `catch (e) { reportFailure(e); throw e; }`,
  );
  // The raw wasm no longer exists: drop its preload (and with it the integrity hash of the old bytes).
  const preload = new RegExp(`<link rel="preload"[^>]*href="\\./${wasm.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"[^>]*>`);
  if (!preload.test(out)) throw new Error('index.html: expected a <link rel="preload"> for the wasm');
  return out.replace(preload, '');
}

async function walk(dir, base = dir) {
  const out = [];
  for (const e of await fs.readdir(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) out.push(...(await walk(p, base)));
    else out.push({ path: path.relative(base, p).split(path.sep).join('/'), bytes: (await fs.stat(p)).size });
  }
  return out.sort((a, b) => a.path.localeCompare(b.path));
}

export async function packageDist(distDir, outDir) {
  const top = (await fs.readdir(distDir)).sort();
  const wasms = top.filter((f) => f.endsWith('_bg.wasm'));
  const jss = top.filter((f) => /^[^/]+\.js$/.test(f) && !f.endsWith('_bg.js'));
  if (wasms.length !== 1) throw new Error(`${distDir}: expected exactly one *_bg.wasm, found ${wasms.length}`);
  if (jss.length !== 1) throw new Error(`${distDir}: expected exactly one init script (*.js), found ${jss.length}`);
  if (!top.includes('index.html')) throw new Error(`${distDir}: no index.html`);
  const [wasm] = wasms;
  const [js] = jss;

  const dist = path.resolve(distDir);
  const out = path.resolve(outDir);
  const inside = (a, b) => a === b || a.startsWith(b + path.sep);
  if (inside(out, dist) || inside(dist, out)) {
    throw new Error(`out dir ${out} overlaps the dist dir ${dist} (same, inside or an ancestor); choose a separate directory`);
  }
  const existing = await fs.readdir(out).catch(() => null);
  if (existing && existing.length && !existing.includes(MARKER)) {
    throw new Error(`out dir ${out} is not empty and has no ${MARKER} marker from a previous run; refusing to delete it`);
  }
  await fs.rm(outDir, { recursive: true, force: true });
  try {
    return await build();
  } catch (err) {
    await fs.rm(outDir, { recursive: true, force: true });
    throw err;
  }

  async function build() {
  await fs.cp(distDir, outDir, { recursive: true });
  const gz = await gzip(await fs.readFile(path.join(distDir, wasm)), { level: 9 });
  await fs.rm(path.join(outDir, wasm));
  await fs.writeFile(path.join(outDir, wasm + '.gz'), gz);

  const html = await fs.readFile(path.join(distDir, 'index.html'), 'utf8');
  await fs.writeFile(path.join(outDir, 'index.html'), rewriteIndexHtml(html, { js, wasmGz: wasm + '.gz' }));

  await fs.writeFile(path.join(outDir, MARKER), 'written by tools/web-package/package.mjs; safe to replace\n');
  await fs.copyFile(path.join(HERE, 'loader.js'), path.join(outDir, 'loader.js'));
  await fs.copyFile(path.join(HERE, '_headers'), path.join(outDir, '_headers'));
  for (const f of ['embed.html', 'embed.js']) await fs.copyFile(path.join(HERE, '..', 'web-embed', f), path.join(outDir, f));

  const files = (await walk(outDir)).filter((f) => f.path !== MARKER);
  const over = files.filter((f) => f.bytes > LIMIT_BYTES);
  if (over.length) {
    throw new Error(
      over.map((f) => `${f.path} is ${f.bytes.toLocaleString('en-US')} bytes, over the ${LIMIT_BYTES.toLocaleString('en-US')} byte per-file limit`).join('\n'),
    );
  }
  return { files };
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [dist, out] = process.argv.slice(2);
  if (!dist || !out) {
    console.error('usage: node tools/web-package/package.mjs <trunk-dist-dir> <out-dir>');
    process.exit(2);
  }
  try {
    const { files } = await packageDist(dist, out);
    for (const f of files) if (f.bytes > 1024 * 1024) console.log(`${(f.bytes / 1048576).toFixed(2)} MiB  ${f.bytes.toLocaleString('en-US')}  ${f.path}`);
    console.log(`packaged ${files.length} files into ${out}`);
  } catch (err) {
    console.error(`error: ${err.message}`);
    process.exit(1);
  }
}
