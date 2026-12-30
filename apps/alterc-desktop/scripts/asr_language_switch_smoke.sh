#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Real TinyASR language auto-detection smoke test: English → Persian → English
# against the same installed kit + language pack(s), simulating a speaker who
# changes language between recordings. Requires two 16 kHz mono PCM16 WAV files.
#
# Usage:
#   apps/alterc-desktop/scripts/asr_language_switch_smoke.sh \
#       [binary] <english.wav> <persian.wav> [models_dir]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
BIN="${1:-$ROOT/target/release/alterc-desktop}"
shift || true
[[ $# -ge 2 ]] || { echo "usage: $0 [binary] <english.wav> <persian.wav> [models_dir]" >&2; exit 2; }
EN_WAV="$1"; FA_WAV="$2"; shift 2
MODELS="${1:-$HOME/Library/Application Support/AlterC/models/tinyasr}"
[[ -x "$BIN" ]] || { echo "missing binary: $BIN" >&2; exit 1; }
[[ -f "$EN_WAV" && -f "$FA_WAV" ]] || { echo "missing WAV input" >&2; exit 1; }
[[ -d "$MODELS" ]] || { echo "missing models dir: $MODELS" >&2; exit 1; }

check_lang() {
  local wav="$1" want="$2" label="$3" out
  out="$("$BIN" --tinyasr-worker "$wav" --models-dir "$MODELS" 2>/dev/null)"
  printf '%s\n' "$out"
  if ! printf '%s' "$out" | grep -q "\"ok\":true" || ! printf '%s' "$out" | grep -q "\"language\":\"$want\""; then
    echo "FAIL: $label expected language=$want" >&2
    return 1
  fi
}

echo "== 1. English utterance"
check_lang "$EN_WAV" en "first recording"
echo "== 2. Persian utterance (language switch)"
check_lang "$FA_WAV" fa "second recording"
echo "== 3. English again after switch"
check_lang "$EN_WAV" en "third recording"
echo "asr-language-switch smoke: PASS (en → fa → en re-detected on every recording)"
