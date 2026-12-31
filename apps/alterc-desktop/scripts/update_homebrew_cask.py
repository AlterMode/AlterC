#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Generate Casks/alterc.rb for the public AlterMode/homebrew-alterc tap.

Usage:
  update_homebrew_cask.py --version 1.0.3 --checksums dist/SHA256SUMS-1.0.3.txt --output Casks/alterc.rb

Only the public DMG URL and its SHA-256 are written; no secrets or tokens.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path


def read_dmg_sha256(checksums: Path, version: str) -> str:
    wanted = f"AlterC-{version}-macos-arm64.dmg"
    for line in checksums.read_text().splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1] == wanted:
            digest = parts[0].strip().lower()
            if re.fullmatch(r"[0-9a-f]{64}", digest):
                return digest
            raise SystemExit(f"invalid sha256 for {wanted}: {digest!r}")
    raise SystemExit(f"missing {wanted} in {checksums}")


def render_cask(version: str, sha256: str) -> str:
    return f'''cask "alterc" do
  version "{version}"
  sha256 "{sha256}"

  url "https://github.com/AlterMode/alterc/releases/download/v#{{version}}/AlterC-#{{version}}-macos-arm64.dmg"
  name "AlterC"
  desc "Local-first command layer for macOS"
  homepage "https://github.com/AlterMode/alterc"

  livecheck do
    url :homepage
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :ventura

  app "AlterC.app"

  uninstall quit: "xyz.altermode.alterc"

  zap trash: [
    "~/Library/Application Support/AlterC",
    "~/Library/Caches/xyz.altermode.alterc",
    "~/Library/HTTPStorages/xyz.altermode.alterc",
    "~/Library/Preferences/xyz.altermode.alterc.plist",
    "~/Library/Saved Application State/xyz.altermode.alterc.savedState",
  ]
end
'''


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True)
    parser.add_argument("--checksums", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    # Tolerate a leading "v" if a caller passes a tag.
    version = args.version.strip().lstrip("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?", version):
        raise SystemExit(f"unexpected release version: {version!r}")
    sha256 = read_dmg_sha256(args.checksums, version)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(render_cask(version, sha256))
    print(f"wrote {args.output} for AlterC {version} ({sha256[:12]}…)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
