#!/usr/bin/env bash
# Build AlterC.app for macOS (Apple silicon).
#
# Usage:
#   apps/alterc-desktop/scripts/bundle_macos.sh
#   ALTERC_PROFILE=debug apps.../bundle_macos.sh   # faster, not for sharing
#   ALTERC_SIGN_IDENTITY="Developer ID Application: ..." \
#     ALTERC_NOTARY_PROFILE=alterc-notary apps.../bundle_macos.sh
#
# The script compiles the Rust app, copies the four Swift sidecars and the
# optional 5.2 MB detector into the bundle, builds the .icns from assets/icon.svg,
# writes Info.plist, signs the app (Developer ID / Apple Development when
# available, otherwise ad-hoc), staples a notarization ticket when
# ALTERC_NOTARY_PROFILE is set, and writes .zip + .dmg under dist/.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP_DIR="$ROOT/apps/alterc-desktop"
DIST="$ROOT/dist"
BUNDLE="$DIST/AlterC.app"
PROFILE="${ALTERC_PROFILE:-release}"
VERSION="$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")"
SIDECAR_BIN="${ALTERC_SIDECARS:-$HOME/.local/bin}"
MODEL_SRC="${ALTERC_MODEL:-$HOME/.local/share/local-eyes}"
SIDECARS=(ui-scan ui-act ui-ax ui-app)

cd "$ROOT"

if [[ "${ALTERC_SKIP_BUILD:-0}" != "1" ]]; then
  echo "==> Building alterc-desktop + alterc-mcp ($PROFILE)"
  cargo build -p alterc-desktop --bins --profile "$PROFILE"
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

for tool in "${SIDECARS[@]}"; do
  if [[ ! -x "$SIDECAR_BIN/$tool" ]]; then
    echo "error: sidecar $SIDECAR_BIN/$tool is missing." >&2
    echo "Run ./scripts/install.sh from the repository root once, then re-run this script." >&2
    exit 1
  fi
done

echo "==> Creating $BUNDLE"
rm -rf "$BUNDLE"
mkdir -p \
  "$BUNDLE/Contents/MacOS" \
  "$BUNDLE/Contents/Resources/bin" \
  "$BUNDLE/Contents/Resources/models"

cp "$BIN" "$BUNDLE/Contents/MacOS/AlterC"
cp "$MCP_BIN" "$BUNDLE/Contents/MacOS/alterc-mcp"
chmod 755 "$BUNDLE/Contents/MacOS/AlterC" "$BUNDLE/Contents/MacOS/alterc-mcp"

for tool in "${SIDECARS[@]}"; do
  cp "$SIDECAR_BIN/$tool" "$BUNDLE/Contents/Resources/bin/$tool"
  chmod 755 "$BUNDLE/Contents/Resources/bin/$tool"
done

echo "==> Compiling alterc-system (permissions + Apple Speech helper)"
SWIFT_LOG="$DIST/.swift-build.log"
if ! xcrun swiftc -O \
  -framework Foundation -framework AVFoundation -framework Speech \
  -framework CoreGraphics -framework ApplicationServices \
  "$APP_DIR/swift/alterc_system.swift" \
  -o "$BUNDLE/Contents/Resources/bin/alterc-system" >"$SWIFT_LOG" 2>&1; then
  cat "$SWIFT_LOG" >&2
  exit 1
fi
rm -f "$SWIFT_LOG"
chmod 755 "$BUNDLE/Contents/Resources/bin/alterc-system"

if [[ -d "$MODEL_SRC/model.mlmodelc" ]]; then
  cp -R "$MODEL_SRC/model.mlmodelc" "$BUNDLE/Contents/Resources/models/model.mlmodelc"
  if [[ -f "$MODEL_SRC/LICENSE-rocuronium" ]]; then
    cp "$MODEL_SRC/LICENSE-rocuronium" "$BUNDLE/Contents/Resources/models/LICENSE-rocuronium"
  fi
  echo "    bundled detector: $(du -sh "$BUNDLE/Contents/Resources/models" | awk '{print $1}')"
else
  echo "    warning: $MODEL_SRC/model.mlmodelc not found; ui-scan will run OCR without the detector" >&2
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
  <string>AlterC</string>
  <key>CFBundleExecutable</key>
  <string>AlterC</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundleIdentifier</key>
  <string>xyz.altermode.alterc</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>AlterC</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$VERSION</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.productivity</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>AlterC records your voice so spoken commands can be transcribed into the composer.</string>
  <key>NSSpeechRecognitionUsageDescription</key>
  <string>AlterC uses Apple Speech to turn spoken commands into text in the composer.</string>
  <key>NSHumanReadableCopyright</key>
  <string>© 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Private preview.</string>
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
for tool in "${SIDECARS[@]}"; do
  sign_one "$BUNDLE/Contents/Resources/bin/$tool"
done
sign_one "$BUNDLE/Contents/Resources/bin/alterc-system"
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

ZIP="$DIST/AlterC-${VERSION}-macos-arm64.zip"
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$BUNDLE" "$ZIP"

echo "==> Building DMG"
DMG="$DIST/AlterC-${VERSION}-macos-arm64.dmg"
STAGE="$DIST/.dmg-stage"
rm -rf "$STAGE" "$DMG"
mkdir -p "$STAGE"
cp -R "$BUNDLE" "$STAGE/AlterC.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "AlterC ${VERSION}" -srcfolder "$STAGE" -ov -format UDZO -fs HFS+ "$DMG" >/dev/null
rm -rf "$STAGE"
hdiutil verify "$DMG" >/dev/null

echo
echo "Built:"
du -sh "$BUNDLE" "$ZIP" "$DMG"
echo "  $BUNDLE"
echo "  $ZIP"
echo "  $DMG"
echo
echo "Run:  open \"$BUNDLE\""
echo "Ship: apps/alterc-desktop/scripts/release_github.sh"
