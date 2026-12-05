// Tests for embed.js. Run: node --test tools/web-embed/*.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const { createEmbed, controlTarget, stageOfLab, agentOriginsFor } = createRequire(import.meta.url)('./embed.js');

const ERP = 'https://app.craneye.com';
const SELF = 'https://cad.example.test';
const tick = () => new Promise((r) => setTimeout(r, 0));

/** A fake outer window, inner frame and WebSocket constructor, wired into one embed. */
function setup({ search = '?parent=' + encodeURIComponent(ERP), request, agentRequest, noAgentApi = false, stage, runMs } = {}) {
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
  const agentCalls = [];
  const innerWin = {
    postMessage: (msg, origin) => toInner.push({ msg, origin }),
    cadcraft: {
      request:
        request ||
        (async (method, params) => {
          calls.push({ method, params });
          if (method === 'agent.consent') return { allowed: params.allowed, connected: params.connected };
          return { echoed: method };
        }),
      ...(noAgentApi
        ? {}
        : {
            agentRequest:
              agentRequest ||
              (async (method, params) => {
                agentCalls.push({ method, params });
                return { ok: true, result: { ran: method } };
              }),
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
  const embed = createEmbed({ win, inner, WebSocket: FakeWebSocket, stage, runMs });
  const dispatch = (ev) => listeners.forEach((fn) => fn(ev));
  const fromParent = (data, origin = ERP) => dispatch({ data, origin, source: parent });
  const fromInner = (data) => dispatch({ data, origin: SELF, source: innerWin });
  return { embed, win, inner, toParent, toInner, calls, agentCalls, sockets, fromParent, fromInner, listeners };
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

// ---------- coding agent through the page that embeds the editor (Task 15) ----------

const ADMIN = 'https://admin.craneye.com';
const agentReplies = (toParent) => toParent.filter((m) => m.msg.type === 'cadcraft:agent-reply').map((m) => m.msg);
const state = (allowed, connected = true) => ({ type: 'cadcraft:agent-state', connected, allowed });
const request = (id, method = 'engine.execute', params = { command: 'circle', params: {} }) => ({ type: 'cadcraft:agent-request', id, method, params });
const consents = (calls) => calls.filter((c) => c.method === 'agent.consent').map((c) => c.params);

function allowed(t) {
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(state(true));
  return t;
}

test('the probe is answered once the editor can take agent requests', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent({ type: 'cadcraft:agent-probe' });
  assert.deepEqual(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-supported').map((m) => m.msg), [{ type: 'cadcraft:agent-supported', version: 1 }]);
  assert.equal(t.toParent.at(-1).origin, ERP);
  // An editor with no agentRequest does not claim to support it.
  const old = setup({ noAgentApi: true });
  old.fromParent({ type: 'cadcraft:agent-probe' });
  assert.equal(old.toParent.filter((m) => m.msg.type === 'cadcraft:agent-supported').length, 0);
});

test('older_parent_without_relay_message_is_unaffected', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent({ type: 'cadcraft:open', name: 'a.dxf', bytes: new ArrayBuffer(4) });
  t.fromParent(cmd({ id: 1, method: 'ping' }));
  await tick();
  assert.equal(t.toInner.filter((m) => m.msg.type === 'cadcraft:open').length, 1);
  assert.equal(replies(t.toParent)[0].id, 1);
  assert.equal(t.agentCalls.length, 0);
});

test('tab_must_consent_before_any_request', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  // Before any state, and while connected but not allowed: nothing runs.
  t.fromParent(request('r1'));
  t.fromParent(state(false, true));
  t.fromParent(request('r2'));
  await tick();
  assert.equal(t.agentCalls.length, 0, 'a request ran before the person allowed');
  const r = agentReplies(t.toParent);
  assert.deepEqual(r.map((x) => [x.id, x.ok, x.state]), [['r1', false, 'not-run'], ['r2', false, 'not-run']]);
  // Allowed: it runs, and the editor is told (so the agent switch is on there too).
  t.fromParent(state(true, true));
  t.fromParent(request('r3'));
  await tick();
  assert.deepEqual(t.agentCalls.map((c) => c.method), ['engine.execute']);
  assert.deepEqual(consents(t.calls).at(-1), { allowed: true, connected: true });
  assert.deepEqual(agentReplies(t.toParent).at(-1), { type: 'cadcraft:agent-reply', id: 'r3', ok: true, result: { ran: 'engine.execute' } });
});

test('disconnect_refuses_everything_after_it_and_switches_the_editor_off', async () => {
  const t = allowed(setup());
  t.fromParent(request('a'));
  await tick();
  assert.equal(t.agentCalls.length, 1);
  t.fromParent(state(false, false));
  assert.deepEqual(consents(t.calls).at(-1), { allowed: false, connected: false });
  t.fromParent(request('b'));
  await tick();
  assert.equal(t.agentCalls.length, 1, 'a request ran after Disconnect');
  assert.deepEqual(agentReplies(t.toParent).at(-1).state, 'not-run');
  // A request still waiting when the person stops it is answered as not run, never started.
  const t2 = allowed(setup({ agentRequest: () => new Promise(() => {}) }));
  t2.fromParent(request('slow'));
  t2.fromParent(request('queued'));
  await tick();
  t2.fromParent(state(false, false));
  await tick();
  const r = agentReplies(t2.toParent);
  // The queued one never started; the running one is answered at once as one that may have run.
  assert.deepEqual(r.map((x) => [x.id, x.state, x.ok]), [['queued', 'not-run', false], ['slow', undefined, false]].sort());
  assert.match(r.find((x) => x.id === 'slow').error, /may have run/);
});

test('agent messages come only from the ERP page that framed the editor', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(state(true));
  t.agentCalls.length = 0;
  const before = t.toParent.length;
  // Another origin, an admin origin, a lookalike, no source, and a sibling window: all ignored.
  for (const origin of ['https://evil.example', ADMIN, 'https://app.craneye.com.evil.example', 'http://app.craneye.com', 'null']) {
    t.fromParent(request('x'), origin);
    t.fromParent(state(true), origin);
    t.fromParent({ type: 'cadcraft:agent-probe' }, origin);
  }
  const stranger = { postMessage() {} };
  const dispatch = (data, origin, source) => t.listeners.forEach((fn) => fn({ data, origin, source }));
  dispatch(request('y'), ERP, stranger);
  await tick();
  assert.equal(t.agentCalls.length, 0);
  assert.equal(t.toParent.length, before, 'nothing was answered to an origin that is not the page');
});

test('a forged agent message from the editor frame is not an agent request', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(state(true));
  t.fromInner(request('forged'));
  t.fromInner(state(true));
  t.fromInner({ type: 'cadcraft:agent-save-result', id: 'forged', ok: true });
  await tick();
  assert.equal(t.agentCalls.length, 0);
  assert.equal(agentReplies(t.toParent).length, 0);
  // Nothing of the agent protocol the editor frame says reaches the page: only the relay speaks it.
  assert.equal(t.toParent.filter((m) => m.msg.type.indexOf('cadcraft:agent-') === 0).length, 0);
});

test('an allowed state without a connection allows nothing', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(state(true, false));
  t.fromParent(request('r'));
  await tick();
  assert.equal(t.agentCalls.length, 0);
  assert.deepEqual(consents(t.calls).at(-1), { allowed: false, connected: false });
});

