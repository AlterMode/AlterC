#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Generate a CycloneDX 1.5 SBOM from Cargo metadata for an AlterC release."""
from __future__ import annotations

import datetime
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def version() -> str:
    for line in (ROOT / "Cargo.toml").read_text().splitlines():
        if line.strip().startswith("version ="):
            return line.split('"')[1]
    raise SystemExit("workspace version not found")


def main() -> int:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "dist" / "AlterC-sbom.cdx.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1"],
            cwd=ROOT,
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    app_version = version()
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    timestamp = (
        datetime.datetime.fromtimestamp(int(epoch), datetime.timezone.utc)
        if epoch
        else datetime.datetime.now(datetime.timezone.utc)
    ).strftime("%Y-%m-%dT%H:%M:%SZ")
    components = []
    for pkg in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        license_expr = pkg.get("license") or ""
        item = {
            "type": "library",
            "bom-ref": f"cargo:{pkg['name']}@{pkg['version']}",
            "name": pkg["name"],
            "version": pkg["version"],
        }
        if license_expr:
            item["licenses"] = [{"expression": license_expr}]
        if pkg.get("repository"):
            item["externalReferences"] = [{"type": "vcs", "url": pkg["repository"]}]
        components.append(item)
    bom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "timestamp": timestamp,
            "tools": [{"name": "alterc-generate-sbom", "version": app_version}],
            "component": {
                "type": "application",
                "name": "AlterC",
                "version": app_version,
                "licenses": [{"expression": "AGPL-3.0-or-later"}],
                "externalReferences": [
                    {"type": "vcs", "url": "https://github.com/AlterMode/alterc"},
                    {"type": "website", "url": "https://altermode.xyz"},
                ],
            },
        },
        "components": components,
    }
    out.write_text(json.dumps(bom, indent=2, ensure_ascii=False) + "\n")
    print(f"sbom: {out} components={len(components)} alterc={app_version}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
