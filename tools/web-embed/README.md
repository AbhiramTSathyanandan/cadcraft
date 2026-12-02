# web-embed — embed CADCraft in a page on another origin

`embed.html` is a static relay. It frames `/index.html?host=parent` (CADCraft's same-origin
postMessage bridge, see `apps/cadcraft-web/src/host.rs`) and forwards `cadcraft:*` messages
between that frame and an allow-listed parent page on a different origin:

- parent → CADCraft: `{ type: 'cadcraft:open', name, bytes }` (bytes `ArrayBuffer` or `Uint8Array`)
- CADCraft → parent: `cadcraft:ready`, `cadcraft:save { name, bytes }`, `cadcraft:dirty { dirty }`,
  `cadcraft:failed { error }`; plus `cadcraft:embed-ready` from the relay itself when it loads
  with `?parent=<origin>`.

Edit `ALLOWED` in `embed.js` to change which parent origins are accepted.

## Command channel

The relay also drives the editor's page API (`window.cadcraft.request(method, params)`, installed
by `craft-web-api` in the inner frame). The parent posts `{ type: 'cadcraft:command', line }`
where `line` is one JSON object `{ id, method, params }`; the relay answers with
`{ type: 'cadcraft:command-reply', line }`, one JSON object carrying the same `id`:
`{ id, ok: true, result }` or `{ id, ok: false, error }` (the shape of the desktop control
protocol, so `CadLabClient` in the ERP is unchanged). A malformed line gets `{ ok: false, error }`.
Commands sent before the editor posts `cadcraft:ready` are queued until it does. Only the
allow-listed parent can send commands.

## `?control=` (agent control)

`embed.html?control=ws://localhost:7980` (or a bare port) makes the relay open that WebSocket
itself and answer each incoming JSON line through the same page API, replying on the socket; the
other end is `tools/web-control-relay`. Only loopback targets are accepted (`localhost`,
`127.0.0.1`, `[::1]`); anything else is refused and logged. Any page that frames the relay can
make it connect to a loopback socket this way; the local relay is the trust boundary (unchanged).

## Tests

```sh
node --test tools/web-embed/*.test.mjs
```

(No npm dependencies. On Node 22 pass the file; `node --test tools/web-embed/` only works on Node 20.)

Deploy: copy it next to the web build and publish the directory —

```sh
trunk build --release   # in apps/cadcraft-web, or reuse dist/web
cp tools/web-embed/embed.html tools/web-embed/embed.js dist/web/
npx wrangler pages deploy dist/web --project-name craneye-cad-lab --branch main
```
