#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Smoke test for the real mark-menu -> Settings path on a built AlterC.app.
#
# Usage: apps/alterc-desktop/scripts/menu_settings_smoke.sh [dist/AlterC.app]
#
# Launches the bundle with a temporary ALTERC_DATA_DIR, clicks the dock mark,
# clicks the Settings row in the mark menu, and verifies that an "AlterC
# Settings" window opens. Uses the local ui-scan/ui-act/ui-ax helpers.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP="${1:-$ROOT/dist/AlterC.app}"
BIN="$APP/Contents/MacOS/AlterC"
UI_ACT="${LOCAL_EYES_PREFIX:-$HOME/.local/bin}/ui-act"
UI_SCAN="${LOCAL_EYES_PREFIX:-$HOME/.local/bin}/ui-scan"
UI_AX="${LOCAL_EYES_PREFIX:-$HOME/.local/bin}/ui-ax"
DATA="$(mktemp -d "${TMPDIR:-/tmp}/alterc-menu-smoke.XXXXXX")"
LOG="$DATA/smoke.log"
PID=""

fail() { echo "menu-settings smoke: FAIL: $*" >&2; exit 1; }

cleanup() {
  if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  rm -rf "$DATA"
}
trap cleanup EXIT

[[ -x "$BIN" ]] || fail "missing $BIN"
for tool in "$UI_ACT" "$UI_SCAN" "$UI_AX"; do
  [[ -x "$tool" ]] || fail "missing helper $tool (run ./scripts/install.sh)"
done

ALTERC_DATA_DIR="$DATA" "$BIN" >"$LOG" 2>&1 &
PID=$!

sleep 2.5
if ! kill -0 "$PID" 2>/dev/null; then
  cat "$LOG" >&2
  fail "AlterC exited during startup"
fi

WID=""
for _ in $(seq 1 30); do
  WINDOWS="$("$UI_AX" windows --app AlterC 2>/dev/null || true)"
  WID="$(printf '%s\n' "$WINDOWS" | sed -n 's/^w-\([0-9][0-9]*\) onscreen=1 .*title="AlterC".*/\1/p' | head -1)"
  [[ -n "$WID" ]] && break
  sleep 0.25
done
[[ -n "$WID" ]] || fail "could not find the on-screen AlterC dock window (log: $LOG)"

# Dock is 420x56 at the top centre: mark centre ~ (24, 28) in window coords.
# The menu opens under the dock: gap 6, pad 6, row 1 44 px, 1 px separator,
# row 2 44 px. Its centre is y = 56 + 6 + 6 + 44 + 1 + 22 = 135; click at x=100.
"$UI_ACT" --window-id "$WID" --steps '[{"click":[24,28]},{"wait":0.6},{"click":[100,135]},{"wait":1.2}]' >/dev/null 2>&1 || true

OPENED=0
for _ in $(seq 1 16); do
  WINDOWS="$("$UI_AX" windows --app AlterC 2>/dev/null || true)"
  if printf '%s' "$WINDOWS" | grep -qi "AlterC Settings"; then
    OPENED=1
    break
  fi
  sleep 0.25
done

if [[ "$OPENED" != "1" ]]; then
  echo "$WINDOWS" >&2
  fail "AlterC Settings window did not open from the mark menu"
fi
if ! kill -0 "$PID" 2>/dev/null; then
  fail "AlterC exited while opening Settings"
fi
echo "menu-settings smoke: PASS (dock $WID -> Settings window opened)"
