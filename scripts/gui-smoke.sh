#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Manual real-macOS GUI v2 smoke for alterc-gui's MacDesktop adapter.
#
# Not run in CI: it needs a logged-in desktop session and Accessibility +
# Screen Recording permission for the invoking terminal/app. The local smoke
# opens a temporary TextEdit document and drives Calculator through a short
# arithmetic sequence (starting with All Clear). It leaves the temporary
# document open in TextEdit after removing the temp file.
#
# Usage:
#   scripts/gui-smoke.sh [report.md]
# Env:
#   ALTERC_GUI_PRIVATE_SKYLIGHT=1   opt in to FocusedBackground/SkyLight input
#   ALTERC_GUI_SMOKE_PROFILE=debug|release (default release)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPORT="${1:-}"
PROFILE="${ALTERC_GUI_SMOKE_PROFILE:-release}"

if [[ "$(uname -s)" != "Darwin" || "$(uname -m)" != "arm64" ]]; then
    echo "gui-smoke: requires macOS on Apple silicon" >&2
    exit 1
fi

SMOKE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/alterc-gui-smoke.XXXXXX")"
SMOKE_FILE="$SMOKE_DIR/alterc-gui-smoke.txt"
printf 'AlterC GUI smoke seed\n' > "$SMOKE_FILE"
cleanup() {
    rm -rf "$SMOKE_DIR"
}
trap cleanup EXIT

echo "gui-smoke: opening Calculator and TextEdit with $SMOKE_FILE"
open -a Calculator
open -a TextEdit "$SMOKE_FILE"
# Give both apps a moment to create their accessibility trees.
sleep 2

BUILD_ARGS=(build -p alterc-gui --features macos-native --example macos_smoke --target aarch64-apple-darwin)
if [[ "$PROFILE" == "release" ]]; then
    BUILD_ARGS+=(--release)
elif [[ "$PROFILE" != "debug" ]]; then
    echo "gui-smoke: ALTERC_GUI_SMOKE_PROFILE must be debug or release" >&2
    exit 2
fi
cargo "${BUILD_ARGS[@]}" --manifest-path "$ROOT/Cargo.toml" >/dev/null
BIN="$ROOT/target/aarch64-apple-darwin/$PROFILE/examples/macos_smoke"

if [[ -n "$REPORT" ]]; then
    mkdir -p "$(dirname "$REPORT")"
    {
        echo "# GUI v2 macOS smoke"
        echo
        echo "- date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
        echo "- host: $(uname -sm), $(sw_vers -productVersion 2>/dev/null || echo unknown)"
        echo "- profile: $PROFILE"
        echo "- private_skylight: ${ALTERC_GUI_PRIVATE_SKYLIGHT:-0}"
        echo
        echo '```text'
        "$BIN"
        echo '```'
    } | tee "$REPORT"
else
    "$BIN"
fi
