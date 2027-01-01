#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Build AlterC.app for macOS (Apple silicon).
#
# Usage:
#   apps/alterc-desktop/scripts/bundle_macos.sh
#   ALTERC_DEV=1 apps/alterc-desktop/scripts/bundle_macos.sh   # AlterC Dev.app
#   ALTERC_PROFILE=debug apps/alterc-desktop/scripts/bundle_macos.sh  # dev bundle
#   ALTERC_RELEASE=1 ALTERC_SIGN_IDENTITY="Developer ID Application: ..." \
#     ALTERC_NOTARY_PROFILE=alterc-notary apps/alterc-desktop/scripts/bundle_macos.sh
#
# The script builds the app with the in-process `gui-v2-native` backend (AX,
# menu mining, input and microphone capture all in AlterC.app), builds the
# .icns from assets/icon.svg, writes Info.plist, signs the app (Developer ID /
# Apple Development or local identity when available, otherwise ad-hoc),
# staples a notarization ticket when ALTERC_NOTARY_PROFILE is set, and writes
# .zip + .dmg under dist/. No model weights are copied into the app bundle.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP_DIR="$ROOT/apps/alterc-desktop"
DIST="$ROOT/dist"
PROFILE="${ALTERC_PROFILE:-release}"
VERSION="$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")"
DEV_MODE="${ALTERC_DEV:-0}"
if [[ "$PROFILE" != "release" && "${ALTERC_DEV:-}" == "" ]]; then
  DEV_MODE=1
fi
if [[ "$DEV_MODE" == "1" ]]; then
  BUNDLE="$DIST/AlterC Dev.app"
  DISPLAY_NAME="AlterC Dev"
  BUNDLE_NAME="AlterC Dev"
  BUNDLE_ID="xyz.altermode.alterc.dev"
  ARTIFACT_STEM="AlterC-${VERSION}-dev-macos-arm64"
else
  BUNDLE="$DIST/AlterC.app"
  DISPLAY_NAME="AlterC"
  BUNDLE_NAME="AlterC"
  BUNDLE_ID="xyz.altermode.alterc"
  ARTIFACT_STEM="AlterC-${VERSION}-macos-arm64"
fi
SIDECAR_BIN="${ALTERC_SIDECARS:-$HOME/.local/bin}"
LEGACY_UI="${ALTERC_LEGACY_UI:-0}"
SIDECARS=(ui-scan ui-act ui-ax ui-app)

cd "$ROOT"

if [[ "${ALTERC_SKIP_BUILD:-0}" != "1" ]]; then
  echo "==> Building alterc-desktop + alterc-mcp ($PROFILE, gui-v2-native)"
  cargo build -p alterc-desktop --bins --profile "$PROFILE" --features gui-v2-native
fi

if [[ "$PROFILE" == "release" ]]; then
  BIN="$ROOT/target/release/alterc-desktop"
  MCP_BIN="$ROOT/target/release/alterc-mcp"
else
  BIN="$ROOT/target/$PROFILE/alterc-desktop"
  MCP_BIN="$ROOT/target/$PROFILE/alterc-mcp"
fi

if [[ ! -x "$BIN" || ! -x "$MCP_BIN" ]]; then
  echo "error: built binaries not found at $BIN / $MCP_BIN" >&2
  exit 1
fi

if [[ "$LEGACY_UI" == "1" ]]; then
  for tool in "${SIDECARS[@]}"; do
    if [[ ! -x "$SIDECAR_BIN/$tool" ]]; then
      echo "error: ALTERC_LEGACY_UI=1 needs $SIDECAR_BIN/$tool." >&2
      echo "Run ./scripts/install.sh once, or leave legacy UI off (the default uses in-process AX)." >&2
      exit 1
    fi
  done
fi

echo "==> Creating $BUNDLE"
rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"

cp "$BIN" "$BUNDLE/Contents/MacOS/AlterC"
cp "$MCP_BIN" "$BUNDLE/Contents/MacOS/alterc-mcp"
chmod 755 "$BUNDLE/Contents/MacOS/AlterC" "$BUNDLE/Contents/MacOS/alterc-mcp"

if [[ "$LEGACY_UI" == "1" ]]; then
  mkdir -p "$BUNDLE/Contents/Resources/bin"
  for tool in "${SIDECARS[@]}"; do
    cp "$SIDECAR_BIN/$tool" "$BUNDLE/Contents/Resources/bin/$tool"
    chmod 755 "$BUNDLE/Contents/Resources/bin/$tool"
  done
  echo "    note: ALTERC_LEGACY_UI=1 copied debug sidecars; TCC grants may not reach them. Never use this mode to validate permissions."
else
  echo "    no sidecars or model weights in the bundle: AX/menus/input/microphone run in-process"
fi

