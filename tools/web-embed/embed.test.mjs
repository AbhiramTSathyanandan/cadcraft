// Tests for embed.js. Run: node --test tools/web-embed/*.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const { createEmbed, controlTarget } = createRequire(import.meta.url)('./embed.js');

const ERP = 'https://app.craneye.com';
const SELF = 'https://cad.example.test';
const tick = () => new Promise((r) => setTimeout(r, 0));

/** A fake outer window, inner frame and WebSocket constructor, wired into one embed. */
function setup({ search = '?parent=' + encodeURIComponent(ERP), request } = {}) {
  const listeners = [];
  const toParent = [];
  const parent = { postMessage: (msg, origin) => toParent.push({ msg, origin }) };
  const win = {
    parent,
    location: { origin: SELF, search },
    addEventListener: (type, fn) => type === 'message' && listeners.push(fn),
  };
  const toInner = [];
  const calls = [];
  const innerWin = {
    postMessage: (msg, origin) => toInner.push({ msg, origin }),
    cadcraft: {
      request:
        request ||
        (async (method, params) => {
          calls.push({ method, params });
          return { echoed: method };
        }),
    },
  };
  const inner = { contentWindow: innerWin, src: '' };
  const sockets = [];
  class FakeWebSocket {
    constructor(url) {
      this.url = url;
      this.sent = [];
      this.readyState = 0;
      sockets.push(this);
    }
    send(s) {
      this.sent.push(s);
    }
    open() {
      this.readyState = 1;
      this.onopen && this.onopen({});
    }
    receive(data) {
      this.onmessage && this.onmessage({ data });
    }
  }
  FakeWebSocket.OPEN = 1;
  const embed = createEmbed({ win, inner, WebSocket: FakeWebSocket });
  const dispatch = (ev) => listeners.forEach((fn) => fn(ev));
  const fromParent = (data, origin = ERP) => dispatch({ data, origin, source: parent });
  const fromInner = (data) => dispatch({ data, origin: SELF, source: innerWin });
  return { embed, win, inner, toParent, toInner, calls, sockets, fromParent, fromInner };
}

const cmd = (obj) => ({ type: 'cadcraft:command', line: JSON.stringify(obj) });
const replies = (toParent) => toParent.filter((m) => m.msg.type === 'cadcraft:command-reply').map((m) => JSON.parse(m.msg.line));

test('command is answered with the same id', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(cmd({ id: 7, method: 'engine.execute', params: { command: 'document.bytes' } }));
  await tick();
  assert.deepEqual(t.calls, [{ method: 'engine.execute', params: { command: 'document.bytes' } }]);
  const r = replies(t.toParent);
  assert.equal(r.length, 1);
  assert.equal(r[0].id, 7);
  assert.equal(t.toParent.at(-1).origin, ERP);
});

test('reply shape matches the old control link: {id, ok:true, result} and {id, ok:false, error}', async () => {
  // window.cadcraft.request resolves with the engine reply's `result` and rejects with an Error
  // carrying `error`; the ERP client reads `ok`, `error` and `result.data`.
  const t = setup({
    request: async (method) => {
      if (method === 'bad') throw new Error('no such command');
      return { data: 'QUJD' };
    },
  });
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(cmd({ id: 1, method: 'engine.execute', params: {} }));
  t.fromParent(cmd({ id: 2, method: 'bad' }));
  await tick();
  const r = replies(t.toParent);
  assert.deepEqual(r[0], { id: 1, ok: true, result: { data: 'QUJD' } });
  assert.deepEqual(r[1], { id: 2, ok: false, error: 'no such command' });
});

test('params default to an empty object and string ids survive', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(cmd({ id: 'a-1', method: 'ping' }));
  await tick();
  assert.deepEqual(t.calls[0].params, {});
  assert.equal(replies(t.toParent)[0].id, 'a-1');
});

test('a command that arrives before cadcraft:ready waits for it', async () => {
  const t = setup();
  t.fromParent(cmd({ id: 1, method: 'ping' }));
  await tick();
  assert.equal(t.calls.length, 0);
  assert.equal(replies(t.toParent).length, 0);
  t.fromInner({ type: 'cadcraft:ready' });
  await tick();
  assert.equal(t.calls.length, 1);
  assert.equal(replies(t.toParent)[0].id, 1);
});

