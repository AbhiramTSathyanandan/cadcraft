// Browser loader for the packaged web build: the wasm ships gzip-compressed (Cloudflare Pages
// rejects files over 25 MiB), so fetch it, inflate it in the page and hand wasm-bindgen a
// `Response` with the wasm MIME type so streaming compilation still works.
// Used by the rewritten index.html: `init({ module_or_path: wasmResponse('./<name>_bg.wasm.gz') })`.
// The same page runs bare and framed (`?host=parent` inside embed.html), so failures are shown
// as plain text and, when framed, posted to the parent as `cadcraft:failed`.

/**
 * @param {string} url the `.wasm.gz` URL
 * @param {object} [env] test seams; defaults are the browser globals
 * @returns {Promise<Response>} rejects (after reporting) when the module cannot be loaded
 */
export async function wasmResponse(url, env = {}) {
  const has = (k) => Object.prototype.hasOwnProperty.call(env, k);
  const doFetch = has('fetch') ? env.fetch : globalThis.fetch.bind(globalThis);
  const Decompress = has('DecompressionStream') ? env.DecompressionStream : globalThis.DecompressionStream;
  const doc = has('document') ? env.document : globalThis.document;
  const parent = has('parent') ? env.parent : globalThis.parent !== globalThis ? globalThis.parent : undefined;
  const search = has('search') ? env.search : globalThis.location?.search ?? '';
  const origin = has('origin') ? env.origin : globalThis.location?.origin;
  try {
    if (!Decompress) throw new Error('This browser does not support DecompressionStream; please update it to open Craneye CAD.');
    const res = await doFetch(url);
    if (!res.ok || !res.body) throw new Error(`Could not download ${url} (HTTP ${res.status})`);
    return new Response(res.body.pipeThrough(new Decompress('gzip')), {
      status: 200,
      headers: { 'content-type': 'application/wasm' },
    });
  } catch (err) {
    const message = String(err?.message ?? err);
    const label = doc?.getElementById('cadcraft_loading');
    if (label) label.textContent = message;
    if (parent && new URLSearchParams(search).get('host') === 'parent') {
      // Same-origin parent (the embed relay), as in apps/cadcraft-web/src/host.rs.
      parent.postMessage({ type: 'cadcraft:failed', error: message }, origin);
    }
    throw err;
  }
}
