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

    function markReady() {
      ready = true;
      var q2 = queue;
      queue = [];
      q2.forEach(function (item) { answer(item.line).then(item.reply); });
    }

    function handleMessage(ev) {
      var d = ev.data;
      if (!d || typeof d.type !== 'string' || d.type.indexOf('cadcraft:') !== 0) return;

      if (inner.contentWindow && ev.source === inner.contentWindow && ev.origin === win.location.origin) {
        // inner CADCraft -> outer parent
        if (d.type === 'cadcraft:ready') markReady();
        toParent(d, d.bytes instanceof ArrayBuffer ? [d.bytes] : []);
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

  var api = { createEmbed: createEmbed, controlTarget: controlTarget, allowed: allowed };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.CadcraftEmbed = api;
})(typeof window !== 'undefined' ? window : globalThis);
