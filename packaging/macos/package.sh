#!/usr/bin/env bash
# Build, sign and (optionally) notarize the macOS release artifact:
#
#   $DIST/craneye-cad-<version>-macos-<arch>.dmg       Craneye CAD.app on a drag-to-Applications DMG
#
# craneye: the CLI is not packaged (it would be the product without the sign-in); the coding agent
# launcher (craneye-cad-mcp) is, inside the bundle beside the app, built for the same stage in the
# same cargo build. <version> is Craneye CAD's own (brand::VERSION). CRANEYE_STAGE=dev|prod picks
# the server the build talks to.
#
# Usage: CRANEYE_STAGE=dev packaging/macos/package.sh [--arch universal|aarch64|x86_64] [--skip-build]
#
# Signing (env):
#   MACOS_SIGN_IDENTITY   codesign identity (name or SHA-1). Default "-" = ad-hoc (local testing;
#                         Gatekeeper will reject the result on other Macs). In CI, import-cert.sh sets it.
#   MACOS_KEYCHAIN        keychain holding the identity (optional)
# Notarization (env; all three needed, and a real identity):
#   APPLE_ID, APPLE_PASSWORD (app-specific password), APPLE_TEAM_ID
set -euo pipefail
# craneye: a package must name its stage; nothing is chosen by default.
: "${CRANEYE_STAGE:?CRANEYE_STAGE is required: dev or prod (test builds use dev)}"
case "$CRANEYE_STAGE" in dev | prod) ;; *) echo "CRANEYE_STAGE must be dev or prod, not $CRANEYE_STAGE" >&2; exit 2 ;; esac
export CRANEYE_STAGE
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/macos"

ARCH=universal
SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h | --help) sed -n '2,19p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$ARCH" in
  universal) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin) ;;
  aarch64) TARGETS=(aarch64-apple-darwin) ;;
  x86_64) TARGETS=(x86_64-apple-darwin) ;;
  *) echo "unknown --arch $ARCH" >&2; exit 2 ;;
esac

# Keep in sync with LSMinimumSystemVersion in Info.plist.in.
export MACOSX_DEPLOYMENT_TARGET=11.0
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
# craneye: Craneye CAD's own version (brand::VERSION), not the CADCraft workspace version.
VERSION="$(sed -n 's/^pub const VERSION: &str = "\(.*\)";$/\1/p' "$ROOT/crates/ui-egui/src/brand.rs")"
[[ -n "$VERSION" ]] || { echo "error: no VERSION in crates/ui-egui/src/brand.rs" >&2; exit 1; }
SHORT_VERSION="${VERSION%%-*}"
WORK="$CARGO_TARGET_DIR/macos-package"
# craneye: the bundle, its executable and icon, and the DMG volume are named Craneye CAD.
APP="$WORK/Craneye CAD.app"
# craneye: a prod package says so in its file name; dev keeps the plain name.
STAGE_SUFFIX=""; [[ "$CRANEYE_STAGE" = prod ]] && STAGE_SUFFIX="-prod"
DMG="$DIST/craneye-cad-$VERSION-macos-$ARCH$STAGE_SUFFIX.dmg"

NOTARIZE=0
if [[ "$IDENTITY" = "-" ]]; then
  warn "macOS: ad-hoc signing (no MACOS_SIGN_IDENTITY); artifacts are not notarized"
elif [[ -n "${APPLE_ID:-}" ]] && [[ -n "${APPLE_PASSWORD:-}" ]] && [[ -n "${APPLE_TEAM_ID:-}" ]]; then
  NOTARIZE=1
else
  warn "macOS: APPLE_ID / APPLE_PASSWORD / APPLE_TEAM_ID incomplete; signed but not notarized"
fi

echo "==> Craneye CAD $VERSION ($CRANEYE_STAGE) for macOS ($ARCH), identity: $IDENTITY, notarize: $NOTARIZE"