echo "==> Building AppIcon.icns"
ICON_BUILD="$DIST/.icon-build"
rm -rf "$ICON_BUILD"
mkdir -p "$ICON_BUILD/AppIcon.iconset"
magick -background none "$APP_DIR/assets/icon.svg" -resize 1024x1024 "$ICON_BUILD/icon_1024.png"
for spec in "16 icon_16x16" "32 icon_16x16@2x" "32 icon_32x32" "64 icon_32x32@2x" "128 icon_128x128" "256 icon_128x128@2x" "256 icon_256x256" "512 icon_256x256@2x" "512 icon_512x512"; do
  size="${spec%% *}"
  name="${spec#* }"
  sips -z "$size" "$size" "$ICON_BUILD/icon_1024.png" --out "$ICON_BUILD/AppIcon.iconset/$name.png" >/dev/null
done
cp "$ICON_BUILD/icon_1024.png" "$ICON_BUILD/AppIcon.iconset/icon_512x512@2x.png"
iconutil -c icns "$ICON_BUILD/AppIcon.iconset" -o "$BUNDLE/Contents/Resources/AppIcon.icns"
rm -rf "$ICON_BUILD"

echo "==> Writing Info.plist"
cat > "$BUNDLE/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>$DISPLAY_NAME</string>
  <key>CFBundleExecutable</key>
  <string>AlterC</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$BUNDLE_NAME</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$VERSION</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key>
  <string>14.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>AlterC records your voice so spoken commands can be transcribed into the composer.</string>
  <key>NSRemindersFullAccessUsageDescription</key>
  <string>AlterC creates reminders you ask for (for example “remind me in 15 minutes to call Ali”) in your Reminders lists.</string>
  <key>NSRemindersUsageDescription</key>
  <string>AlterC creates reminders you ask for in your Reminders lists.</string>
  <key>NSAppleEventsUsageDescription</key>
  <string>AlterC uses System Events or Reminders automation only for commands you request, such as switching appearance or creating a reminder when the primary API is unavailable.</string>
  <key>NSHumanReadableCopyright</key>
  <string>© 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Licensed under AGPL-3.0-or-later.</string>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
PLIST
plutil -lint "$BUNDLE/Contents/Info.plist" >/dev/null

# Prefer an explicit identity, then a real Developer ID, then Apple Development.
# A stable signing identity keeps macOS TCC grants (Screen Recording,
# Accessibility) across rebuilds; ad-hoc signatures change every build and reset
# those grants. There is no identity on every machine, so ad-hoc stays the
# fallback and the script prints a warning instead of failing.
LOCAL_CN="${ALTERC_LOCAL_SIGN_CN:-AlterC Local Signing}"
SIGN_IDENTITY="${ALTERC_SIGN_IDENTITY:-}"
SIGN_MODE="developer"
if [[ "$DEV_MODE" == "1" && -z "$SIGN_IDENTITY" ]]; then
  if security find-identity -v -p codesigning "$HOME/Library/Keychains/login.keychain-db" 2>/dev/null | grep -Fq "\"$LOCAL_CN\""; then
    SIGN_IDENTITY="$LOCAL_CN"
    SIGN_MODE="local"
    echo "==> Dev bundle uses local signing identity: $SIGN_IDENTITY (run local_signing.sh once if missing)"
  fi
fi
if [[ -z "$SIGN_IDENTITY" ]]; then
  SIGN_IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/Developer ID Application/{print $2; exit}')"
fi
if [[ -z "$SIGN_IDENTITY" ]]; then
  SIGN_IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null | awk -F'"' '/Apple Development/{print $2; exit}')"
fi
if [[ -z "$SIGN_IDENTITY" ]]; then
  # Local self-signed identity for this Mac only (see local_signing.sh).
  if [[ "${ALTERC_LOCAL_SIGN:-0}" == "1" ]] && ! security find-identity -v -p codesigning "$HOME/Library/Keychains/login.keychain-db" 2>/dev/null | grep -Fq "\"$LOCAL_CN\""; then
    echo "error: ALTERC_LOCAL_SIGN=1 but '$LOCAL_CN' is not a valid codesigning identity; run apps/alterc-desktop/scripts/local_signing.sh first." >&2
    exit 1
  fi
  if security find-identity -v -p codesigning "$HOME/Library/Keychains/login.keychain-db" 2>/dev/null | grep -Fq "\"$LOCAL_CN\""; then
    SIGN_IDENTITY="$LOCAL_CN"
    SIGN_MODE="local"
  else
    SIGN_IDENTITY="-"
    SIGN_MODE="adhoc"
  fi
fi

if [[ "$SIGN_MODE" == "adhoc" ]]; then
  if [[ "${ALTERC_RELEASE:-0}" == "1" ]]; then
    echo "error: ALTERC_RELEASE=1 requires a stable non-ad-hoc signing identity (set ALTERC_SIGN_IDENTITY and import the certificate)." >&2
    exit 1
  fi
  echo "==> Ad-hoc signing (no Developer ID / Apple Development / local identity found)"
