#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Publish the current version's DMG + ZIP as a GitHub Release.
#
# Usage:
#   apps/alterc-desktop/scripts/release_github.sh
#   RELEASE_NOTES="..." apps/alterc-desktop/scripts/release_github.sh
#
# Requires: gh authenticated with access to the repository, and a prior run of
# bundle_macos.sh so dist/AlterC-<version>-macos-arm64.{dmg,zip} exist.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
VERSION="$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")"
TAG="v${VERSION}"
DIST="$ROOT/dist"
DMG="$DIST/AlterC-${VERSION}-macos-arm64.dmg"
ZIP="$DIST/AlterC-${VERSION}-macos-arm64.zip"

cd "$ROOT"
for f in "$DMG" "$ZIP"; do
  if [[ ! -f "$f" ]]; then
    echo "error: missing $f — run apps/alterc-desktop/scripts/bundle_macos.sh first." >&2
    exit 1
  fi
done

NOTES="${RELEASE_NOTES:-AlterC ${VERSION} for macOS (Apple silicon).

- Install from the DMG (drag AlterC.app into Applications) or unzip the archive.
- Builds are ad-hoc signed and not notarized unless built with a Developer ID identity; on first launch, right-click Open (or allow it in System Settings → Privacy & Security).
- Local speech models and Ollama are optional downloads; Ollama is off by default and no model weights are bundled.
- Request logs stay in Settings → History & logs (off by default); the floating panel shows only the final report.
- TCC permissions (Screen Recording / Accessibility) need to be granted after installing an ad-hoc build.}"

if gh release view "$TAG" >/dev/null 2>&1; then
  gh release upload "$TAG" "$DMG" "$ZIP" --clobber
else
  gh release create "$TAG" "$DMG" "$ZIP" --target main --title "AlterC ${VERSION}" --notes "$NOTES"
fi

gh release view "$TAG" --json url,assets --jq '{url: .url, assets: [.assets[].name]}'
