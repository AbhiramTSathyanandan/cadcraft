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

## A coding agent in the tab (`cadcraft:agent-*`)

The ERP page owns the relay socket and the person's consent (its strip: Connect, Allow, Stop); the
editor only runs what it is told to, under its agent policy (`agent_ui::policy`: one undo step,
no UI input, no files by path on the web, ask before saving, locked refuses). The relay answers
all of this itself; none of it is passed on to the editor frame.

Which origins: one stage's, never a union. `AGENT_ORIGINS` has a prod list (`erp.`, `app.craneye.com`, the prod
`pages.dev` ERP) and a dev list (`devapp.craneye.com`, the dev `pages.dev` ERP, `localhost:3000`). The stage is
`DEPLOY_STAGE` in `embed.js` if the deploy step sets it, else read from the lab's own origin (`localhost` or a
name with a `dev` part is dev; any other lab is prod). So the shared `craneye-cad-lab.pages.dev` is a prod lab:
it trusts no dev ERP and no localhost for coding agents; a dev ERP needs a dev lab (for example
`craneye-cad-lab-dev.pages.dev`) or `DEPLOY_STAGE = 'dev'`. This does not change what `cadcraft:command` accepts.

Stop: when the page says `allowed: false` the editor is told at once. What was only waiting (the save question,
the requests behind it, the relay's queue) is answered "not run"; the request the editor was already running is
answered at once as one that may have run, and a late answer from it is ignored. A request that is not answered
in 120 s is given up on the same way. A save that the page did not store (Stop, over 25 MiB, a second drawing in
one request, or none handed over) is answered "the drawing was not stored", never as saved.

Parent to relay (only from the ERP web origins in `AGENT_ORIGINS`, only the framing window, only
the origin that framed it; anything else is ignored):
- `cadcraft:agent-probe` → `cadcraft:agent-supported {version: 1}` when the editor can take agent requests.
- `cadcraft:agent-state {connected, allowed}` (two booleans). The editor is told (`agent.consent`), and a
  request that waits when `allowed` goes false is answered `not-run`.
- `cadcraft:agent-request {id, method, params}`: `id` 1 to 64 of `[A-Za-z0-9._:-]`, `method` one of the 11 in
  `AGENT_METHODS`, `params` an object up to 8 MiB. Not allowed, malformed, too big, or too many waiting
  (8): `cadcraft:agent-reply {id, ok: false, error, state: 'not-run'}`. Otherwise one at a time through
  `window.cadcraft.agentRequest`, answered `{id, ok: true, result}` or `{id, ok: false, error ≤ 4000 chars}`;
  a request that waited 90 s is not started.
- `cadcraft:agent-save-result {id, ok, error?}`: the page's answer to a save (below).

Editor to parent: `cadcraft:agent-supported`, `cadcraft:agent-reply`, and `cadcraft:agent-save {id, name, bytes}`
for a drawing an agent saved after the person approved it (the editor posts `cadcraft:agent-file` to the relay,
which sends it as the running request's save and holds that request's reply until the page says how it was
stored). Nothing else of this protocol is forwarded from the editor frame.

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