elif [[ "$SIGN_MODE" == "local" ]]; then
  echo "==> Signing with local identity: $SIGN_IDENTITY (this Mac only; no notarization, no hardened runtime)"
else
  echo "==> Signing with: $SIGN_IDENTITY"
fi

sign_one() {
  local target="$1"
  if [[ "$SIGN_MODE" == "adhoc" ]]; then
    codesign --force --sign - --timestamp=none "$target" >/dev/null
  elif [[ "$SIGN_MODE" == "local" ]]; then
    # Self-signed local identity: no timestamp server, no notarization.
    # Hardened runtime is intentionally off until verified with a local cert.
    codesign --force --sign "$SIGN_IDENTITY" --timestamp=none "$target" >/dev/null
  else
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$target" >/dev/null
  fi
}
if [[ "$LEGACY_UI" == "1" ]]; then
  for tool in "${SIDECARS[@]}"; do
    sign_one "$BUNDLE/Contents/Resources/bin/$tool"
  done
fi
sign_one "$BUNDLE/Contents/MacOS/alterc-mcp"
sign_one "$BUNDLE/Contents/MacOS/AlterC"
if [[ "$SIGN_MODE" == "adhoc" ]]; then
  codesign --force --deep --sign - --timestamp=none "$BUNDLE" >/dev/null
elif [[ "$SIGN_MODE" == "local" ]]; then
  codesign --force --deep --sign "$SIGN_IDENTITY" --timestamp=none "$BUNDLE" >/dev/null
else
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$BUNDLE" >/dev/null
fi
codesign --verify --deep --strict "$BUNDLE"
if [[ "$SIGN_MODE" == "adhoc" ]]; then
  echo "    signature ok (ad-hoc)"
  echo "    note: Screen Recording / Accessibility grants reset after each ad-hoc rebuild."
  echo "          Run apps/alterc-desktop/scripts/local_signing.sh once (free, this Mac only),"
  echo "          or set ALTERC_SIGN_IDENTITY, to keep TCC/Keychain grants across rebuilds."
elif [[ "$SIGN_MODE" == "local" ]]; then
  echo "    signature ok (local: $SIGN_IDENTITY)"
  echo "    note: this identity is trusted only on this Mac; public distribution still needs Developer ID + notarization."
else
  echo "    signature ok ($SIGN_IDENTITY)"
fi
echo "    designated requirement:"
codesign -d -r- "$BUNDLE" 2>&1 | grep -E "^designated|^# designated" | sed 's/^/      /' || true

if [[ -n "${ALTERC_NOTARY_PROFILE:-}" ]]; then
  if [[ "$SIGN_MODE" != "developer" ]]; then
    echo "error: ALTERC_NOTARY_PROFILE is set but the app is ad-hoc/local signed; notarization needs a Developer ID identity." >&2
    exit 1
  fi
  echo "==> Notarizing with keychain profile: $ALTERC_NOTARY_PROFILE"
  NOTARY_ZIP="$DIST/.notary-submit.zip"
  rm -f "$NOTARY_ZIP"
  ditto -c -k --sequesterRsrc --keepParent "$BUNDLE" "$NOTARY_ZIP"
  xcrun notarytool submit "$NOTARY_ZIP" --keychain-profile "$ALTERC_NOTARY_PROFILE" --wait
  rm -f "$NOTARY_ZIP"
  xcrun stapler staple "$BUNDLE"
  xcrun stapler validate "$BUNDLE"
  echo "    notarization ticket stapled"
fi

ZIP="$DIST/${ARTIFACT_STEM}.zip"
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$BUNDLE" "$ZIP"

if [[ "$DEV_MODE" != "1" ]]; then
  echo "==> Building DMG"
  DMG="$DIST/${ARTIFACT_STEM}.dmg"
  STAGE="$DIST/.dmg-stage"
  rm -rf "$STAGE" "$DMG"
  mkdir -p "$STAGE"
  cp -R "$BUNDLE" "$STAGE/AlterC.app"
  ln -s /Applications "$STAGE/Applications"
  hdiutil create -volname "AlterC ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO -fs HFS+ "$DMG" >/dev/null
  rm -rf "$STAGE"
  hdiutil verify "$DMG" >/dev/null
fi

echo
echo "Built:"
if [[ "$DEV_MODE" == "1" ]]; then
  du -sh "$BUNDLE" "$ZIP"
  echo "  $BUNDLE"
  echo "  $ZIP"
else
  du -sh "$BUNDLE" "$ZIP" "$DMG"
  echo "  $BUNDLE"
  echo "  $ZIP"
  echo "  $DMG"
fi
echo
echo "Run:  open \"$BUNDLE\""
if [[ "$DEV_MODE" != "1" ]]; then
  echo "Ship: apps/alterc-desktop/scripts/release_github.sh"
fi