test('a message from a non-allow-listed origin is ignored', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(cmd({ id: 1, method: 'ping' }), 'https://evil.example');
  t.fromParent({ type: 'cadcraft:open', name: 'a.dxf', bytes: new ArrayBuffer(1) }, 'https://evil.example');
  await tick();
  assert.equal(t.calls.length, 0);
  assert.equal(t.toInner.length, 0);
  assert.equal(replies(t.toParent).length, 0);
});

test('a command from a window that is not the parent is ignored', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  const other = { postMessage() {} };
  // dispatch through the same handler with a foreign source
  t.embed.handleMessage({ data: cmd({ id: 1, method: 'ping' }), origin: ERP, source: other });
  await tick();
  assert.equal(t.calls.length, 0);
});

test('a malformed line gets an error reply, not an exception', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  assert.doesNotThrow(() => t.fromParent({ type: 'cadcraft:command', line: '{not json' }));
  assert.doesNotThrow(() => t.fromParent({ type: 'cadcraft:command', line: 42 }));
  assert.doesNotThrow(() => t.fromParent(cmd({ id: 3 }))); // no method
  await tick();
  const r = replies(t.toParent);
  assert.equal(r.length, 3);
  assert.ok(r.every((x) => x.ok === false));
  assert.ok(r.some((x) => /bad JSON/.test(x.error)));
  assert.ok(r.some((x) => x.id === 3));
  assert.equal(t.calls.length, 0);
});

test('a missing window.cadcraft is an error reply with the id', async () => {
  const t = setup();
  delete t.inner.contentWindow.cadcraft;
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(cmd({ id: 9, method: 'ping' }));
  await tick();
  const r = replies(t.toParent)[0];
  assert.equal(r.id, 9);
  assert.equal(r.ok, false);
});

test('open, save, ready, dirty and failed are still relayed; embed-ready is posted', () => {
  const t = setup();
  assert.deepEqual(t.toParent[0], { msg: { type: 'cadcraft:embed-ready' }, origin: ERP });
  const bytes = new Uint8Array([1, 2, 3]);
  t.fromParent({ type: 'cadcraft:open', name: 'a.dxf', bytes });
  assert.equal(t.toInner.length, 1);
  assert.equal(t.toInner[0].origin, SELF);
  assert.equal(t.toInner[0].msg.type, 'cadcraft:open');
  assert.ok(t.toInner[0].msg.bytes instanceof ArrayBuffer);
  assert.equal(t.toInner[0].msg.bytes.byteLength, 3);
  for (const m of [
    { type: 'cadcraft:ready', version: '1' },
    { type: 'cadcraft:save', name: 'a.dxf', bytes: new ArrayBuffer(2) },
    { type: 'cadcraft:dirty', dirty: true },
    { type: 'cadcraft:failed', error: 'x' },
  ]) {
    const before = t.toParent.length;
    t.fromInner(m);
    assert.equal(t.toParent.length, before + 1, m.type);
    assert.equal(t.toParent.at(-1).msg.type, m.type);
    assert.equal(t.toParent.at(-1).origin, ERP);
  }
  const before = t.toParent.length;
  t.fromInner({ type: 'not-cadcraft', x: 1 });
  assert.equal(t.toParent.length, before);
});

test('the inner frame loads without a control parameter', () => {
  const t = setup({ search: '?parent=' + encodeURIComponent(ERP) + '&control=7980' });
  assert.equal(t.inner.src, '/index.html?host=parent');
});

test('?control=ws://127.0.0.1:7980 is accepted and ws://example.com is refused', () => {
  assert.equal(controlTarget('ws://127.0.0.1:7980'), 'ws://127.0.0.1:7980');
  assert.equal(controlTarget('7980'), 'ws://localhost:7980');
  assert.equal(controlTarget('ws://[::1]:7980'), 'ws://[::1]:7980');
  assert.equal(controlTarget('ws://localhost:7980/x'), 'ws://localhost:7980/x');
  assert.equal(controlTarget('ws://example.com'), null);
  assert.equal(controlTarget('ws://localhost.evil.com:1'), null);
  assert.equal(controlTarget('ws://localhost@evil.com:1'), null);
  assert.equal(controlTarget('http://localhost:7980'), null);
  assert.equal(controlTarget(''), null);

  const ok = setup({ search: '?control=ws://127.0.0.1:7980' });
  assert.equal(ok.sockets.length, 1);
  assert.equal(ok.sockets[0].url, 'ws://127.0.0.1:7980');
  const bad = setup({ search: '?control=ws://example.com' });
  assert.equal(bad.sockets.length, 0);
  const none = setup({ search: '' });
  assert.equal(none.sockets.length, 0);
});

