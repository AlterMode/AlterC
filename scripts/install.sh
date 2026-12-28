#!/usr/bin/env bash
# AlterC sidecars installer for macOS (Apple silicon); originally local-eyes.
# Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
# https://github.com/AlterMode/alterc
# License: ACRCL-1.0 (see LICENSE); attribution and link required; commercial use reserved.
# Installs ui-scan and ui-act into ~/.local/bin and the 5.2 MB Core ML model
# into ~/.local/share/local-eyes (legacy path kept for upgrades). No daemon, no service files, no telemetry.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${LOCAL_EYES_PREFIX:-$HOME/.local/bin}"
DATA="${LOCAL_EYES_DATA:-$HOME/.local/share/local-eyes}"
MODEL_REPO="kageroumado/rocuronium-ui-detector"
MODEL_COMMIT="ea555c1812c04761211b39c60ba9e24dffb648b3"
BASE_URL="https://huggingface.co/$MODEL_REPO/resolve/$MODEL_COMMIT"

die() { echo "install: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "missing required command: $1"; }

[[ "$(uname -s)" == "Darwin" ]] || die "AlterC sidecars run on macOS only"
[[ "$(uname -m)" == "arm64" ]] || die "the bundled detector model is built for Apple silicon (arm64)"
need swiftc
need curl
need shasum

if ! xcode-select -p >/dev/null 2>&1; then
    die "Xcode Command Line Tools are missing; run: xcode-select --install"
fi

echo "installing binaries to $PREFIX"
mkdir -p "$PREFIX"
swiftc -O "$ROOT/scripts/ui-scan.swift" -o "$PREFIX/ui-scan"
swiftc -O "$ROOT/scripts/ui-act.swift" -o "$PREFIX/ui-act"
swiftc -O "$ROOT/scripts/ui-ax.swift" -o "$PREFIX/ui-ax"
swiftc -O "$ROOT/scripts/ui-app.swift" -o "$PREFIX/ui-app"
chmod +x "$PREFIX/ui-scan" "$PREFIX/ui-act" "$PREFIX/ui-ax" "$PREFIX/ui-app"

echo "downloading detector weights to $DATA"
mkdir -p \
    "$DATA/model.mlpackage/Data/com.apple.CoreML/weights"

fetch() { # url dest expected_sha256
    local url="$1" dest="$2" want="$3"
    if [[ -f "$dest" ]] && [[ "$(shasum -a 256 "$dest" | awk '{print $1}')" == "$want" ]]; then
        return
    fi
    curl -fL --retry 3 --silent --show-error "$url" -o "$dest"
    local got
    got="$(shasum -a 256 "$dest" | awk '{print $1}')"
    [[ "$got" == "$want" ]] || die "checksum mismatch for $(basename "$dest"): got $got, want $want"
}

fetch "$BASE_URL/model.mlpackage/Manifest.json" \
    "$DATA/model.mlpackage/Manifest.json" \
    "98adefe93c973763d68ccab872fda6ee56bfddba109b213f775235eb7dfc9429"
fetch "$BASE_URL/model.mlpackage/Data/com.apple.CoreML/model.mlmodel" \
    "$DATA/model.mlpackage/Data/com.apple.CoreML/model.mlmodel" \
    "491ed685d1004551e09dc8218095fd4078cf27b0159b619b543caf2eb70813dc"
fetch "$BASE_URL/model.mlpackage/Data/com.apple.CoreML/weights/weight.bin" \
    "$DATA/model.mlpackage/Data/com.apple.CoreML/weights/weight.bin" \
    "5c0a5bca16565b9447196a70c8394a197cc4ca9f28a1a6da37bd6b15a5397177"
fetch "$BASE_URL/LICENSE" "$DATA/LICENSE-rocuronium" \
    "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"

echo "compiling model for Core ML"
"$PREFIX/ui-scan" --compile-only --model "$DATA/model.mlpackage" >/dev/null
rm -rf "$DATA/model.mlpackage"

echo
echo "installed:"
echo "  $PREFIX/ui-scan   $("$PREFIX/ui-scan" --version 2>/dev/null || echo ok)"
echo "  $PREFIX/ui-act"
echo "  $PREFIX/ui-ax"
echo "  $PREFIX/ui-app"
echo "  $DATA/model.mlmodelc ($(du -sh "$DATA" | awk '{print $1}'))"
echo
echo "try: $PREFIX/ui-scan --app \"Finder\""
echo "note: grant Screen Recording (and Accessibility for ui-act) to your terminal/agent host."