test('an agent request is checked before it reaches the editor', async () => {
  const t = allowed(setup());
  const big = { text: 'x'.repeat(9 * 1024 * 1024) };
  const bad = [
    request('', 'engine.execute'),
    request('a'.repeat(65)),
    request('ok-id', 'ui.click'),
    request('ok-id2', 'cadcraft:command'),
    request('ok-id3', 'engine.execute', []),
    request('ok-id4', 'engine.execute', 'text'),
    request('ok-id5', 'engine.execute', big),
    { type: 'cadcraft:agent-request', id: 7, method: 'engine.execute', params: {} },
    { type: 'cadcraft:agent-request', id: 'ok-id6', method: 5, params: {} },
    { type: 'cadcraft:agent-request', id: 'ok-id7' },
  ];
  for (const m of bad) t.fromParent(m);
  await tick();
  assert.equal(t.agentCalls.length, 0, JSON.stringify(t.agentCalls.map((c) => c.method)));
  // Each that had a usable id was answered as not run, so the relay is not left waiting.
  for (const r of agentReplies(t.toParent)) assert.equal(r.state, 'not-run');
  // Methods of the allow-list pass.
  for (const method of ['agent.hello', 'app.save', 'cmdline.input', 'cmdline.key', 'cmdline.script', 'drawing.inspect', 'engine.commands', 'engine.execute', 'ui.inspect', 'ui.render', 'ui.screenshot']) {
    t.fromParent(request('m-' + method, method, {}));
    await tick();
  }
  assert.equal(t.agentCalls.length, 11);
});