# ---- build -------------------------------------------------------------------------------------
if [[ "$SKIP_BUILD" = 0 ]]; then
  args=()
  for t in "${TARGETS[@]}"; do args+=(--target "$t"); done
  (cd "$ROOT" && cargo build --release --locked -p cadcraft -p craneye-cad-mcp "${args[@]}") # craneye: the launcher too, for the same stage
fi

rm -rf "$WORK"
mkdir -p "$WORK/bin"
for bin in cadcraft craneye-cad-mcp; do # craneye: the app and the coding agent launcher
  inputs=()
  for t in "${TARGETS[@]}"; do inputs+=("$CARGO_TARGET_DIR/$t/release/$bin"); done
  lipo -create -output "$WORK/bin/$bin" "${inputs[@]}"
  lipo -info "$WORK/bin/$bin"
done

# ---- signing helpers ---------------------------------------------------------------------------
sign() {
  # Hardened runtime + secure timestamp for a real identity; ad-hoc can't be timestamped.
  local ts=(--timestamp)
  [[ "$IDENTITY" = "-" ]] && ts=(--timestamp=none)
  local kc=()
  [[ -n "${MACOS_KEYCHAIN:-}" ]] && kc=(--keychain "$MACOS_KEYCHAIN")
  codesign --force --sign "$IDENTITY" ${kc[@]+"${kc[@]}"} "${ts[@]}" "$@"
}

# `stapler staple` and `stapler validate` both fetch the ticket from Apple's CloudKit, and a dropped
# connection there (NSURLErrorDomain -1005, "Error 68") fails them although notarization worked.
# Both are idempotent, so retry with a pause; a missing or bad ticket still fails every try.
stapler_retry() {
  local try
  for try in 1 2 3 4; do
    xcrun stapler "$1" "$2" && return 0
    [[ "$try" = 4 ]] && break
    echo "stapler $1 failed (try $try of 4); retrying in $((try * 20)) s" >&2
    sleep $((try * 20))
  done
  echo "error: stapler $1 $(basename "$2") failed 4 times" >&2
  exit 1
}

notarize() {
  local file="$1" out id status
  echo "==> notarizing $(basename "$file") (this can take a few minutes)"
  out="$(xcrun notarytool submit "$file" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
    --team-id "$APPLE_TEAM_ID" --wait --timeout 1h --output-format json)" || true
  echo "$out"
  id="$(printf '%s' "$out" | plutil -extract id raw -o - - 2>/dev/null || true)"
  status="$(printf '%s' "$out" | plutil -extract status raw -o - - 2>/dev/null || true)"
  if [[ "$status" != "Accepted" ]]; then
    if [[ -n "$id" ]]; then
      xcrun notarytool log "$id" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" || true
    fi
    echo "error: notarization of $(basename "$file") failed (status: ${status:-unknown})" >&2
    exit 1
  fi
}

# ---- Craneye CAD.app ----------------------------------------------------------------------------
echo "==> assembling $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# Executable and icon carry the display name (CFBundleExecutable / CFBundleIconFile).
cp "$WORK/bin/cadcraft" "$APP/Contents/MacOS/Craneye CAD"
# craneye: the coding agent launcher, a console program beside the app: no engine session, no account.
cp "$WORK/bin/craneye-cad-mcp" "$APP/Contents/MacOS/craneye-cad-mcp"
cp "$ROOT/assets/app-icon/cadcraft.icns" "$APP/Contents/Resources/Craneye CAD.icns"
# The licences and the bundled dependency font notices are installed before the app is signed.
cp "$ROOT/LICENSE-MIT" "$ROOT/LICENSE-APACHE" "$ROOT/NOTICE" "$ROOT/ATTRIBUTION.md" \
  "$APP/Contents/Resources/"
# Licences of the embedded craft-fonts fonts (only when built with CRAFT_FONTS_DIR).
copy_font_licences "$APP/Contents/Resources"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/$SHORT_VERSION/g" \
  -e "s/@BUILD_SHA@/${CADCRAFT_BUILD_SHA:-unknown}/g" \
  "$HERE/Info.plist.in" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
