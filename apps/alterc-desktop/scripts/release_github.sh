#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Local fallback to publish the current version's release assets with gh.
# The preferred path is .github/workflows/release.yml on a v* tag.
#
# Usage:
#   apps/alterc-desktop/scripts/release_github.sh
#   RELEASE_NOTES="..." apps/alterc-desktop/scripts/release_github.sh
#
# Requires: gh authenticated with repo access and a prior run of
# bundle_macos.sh so dist/AlterC-<version>-macos-arm64.{dmg,zip} exist.
# Builds the AGPL source archive from the tag (or HEAD when missing locally),
# copies the third-party license bundle, generates a CycloneDX SBOM and
# SHA256SUMS-<version>.txt before creating/updating the GitHub Release.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
VERSION="$(awk -F'"' '/^version = /{print $2; exit}' "$ROOT/Cargo.toml")"
TAG="v${VERSION}"
DIST="$ROOT/dist"
DMG="$DIST/AlterC-${VERSION}-macos-arm64.dmg"
ZIP="$DIST/AlterC-${VERSION}-macos-arm64.zip"
SOURCE="$DIST/AlterC-${VERSION}-source.tar.gz"
LICENSE_BUNDLE="$DIST/third-party-license-texts.tar.gz"
SBOM="$DIST/AlterC-${VERSION}-sbom.cdx.json"
SUMS="$DIST/SHA256SUMS-${VERSION}.txt"

cd "$ROOT"
for f in "$DMG" "$ZIP"; do
  if [[ ! -f "$f" ]]; then
    echo "error: missing $f — run apps/alterc-desktop/scripts/bundle_macos.sh first." >&2
    exit 1
  fi
done

if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  git archive --format=tar.gz --prefix="AlterC-${VERSION}/" -o "$SOURCE" "$TAG"
else
  echo "warning: tag $TAG not found locally; archiving HEAD instead" >&2
  git archive --format=tar.gz --prefix="AlterC-${VERSION}/" -o "$SOURCE" HEAD
fi
cp "$ROOT/docs/third-party-license-texts.tar.gz" "$LICENSE_BUNDLE"
python3 "$ROOT/apps/alterc-desktop/scripts/generate_sbom.py" "$SBOM"
(
  cd "$DIST"
  shasum -a 256 \
    "AlterC-${VERSION}-macos-arm64.zip" \
    "AlterC-${VERSION}-macos-arm64.dmg" \
    "AlterC-${VERSION}-source.tar.gz" \
    "third-party-license-texts.tar.gz" \
    "AlterC-${VERSION}-sbom.cdx.json" > "SHA256SUMS-${VERSION}.txt"
)

if [[ -z "${RELEASE_NOTES:-}" ]]; then
  NOTES_FILE="$ROOT/docs/RELEASE-v${VERSION}.md"
  if [[ -f "$NOTES_FILE" ]]; then
    NOTES="$(cat "$NOTES_FILE")"
  else
    NOTES="AlterC ${VERSION} for macOS (Apple silicon)."
  fi
else
  NOTES="$RELEASE_NOTES"
fi

ASSETS=(
  "$ZIP"
  "$DMG"
  "$SUMS"
  "$SOURCE"
  "$LICENSE_BUNDLE"
  "$SBOM"
)

if gh release view "$TAG" >/dev/null 2>&1; then
  gh release upload "$TAG" "${ASSETS[@]}" --clobber
else
  gh release create "$TAG" "${ASSETS[@]}" \
    --target main \
    --title "AlterC ${VERSION}" \
    --notes "$NOTES"
fi

gh release view "$TAG" --json url,assets --jq '{url: .url, assets: [.assets[] | {name, size, state}]}'