test('requests run one at a time and only so many wait', async () => {
  let release;
  const t = allowed(setup({ agentRequest: (method) => new Promise((r) => { release = () => r({ ok: true, result: method }); }) }));
  for (let i = 0; i < 12; i++) t.fromParent(request('q' + i));
  await tick();
  const refused = agentReplies(t.toParent).filter((r) => r.state === 'not-run');
  assert.ok(refused.length >= 3, 'the queue is bounded: ' + refused.length);
  assert.equal(t.agentCalls.length, 0 + 0);
  release();
  await tick();
});

test('an agent reply carries ok/result, or error and not-run, cut to a sane size', async () => {
  const t = allowed(
    setup({
      agentRequest: async (method) => {
        if (method === 'agent.hello') return { ok: false, error: 'locked'.repeat(2000), state: 'not-run' };
        if (method === 'cmdline.key') throw new Error('boom');
        return { ok: true, result: { v: 1 } };
      },
    })
  );
  t.fromParent(request('a', 'agent.hello', {}));
  t.fromParent(request('b', 'cmdline.key', { key: 'escape' }));
  t.fromParent(request('c', 'drawing.inspect', {}));
  await tick();
  await tick();
  await tick();
  const [a, b, c] = ['a', 'b', 'c'].map((id) => agentReplies(t.toParent).find((r) => r.id === id));
  assert.equal(a.ok, false);
  assert.equal(a.state, 'not-run');
  assert.ok(a.error.length <= 4000);
  assert.equal(b.ok, false);
  assert.match(b.error, /boom/);
  assert.equal(b.state, undefined);
  assert.deepEqual(c, { type: 'cadcraft:agent-reply', id: 'c', ok: true, result: { v: 1 } });
});