printf 'APPL????' >"$APP/Contents/PkgInfo"

# Sign inside-out: nested code first, then the bundle itself (no --deep on the final signature).
# Nested code is the main executable and (craneye) the coding agent launcher.
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP/Contents/MacOS/Craneye CAD"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP/Contents/MacOS/craneye-cad-mcp"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP"
codesign --verify --strict --deep --verbose=2 "$APP"

if [[ "$NOTARIZE" = 1 ]]; then
  ditto -c -k --keepParent "$APP" "$WORK/craneye-cad-notarize.zip"
  notarize "$WORK/craneye-cad-notarize.zip"
  stapler_retry staple "$APP"
  stapler_retry validate "$APP"
  spctl --assess --type execute -vvv "$APP"
fi

# ---- DMG ---------------------------------------------------------------------------------------
echo "==> building $DMG"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/Craneye CAD.app"
ln -s /Applications "$STAGE/Applications"
# Finder window layout: background, icon size and positions (packaging/macos/dmg/README.md).
mkdir -p "$STAGE/.background"
cp "$HERE/dmg/background.tiff" "$STAGE/.background/background.tiff"
cp "$HERE/dmg/dmg-layout.DS_Store" "$STAGE/.DS_Store"
rm -f "$DMG" "$WORK/raw.dmg"
# craneye: `hdiutil create -fs HFS+ -srcfolder` keeps the bundle's files as they are, so the app
# copied out of the image still passes `codesign --verify --strict`. `makehybrid` puts a
# com.apple.FinderInfo attribute on every file, which fails that check (CRANEYE-PATCHES.md), but it
# attaches no device, so it is the fallback where `create` fails ("Resource busy" on CI runners,
# hangs in sandboxed sessions). The volume name has no version: .DS_Store finds the background
# through an alias that includes it.
CREATED=hybrid
if hdiutil create -fs HFS+ -volname "Craneye CAD" -srcfolder "$STAGE" -format UDZO -imagekey zlib-level=9 -ov "$DMG"; then
  CREATED=create
else
  echo "WARNING: hdiutil create failed; falling back to makehybrid (files in the image carry Finder information)" >&2
  rm -f "$DMG"
  hdiutil makehybrid -hfs -hfs-volume-name "Craneye CAD" -hfs-openfolder "$STAGE" -o "$WORK/raw.dmg" "$STAGE"
  hdiutil convert "$WORK/raw.dmg" -format UDZO -imagekey zlib-level=9 -o "$DMG"
  rm -f "$WORK/raw.dmg"
fi
# The app as a person gets it: copied out of the mounted image, then checked strictly.
CHECK="$WORK/dmg-check"
rm -rf "$CHECK"; mkdir -p "$CHECK/mnt"
hdiutil attach -readonly -nobrowse -mountpoint "$CHECK/mnt" "$DMG" >/dev/null
ditto "$CHECK/mnt/Craneye CAD.app" "$CHECK/Craneye CAD.app"
hdiutil detach "$CHECK/mnt" >/dev/null
if codesign --verify --strict --deep "$CHECK/Craneye CAD.app"; then
  echo "==> the app copied out of the image passes codesign --strict ($CREATED)"
elif [[ "$CREATED" = create ]]; then
  echo "the app copied out of the image fails codesign --strict" >&2; exit 1
else
  echo "WARNING: the app copied out of the image fails codesign --strict (makehybrid fallback)" >&2
fi
rm -rf "$CHECK"
sign "$DMG"
codesign --verify --strict --verbose=2 "$DMG"
if [[ "$NOTARIZE" = 1 ]]; then
  notarize "$DMG"
  stapler_retry staple "$DMG"
  stapler_retry validate "$DMG"
  spctl --assess --type open --context context:primary-signature -vvv "$DMG"
fi

echo "==> done"
ls -lh "$DMG"
