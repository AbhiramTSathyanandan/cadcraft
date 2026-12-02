// Browser loader for the packaged web build: the wasm ships gzip-compressed (Cloudflare Pages
// rejects files over 25 MiB), so fetch it, inflate it in the page and hand wasm-bindgen a
// `Response` with the wasm MIME type so streaming compilation still works.
// Used by the rewritten index.html:
//   try { wasm = await init({ module_or_path: wasmResponse('./<name>_bg.wasm.gz') }); }
//   catch (e) { reportFailure(e); throw e; }
// The same page runs bare and framed (`?host=parent` inside embed.html), so failures are shown
// as plain text and, when framed, posted to the parent as `cadcraft:failed`.

const reported = new WeakSet();

const envOf = (env, key, fallback) => (Object.prototype.hasOwnProperty.call(env, key) ? env[key] : fallback());

/**
 * Show `err` in the page and, when framed with `?host=parent`, tell the parent. Reports each
 * error object once, so a failure seen by both wasmResponse and the caller is not posted twice.
 */
export function reportFailure(err, env = {}) {
  if (err && typeof err === 'object') {
    if (reported.has(err)) return;
    reported.add(err);
  }
  const doc = envOf(env, 'document', () => globalThis.document);
  const parent = envOf(env, 'parent', () => (globalThis.parent !== globalThis ? globalThis.parent : undefined));
  const search = envOf(env, 'search', () => globalThis.location?.search ?? '');
  const origin = envOf(env, 'origin', () => globalThis.location?.origin);
  const message = String(err?.message ?? err);
  const target = doc?.getElementById('cadcraft_loading') ?? doc?.body;
  if (target) target.textContent = message;
  if (parent && new URLSearchParams(search).get('host') === 'parent') {
    // Same-origin parent (the embed relay), as in apps/cadcraft-web/src/host.rs.
    parent.postMessage({ type: 'cadcraft:failed', error: message }, origin);
  }
}

/** Read chunks until at least `n` bytes are buffered (or the stream ends). */
async function peek(reader, n) {
  const chunks = [];
  let len = 0;
  while (len < n) {
    const { done, value } = await reader.read();
    if (done) break;
    chunks.push(value);
    len += value.length;
  }
  const head = new Uint8Array(len);
  let at = 0;
  for (const c of chunks) {
    head.set(c, at);
    at += c.length;
  }
  return head;
}

/** The stream `head` followed by whatever `reader` still has. */
function replay(head, reader) {
  let sent = false;
  return new ReadableStream({
    async pull(controller) {
      if (!sent) {
        sent = true;
        if (head.length) return controller.enqueue(head);
      }
      const { done, value } = await reader.read();
      if (done) controller.close();
      else controller.enqueue(value);
    },
    cancel: (reason) => reader.cancel(reason),
  });
}

/**
 * @param {string} url the `.wasm.gz` URL
 * @param {object} [env] test seams; defaults are the browser globals
 * @returns {Promise<Response>} rejects (after reporting) when the module cannot be fetched or
 *   is not gzip/wasm. Corrupt gzip is only detectable while the body is consumed, so the caller
 *   must also `reportFailure` if `init` rejects.
 */
export async function wasmResponse(url, env = {}) {
  try {
    const doFetch = envOf(env, 'fetch', () => globalThis.fetch.bind(globalThis));
    const Decompress = envOf(env, 'DecompressionStream', () => globalThis.DecompressionStream);
    const res = await doFetch(url);
    if (!res.ok || !res.body) throw new Error(`Could not download ${url} (HTTP ${res.status})`);
    const reader = res.body.getReader();
    const head = await peek(reader, 4);
    let body = replay(head, reader);
    if (head[0] === 0x1f && head[1] === 0x8b) {
      if (!Decompress) throw new Error('This browser does not support DecompressionStream; please update it to open Craneye CAD.');
      body = body.pipeThrough(new Decompress('gzip'));
    } else if (!(head[0] === 0x00 && head[1] === 0x61 && head[2] === 0x73 && head[3] === 0x6d)) {
      // A host that sent Content-Encoding: gzip has already inflated the file, which is the
      // raw-wasm case above; anything else is an error page or a wrong file.
      throw new Error(`${url} is neither gzip nor WebAssembly (got an unexpected response)`);
    }
    return new Response(body, { status: 200, headers: { 'content-type': 'application/wasm' } });
  } catch (err) {
    reportFailure(err, env);
    throw err;
  }
}