test('a file the editor hands over during an agent request goes to the page as that request\'s save', async () => {
  const bytes = new ArrayBuffer(8);
  let t;
  t = allowed(
    setup({
      agentRequest: async () => {
        t.fromInner({ type: 'cadcraft:agent-file', name: 'Plan.dxf', bytes });
        return { ok: true, result: { name: 'Plan.dxf' } };
      },
    })
  );
  t.fromParent(request('save1', 'app.save', {}));
  await tick();
  await tick();
  const saves = t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save');
  assert.equal(saves.length, 1);
  assert.equal(saves[0].msg.id, 'save1');
  assert.equal(saves[0].msg.name, 'Plan.dxf');
  assert.equal(saves[0].origin, ERP);
  // The reply to the agent waits for the page's answer to the save.
  assert.equal(agentReplies(t.toParent).length, 0);
  t.fromParent({ type: 'cadcraft:agent-save-result', id: 'save1', ok: false, error: 'the plan is locked' });
  await tick();
  const r = agentReplies(t.toParent);
  assert.equal(r.length, 1);
  assert.equal(r[0].ok, false);
  assert.match(r[0].error, /plan is locked/);
  // The generic path never forwards the internal message.
  assert.equal(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-file').length, 0);
});

test('a handed-over file with no agent request running, or from the page, goes nowhere', async () => {
  const t = allowed(setup());
  t.fromInner({ type: 'cadcraft:agent-file', name: 'Plan.dxf', bytes: new ArrayBuffer(4) });
  t.fromParent({ type: 'cadcraft:agent-file', name: 'Plan.dxf', bytes: new ArrayBuffer(4) });
  await tick();
  assert.equal(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save' || m.msg.type === 'cadcraft:agent-file').length, 0);
  assert.equal(t.toInner.filter((m) => m.msg.type === 'cadcraft:agent-file').length, 0);
});

test('bad agent-state values do not switch the editor on', async () => {
  const t = setup();
  t.fromInner({ type: 'cadcraft:ready' });
  for (const m of [{ type: 'cadcraft:agent-state' }, { type: 'cadcraft:agent-state', connected: 'yes', allowed: 'yes' }, { type: 'cadcraft:agent-state', connected: true, allowed: 1 }]) t.fromParent(m);
  t.fromParent(request('r'));
  await tick();
  assert.equal(t.agentCalls.length, 0);
  assert.equal(consents(t.calls).filter((c) => c.allowed === true).length, 0);
});

test('agent state is told to the editor again when it reloads', async () => {
  const t = allowed(setup());
  const first = consents(t.calls).length;
  t.fromInner({ type: 'cadcraft:ready' });
  await tick();
  assert.ok(consents(t.calls).length > first, 'a reloaded editor is told whether a coding agent is allowed');
});

// ---------- review r2 ----------

const fileMsg = (bytes = new ArrayBuffer(8), name = 'Plan.dxf') => ({ type: 'cadcraft:agent-file', name, bytes });

test('a save the page never got is not told as stored: Stop, too big, a second one, none at all', async () => {
  // 1. Stop lands while the request runs: it is answered at once, never as saved.
  let t;
  let release;
  t = allowed(setup({ agentRequest: () => new Promise((r) => { release = r; }) }));
  t.fromParent(request('s1', 'app.save', {}));
  await tick();
  t.fromParent(state(false, false));
  t.fromInner(fileMsg());
  release({ ok: true, result: { name: 'Plan.dxf' } });
  await tick();
  const r1 = agentReplies(t.toParent).filter((r) => r.id === 's1');
  assert.equal(r1.length, 1, 'answered once');
  assert.equal(r1[0].ok, false);
  assert.equal(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save').length, 0);
  // 2. Over the cap.
  t = allowed(setup({ agentRequest: async () => { t.fromInner(fileMsg(new ArrayBuffer(25 * 1024 * 1024 + 1))); return { ok: true, result: {} }; } }));
  t.fromParent(request('s2', 'app.save', {}));
  await tick();
  await tick();
  const r2 = agentReplies(t.toParent).find((r) => r.id === 's2');
  assert.equal(r2.ok, false);
  assert.match(r2.error, /not stored.*25 MiB/);
  assert.equal(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save').length, 0);
  // 3. A second save in the same request: the first is stored, the request says the second was not.
  t = allowed(setup({ agentRequest: async () => { t.fromInner(fileMsg()); t.fromInner(fileMsg()); return { ok: true, result: {} }; } }));
  t.fromParent(request('s3', 'app.save', {}));
  await tick();
  await tick();
  assert.equal(t.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save').length, 1);
  t.fromParent({ type: 'cadcraft:agent-save-result', id: 's3', ok: true });
  await tick();
  const r3 = agentReplies(t.toParent).find((r) => r.id === 's3');
  assert.equal(r3.ok, false);
  assert.match(r3.error, /only one drawing/);
  // 4. An app.save that says ok but handed nothing over.
  t = allowed(setup({ agentRequest: async () => ({ ok: true, result: { name: 'Plan.dxf' } }) }));
  t.fromParent(request('s4', 'app.save', {}));
  await tick();
  const r4 = agentReplies(t.toParent).find((r) => r.id === 's4');
  assert.equal(r4.ok, false);
  assert.match(r4.error, /not stored/);
});

test('a stored save is told as stored, and a file needs allowed and a name and bytes', async () => {
  let t;
  t = allowed(setup({ agentRequest: async () => { t.fromInner(fileMsg()); return { ok: true, result: { name: 'Plan.dxf' } }; } }));
  t.fromParent(request('ok1', 'app.save', {}));
  await tick();
  await tick();
  t.fromParent({ type: 'cadcraft:agent-save-result', id: 'ok1', ok: true });
  await tick();
  assert.equal(agentReplies(t.toParent).find((r) => r.id === 'ok1').ok, true);
  // Not allowed at all: a file from the editor goes nowhere, however it is shaped.
  const u = setup();
  u.fromInner({ type: 'cadcraft:ready' });
  u.fromInner(fileMsg());
  assert.equal(u.toParent.filter((m) => m.msg.type === 'cadcraft:agent-save').length, 0);
});

test('the agent origins belong to one stage: prod has no dev ERP and no localhost, dev has no prod', () => {
  const prod = agentOriginsFor('prod');
  const dev = agentOriginsFor('dev');
  for (const o of prod) assert.ok(!/devapp|-dev|localhost|127\.0\.0\.1/.test(o), o);
  for (const o of dev) assert.ok(!/^https:\/\/(app|erp)\.craneye\.com$|erp-app\.pages\.dev$/.test(o), o);
  assert.equal(stageOfLab('https://craneye-cad-lab.pages.dev'), 'prod');
  assert.equal(stageOfLab('https://craneye-cad-lab-dev.pages.dev'), 'dev');
  assert.equal(stageOfLab('http://localhost:8080'), 'dev');
  assert.equal(stageOfLab('https://cad.example.test'), 'prod');
});

test('a prod lab does not let the dev ERP or localhost drive an agent, and a dev lab does not let prod', async () => {
  for (const [stage, good, bad] of [
    ['prod', 'https://app.craneye.com', ['https://devapp.craneye.com', 'http://localhost:3000', 'http://127.0.0.1:3000', 'https://craneye-erp-app-dev.pages.dev']],
    ['dev', 'https://devapp.craneye.com', ['https://app.craneye.com', 'https://erp.craneye.com', 'https://craneye-erp-app.pages.dev']],
  ]) {
    for (const origin of [good, ...bad]) {
      const t = setup({ search: '?parent=' + encodeURIComponent(origin), stage });
      t.fromInner({ type: 'cadcraft:ready' });
      t.fromParent(state(true), origin);
      t.fromParent(request('x'), origin);
      await tick();
      assert.equal(t.agentCalls.length, origin === good ? 1 : 0, `${stage} lab, parent ${origin}`);
    }
  }
});

test('an allowed-but-not-agent origin (the admin site) cannot drive an agent, and the origin must be the one that framed us', async () => {
  const t = setup({ search: '?parent=' + encodeURIComponent(ADMIN) });
  t.fromInner({ type: 'cadcraft:ready' });
  t.fromParent(state(true), ADMIN);
  t.fromParent(request('a'), ADMIN);
  await tick();
  assert.equal(t.agentCalls.length, 0, 'the admin site ran an agent request');
  // An agent origin that is not the one that framed the editor is refused too.
  const u = setup({ search: '?parent=' + encodeURIComponent('https://app.craneye.com') });
  u.fromInner({ type: 'cadcraft:ready' });
  u.fromParent(state(true), 'https://erp.craneye.com');
  u.fromParent(request('b'), 'https://erp.craneye.com');
  await tick();
  assert.equal(u.agentCalls.length, 0, 'an agent origin that did not frame us ran a request');
});

test('agent.consent is not a method an agent can name', async () => {
  const t = allowed(setup());
  t.fromParent(request('c1', 'agent.consent', { allowed: true, connected: true }));
  await tick();
  assert.equal(t.agentCalls.length, 0);
  assert.equal(agentReplies(t.toParent).find((r) => r.id === 'c1').state, 'not-run');
});

test('a request that never answers is given up on, a duplicate id is one request, and params are plain JSON', async () => {
  // Duplicate ids: once.
  let n = 0;
  const t = allowed(setup({ agentRequest: async () => { n += 1; return { ok: true, result: {} }; } }));
  t.fromParent(request('d1'));
  t.fromParent(request('d1'));
  await tick();
  assert.equal(n, 1);
  assert.equal(agentReplies(t.toParent).filter((r) => r.id === 'd1').length, 1);
  // Params are what was measured: JSON, not whatever the clone carried.
  const seen = [];
  const u = allowed(setup({ agentRequest: async (m, p) => { seen.push(p); return { ok: true, result: {} }; } }));
  u.fromParent(request('p1', 'engine.execute', { a: new Date(0), m: new Map([[1, 2]]), n: { __proto__: null, x: 1 } }));
  await tick();
  assert.equal(Object.getPrototypeOf(seen[0].n), Object.prototype);
  assert.equal(typeof seen[0].a, 'string');
  assert.deepEqual(seen[0].m, {});
});

test('a request the editor never answers is given up on and does not hold the queue', async () => {
  let calls = 0;
  const t = allowed(setup({ runMs: 40, agentRequest: () => { calls += 1; return calls === 1 ? new Promise(() => {}) : Promise.resolve({ ok: true, result: {} }); } }));
  t.fromParent(request('hang'));
  t.fromParent(request('after'));
  await new Promise((r) => setTimeout(r, 120));
  const r = agentReplies(t.toParent);
  assert.equal(r.find((x) => x.id === 'hang').ok, false);
  assert.match(r.find((x) => x.id === 'hang').error, /may have run/);
  assert.equal(r.find((x) => x.id === 'after').ok, true, 'the request behind it never ran');
});
