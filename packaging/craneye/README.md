# Craneye CAD test builds

Test builds are for internal testing only. They are not signed by Apple or Microsoft, so each
operating system warns before the first launch.

**Sign-in is not in this build yet.** The app opens straight into the editor; About shows the
version and "Stage: dev". Builds made after sign-in lands ask for a Craneye account first.

## Install on a Mac (test build, unsigned)

1. Open `craneye-cad-<version>-macos-aarch64.dmg` and drag **Craneye CAD** onto **Applications**.
   (Apple silicon Macs only.)
2. First launch: in Finder, right-click **Craneye CAD** in Applications and choose **Open**, then
   **Open** again. On macOS 15 or later, if there is no Open button: try to open it once, then go to
   System Settings > Privacy & Security and choose **Open Anyway**.
3. Each new test build has a new ad-hoc signature, so macOS may ask again after an update.

To remove it: drag **Craneye CAD** from Applications to the Bin. Its settings, recent files and
autosave copies are in `~/Library/Application Support/Craneye CAD`; delete that folder too for a
clean start.

## Install on Windows (test build, unsigned)

1. Run `craneye-cad-<version>-windows-x64.msi`.
2. SmartScreen shows "Windows protected your PC": choose **More info**, then **Run anyway**. The
   installer shows "Unknown publisher"; that is expected for a test build.
3. Craneye CAD appears in the Start menu. `.dxf` and `.dwg` files offer it under **Open with**.

To remove it: Settings > Apps > Installed apps > Craneye CAD > Uninstall. Settings, recent files
and autosave copies are in `%APPDATA%\Craneye CAD`.

## Which server a build uses

A build is made for one stage and cannot be switched afterwards. Test builds use the **dev** stage
(devapp.craneye.com accounts) and About shows "Stage: dev". A production build shows no stage.

## What to try

- File > New blank drawing (metric), draw, Save As a `.dxf`, close, and open it again from the
  Start page's Recent list.
- Open a `.dxf` from Finder or Explorer with **Open with > Craneye CAD**, and by double-clicking
  once Craneye CAD is the default for `.dxf`.
- Autosave and recovery: type `savetime 1` at the command line, draw something, wait a little over
  a minute, then force-quit the app (Activity Monitor on a Mac, Task Manager on Windows). On the
  next launch Drawing Recovery lists the drawing and opens it as an unsaved copy.
