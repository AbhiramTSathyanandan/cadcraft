# Craneye CAD test builds

Test builds are for internal testing only. They are not signed by Apple or Microsoft, so each
operating system warns before the first launch.

Craneye CAD asks for a Craneye account (email and password) before the editor opens. Field-crew
accounts and accounts without a workspace are refused with a message. About shows the version,
"Stage: dev" and the signed-in account, and has **Sign out**.

## Install on a Mac (test build, unsigned)

1. Open `craneye-cad-<version>-macos-aarch64.dmg` and drag **Craneye CAD** onto **Applications**.
   (Apple silicon Macs only.)
2. First launch: in Finder, right-click **Craneye CAD** in Applications and choose **Open**, then
   **Open** again. On macOS 15 or later, if there is no Open button: try to open it once, then go to
   System Settings > Privacy & Security and choose **Open Anyway**.
3. Sign in with a devapp.craneye.com account. macOS asks once whether Craneye CAD may use the
   keychain item it just saved: choose **Always Allow**.
4. Each new test build has a new ad-hoc signature, so macOS may ask again after an update (both
   for opening the app and for the keychain).

To remove it: About > Sign out, then drag **Craneye CAD** from Applications to the Bin. Its
settings, recent files and autosave copies are in `~/Library/Application Support/Craneye CAD`;
delete that folder too for a clean start. If you removed the app without signing out, delete the
`com.craneye.cad.dev` item in Keychain Access.

## Install on Windows (test build, unsigned)

1. Run `craneye-cad-<version>-windows-x64.msi`.
2. SmartScreen shows "Windows protected your PC": choose **More info**, then **Run anyway**. The
   installer shows "Unknown publisher"; that is expected for a test build.
3. Craneye CAD appears in the Start menu. `.dxf` and `.dwg` files offer it under **Open with**.

To remove it: About > Sign out, then Settings > Apps > Installed apps > Craneye CAD > Uninstall.
Settings, recent files and autosave copies are in `%APPDATA%\Craneye CAD`. A session left behind
is a `com.craneye.cad.dev` entry in Credential Manager (Windows Credentials).

## Which server a build uses

A build is made for one stage and cannot be switched afterwards. Test builds use the **dev** stage
(devapp.craneye.com accounts) and About shows "Stage: dev". A production build shows no stage.

## Offline use

After a successful online sign-in, Craneye CAD opens without a connection for 30 days; About shows
how many days are left. After that, or if the computer's clock is set earlier than the last online
check, it asks you to sign in again. An open window checks the account once a day; if the account
was signed out everywhere or suspended, the window locks behind a sign-in panel while your
drawings stay open and autosave keeps running.

## What to try

- Sign in, quit, and open again: it goes straight to the editor. A wrong password shows the
  server's message.
- On the Start page, New blank drawing (metric), draw, Save As a `.dxf`, close, and open it again from the
  Start page's Recent list.
- Open a `.dxf` from Finder or Explorer with **Open with > Craneye CAD**, and by double-clicking
  once Craneye CAD is the default for `.dxf`.
- Autosave and recovery: type `savetime 1` at the command line, draw something, wait a little over
  a minute, then force-quit the app (Activity Monitor on a Mac, Task Manager on Windows). On the
  next launch Drawing Recovery lists the drawing and opens it as an unsaved copy.

## Connect a coding agent

Craneye CAD ships a small program, **craneye-cad-mcp**, beside the app. A coding agent (Claude Code,
Cursor, VS Code, Codex, Windsurf ...) starts it, and it connects the agent to the Craneye CAD that
is open and signed in on this computer. It has no drawing engine and no account of its own, and it
refuses to work unless the app is running, signed in and has the switch on.

1. In Craneye CAD choose **Help > Connect a Coding Agent...** and turn on **Let coding agents use
   Craneye CAD**. It is off every time the app starts.
2. Pick the agent's tab and press **Copy setup**. Paste it into the agent as the tab says (for
   Claude Code it is one `claude mcp add` line). It names only the launcher; it holds no secret.
3. Choose a folder the agent may read from and one it saves into, if it should handle files.
   With no folder it can draw but cannot read or save any file. By default the app asks you
   before the agent saves or overwrites a file, and **Edit > Undo Everything the Agent Did**
   takes back everything it changed.

Where the launcher is:

- Mac: `/Applications/Craneye CAD.app/Contents/MacOS/craneye-cad-mcp`
- Windows (installer): the folder the installer chose, next to `cadcraft.exe`. The installer defaults to
  one user, `%LOCALAPPDATA%\Programs\Craneye\CAD\craneye-cad-mcp.exe`; installed for all users it is
  `C:\Program Files\Craneye\CAD\craneye-cad-mcp.exe`. (Portable zip): the same folder as `cadcraft.exe`.

The panel shows the real path of the running install. A dev build's launcher talks only to a dev
app, and a production one only to a production app. `craneye-cad-mcp --status` says whether it can
reach the app and, if not, why (not running, locked, signed out, switched off, field-crew account,
no workspace). **Reset access** in the panel disconnects every agent and makes a new connection
secret; the agents reconnect by themselves.

### What the Windows build does not do

The connection is held to the same rules on Windows as on the Mac, except two things the Rust
standard library alone cannot do: the files `craneye-cad-<stage>-agent.json` and
`cadcraft-control-<port>.token` get the folder ACL of `%LOCALAPPDATA%` (you, SYSTEM and
Administrators) rather than an explicit owner-only ACL, and the loopback port is bound without
`SO_EXCLUSIVEADDRUSE` (that needs a socket crate or `unsafe`, which this repository does not use).
What stands in for them: the launcher opens a discovery or token file as the link itself (`FILE_FLAG_OPEN_REPARSE_POINT`) and refuses it if it is a link or junction (written from the documented semantics, not run on Windows),
and it never sends the token or a request to a program that has not first proved, with an HMAC of a
fresh nonce keyed by the token, that it is the app that wrote the file. A program that merely
shares the port can therefore neither learn the token nor be taken for the app. This has been
checked by reading, not run on Windows.

## Pre-production DMG: Finder information on the bundle's files (open, not fixed)
`hdiutil makehybrid -hfs` writes a `com.apple.FinderInfo` attribute on every file it puts in the image. `codesign --verify --strict --deep` passes on the staged bundle and on a `ditto` copy of it, but fails ("resource fork, Finder information, or similar detritus not allowed") on a copy taken out of the mounted DMG, naming `Contents/MacOS/craneye-cad-mcp` first (the same holds for the main binary and the resources). Clearing the attributes on the staged bundle before `hdiutil` does NOT help (tried: the image adds them again). Running `xattr -cr` on the installed copy does make the strict check pass. Gatekeeper's ordinary check is not `--strict`, and the signature itself is intact, so this is a release-hygiene item, not a security one. Before the production DMG: try an image built another way (`hdiutil create -fs HFS+ -srcfolder`, or an APFS image) and re-run the strict check on a copy taken out of the mounted result, and notarize only a DMG whose contents pass it.