test('socket lines wait for ready, then are answered on the socket with the same id', async () => {
  const t = setup({ search: '?control=7980' });
  const ws = t.sockets[0];
  ws.open();
  ws.receive(JSON.stringify({ id: 'relay-1', method: 'engine.execute', params: { command: 'x' } }) + '\n');
  await tick();
  assert.equal(t.calls.length, 0);
  assert.equal(ws.sent.length, 0);
  t.fromInner({ type: 'cadcraft:ready' });
  await tick();
  assert.equal(t.calls.length, 1);
  assert.deepEqual(JSON.parse(ws.sent[0]), { id: 'relay-1', ok: true, result: { echoed: 'engine.execute' } });
});

test('several lines in one frame are each answered; a bad one gets an error line', async () => {
  const t = setup({ search: '?control=7980' });
  const ws = t.sockets[0];
  ws.open();
  t.fromInner({ type: 'cadcraft:ready' });
  ws.receive('{"id":1,"method":"a"}\n\nnope\n{"id":2,"method":"b"}');
  await tick();
  const out = ws.sent.map((s) => JSON.parse(s));
  assert.equal(out.length, 3);
  assert.deepEqual(out.filter((o) => o.id !== undefined).map((o) => o.id).sort(), [1, 2]);
  assert.ok(out.some((o) => o.ok === false && /bad JSON/.test(o.error)));
});

test('a throwing WebSocket constructor still posts embed-ready and commands still work', async () => {
  const listeners = [];
  const toParent = [];
  const parent = { postMessage: (msg, origin) => toParent.push({ msg, origin }) };
  const win = { parent, location: { origin: SELF, search: '?parent=' + encodeURIComponent(ERP) + '&control=ws://localhost:abc' }, addEventListener: (t, fn) => listeners.push(fn) };
  const innerWin = { postMessage() {}, cadcraft: { request: async () => ({ v: 1 }) } };
  const Throwing = function () { throw new Error('SecurityError'); };
  const quiet = console.error;
  console.error = () => {};
  try {
    createEmbed({ win, inner: { contentWindow: innerWin }, WebSocket: Throwing });
  } finally {
    console.error = quiet;
  }
  assert.equal(toParent[0].msg.type, 'cadcraft:embed-ready');
  listeners.forEach((fn) => fn({ data: { type: 'cadcraft:ready' }, origin: SELF, source: innerWin }));
  listeners.forEach((fn) => fn({ data: cmd({ id: 1, method: 'ping' }), origin: ERP, source: parent }));
  await tick();
  assert.deepEqual(replies(toParent).map((r) => r.id), [1]);
});

test('a non-cadcraft message from the allow-listed parent is not forwarded', () => {
  const t = setup();
  t.fromParent({ type: 'something-else', x: 1 });
  t.fromParent('cadcraft:open');
  assert.equal(t.toInner.length, 0);
});

test('cadcraft:ready from the parent does not release the queue', async () => {
  const t = setup();
  t.fromParent(cmd({ id: 1, method: 'ping' }));
  t.fromParent({ type: 'cadcraft:ready' });
  await tick();
  assert.equal(t.calls.length, 0);
  assert.equal(replies(t.toParent).length, 0);
});

test('a reply is dropped without throwing when the socket is no longer OPEN', async () => {
  const t = setup({ search: '?control=7980' });
  const ws = t.sockets[0];
  ws.open();
  t.fromInner({ type: 'cadcraft:ready' });
  ws.receive('{"id":1,"method":"a"}');
  ws.readyState = 3;
  await tick();
  assert.equal(t.calls.length, 1);
  assert.equal(ws.sent.length, 0);
});
