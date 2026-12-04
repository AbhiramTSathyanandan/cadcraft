#!/usr/bin/env node
// Smoke test of the packaged web build, the way the Craneye ERP uses it.
//
//   node tools/web-smoke/smoke.mjs <packaged-dir>
//
// <packaged-dir> is the output of `node tools/web-package/package.mjs <trunk-dist> <out>`.
// The script serves it as the "lab" origin, serves a tiny parent page on an origin that
// tools/web-embed/embed.js allow-lists, starts headless Chrome and drives it over the Chrome
// DevTools Protocol. It sends the same messages and commands the ERP sends (packages/cad-lab:
// CadLabEditor.tsx and cad-lab-client.ts) and prints one PASS/FAIL line per check. Exit code 0
// only if every check passed. No npm dependencies (Node 22: fetch, WebSocket, node:http).
// The control-socket check starts tools/web-control-relay/relay.mjs, which needs `ws`
// (`npm ci` in that folder; done here when it is missing).

import http from "node:http";
import net from "node:net";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../..");
const CHROME = process.env.CHROME_BIN || "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const FIXTURE = path.join(HERE, "fixtures", "sheet.dxf");
const require = createRequire(import.meta.url);
const embedJs = require(path.join(ROOT, "tools/web-embed/embed.js"));

const labDir = process.argv[2] && path.resolve(process.argv[2]);
if (!labDir || !fs.existsSync(path.join(labDir, "embed.html"))) {
  console.error("usage: node tools/web-smoke/smoke.mjs <packaged-dir>   (a directory made by tools/web-package/package.mjs)");
  process.exit(2);
}

const cleanups = [];
const results = [];
let startedAt = Date.now();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const log = (m) => console.log(`[${((Date.now() - startedAt) / 1000).toFixed(1)}s] ${m}`);

async function check(name, fn) {
  try {
    const detail = await fn();
    results.push({ name, ok: true });
    console.log(`PASS ${name}${detail ? ` - ${detail}` : ""}`);
  } catch (e) {
    results.push({ name, ok: false });
    console.log(`FAIL ${name} - ${e && e.message ? e.message : e}`);
  }
}
function assert(cond, msg) {
  if (!cond) throw new Error(msg);
}

// ---------- servers ----------

function freePort(host = "127.0.0.1") {
  return new Promise((resolve, reject) => {
    const s = net.createServer();
    s.once("error", reject);
    s.listen(0, host, () => {
      const { port } = s.address();
      s.close(() => resolve(port));
    });
  });
}

// Whether anything already answers on `localhost:port`, on either address family: a dev server on
// [::]:3000 does not stop us binding 127.0.0.1:3000, but the browser would reach the other one.
function inUse(port) {
  const probe = (host) => new Promise((resolve) => {
    const c = net.connect(port, host);
    c.once("connect", () => { c.destroy(); resolve(true); });
    c.once("error", () => resolve(false));
  });
  return Promise.all([probe("127.0.0.1"), probe("::1")]).then((r) => r.some(Boolean));
}

function listen(server, port, host) {
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, host, () => resolve(server.address().port));
  });
}

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".json": "application/json", ".gz": "application/octet-stream", ".css": "text/css" };

