// Logic of embed.html, kept out of the page so Node tests can load it.
//
// The page frames CADCraft's own `/index.html?host=parent` and is the only thing the inner frame
// sees as its parent. It relays `cadcraft:*` postMessages between that frame and an allow-listed
// outer parent on another origin, and answers control commands through the inner frame's page API
// (`window.cadcraft.request(method, params)`, installed by `craft-web-api`; same origin, so it is
// called directly). Commands arrive two ways, both one JSON line `{id, method, params}`:
//   - `{type:'cadcraft:command', line}` from the outer parent, answered with
//     `{type:'cadcraft:command-reply', line}`;
//   - text frames on `?control=ws://localhost:PORT` (loopback only), answered on the socket.
// A reply is one JSON line carrying the request's id: `{id, ok:true, result}` or
// `{id, ok:false, error}`, the shape the desktop control protocol and the old Rust control link used.
(function (root) {
  'use strict';

  var ALLOWED = [
    'http://localhost:3000', 'http://127.0.0.1:3000', 'http://localhost:3002', 'http://localhost:3005',
    'http://127.0.0.1:3002', 'http://127.0.0.1:3005',
    'https://erp.craneye.com', 'https://app.craneye.com', 'https://devapp.craneye.com',
    'https://admin.craneye.com', 'https://devadmin.craneye.com',
    'https://craneye-erp-app.pages.dev', 'https://craneye-erp-app-dev.pages.dev',
    'https://craneye-admin.pages.dev', 'https://craneye-admin-dev.pages.dev'
  ];

  // The pages that may pair a coding agent with the editor (Task 15): the ERP web origins of ONE stage,
  // exactly. Not the admin sites and not preview deployments: a coding agent reaches the editor only
  // through the page the person signed in to. The prod list has no dev ERP and no localhost.
  var AGENT_ORIGINS = {
    prod: ['https://erp.craneye.com', 'https://app.craneye.com', 'https://craneye-erp-app.pages.dev'],
    dev: ['https://devapp.craneye.com', 'https://craneye-erp-app-dev.pages.dev', 'http://localhost:3000', 'http://127.0.0.1:3000']
  };
  // The stage of this deployment of the lab: the deploy step may set it here ('dev' or 'prod'); left
  // null it is read from the lab's own origin (localhost, or a name with a "dev" part, is dev; every
  // other lab is prod, so a lab that is not marked as dev never trusts the dev ERP or localhost).
  var DEPLOY_STAGE = null;

  function stageOfLab(origin) {
    var host = String(origin || '').replace(/^[a-z]+:\/\//, '').split(/[\/:]/)[0];
    if (host === 'localhost' || host === '127.0.0.1') return 'dev';
    // (".dev" at the end of pages.dev is the host's own suffix, not a stage.)
    return /(^|[.-])dev([.-]|$)/.test(host.replace(/\.pages\.dev$/, '')) ? 'dev' : 'prod';
  }

  function agentOriginsFor(stage) {
    return AGENT_ORIGINS[stage === 'dev' ? 'dev' : 'prod'];
  }
  // The methods a coding agent may call through the page (the page's own list; the editor's agent
  // policy is the gate that matters, this only keeps anything else from ever reaching it).
  var AGENT_METHODS = [
    'agent.hello', 'app.save', 'cmdline.input', 'cmdline.key', 'cmdline.script', 'drawing.inspect',
    'engine.commands', 'engine.execute', 'ui.inspect', 'ui.render', 'ui.screenshot'
  ];
  var AGENT_ID = /^[A-Za-z0-9._:-]{1,64}$/;
  var MAX_AGENT_REQUEST = 8 * 1024 * 1024; // bytes of params
  var MAX_AGENT_FILE = 25 * 1024 * 1024;
  var MAX_AGENT_QUEUE = 8;
  var MAX_AGENT_ERROR = 4000;
  var AGENT_QUEUE_MS = 90000; // a request that waited this long is not started: its caller gave up
  var AGENT_SAVE_MS = 30000;
  var AGENT_RUN_MS = 120000; // a running request that has not answered by then is given up on

  function agentOrigin(origin, stage) {
    return agentOriginsFor(stage).indexOf(origin) !== -1;
  }

  function allowed(origin) {
    if (ALLOWED.indexOf(origin) !== -1) return true;
    return /^https:\/\/[a-z0-9-]+\.craneye-(erp-app|erp-app-dev|admin|admin-dev)\.pages\.dev$/.test(origin);
  }

  // `?control=` as a loopback WebSocket URL, or null. A bare port means ws://localhost:PORT.
  // Loopback is localhost, 127.0.0.1 or [::1] (the rule of the old control_target.rs); a userinfo
  // part ("localhost@evil.com") is refused too, since the connection would go to what follows it.
  function controlTarget(value) {
    var v = String(value == null ? '' : value).trim();
    if (!v) return null;
    var url = /^[0-9]+$/.test(v) ? 'ws://localhost:' + v : v;
    var m = /^wss?:\/\/(.*)$/.exec(url);
    if (!m) return null;
    var authority = m[1].split(/[\/?#]/)[0];
    if (authority.indexOf('@') !== -1) return null;
    var host;
    if (authority.charAt(0) === '[') host = authority.slice(1).split(']')[0];
    else host = authority.split(':')[0];
    return host === 'localhost' || host === '127.0.0.1' || host === '::1' ? url : null;
  }

  function createEmbed(deps) {
    var win = deps.win;
    var inner = deps.inner;
    var WS = deps.WebSocket;
    var search = new URLSearchParams(win.location.search);

    var parentOrigin = null;
    var q = search.get('parent');
    if (q && allowed(q)) parentOrigin = q;

    var ready = false;
    var queue = []; // commands that arrived before the inner frame said cadcraft:ready

    // The coding agent (Task 15). The page owns the relay socket and the person's consent; this is
    // told `{connected, allowed}` and runs requests only while allowed, one at a time, through the
    // editor's agent entry point `window.cadcraft.agentRequest`, which holds them to the agent policy.
    var stage = deps.stage || DEPLOY_STAGE || stageOfLab(win.location.origin);
    var agent = { known: false, connected: false, allowed: false };
    var agentQueue = [];
    var agentRunning = null; // {id, filed: bool, waiting: {reply} | null}

    function toParent(msg, transfer) {
      if (!parentOrigin || win.parent === win) return;
      try {
        win.parent.postMessage(msg, parentOrigin, transfer || []);
      } catch (e) {
        console.error('embed: could not post to parent', e);
      }
    }

    // One request line in, one reply object out. Never throws.
    function answer(line) {
      var msg;
      try {
        msg = JSON.parse(line);
      } catch (e) {
        return Promise.resolve({ ok: false, error: 'bad JSON: ' + (e && e.message) });
      }
      if (!msg || typeof msg !== 'object' || Array.isArray(msg)) {
        return Promise.resolve({ ok: false, error: 'bad request: expected a JSON object' });
      }
      var id = msg.id === undefined ? null : msg.id;
      if (typeof msg.method !== 'string' || !msg.method) {
        return Promise.resolve({ id: id, ok: false, error: 'bad request: missing method' });
      }
      var api = inner.contentWindow && inner.contentWindow.cadcraft;
      if (!api || typeof api.request !== 'function') {
        return Promise.resolve({ id: id, ok: false, error: 'the editor is not ready: window.cadcraft is missing' });
      }
      var params = msg.params === undefined || msg.params === null ? {} : msg.params;
      var call;
      try {
        call = Promise.resolve(api.request(msg.method, params));
      } catch (e) {
        call = Promise.reject(e);
      }
      return call.then(
        function (result) { return { id: id, ok: true, result: result === undefined ? null : result }; },
        function (err) { return { id: id, ok: false, error: (err && err.message) || String(err) }; }
      );
    }

    function submit(line, reply) {
      if (!ready) {
        queue.push({ line: line, reply: reply });
        return;
      }
      answer(line).then(reply);
    }

    // ---- coding agent ----
    function agentApi() {
      var api = inner.contentWindow && inner.contentWindow.cadcraft;
      return api && typeof api.agentRequest === 'function' ? api : null;
    }

    function agentReply(id, ok, rest) {
      toParent(Object.assign({ type: 'cadcraft:agent-reply', id: id, ok: ok }, rest));
    }

    function notRun(id, why) {
      agentReply(id, false, { error: why, state: 'not-run' });
    }

    // Tell the editor whether a coding agent is allowed here (it switches its agent policy on or off).
    function applyConsent() {
      if (!agent.known || !ready) return;
      var api = inner.contentWindow && inner.contentWindow.cadcraft;
      if (!api || typeof api.request !== 'function') return;
      try {
        Promise.resolve(api.request('agent.consent', { allowed: agent.allowed, connected: agent.connected })).catch(function () {});
      } catch (e) { /* the editor is not ready: the next cadcraft:ready asks again */ }
    }

    function cut(text) {
      var s = String(text == null ? 'error' : text);
      return s.length > MAX_AGENT_ERROR ? s.slice(0, MAX_AGENT_ERROR) : s;
    }

    function finishAgent(item, reply, run) {
      // The request was already answered (Stop, or the guard below): what it says now is ignored.
      if (agentRunning !== run) return;
      var send = function (r) {
        if (run.timer) clearTimeout(run.timer);
        agentRunning = null;
        if (r.ok) agentReply(item.id, true, r.result === undefined ? {} : { result: r.result });
        else agentReply(item.id, false, r.state === 'not-run' ? { error: r.error, state: 'not-run' } : { error: r.error });
        pumpAgent();
      };
      // A save that was dropped is never told as stored; nor is an app.save that handed nothing over.
      if (reply.ok && (run.dropped || (run.method === 'app.save' && !run.filed))) {
        send({ ok: false, error: 'the drawing was not stored: ' + (run.dropped || 'the editor handed no drawing to the page') });
        return;
      }
      if (run.filed) {
        // A drawing went to the page: the agent hears how it was stored.
        run.waiting = { reply: reply, send: send };
        var timer = setTimeout(function () {
          if (run.waiting) { run.waiting = null; send({ ok: false, error: 'the page did not say whether the drawing was stored' }); }
        }, AGENT_SAVE_MS);
        if (timer && timer.unref) timer.unref();
        return;
      }
      send(reply);
    }

    function pumpAgent() {
      while (!agentRunning && agentQueue.length) {
        var item = agentQueue.shift();
        if (!agent.allowed) { notRun(item.id, 'the person has not allowed a coding agent in this tab'); continue; }
        if (Date.now() - item.at > AGENT_QUEUE_MS) { notRun(item.id, 'waited too long for its turn in the editor'); continue; }
        var api = agentApi();
        if (!api) { notRun(item.id, 'the editor is not ready for a coding agent'); continue; }
        var run = { id: item.id, method: item.method, filed: false, dropped: null, waiting: null, timer: null };
        agentRunning = run;
        // A request that never answers (a hidden tab, a panic in the editor) must not hold the queue.
        run.timer = setTimeout(function () {
          if (agentRunning !== run) return;
          agentRunning = null;
          agentReply(run.id, false, { error: 'the editor did not answer in time; the request may have run' });
          pumpAgent();
        }, deps.runMs || AGENT_RUN_MS);
        if (run.timer && run.timer.unref) run.timer.unref();
        var call;
        try {
          call = Promise.resolve(api.agentRequest(item.method, item.params));
        } catch (e) {
          call = Promise.reject(e);
        }
        (function (it) {
          call.then(
            function (r) {
              if (r && typeof r === 'object' && r.ok === true) finishAgent(it, { ok: true, result: r.result }, run);
              else finishAgent(it, { ok: false, error: cut(r && r.error), state: r && r.state === 'not-run' ? 'not-run' : undefined }, run);
            },
            function (err) { finishAgent(it, { ok: false, error: cut((err && err.message) || err) }, run); }
          );
        })(item);
      }
    }

    function dropAgentQueue(why) {
      var q3 = agentQueue;
      agentQueue = [];
      q3.forEach(function (it) { notRun(it.id, why); });
      // The request the editor is running is not taken back: it is answered now, as one that may have
      // run, so that nothing waits on it and a late answer is ignored.
      var run = agentRunning;
      if (run) {
        if (run.timer) clearTimeout(run.timer);
        agentRunning = null;
        agentReply(run.id, false, { error: 'stopped while the editor was running it; it may have run' });
      }
    }

    function handleAgentRequest(d) {
      var id = typeof d.id === 'string' && AGENT_ID.test(d.id) ? d.id : null;
      if (id === null) return; // nothing to answer to
      var size = 0;
      var params = d.params === undefined ? {} : d.params;
      var okParams = params !== null && typeof params === 'object' && !Array.isArray(params);
      if (okParams) {
        // What was measured is what is passed on: plain JSON, nothing a structured clone can carry.
        try {
          var text = JSON.stringify(params);
          size = text.length;
          if (size <= MAX_AGENT_REQUEST) params = JSON.parse(text);
        } catch (e) { okParams = false; }
      }
      // The same id twice is one request: the relay settles an id once.
      if (agentQueue.some(function (q) { return q.id === id; }) || (agentRunning && agentRunning.id === id)) return;
      if (typeof d.method !== 'string' || AGENT_METHODS.indexOf(d.method) === -1) return notRun(id, 'not available to a coding agent');
      if (!okParams) return notRun(id, 'bad request: params must be an object');
      if (size > MAX_AGENT_REQUEST) return notRun(id, 'request too large');
      if (!agent.allowed) return notRun(id, 'the person has not allowed a coding agent in this tab');
      if (agentQueue.length >= MAX_AGENT_QUEUE) return notRun(id, 'too many requests are waiting in the editor');
      agentQueue.push({ id: id, method: d.method, params: params, at: Date.now() });
      pumpAgent();
    }

    // A message from the page that framed us. Only the ERP origins, only the framing window.
    function handleAgentFromParent(ev, d) {
      if (ev.source !== win.parent || !agentOrigin(ev.origin, stage) || parentOrigin !== ev.origin) return;
      switch (d.type) {
        case 'cadcraft:agent-probe':
          if (agentApi()) toParent({ type: 'cadcraft:agent-supported', version: 1 });
          return;
        case 'cadcraft:agent-state':
          if (typeof d.allowed !== 'boolean' || typeof d.connected !== 'boolean') return;
          agent.known = true;
          agent.connected = d.connected;
          agent.allowed = d.allowed && d.connected;
          applyConsent();
          if (!agent.allowed) dropAgentQueue('the person stopped the coding agent');
          return;
        case 'cadcraft:agent-request':
          handleAgentRequest(d);
          return;
        case 'cadcraft:agent-save-result':
          if (agentRunning && agentRunning.waiting && d.id === agentRunning.id && typeof d.ok === 'boolean') {
            var w = agentRunning.waiting;
            agentRunning.waiting = null;
            if (d.ok) w.send(w.reply);
            else w.send({ ok: false, error: cut('saving to the plan failed: ' + (typeof d.error === 'string' ? d.error : 'unknown error')) });
          }
          return;
        default:
          return; // anything else of ours is not the page's to send
      }
    }

    // The editor handing the page a drawing while it runs an agent request: the page stores it as
    // that request's save. Only while a request is running and allowed, one file per request.
    function handleAgentFile(d) {
      var run = agentRunning;
      if (!run) return;
      // Whatever is refused here is remembered, so the request is not answered as saved.
      var drop = function (why) { run.dropped = run.dropped || why; };
      if (!agent.allowed) return drop('the coding agent was stopped before the drawing reached the page');
      if (run.filed) return drop('only one drawing can be stored by one request');
      if (typeof d.name !== 'string' || !d.name || d.name.length > 200) return drop('the drawing had no usable name');
      if (!(d.bytes instanceof ArrayBuffer)) return drop('the drawing was not bytes');
      if (d.bytes.byteLength > MAX_AGENT_FILE) return drop('the drawing is larger than 25 MiB');
      agentRunning.filed = true;
      toParent({ type: 'cadcraft:agent-save', id: agentRunning.id, name: d.name, bytes: d.bytes }, [d.bytes]);
    }

    function markReady() {
      ready = true;
      applyConsent();
      var q2 = queue;
      queue = [];
      q2.forEach(function (item) { answer(item.line).then(item.reply); });
    }

    function handleMessage(ev) {
      var d = ev.data;
      if (!d || typeof d.type !== 'string' || d.type.indexOf('cadcraft:') !== 0) return;

      if (inner.contentWindow && ev.source === inner.contentWindow && ev.origin === win.location.origin) {
        // inner CADCraft -> outer parent
        if (d.type === 'cadcraft:agent-file') return handleAgentFile(d);
        // Nothing else of the agent protocol is the editor's to say to the page.
        if (d.type.indexOf('cadcraft:agent-') === 0) return;
        if (d.type === 'cadcraft:ready') markReady();
        toParent(d, d.bytes instanceof ArrayBuffer ? [d.bytes] : []);
        return;
      }

      if (d.type.indexOf('cadcraft:agent-') === 0) {
        // The agent protocol is answered here and never passed on to the editor frame.
        if (ev.source === win.parent) handleAgentFromParent(ev, d);
        return;
      }

      if (ev.source === win.parent && allowed(ev.origin)) {
        // outer parent -> inner CADCraft
        parentOrigin = ev.origin;
        if (d.type === 'cadcraft:command') {
          var line = d.line;
          var reply = function (obj) { toParent({ type: 'cadcraft:command-reply', line: JSON.stringify(obj) }); };
          if (typeof line !== 'string') reply({ ok: false, error: 'bad request: line must be a string' });
          else submit(line, reply);
          return;
        }
        var bytes = d.bytes;
        if (bytes && !(bytes instanceof ArrayBuffer) && bytes.buffer instanceof ArrayBuffer) {
          bytes = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
        }
        var out = Object.assign({}, d, bytes ? { bytes: bytes } : {});
        inner.contentWindow.postMessage(out, win.location.origin, bytes instanceof ArrayBuffer ? [bytes] : []);
      }
    }

    function openControl() {
      var raw = search.get('control');
      if (raw === null) return null;
      var url = controlTarget(raw);
      if (!url) {
        console.error('embed: refusing ?control=' + raw + ' (only ws://localhost, 127.0.0.1 or [::1])');
        return null;
      }
      var socket;
      try {
        socket = new WS(url);
      } catch (e) {
        console.error('embed: could not open control socket ' + url, e);
        return null;
      }
      socket.onmessage = function (ev) {
        if (typeof ev.data !== 'string') return;
        ev.data.split('\n').forEach(function (line) {
          line = line.replace(/\r$/, '');
          if (!line.trim()) return;
          submit(line, function (obj) {
            if (socket.readyState === WS.OPEN) socket.send(JSON.stringify(obj));
          });
        });
      };
      socket.onerror = function () { console.error('embed: control socket error (is the relay running?)'); };
      return socket;
    }

    win.addEventListener('message', handleMessage);
    inner.src = '/index.html?host=parent';
    var socket = openControl();
    if (parentOrigin) toParent({ type: 'cadcraft:embed-ready' });

    return { handleMessage: handleMessage, answer: answer, socket: socket };
  }

  var api = { createEmbed: createEmbed, controlTarget: controlTarget, allowed: allowed, agentOrigin: agentOrigin, stageOfLab: stageOfLab, agentOriginsFor: agentOriginsFor };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.CadcraftEmbed = api;
})(typeof window !== 'undefined' ? window : globalThis);
