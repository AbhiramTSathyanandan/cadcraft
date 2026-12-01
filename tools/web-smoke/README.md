# web-smoke — prove the packaged web build still does what the Craneye ERP relies on

```
node tools/web-package/package.mjs <trunk-dist> <out>      # once, makes the packaged folder
node tools/web-smoke/smoke.mjs <out>
```

No npm dependencies in the script itself (Node 22). It serves `<out>` as the lab origin, serves a
parent page on an origin from `tools/web-embed/embed.js`'s allow-list (`http://localhost:3000`, or
3002/3005 when something already answers on 3000, as the ERP dev server does), starts headless
Chrome (`/Applications/Google Chrome.app/...`, override with `CHROME_BIN`) and drives it over the
DevTools Protocol. One `PASS`/`FAIL` line per check; exit code 1 on any failure. Every process and
temp directory it starts is removed, also on failure. It needs about a minute and a free
`localhost:3000`, `3002` or `3005`.

What it sends is what `erp-webapp/packages/cad-lab` sends: `cadcraft:open` with a `Uint8Array`,
`cadcraft:command` lines `{id, method, params}`, `engine.execute` with `document.bytes`
`{format:'dxf'}` and `exportpdf {paper, landscape, fit}`, and the assistant's control methods.
The control-socket check starts `tools/web-control-relay/relay.mjs` (runs `npm ci` there first
if `ws` is missing) and talks to its TCP port.

`fixtures/sheet.dxf` is a hand-written R2000 drawing: three LINEs and two TEXTs.

A check that fails because the ERP and this build disagree is a finding, not a script bug: the
test then asserts the current behaviour and says which ERP change is needed (see the comment
at the `engine.commands` check).
