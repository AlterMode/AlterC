#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Fail if current (non-historical) files still mention removed legacy license
# names or preview wording. The pattern is assembled so this script itself
# does not contain the banned tokens.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
cd "$ROOT"
pat="$(printf '%s|' 'ac''rcl' 'ler''cl' 'licenseref-ac''rcl' 'fs''l' 'bus''l' 'source-avail''able' 'private pre''view')"
pat="${pat%|}"
if grep -rnIEi \
  --exclude-dir=target --exclude-dir=dist --exclude-dir=.git --exclude-dir=vendor \
  --exclude-dir=.agents --exclude='RELEASE-v0.2.7.md' --exclude='RELEASE-v0.2.8.md' \
  "$pat" . ; then
  echo "release hygiene: FAIL (legacy license/preview wording found)" >&2
  exit 1
fi
echo "release hygiene: OK"