// What a static host does for the packaged folder: files as they are (no Content-Encoding on
// .wasm.gz, as _headers asks), and `/embed` answering with embed.html like Cloudflare Pages does.
function labServer() {
  return http.createServer((req, res) => {
    let p = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (p === "/") p = "/index.html";
    if (p === "/embed") p = "/embed.html";
    const file = path.join(labDir, path.normalize(p));
    if (!file.startsWith(labDir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      res.writeHead(404).end("not found");
      return;
    }
    res.writeHead(200, { "content-type": TYPES[path.extname(file)] || "application/octet-stream", "cache-control": "no-store" });
    fs.createReadStream(file).pipe(res);
  });
}

// The page the ERP would be: frames <lab>/embed?parent=<its own origin> and keeps what comes back.
const PARENT_PAGE = (labOrigin, parentOrigin, extraQuery) => `<!doctype html><meta charset="utf-8"><title>parent</title>
<iframe id="lab" style="width:1000px;height:700px;border:0" src="${labOrigin}/embed?parent=${encodeURIComponent(parentOrigin)}${extraQuery}"></iframe>
<script>
const LAB = ${JSON.stringify(labOrigin)};
const msgs = [];
let nextId = 1;
window.__msgs = msgs;
addEventListener('message', (ev) => {
  const d = ev.data;
  msgs.push({ at: Date.now(), origin: ev.origin, fromLab: ev.source === document.getElementById('lab').contentWindow, data: d });
});
const lab = () => document.getElementById('lab').contentWindow;
const until = async (pred, ms, what) => {
  const end = Date.now() + ms;
  for (;;) {
    const v = pred();
    if (v) return v;
    if (Date.now() > end) throw new Error('timed out after ' + ms + ' ms waiting for ' + what);
    await new Promise((r) => setTimeout(r, 25));
  }
};
// First message of this type not yet taken; its data (bytes become a plain array of numbers).
window.__take = async (type, ms) => {
  const m = await until(() => msgs.find((x) => !x.taken && x.data && x.data.type === type), ms, type);
  m.taken = true;
  const d = Object.assign({}, m.data);
  if (d.bytes) d.bytes = { ctor: d.bytes.constructor.name, byteLength: d.bytes.byteLength, head: Array.from(new Uint8Array(d.bytes.buffer || d.bytes).slice(0, 8)), b64: (() => { const u = new Uint8Array(d.bytes.buffer || d.bytes); let s = ''; for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode.apply(null, u.subarray(i, i + 0x8000)); return btoa(s); })() };
  return { origin: m.origin, fromLab: m.fromLab, data: d };
};
window.__count = (type) => msgs.filter((x) => x.data && x.data.type === type).length;
window.__all = () => msgs.map((m) => (m.data && m.data.type) || typeof m.data);
// Exactly what the ERP's CadLabClient does: post {type:'cadcraft:command', line}, wait for the
// command-reply whose line carries the id.
window.__cmd = async (method, params, ms) => {
  const id = nextId++;
  lab().postMessage({ type: 'cadcraft:command', line: JSON.stringify({ id, method, params }) }, LAB);
  const m = await until(() => msgs.find((x) => !x.taken && x.data && x.data.type === 'cadcraft:command-reply' && JSON.parse(x.data.line).id === id), ms || 30000, method + ' reply #' + id);
  m.taken = true;
  return JSON.parse(m.data.line);
};
// The ERP sends the drawing as a Uint8Array from TextEncoder.
window.__open = (name, text) => lab().postMessage({ type: 'cadcraft:open', name, bytes: new TextEncoder().encode(text) }, LAB);
window.__rawCommand = (line) => lab().postMessage({ type: 'cadcraft:command', line }, LAB);
// What the ERP's relay bridge does for a coding agent (Task 15): state, then a request whose
// agent-reply carries the id.
window.__agentState = (connected, allowed) => lab().postMessage({ type: 'cadcraft:agent-state', connected, allowed }, LAB);
window.__agent = async (method, params, ms) => {
  const id = 'smoke-' + nextId++;
  lab().postMessage({ type: 'cadcraft:agent-request', id, method, params }, LAB);
  const m = await until(() => msgs.find((x) => !x.taken && x.data && x.data.type === 'cadcraft:agent-reply' && x.data.id === id), ms || 30000, method + ' agent reply ' + id);
  m.taken = true;
  return m.data;
};
window.__probe = async () => {
  const before = msgs.filter((x) => x.data && x.data.type === 'cadcraft:agent-supported').length;
  lab().postMessage({ type: 'cadcraft:agent-probe' }, LAB);
  await until(() => msgs.filter((x) => x.data && x.data.type === 'cadcraft:agent-supported').length > before, 10000, 'agent-supported');
  return msgs.filter((x) => x.data && x.data.type === 'cadcraft:agent-supported').at(-1).data;
};
</script>`;

function parentServer(labOrigin, ownOrigin, extraQuery = "") {
  return http.createServer((req, res) => {
    res.writeHead(200, { "content-type": "text/html", "cache-control": "no-store" });
    res.end(PARENT_PAGE(labOrigin, ownOrigin, extraQuery));
  });
}

// ---------- Chrome over CDP ----------

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.events = [];
    this.opened = new Promise((res, rej) => {
      this.ws.onopen = res;
      this.ws.onerror = () => rej(new Error("DevTools socket error"));
    });
    this.ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data);
      if (m.id && this.pending.has(m.id)) {
        const { res, rej } = this.pending.get(m.id);
        this.pending.delete(m.id);
        m.error ? rej(new Error(`${m.error.message}`)) : res(m.result);
      } else if (m.method) this.events.push(m);
    };
  }
  send(method, params = {}, sessionId) {
    const id = this.nextId++;
    return new Promise((res, rej) => {
      this.pending.set(id, { res, rej });
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  }
  // Evaluate `expression` in a page, awaiting its promise; the value comes back by value.
  async eval(sessionId, expression, awaitPromise = true) {
    const r = await this.send("Runtime.evaluate", { expression, awaitPromise, returnByValue: true }, sessionId);
    if (r.exceptionDetails) {
      const d = r.exceptionDetails;
      throw new Error((d.exception && (d.exception.description || d.exception.value)) || d.text);
    }
    return r.result.value;
  }
  consoleLines(sessionId) {
    return this.events
      .filter((e) => e.sessionId === sessionId && (e.method === "Runtime.consoleAPICalled" || e.method === "Runtime.exceptionThrown" || e.method === "Log.entryAdded"))
      .map((e) => {
        if (e.method === "Runtime.consoleAPICalled") return `console.${e.params.type}: ${e.params.args.map((a) => a.value ?? a.description ?? "").join(" ")}`;
        if (e.method === "Log.entryAdded") return `log.${e.params.entry.level}: ${e.params.entry.text} ${e.params.entry.url || ""}`;
        return `exception: ${e.params.exceptionDetails.text} ${(e.params.exceptionDetails.exception || {}).description || ""}`;
      });
  }
}

async function startChrome() {
  assert(fs.existsSync(CHROME), `Chrome not found at ${CHROME} (set CHROME_BIN)`);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cadcraft-smoke-chrome-"));
  const port = await freePort();
  const args = [
    "--headless=new",
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${dir}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=1280,900",
    // WebGL without a GPU, as the headless run of the packaging task did.
    "--enable-unsafe-swiftshader",
    "--use-angle=swiftshader",
    "--ignore-gpu-blocklist",
    // The app's frame loop is requestAnimationFrame; keep every tab counted as visible.
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "about:blank",
  ];
  const child = spawn(CHROME, args, { stdio: "ignore" });
  cleanups.push(() => {
    try { child.kill("SIGKILL"); } catch {}
    fs.rmSync(dir, { recursive: true, force: true });
  });
  let version;
  for (let i = 0; i < 100; i++) {
    try {
      version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
      break;
    } catch {
      await sleep(100);
    }
  }
  assert(version, "Chrome did not open its DevTools port");
  const cdp = new Cdp(version.webSocketDebuggerUrl);
  await cdp.opened;
  log(`Chrome ${version.Browser}`);
  return cdp;
}

async function openTab(cdp, url) {
  const { targetId } = await cdp.send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await cdp.send("Target.attachToTarget", { targetId, flatten: true });
  await cdp.send("Runtime.enable", {}, sessionId);
  await cdp.send("Log.enable", {}, sessionId);
  await cdp.send("Page.enable", {}, sessionId);
  await cdp.send("Page.navigate", { url }, sessionId);
  for (let i = 0; i < 100; i++) {
    const r = await cdp.send("Runtime.evaluate", { expression: "document.readyState === 'complete' && location.href !== 'about:blank'", returnByValue: true }, sessionId).catch(() => null);
    if (r && r.result && r.result.value === true) break;
    await sleep(100);
  }
  return { targetId, sessionId };
}

// ---------- the run ----------

const b64ToText = (b64) => Buffer.from(b64, "base64").toString("utf8");

async function main() {
  const labPort = await freePort();
  const labOrigin = `http://localhost:${labPort}`;
  const lab = labServer();
  await listen(lab, labPort, "127.0.0.1");
  cleanups.push(() => lab.close());

  // A parent origin the embed allows: the ERP dev server's own, or the next one on its list.
  const candidates = ["http://localhost:3000", "http://localhost:3002", "http://localhost:3005"];
  let parentOrigin = null;
  let parent = null;
  for (const o of candidates) {
    assert(embedJs.allowed(o), `${o} is not on embed.js's allow-list any more`);
    if (await inUse(Number(new URL(o).port))) {
      log(`${o} is busy`);
      continue;
    }
    const s = parentServer(labOrigin, o);
    try {
      await listen(s, Number(new URL(o).port), "127.0.0.1");
      parent = s;
      parentOrigin = o;
      break;
    } catch (e) {
      if (e.code !== "EADDRINUSE") throw e;
      log(`${o} is busy`);
    }
  }
  assert(parent, "no allow-listed parent port (3000, 3002, 3005) is free");
  cleanups.push(() => parent.close());
  log(`lab ${labOrigin}  parent ${parentOrigin}  packaged ${labDir}`);

  // The control relay (real node binary, ground rules).
  const relayDir = path.join(ROOT, "tools/web-control-relay");
  if (!fs.existsSync(path.join(relayDir, "node_modules/ws"))) {
    log("installing the relay's one dependency (npm ci in tools/web-control-relay)");
    const r = spawnSync("npm", ["ci", "--omit=dev"], { cwd: relayDir, encoding: "utf8" });
    assert(r.status === 0, `npm ci failed: ${r.stderr}`);
  }
  const tcpPort = await freePort();
  const wsPort = await freePort();
  const relay = spawn(process.execPath, [path.join(relayDir, "relay.mjs"), "--tcp", String(tcpPort), "--ws", String(wsPort)], { stdio: "ignore" });
  cleanups.push(() => { try { relay.kill("SIGKILL"); } catch {} });

  const cdp = await startChrome();
  const tab = await openTab(cdp, `${parentOrigin}/`);
  const S = tab.sessionId;
  const ev = (expr, wait = true) => cdp.eval(S, expr, wait);
  startedAt = Date.now();

  let ready = false;
  await check("embed-ready arrives", async () => {
    const m = await ev(`__take('cadcraft:embed-ready', 60000)`);
    assert(m.fromLab && m.origin === labOrigin, `came from ${m.origin}, fromLab=${m.fromLab}`);
    return `from ${m.origin}`;
  });

  await check("cadcraft:ready arrives", async () => {
    try {
      const m = await ev(`__take('cadcraft:ready', 150000)`);
      ready = true;
      return m.data.version ? `version ${m.data.version}` : "no version field";
    } catch (e) {
      const all = await ev("__all()");
      throw new Error(`${e.message}; parent saw ${JSON.stringify(all)}; page console: ${cdp.consoleLines(S).slice(-8).join(" | ")}`);
    }
  });

  if (!ready) {
    console.log("SKIP every remaining check on this page: the editor never said ready");
  } else {
    // ---- the checks that use the editor ----
    let openedHandles = [];
    await check("engine.commands lists circle with its parameter doc", async () => {
      const r = await ev(`__cmd('engine.commands', {})`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const list = r.result && (r.result.commands || r.result);
      assert(Array.isArray(list), `result is not a list: ${JSON.stringify(r).slice(0, 200)}`);
      // Feeds tools/command-reference/generate.py with the live catalogue.
      if (process.env.SMOKE_DUMP_COMMANDS) fs.writeFileSync(process.env.SMOKE_DUMP_COMMANDS, JSON.stringify(list));
      const c = list.find((x) => x.id === "circle");
      assert(c, "no circle command");
      return `${list.length} commands; circle params: ${c.params}`;
    });

    await check("cadcraft:open accepts the DXF and drawing.inspect reports its entities", async () => {
      const text = fs.readFileSync(FIXTURE, "utf8");
      await ev(`__open('sheet.dxf', ${JSON.stringify(text)}); true`, false);
      // No ack message exists for open: poll the editor until the drawing has landed.
      let info = null;
      for (let i = 0; i < 200; i++) {
        const r = await ev(`__cmd('drawing.inspect', {entities: true, limit: 50})`);
        assert(r.ok === true, JSON.stringify(r).slice(0, 300));
        info = r.result;
        if ((info.entities && info.entities.length) >= 5) break;
        await sleep(150);
      }
      const ents = info.entities || [];
      const types = ents.map((e) => e.type).sort().join(",");
      assert(ents.length === 5, `expected 5 entities, got ${ents.length}: ${JSON.stringify(info).slice(0, 400)}`);
      assert(ents.filter((e) => /line/i.test(e.type)).length === 3, `types ${types}`);
      assert(ents.filter((e) => /^text$/i.test(e.type)).length === 2, `types ${types}`);
      const texts = JSON.stringify(ents);
      assert(texts.includes("Radius 18.0 m") && texts.includes("FIXTURE SHEET"), "TEXT contents missing from inspect");
      openedHandles = ents.map((e) => e.handle);
      return `entities: ${types}`;
    });

    await check("texts command reads the TEXT strings", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'texts', params: {}})`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const s = JSON.stringify(r.result);
      assert(s.includes("Radius 18.0 m"), s.slice(0, 300));
    });

    await check("engine.execute circle {center, radius} replies ok:true with the request id", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'circle', params: {center: [9, 6], radius: 3}})`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      assert(typeof r.id === "number", `no numeric id in ${JSON.stringify(r)}`);
      return JSON.stringify(r.result).slice(0, 120);
    });

    await check("circle shows up in the query_entities form the assistant uses", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'entities', params: {type: 'Circle'}})`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      assert(r.result.count === 1, JSON.stringify(r.result).slice(0, 300));
    });

    await check("unknown command comes back as ok:false with the same id (ERP rejects on it)", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'no-such-command', params: {}})`);
      assert(r.ok === false && typeof r.error === "string" && typeof r.id === "number", JSON.stringify(r).slice(0, 300));
      return r.error.slice(0, 100);
    });

    await check("document.bytes {format:'dxf'} (the ERP's save-to-plan) returns DXF containing the circle and the opened entities", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'document.bytes', params: {format: 'dxf'}}, 60000)`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const data = r.result && r.result.data; // the ERP reads (r.result ?? r).data
      assert(typeof data === "string" && data.length > 0, `no data in ${JSON.stringify(r).slice(0, 300)}`);
      const dxf = b64ToText(data);
      assert(/^\s*0\s+SECTION/.test(dxf), `does not start like DXF: ${JSON.stringify(dxf.slice(0, 60))}`);
      assert(/\n\s*CIRCLE\s*\r?\n/.test(dxf), "no CIRCLE entity in the DXF");
      assert(dxf.includes("Radius 18.0 m"), "opened TEXT missing from the DXF");
      assert((dxf.match(/\n\s*LINE\s*\r?\n/g) || []).length === 3, "opened LINEs missing from the DXF");
      return `${dxf.length} bytes of DXF`;
    });

    await check("exportpdf {paper:'A3', landscape, fit} (the ERP's PDF export) returns %PDF bytes as base64 data", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'exportpdf', params: {paper: 'A3', landscape: true, fit: true}}, 90000)`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const data = r.result && r.result.data;
      assert(typeof data === "string" && data.length > 0, `no data in ${JSON.stringify(r).slice(0, 300)}`);
      const head = Buffer.from(data, "base64").subarray(0, 5).toString("latin1");
      assert(head === "%PDF-", `starts with ${JSON.stringify(head)}`);
      return `${Buffer.from(data, "base64").length} bytes`;
    });

    await check("exportpdf {path} delivers a cadcraft:save message whose bytes start with %PDF", async () => {
      const before = await ev(`__count('cadcraft:save')`);
      const r = await ev(`__cmd('engine.execute', {command: 'exportpdf', params: {path: 'sheet.pdf', paper: 'A3', landscape: true, fit: true}}, 90000)`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const m = await ev(`__take('cadcraft:save', 20000)`);
      assert(m.data.name === "sheet.pdf", `name ${m.data.name}`);
      assert(m.data.bytes.ctor === "ArrayBuffer", `bytes arrive as ${m.data.bytes.ctor}, the ERP needs an ArrayBuffer`);
      assert(Buffer.from(m.data.bytes.head).toString("latin1").startsWith("%PDF"), `starts with ${JSON.stringify(Buffer.from(m.data.bytes.head).toString("latin1"))}`);
      assert(before === 0, `${before} cadcraft:save messages arrived before this export asked for one`);
      return `${m.data.name}, ${m.data.bytes.byteLength} bytes`;
    });

    await check("saveas {path} delivers the DXF through cadcraft:save too (File > Save in the editor)", async () => {
      const r = await ev(`__cmd('engine.execute', {command: 'saveas', params: {path: 'plan.dxf'}}, 60000)`);
      assert(r.ok === true, JSON.stringify(r).slice(0, 300));
      const m = await ev(`__take('cadcraft:save', 20000)`);
      assert(m.data.name === "plan.dxf", `name ${m.data.name}`);
      const dxf = b64ToText(m.data.bytes.b64);
      assert(/^\s*0\s+SECTION/.test(dxf) && dxf.includes("CIRCLE"), "not a DXF holding the circle");
      // Keeps a drawing saved by this build, so the next build can be checked against it (SMOKE_OPEN_DXF).
      if (process.env.SMOKE_SAVE_DXF) fs.writeFileSync(process.env.SMOKE_SAVE_DXF, dxf);
      return `${m.data.name}, ${m.data.bytes.byteLength} bytes`;
    });


    // Every control method the ERP's drawing assistant maps its tools to (cad-assist.ts toolToControl).
    await check("the assistant's tool mappings (cmdline.input/script/key, engine.commands {filter}, drawing.inspect, zoom e) all answer ok:true", async () => {
      const calls = [
        ["cmdline.input", { text: "line 0,0 @5,0" }],
        ["cmdline.key", { key: "escape" }],
        ["cmdline.script", { text: "zoom e" }],
        ["cmdline.input", { text: "zoom e" }],
        ["cmdline.input", { text: "u" }], // the reference tells the assistant to undo with `u`
        ["engine.commands", { filter: "circle" }],
        ["drawing.inspect", { entities: false }],
      ];
      for (const [method, params] of calls) {
        const r = await ev(`__cmd(${JSON.stringify(method)}, ${JSON.stringify(params)})`);
        assert(r.ok === true, `${method} ${JSON.stringify(params)} -> ${JSON.stringify(r).slice(0, 300)}`);
        if (method === "engine.commands") {
          const list = r.result && (r.result.commands || r.result);
          // FINDING: `engine.commands` has no `filter` param (only the MCP tool filters, client side),
          // so the ERP's list_commands tool (cad-assist.ts:70, `{filter}`) gets the whole catalogue back.
          // This asserts that current behaviour. ERP-side change: stop sending `filter`, or filter the
          // reply by id/label/alias in toolToControl's caller.
          assert(Array.isArray(list) && list.length > 100, `expected the full catalogue, got ${Array.isArray(list) ? list.length : typeof list}`);
        }
        if (method === "cmdline.input") assert(!r.result.error, `${params.text}: ${r.result.error}`);
      }
      return `${calls.length} calls`;
    });

    // The recipes in docs/assistant-reference-head.md, run for real: find by layer, recolour, move, scale, note, erase.
    await check("assistant recipes work: entities by layer, properties.set colour, move delta, scale, text, erase", async () => {
      const x = async (command, params) => {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })})`);
        assert(r.ok === true, `${command} ${JSON.stringify(params)} -> ${JSON.stringify(r).slice(0, 300)}`);
        return r.result;
      };
      const g = await x("entities", { layer: "GROUND" });
      assert(g.count === 2 && g.entities.length === 2, `GROUND: ${JSON.stringify(g).slice(0, 200)}`);
      const handles = g.entities.map((e) => e.handle);
      for (const color of ["magenta", "128,0,128", 30]) await x("properties.set", { handles, color });
      await x("move", { handles, delta: [2, 0] });
      await x("scale", { handles, base: [0, 0], factor: 0.5 });
      const t = await x("text", { at: [5, 5], text: "4-leg sling", height: 0.4 });
      assert(t.handle, `text returned ${JSON.stringify(t)}`);
      await x("properties.set", { handles: [t.handle], layer: "TEXT" });
      await x("layer.new", { name: "NOTES", color: "red" });
      await x("erase", { handles: [t.handle] });
      const after = await x("entities", { type: "Text" });
      assert(after.count === 2, `expected the 2 fixture texts, ${after.count}`);
      return "ok";
    });

    await check("cadcraft:dirty was reported after the edits", async () => {
      const n = await ev(`__count('cadcraft:dirty')`);
      assert(n > 0, "no cadcraft:dirty message at all");
      return `${n} message(s)`;
    });

    // Lift objects (Phase 2): place a crane, re-pose it, and keep it adjustable through a DXF save and reopen.
    await check("lift.place, lift.set and lift.inspect pose a crane, and it stays adjustable after a DXF save and reopen", async () => {
      const x = async (command, params) => {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
        assert(r.ok === true, `${command} ${JSON.stringify(params)} -> ${JSON.stringify(r).slice(0, 300)}`);
        return r.result;
      };
      // The tool-set buttons run lift.place.<kind>; their JSON form must place the same objects.
      for (const tool of ["lift.place.crawler_lattice", "lift.place.load.box", "lift.place.site.ground_line"]) {
        const t = await x(tool, { at: [120, 0] });
        assert(t && t.handle, `${tool} returned ${JSON.stringify(t)}`);
      }
      const placed = await x("lift.place", { type: "all_terrain", view: "elevation", at: [60, 0] });
      const handle = placed && placed.handle;
      assert(handle, `lift.place returned ${JSON.stringify(placed)}`);
      const before = await x("lift.inspect", { handle });
      const boomAngle = (p) => JSON.stringify(p).match(/"angleDeg":\s*(-?[\d.]+)/);
      const a0 = boomAngle(before.params);
      assert(a0, `no boom angle in ${JSON.stringify(before.params).slice(0, 300)}`);
      const target = Number(a0[1]) > 50 ? 35 : 65;
      await x("lift.set", { handle, params: { boom: { angleDeg: target } } });
      const after = await x("lift.inspect", { handle });
      assert(Number(boomAngle(after.params)[1]) === target, `boom angle is ${boomAngle(after.params)[1]}, asked ${target}`);
      assert(JSON.stringify(after.anchors) !== JSON.stringify(before.anchors), "the anchors did not move, so the crane was not redrawn");
      const saved = await x("document.bytes", { format: "dxf" });
      const dxf = b64ToText(saved.data);
      assert(dxf.includes("LIFT"), "the saved DXF carries no LIFT parameters");
      if (process.env.SMOKE_SAVE_LIFT_DXF) fs.writeFileSync(process.env.SMOKE_SAVE_LIFT_DXF, dxf);
      // Pose it again without saving, so only the reopened file can bring the saved angle back.
      const unsaved = target === 35 ? 50 : 20;
      await x("lift.set", { handle, params: { boom: { angleDeg: unsaved } } });
      await ev(`__open('lift.dxf', ${JSON.stringify(dxf)}); true`, false);
      let reopened = null;
      for (let i = 0; i < 200 && !reopened; i++) {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "lift.inspect", params: { handle } })})`);
        if (r.ok === true && Number((boomAngle(r.result.params) || [])[1]) === target) reopened = r.result;
        else await sleep(150);
      }
      assert(reopened, `after reopening the saved DXF, lift.inspect does not report the saved ${target}° crane`);
      return `handle ${handle}: boom ${a0[1]}° → ${target}°, kept through DXF`;
    });

    // Loads (Phase 5): the typed weight label is drawn as TEXT, escaped so it reads exactly as typed.
    await check("a load keeps its typed weight label verbatim through a DXF save and reopen", async () => {
      const x = async (command, params) => {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
        assert(r.ok === true, `${command} ${JSON.stringify(params)} -> ${JSON.stringify(r).slice(0, 300)}`);
        return r.result;
      };
      const label = "12.5 t (approx.) %%c 100%";
      // What a TEXT value must hold to read back as `label`: every % as %%%, every \ as %%092.
      const escaped = label.replace(/[%\\]/g, (c) => (c === "%" ? "%%%" : "%%092"));
      const placed = await x("lift.place.load.box", { at: [300, 0], params: { label } });
      const handle = placed && placed.handle;
      assert(handle, `lift.place.load.box returned ${JSON.stringify(placed)}`);
      const saved = await x("document.bytes", { format: "dxf" });
      const dxf = b64ToText(saved.data);
      const lines = dxf.split(/\r?\n/);
      const textValue = lines.findIndex((l, i) => l === escaped && /^\s*1\s*$/.test(lines[i - 1] || ""));
      assert(textValue > 0, `the DXF holds no TEXT value ${JSON.stringify(escaped)} (the label is not drawn, or not escaped)`);
      await ev(`__open('labels.dxf', ${JSON.stringify(dxf)}); true`, false);
      let seen = null;
      for (let i = 0; i < 200 && seen === null; i++) {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "lift.inspect", params: { handle } })})`);
        if (r.ok === true && r.result && r.result.params) seen = r.result.params.label;
        else await sleep(150);
      }
      assert(seen === label, `after reopening, the label is ${JSON.stringify(seen)}; typed ${JSON.stringify(label)}`);
      return `TEXT ${JSON.stringify(escaped)}; label kept as typed`;
    });

    await check("every load shape places in both views", async () => {
      const shapes = ["box", "vessel_horizontal", "vessel_vertical", "beam", "module"];
      let n = 0;
      for (const shape of shapes) {
        for (const view of ["elevation", "plan"]) {
          const tool = `lift.place.load.${shape}`;
          const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: tool, params: { view, at: [400 + 20 * n, 0] } })}, 60000)`);
          assert(r.ok === true && r.result && r.result.handle, `${tool} ${view} -> ${JSON.stringify(r).slice(0, 300)}`);
          const q = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "lift.inspect", params: { handle: r.result.handle } })})`);
          assert(q.ok === true, `${tool} ${view}: the placed object does not inspect: ${JSON.stringify(q).slice(0, 300)}`);
          const ins = await ev(`__cmd('drawing.inspect', {entities: true, limit: 5000})`);
          const there = ins.ok === true && (ins.result.entities || []).some((e) => e.handle === r.result.handle);
          assert(there, `${tool} ${view}: no entity ${r.result.handle} in the drawing`);
          n++;
        }
      }
      return `${n} loads placed`;
    });

    // Rigging (Phase 5, Deploy B): the hook → rigging → load chain follows the crane.
    await check("lift.rig hangs rigging and a load from the hook and they follow the boom", async () => {
      const x = async (command, params) => {
        const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
        assert(r.ok === true, `${command} ${JSON.stringify(params)} -> ${JSON.stringify(r).slice(0, 300)}`);
        return r.result;
      };
      // A lift object's insertion point is its slew-centre anchor (its origin) in lift.inspect.
      const origin = async (handle) => (await x("lift.inspect", { handle })).anchors.slewCentre;
      const hookOf = async (handle) => (await x("lift.inspect", { handle })).anchors.hook;
      const crane = (await x("lift.place", { type: "all_terrain", view: "elevation", at: [2000, 0] })).handle;
      const load = (await x("lift.place", { type: "load", view: "elevation", at: [2060, 0], params: { shape: "module", label: "12.5 t" } })).handle;
      const rigged = await x("lift.rig", { crane, load, kind: "spreaderBeam" });
      assert(rigged && rigged.rigging && rigged.load === load, `lift.rig returned ${JSON.stringify(rigged)}`);
      const insp = await x("lift.inspect", { handle: load });
      assert(insp.attachedTo === rigged.rigging, `the load hangs from ${JSON.stringify(insp.attachedTo)}, not the rigging`);
      const held = await x("lift.inspect", { handle: rigged.rigging });
      assert(held.attachedTo === crane, `the rigging hangs from ${JSON.stringify(held.attachedTo)}, not the crane`);
      const [h0, l0, r0] = [await hookOf(crane), await origin(load), await origin(rigged.rigging)];
      const now = Number((JSON.stringify((await x("lift.inspect", { handle: crane })).params).match(/"angleDeg":\s*(-?[\d.]+)/) || [])[1]);
      await x("lift.set", { handle: crane, params: { boom: { angleDeg: now > 50 ? 40 : 65 } } });
      const [h1, l1, r1] = [await hookOf(crane), await origin(load), await origin(rigged.rigging)];
      const moved = (a, b) => [b[0] - a[0], b[1] - a[1]];
      const [dh, dl, dr] = [moved(h0, h1), moved(l0, l1), moved(r0, r1)];
      assert(Math.hypot(...dh) > 1, `the hook did not move: ${JSON.stringify(dh)}`);
      for (const [name, d] of [["load", dl], ["rigging", dr]]) {
        assert(Math.abs(d[0] - dh[0]) < 1e-3 && Math.abs(d[1] - dh[1]) < 1e-3, `the ${name} moved by ${JSON.stringify(d)}, the hook by ${JSON.stringify(dh)}`);
      }
      return `hook moved by [${dh.map((v) => v.toFixed(0)).join(", ")}]; rigging and load followed`;
    });

    await check("every rigging and site kind places in both views", async () => {
      const kinds = [
        ...["sling_2_leg", "sling_4_leg", "shackle", "spreader_beam", "lifting_beam"].map((k) => `rigging.${k}`),
        ...["building", "pipe_rack", "tank", "fence", "road", "ground_line"].map((k) => `site.${k}`),
      ];
      let n = 0;
      for (const kind of kinds) {
        for (const view of ["elevation", "plan"]) {
          const tool = `lift.place.${kind}`;
          const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: tool, params: { view, at: [2400 + 30 * n, 0] } })}, 60000)`);
          assert(r.ok === true && r.result && r.result.handle, `${tool} ${view} -> ${JSON.stringify(r).slice(0, 300)}`);
          const q = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "lift.inspect", params: { handle: r.result.handle } })})`);
          assert(q.ok === true, `${tool} ${view}: the placed object does not inspect: ${JSON.stringify(q).slice(0, 300)}`);
          assert(q.result.params && q.result.params.view === view, `${tool} ${view}: it was placed in ${JSON.stringify(q.result.params && q.result.params.view)}`);
          n++;
        }
      }
      return `${n} objects placed`;
    });

    // Zones and lift dimensions (Phase 5, Deploy C).
    await check("lift.zone draws a swing zone on a plan crane and refuses an elevation one", async () => {
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const plan = await run("lift.place", { type: "all_terrain", view: "plan", at: [3000, 0] });
      assert(plan.ok === true, JSON.stringify(plan).slice(0, 300));
      const insp = await run("lift.inspect", { handle: plan.result.handle });
      const rear = insp.result.anchors.rearReachM;
      const z = await run("lift.zone", { crane: plan.result.handle, kind: "swing" });
      assert(z.ok === true, JSON.stringify(z).slice(0, 300));
      assert(Math.abs(z.result.radiusM - (rear + 1.0)) < 1e-6, `radiusM ${z.result.radiusM}, rear reach ${rear} + the 1 m margin`);
      assert(/do not follow/.test(z.result.note || ""), `note ${JSON.stringify(z.result.note)}`);
      const elev = await run("lift.place", { type: "all_terrain", view: "elevation", at: [3100, 0] });
      const refused = await run("lift.zone", { crane: elev.result.handle, kind: "swing" });
      assert(refused.ok === false && /plan/.test(refused.error || ""), `an elevation zone was not refused with its reason: ${JSON.stringify(refused).slice(0, 300)}`);
      return `${z.result.label}; elevation refused`;
    });

    await check("lift.dim radius gives a dimension whose value equals radiusM", async () => {
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const c = await run("lift.place", { type: "all_terrain", view: "elevation", at: [3200, 0] });
      assert(c.ok === true, JSON.stringify(c).slice(0, 300));
      // As the ERP sends a drawing back: saved, then opened from its DXF (its header carries its own
      // dimension variables, which must not reach a lift dimension).
      const saved = await run("document.bytes", { format: "dxf" });
      await ev(`__open('dims.dxf', ${JSON.stringify(b64ToText(saved.result.data))}); true`, false);
      let radius = null;
      for (let i = 0; i < 200 && radius === null; i++) {
        const r = await run("lift.inspect", { handle: c.result.handle });
        if (r.ok === true) radius = r.result.anchors.radiusM;
        else await sleep(150);
      }
      assert(radius !== null, "the crane did not come back from the DXF");
      const d = await run("lift.dim", { crane: c.result.handle, what: "radius" });
      assert(d.ok === true && d.result.handle, JSON.stringify(d).slice(0, 300));
      assert(d.result.unit === "m" && Math.abs(d.result.value - radius) < 1e-6, `value ${d.result.value} ${d.result.unit}, radiusM ${radius}`);
      // The dimension as it is drawn: its own measurement, in the "Craneye lift" style, with none of
      // the drawing's dimension variables overriding it (they would turn metres into millimetres).
      const props = await run("properties", { handles: [d.result.handle] });
      assert(props.ok === true, JSON.stringify(props).slice(0, 300));
      const text = JSON.stringify(props.result);
      const meas = Number((text.match(/"measurement":(-?[\d.e+-]+)/) || [])[1]);
      const units = Number((await run("getvar", { name: "INSUNITS" })).result.value);
      const perMetre = { 1: 1 / 0.0254, 2: 1 / 0.3048, 5: 100, 6: 1 }[units] || 1000;
      assert(Math.abs(meas / perMetre - radius) < 1e-6, `the dimension measures ${meas} drawing units (${meas / perMetre} m), radiusM ${radius}`);
      assert(text.includes('"style":"Craneye lift"'), `the dimension is not in the Craneye lift style: ${text.slice(0, 300)}`);
      assert(!/"overrides":\{"/.test(text), `the dimension carries overrides of the drawing's dimension variables: ${(text.match(/"overrides":\{[^}]*\}/) || [])[0]}`);
      return `radius ${radius.toFixed(2)} m, measured ${meas} drawing units, no overrides`;
    });

    // The title block, the sheet's PDF and the site plan underlay (Phase 5, Deploy D).
    let sheetPdf = null;
    await check("lift.titleblock A3 then attedit then exportpdf of that layout gives an A3 landscape PDF", async () => {
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const tb = await run("lift.titleblock", { paper: "A3", layout: "Smoke sheet A3" });
      assert(tb.ok === true && tb.result.handle, JSON.stringify(tb).slice(0, 300));
      const ed = await run("attedit", { handle: tb.result.handle, values: { PROJECT: "Smoke project" } });
      assert(ed.ok === true && ed.result.changed === 1, JSON.stringify(ed).slice(0, 300));
      const pdf = await run("exportpdf", { layout: tb.result.layout });
      assert(pdf.ok === true && pdf.result.data, JSON.stringify(pdf).slice(0, 300));
      const bytes = Buffer.from(pdf.result.data, "base64").toString("latin1");
      assert(bytes.startsWith("%PDF-"), "not a PDF");
      const box = (bytes.match(/\/MediaBox\s*\[([^\]]*)\]/) || [])[1];
      assert(box, "no MediaBox");
      const [x0, y0, x1, y1] = box.trim().split(/\s+/).map(Number);
      const [w, h] = [x1 - x0, y1 - y0];
      assert(Math.abs(w - 1190.55) < 0.5 && Math.abs(h - 841.89) < 0.5, `the page is ${w} x ${h} pt, not A3 landscape`);
      sheetPdf = pdf.result.data;
      await run("layout.set", { name: "Model" });
      return `${tb.result.layout}: ${w.toFixed(2)} x ${h.toFixed(2)} pt`;
    });

    await check("pdfimport {data} of that PDF into the current drawing and lift.underlay.scale make the picked distance true", async () => {
      assert(sheetPdf, "no sheet PDF from the check before");
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const imp = await run("pdfimport", { data: sheetPdf, name: "site-plan.pdf", at: [50000, 0] });
      assert(imp.ok === true && (imp.result.handles || []).length > 0, JSON.stringify(imp).slice(0, 300));
      const handles = imp.result.handles;
      const units = Number((await run("getvar", { name: "INSUNITS" })).result.value);
      const perMetre = { 1: 1 / 0.0254, 2: 1 / 0.3048, 5: 100, 6: 1 }[units] || 1000;
      const before = JSON.stringify((await run("properties", { handles: [handles[0]] })).result);
      const [p1, p2] = [[50000, 0], [50100, 0]];
      const sc = await run("lift.underlay.scale", { handles, p1, p2, distanceM: 40 });
      assert(sc.ok === true, JSON.stringify(sc).slice(0, 300));
      // The factor makes p1-p2 (100 drawing units) 40 m in the drawing's units.
      assert(Math.abs(sc.result.factor * 100 - 40 * perMetre) < 1e-6 * perMetre, `factor ${sc.result.factor}, INSUNITS ${units}`);
      const after = JSON.stringify((await run("properties", { handles: [handles[0]] })).result);
      assert(before !== after, "the imported objects did not change");
      const zero = await run("lift.underlay.scale", { handles, p1, p2: p1, distanceM: 40 });
      assert(zero.ok === false, "two equal points were accepted");
      globalThis.__underlayHandles = handles;
      return `${handles.length} objects, factor ${sc.result.factor}`;
    });

    await check("underlay_on_the_web_is_kept_in_the_saved_dxf", async () => {
      const handles = globalThis.__underlayHandles;
      assert(handles && handles.length, "no underlay from the check before");
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const saved = await run("document.bytes", { format: "dxf" });
      assert(saved.ok === true, JSON.stringify(saved).slice(0, 300));
      globalThis.__underlayDxf = saved.result.data;
      await ev(`__open('underlay.dxf', ${JSON.stringify(b64ToText(saved.result.data))}); true`, false);
      // Wait until the reopened drawing is the current one (the one saved has the same handles).
      let opened = false;
      for (let i = 0; i < 200 && !opened; i++) {
        const name = await run("getvar", { name: "DWGNAME" });
        opened = name.ok === true && /underlay/i.test(String(name.result.value));
        if (!opened) await sleep(150);
      }
      assert(opened, "the saved DXF did not open");
      const back = await run("properties", { handles });
      assert(back.ok === true, JSON.stringify(back).slice(0, 300));
      const n = back.result.count;
      assert(n === handles.length, `${n} of ${handles.length} imported objects came back`);
      return `${n} imported objects kept`;
    });

    await check("import {data} of a DXF site plan into the current drawing and lift.underlay.scale scale it", async () => {
      const dxf = globalThis.__underlayDxf;
      assert(dxf, "no DXF from the check before");
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const imp = await run("import", { data: dxf, name: "site-plan.dxf", at: [200000, 0] });
      assert(imp.ok === true && (imp.result.handles || []).length > 0, JSON.stringify(imp).slice(0, 300));
      const sc = await run("lift.underlay.scale", { handles: imp.result.handles, p1: [200000, 0], p2: [200100, 0], distanceM: 40 });
      assert(sc.ok === true && sc.result.factor > 0, JSON.stringify(sc).slice(0, 300));
      return `${imp.result.handles.length} objects from the DXF, factor ${sc.result.factor}`;
    });

    // Lift plan files (Agent MCP, Tasks 3-6): a plan drawn as a whole sheet, kept in the drawing.
    await check("a lift-plan file drawn through lift.plan.draw survives Save to plan and reopen with its table and disclaimer", async () => {
      const plan = JSON.parse(fs.readFileSync(path.join(ROOT, "crates/liftplan/examples/example.json"), "utf8"));
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 120000)`);
      const drawn = await run("lift.plan.draw", { plan });
      assert(drawn.ok === true && drawn.result.ok === true, JSON.stringify(drawn).slice(0, 400));
      const disclaimer = "Figures supplied by the engineer; not checked by Craneye.";
      assert(drawn.result.disclaimer === disclaimer, "the draw result carries no disclaimer");
      const saved = await run("document.bytes", { format: "dxf" });
      assert(saved.ok === true, JSON.stringify(saved).slice(0, 300));
      const dxf = b64ToText(saved.result.data);
      assert(dxf.includes(disclaimer), "the saved DXF does not carry the disclaimer on a sheet");
      assert(dxf.includes("Capacity at radius"), "the saved DXF has no lift data table");
      // Open the saved file as a new drawing: only what the file kept can answer now.
      await ev(`__open('lift-plan.dxf', ${JSON.stringify(dxf)}); true`, false);
      let read = null;
      for (let i = 0; i < 200 && !read; i++) {
        const r = await run("lift.plan.read", {});
        if (r.ok === true && r.result.planId === drawn.result.planId) read = r.result;
        else await sleep(150);
      }
      assert(read, "after reopening the saved DXF, lift.plan.read does not give the plan back");
      assert(read.plan.cranes.length === plan.cranes.length, "the plan read back has other cranes");
      const checks = await run("lift.plan.checks", {});
      assert(checks.ok === true && Array.isArray(checks.result.checks), JSON.stringify(checks).slice(0, 300));
      return `plan ${read.planId}, ${checks.result.checks.length} notice(s) kept`;
    });

    await check("embed refuses relay before consent: a coding agent's request does not run until the page says the person allowed it", async () => {
      const probe = await ev(`__probe()`);
      assert(probe.version === 1, JSON.stringify(probe));
      const before = await ev(`__cmd('drawing.inspect', {})`);
      const n = before.result.entityCount;
      const refused = await ev(`__agent('engine.execute', {command: 'circle', params: {center: [1, 1], radius: 3}})`);
      assert(refused.ok === false && refused.state === 'not-run', JSON.stringify(refused).slice(0, 300));
      await ev(`__agentState(true, false); true`, false);
      const stillRefused = await ev(`__agent('engine.execute', {command: 'circle', params: {center: [1, 1], radius: 3}})`);
      assert(stillRefused.ok === false && stillRefused.state === 'not-run', JSON.stringify(stillRefused).slice(0, 300));
      const after = await ev(`__cmd('drawing.inspect', {})`);
      assert(after.result.entityCount === n, "something was drawn before the person allowed it");
      return "refused before Allow, twice";
    });

    await check("an allowed tab runs an agent request as one undo step and refuses it again after Disconnect", async () => {
      await ev(`__agentState(true, true); true`, false);
      let hello = null;
      for (let i = 0; i < 100 && !(hello && hello.ok); i++) {
        hello = await ev(`__agent('agent.hello', {})`);
        if (!hello.ok) await sleep(100);
      }
      assert(hello && hello.ok === true && hello.result.agentEnabled === true, JSON.stringify(hello).slice(0, 300));
      const n = (await ev(`__cmd('drawing.inspect', {})`)).result.entityCount;
      const undo0 = (await ev(`__cmd('drawing.inspect', {})`)).result.undoDepth;
      const drawn = await ev(`__agent('engine.execute', {command: 'circle', params: {center: [2, 2], radius: 4}})`);
      assert(drawn.ok === true, JSON.stringify(drawn).slice(0, 300));
      const mid = (await ev(`__cmd('drawing.inspect', {})`)).result;
      assert(mid.entityCount === n + 1, "the circle is not there");
      if (undo0 !== undefined) assert(mid.undoDepth === undo0 + 1, "the request was not one undo step");
      // No file by path, no UI input, in a tab.
      const path = await ev(`__agent('engine.execute', {command: 'export', params: {path: '/x.dxf'}})`);
      assert(path.ok === false, JSON.stringify(path).slice(0, 300));
      const click = await ev(`__agent('ui.click', {label: 'Save'})`);
      assert(click.ok === false && click.state === 'not-run', JSON.stringify(click).slice(0, 300));
      await ev(`__agentState(false, false); true`, false);
      const gone = await ev(`__agent('engine.execute', {command: 'circle', params: {center: [3, 3], radius: 1}})`);
      assert(gone.ok === false && gone.state === 'not-run', JSON.stringify(gone).slice(0, 300));
      return "one step, no path, no UI input, refused after Disconnect";
    });

    await check("lift.plan.validate reports every error with its pointer", async () => {
      const run = async (command, params) => ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
      const bad = { format: "craneye-lift-plan", version: 1, units: { length: "m", angle: "deg" }, cranes: "none", stages: [{ id: "s1", cranes: [{ crane: "ghost", pose: { radiusM: -3 } }] }] };
      const r = await run("lift.plan.validate", { plan: bad });
      assert(r.ok === true && r.result.ok === false, JSON.stringify(r).slice(0, 300));
      const pointers = r.result.errors.map((e) => e.pointer);
      for (const want of ["/cranes", "/stages/0/cranes/0/crane", "/stages/0/cranes/0/pose/radiusM"]) assert(pointers.includes(want), `no error at ${want}: ${pointers.join(", ")}`);
      assert(r.result.errors.every((e) => e.message && e.code), "an error has no code or message");
      return `${r.result.errors.length} errors, each with a pointer`;
    });

    // Keeps a drawing of every lift object kind saved by this build, so a later build can be checked
    // against it (SMOKE_OPEN_DXF). Uses only commands and fields that existed before Phase 5, so it
    // also runs against older builds; a form a build lacks is noted, not failed.
    if (process.env.SMOKE_SAVE_OBJECTS_DXF) {
      await check("every load, rigging and site kind in both views, and a labelled load on a hook, saved to SMOKE_SAVE_OBJECTS_DXF", async () => {
        const run = async (command, params) => {
          const r = await ev(`__cmd('engine.execute', ${JSON.stringify({ command, params })}, 60000)`);
          return r.ok === true ? r.result : { error: r.error || JSON.stringify(r).slice(0, 200) };
        };
        const kinds = [
          ...["box", "vessel_horizontal", "vessel_vertical", "beam", "module"].map((k) => `load.${k}`),
          ...["sling_2_leg", "sling_4_leg", "shackle", "spreader_beam", "lifting_beam"].map((k) => `rigging.${k}`),
          ...["building", "pipe_rack", "tank", "fence", "road", "ground_line"].map((k) => `site.${k}`),
        ];
        const missed = [];
        let placed = 0;
        let at = 1000;
        for (const kind of kinds) {
          for (const view of ["elevation", "plan"]) {
            const r = await run(`lift.place.${kind}`, { view, at: [at, view === "plan" ? -100 : 0] });
            if (r && r.handle) placed++;
            else missed.push(`${kind} ${view}: ${r && r.error}`);
          }
          at += 40;
        }
        const crane = await run("lift.place", { type: "all_terrain", view: "elevation", at: [at + 100, 0] });
        const load = await run("lift.place", { type: "load", view: "elevation", at: [at + 160, 0], params: { label: "12.5 t" } });
        let hung = false;
        if (crane && crane.handle && load && load.handle) {
          const a = await run("lift.attach", { handle: load.handle, to: crane.handle });
          hung = !(a && a.error);
          if (!hung) missed.push(`lift.attach: ${a.error}`);
        } else missed.push(`crane or labelled load: ${(crane && crane.error) || (load && load.error)}`);
        assert(placed > 0, `nothing placed: ${missed.join("; ")}`);
        const saved = await run("document.bytes", { format: "dxf" });
        assert(saved && typeof saved.data === "string", `document.bytes: ${saved && saved.error}`);
        const dxf = b64ToText(saved.data);
        assert(dxf.includes("LIFT"), "the saved DXF carries no LIFT parameters");
        fs.writeFileSync(process.env.SMOKE_SAVE_OBJECTS_DXF, dxf);
        return `${placed}/${kinds.length * 2} objects${hung ? ", a labelled load on a hook" : ""} → ${process.env.SMOKE_SAVE_OBJECTS_DXF}${missed.length ? `; not placed: ${missed.join("; ")}` : ""}`;
      });
    }

    // A drawing an earlier build saved must still open: SMOKE_OPEN_DXF names one (made with SMOKE_SAVE_DXF).
    if (process.env.SMOKE_OPEN_DXF) {
      await check("a drawing saved by an earlier build opens with the same entities and saves again", async () => {
        const old = fs.readFileSync(process.env.SMOKE_OPEN_DXF, "utf8");
        // What the file holds per space: model space (ENTITIES without 67=1) and all layouts (the
        // *Paper_Space blocks and ENTITIES with 67=1). Sub-entities (attributes, vertices, SEQEND)
        // belong to their owner; a layout's viewports are compared apart (the overall paper
        // viewport is not an object in the editor); LWPOLYLINE and POLYLINE are one kind here,
        // since a 2D POLYLINE opens as a lightweight one.
        const SUB = new Set(["ATTRIB", "SEQEND", "VERTEX", "ENDBLK", "BLOCK"]);
        const kindOf = (k) => (k === "LWPOLYLINE" ? "POLYLINE" : k);
        const pairs = old.split(/\r?\n/);
        const fileModel = {}, filePaper = {};
        const bump = (m, k) => { m[k] = (m[k] || 0) + 1; };
        let section = null, block = null, cur = null;
        const flush = () => { if (!cur || SUB.has(cur.type)) return; const space = block === null ? (cur.paper ? filePaper : fileModel) : /^\*paper_space/i.test(block) ? filePaper : null; if (space && cur.type !== "VIEWPORT") bump(space, kindOf(cur.type)); };
        for (let i = 0; i + 1 < pairs.length; i += 2) {
          const code = pairs[i].trim(), val = pairs[i + 1].trim();
          if (code === "0") {
            flush();
            cur = null;
            if (val === "SECTION") { section = "?"; continue; }
            if (val === "ENDSEC") { section = null; continue; }
            if (section === "BLOCKS" && val === "BLOCK") { block = "?"; continue; }
            if (section === "BLOCKS" && val === "ENDBLK") { block = null; continue; }
            if (section === "ENTITIES" || (section === "BLOCKS" && block !== null)) cur = { type: val, paper: false };
          } else if (code === "2" && section === "?") section = val;
          else if (code === "2" && section === "BLOCKS" && block === "?") block = val;
          else if (code === "67" && cur && val === "1") cur.paper = true;
        }
        if (section === null) flush();
        // Outside a *Paper_Space block, block definitions are not compared (only spaces).
        const total = (m) => Object.values(m).reduce((a, b) => a + b, 0);
        assert(total(fileModel) > 0, "the saved drawing has no entities to compare");
        const NAMES = { "Block Reference": "INSERT", "Polyline": "POLYLINE", "3D Polyline": "POLYLINE", "Polyface Mesh": "POLYLINE", "2D Solid": "SOLID", "3D Face": "3DFACE", "Multileader": "MULTILEADER", "Raster Image": "IMAGE", "Attribute Definition": "ATTDEF" };
        const editorCounts = (counts) => { const m = {}; for (const [k, n] of Object.entries(counts || {})) { const d = NAMES[k] || k.toUpperCase().replace(/\s+/g, ""); if (d !== "VIEWPORT") m[d] = (m[d] || 0) + n; } return m; };
        const same = (a, b) => JSON.stringify(Object.entries(a).sort()) === JSON.stringify(Object.entries(b).sort());
        await ev(`__open('old.dxf', ${JSON.stringify(old)}); true`, false);
        // Every entity of the space counts (drawing.inspect's counts are not limited, its list is).
        let model = {};
        for (let i = 0; i < 200; i++) {
          await ev(`__cmd('engine.execute', {command: 'layout.set', params: {name: 'Model'}})`);
          const r = await ev(`__cmd('drawing.inspect', {entities: false})`);
          model = editorCounts(r.ok && r.result.counts);
          if (total(model) === total(fileModel)) break;
          await sleep(150);
        }
        assert(same(model, fileModel), `model space: the file has ${JSON.stringify(fileModel)}; the editor shows ${JSON.stringify(model)}`);
        const layouts = await ev(`__cmd('engine.execute', {command: 'layout.list', params: {}})`);
        const paper = {};
        for (const l of (layouts.ok && layouts.result) || []) {
          await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "layout.set", params: { name: l.name } })})`);
          const r = await ev(`__cmd('drawing.inspect', {entities: false})`);
          for (const [k, n] of Object.entries(editorCounts(r.ok && r.result.counts))) paper[k] = (paper[k] || 0) + n;
        }
        await ev(`__cmd('engine.execute', {command: 'layout.set', params: {name: 'Model'}})`);
        assert(same(paper, filePaper), `layouts: the file has ${JSON.stringify(filePaper)}; the editor shows ${JSON.stringify(paper)}`);
        const r = await ev(`__cmd('engine.execute', {command: 'document.bytes', params: {format: 'dxf'}}, 60000)`);
        assert(r.ok === true && b64ToText(r.result.data).includes("ENTITIES"), JSON.stringify(r).slice(0, 300));
        // A crane an earlier build saved must still be a crane: lift.inspect answers for its reference.
        if (old.includes("LIFT")) {
          const ins = await ev(`__cmd('drawing.inspect', {entities: true, limit: 500})`);
          const refs = ((ins.ok && ins.result.entities) || []).filter((e) => /insert|reference/i.test(e.type));
          let lifts = 0;
          for (const e of refs) {
            const q = await ev(`__cmd('engine.execute', ${JSON.stringify({ command: "lift.inspect", params: { handle: e.handle } })})`);
            if (q.ok === true) lifts++;
          }
          assert(lifts > 0, `the file carries LIFT data but none of its ${refs.length} block references answers lift.inspect`);
        }
        return `model ${total(model)} entities (${Object.keys(model).join(", ")}), layouts ${total(paper)}`;
      });
    }
  }

  // ---- the control WebSocket through the relay ----
  const ctl = await openTab(cdp, `${labOrigin}/embed?control=${encodeURIComponent(`ws://127.0.0.1:${wsPort}`)}`);
  await check("control WebSocket: a JSON line sent to the relay's TCP port is answered through the browser", async () => {
    const line = JSON.stringify({ id: 4242, method: "ping", params: {} });
    // The tab connects its socket right away; the embed queues commands until the editor is ready.
    let reply = null;
    for (let attempt = 0; attempt < 60 && !reply; attempt++) {
      reply = await new Promise((resolve) => {
        const sock = net.connect(tcpPort, "127.0.0.1", () => sock.write(line + "\n"));
        let buf = "";
        const t = setTimeout(() => { sock.destroy(); resolve(null); }, 5000);
        sock.on("data", (c) => {
          buf += c;
          if (buf.includes("\n")) {
            clearTimeout(t);
            sock.destroy();
            resolve(buf.split("\n")[0]);
          }
        });
        sock.on("error", () => { clearTimeout(t); resolve(null); });
      });
      if (reply && /no browser tab connected/.test(reply)) { reply = null; await sleep(500); }
    }
    assert(reply, `no reply line; page console: ${cdp.consoleLines(ctl.sessionId).slice(-6).join(" | ")}`);
    const m = JSON.parse(reply);
    assert(m.id === 4242 && m.ok === true && m.result === "pong", `reply ${reply.slice(0, 200)}`);
    return reply;
  });

  // ---- a parent that is not on the allow-list ----
  await check("a parent origin that is not allow-listed gets no reply and no cadcraft:save", async () => {
    const evilPort = await freePort();
    const evilOrigin = `http://localhost:${evilPort}`;
    assert(!embedJs.allowed(evilOrigin), "test origin is allow-listed?");
    const evil = parentServer(labOrigin, evilOrigin);
    await listen(evil, evilPort, "127.0.0.1");
    cleanups.push(() => evil.close());
    const tab2 = await openTab(cdp, `${evilOrigin}/`);
    const e2 = (expr, wait = true) => cdp.eval(tab2.sessionId, expr, wait);
    // Wait until the editor in that frame is really up (the frame is its own process: look inside it).
    let alive = false;
    for (let i = 0; i < 600 && !alive; i++) {
      // The frames share a process (same site), so their execution contexts show up on the page's session.
      const ctxs = cdp.events.filter((x) => x.sessionId === tab2.sessionId && x.method === "Runtime.executionContextCreated" && x.params.context.origin === labOrigin).map((x) => x.params.context.id);
      for (const contextId of ctxs) {
        const r = await cdp.send("Runtime.evaluate", { contextId, returnByValue: true, expression: "(() => { const f = document.getElementById('cad'); return !!(f && f.contentWindow && f.contentWindow.cadcraft); })()" }, tab2.sessionId).catch(() => null);
        if (r && r.result && r.result.value === true) alive = true;
      }
      if (!alive) await sleep(250);
    }
    assert(alive, "the editor in the non-allow-listed frame never came up, so the test would prove nothing");
    await e2(`__open('evil.dxf', ${JSON.stringify(fs.readFileSync(FIXTURE, "utf8"))}); __rawCommand(JSON.stringify({id: 1, method: 'engine.execute', params: {command: 'exportpdf', params: {path: 'leak.pdf', paper: 'A3', fit: true}}})); __rawCommand(JSON.stringify({id: 2, method: 'ping', params: {}})); true`, false);
    await sleep(6000);
    const seen = await e2("__all()");
    assert(seen.length === 0, `the parent received ${JSON.stringify(seen)}`);
    return "6 s of silence after open + export + ping, with the editor up in the frame";
  });

  const failed = results.filter((r) => !r.ok).length;
  console.log(`\n${results.length - failed}/${results.length} checks passed`);
  return failed;
}

async function cleanup() {
  for (const f of cleanups.splice(0).reverse()) {
    try { await f(); } catch {}
  }
}
process.on("SIGINT", async () => { await cleanup(); process.exit(130); });

let code = 1;
try {
  code = (await main()) ? 1 : 0;
} catch (e) {
  console.log(`FAIL smoke test aborted - ${e && e.stack ? e.stack : e}`);
  code = 1;
} finally {
  await cleanup();
}
process.exit(code);
