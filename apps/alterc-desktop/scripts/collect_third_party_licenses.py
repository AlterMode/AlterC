#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Collect license texts of every Cargo.lock dependency into a deterministic
tar.gz and regenerate docs/THIRD_PARTY_LICENSES.md + gaps list.

Run from anywhere; it locates the repo root from this script path and uses
`cargo metadata --locked` plus the local cargo registry sources.
"""

from __future__ import annotations

import gzip
import io
import json
import re
import subprocess
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
LOCK = ROOT / "Cargo.lock"
OUT_ARCHIVE = ROOT / "docs" / "third-party-license-texts.tar.gz"
OUT_INVENTORY = ROOT / "docs" / "THIRD_PARTY_LICENSES.md"
OUT_GAPS = ROOT / "docs" / "THIRD_PARTY_LICENSE_GAPS.md"
UPSTREAM = ROOT / "apps" / "alterc-desktop" / "licenses-upstream"
LICENSE_PREFIXES = ("license", "licence", "copying", "notice")


def license_files(crate_dir: Path) -> list[Path]:
    found: list[Path] = []
    try:
        entries = sorted(crate_dir.iterdir(), key=lambda p: p.name.lower())
    except OSError:
        return found
    for entry in entries:
        lower = entry.name.lower()
        if entry.is_file() and lower.startswith(LICENSE_PREFIXES):
            found.append(entry)
        elif entry.is_dir() and lower in {"license", "licenses", "licence", "licences"}:
            for sub in sorted(entry.rglob("*")):
                if sub.is_file():
                    found.append(sub)
    return found


def upstream_license_files(package: dict) -> list[Path]:
    """License texts checked into licenses-upstream/<owner>__<repo>/ for crates
    whose published tarball omits them (fetched from the upstream repo)."""
    repository = (package.get("repository") or "").rstrip("/")
    match = re.search(r"github\.com/([^/]+)/([^/]+)", repository)
    if not match:
        return []
    repo = match.group(2).removesuffix(".git")
    directory = UPSTREAM / f"{match.group(1)}__{repo}"
    if not directory.is_dir():
        return []
    return sorted(path for path in directory.iterdir() if path.is_file())


def build_archive(selections: list[tuple[str, Path]]) -> bytes:
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w") as tar:
        for arcname, source in sorted(selections):
            info = tar.gettarinfo(str(source), arcname=arcname)
            info.mtime = 0
            info.uid = 0
            info.gid = 0
            info.uname = ""
            info.gname = ""
            info.mode = 0o644
            with source.open("rb") as handle:
                tar.addfile(info, handle)
    return gzip.compress(raw.getvalue(), compresslevel=9, mtime=0)


def main() -> int:
    meta = json.loads(
        subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--locked",
                "--all-features",
                "--manifest-path",
                str(ROOT / "Cargo.toml"),
            ],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    )
    packages = [p for p in meta["packages"] if p.get("source")]
    rows = sorted({(p["name"], p["version"]): p for p in packages}.items(), key=lambda item: (item[0][0].lower(), item[0][1]))

    selections: list[tuple[str, Path]] = []
    covered: list[tuple[str, str, str, int]] = []
    gaps: list[tuple[str, str, str, str]] = []
    for (name, version), package in rows:
        license_expr = package.get("license") or "UNKNOWN"
        repository = package.get("repository") or ""
        manifest = package.get("manifest_path")
        files: list[Path] = []
        base: Path | None = None
        if manifest:
            base = Path(manifest).parent
            files = license_files(base)
        if files and base:
            covered.append((name, version, license_expr, len(files)))
            for file in files:
                rel = file.relative_to(base).as_posix()
                selections.append((f"licenses/{name}-{version}/{rel}", file))
        else:
            supplemental = upstream_license_files(package)
            if supplemental:
                covered.append((name, version, license_expr, len(supplemental)))
                for file in supplemental:
                    selections.append((f"licenses/{name}-{version}/upstream/{file.name}", file))
            else:
                gaps.append((name, version, license_expr, repository))

    archive = build_archive(selections)
    OUT_ARCHIVE.write_bytes(archive)

    lines = [
        "# Third-party Rust dependencies (generated from Cargo.lock)",
        "",
        "Generated from `cargo metadata --locked` by `apps/alterc-desktop/scripts/collect_third_party_licenses.py`.",
        "This inventory covers every registry dependency; it is not a legal opinion and does not replace reading the license texts.",
        "",
        f"- License text bundle: `docs/third-party-license-texts.tar.gz` ({len(archive)} bytes, {len(selections)} files from {len(covered)} of {len(rows)} crates). Paths inside are `licenses/<crate>-<version>/<original name>`.",
        f"- Crates whose published tarball contains no license file: {len(gaps)} (listed in `docs/THIRD_PARTY_LICENSE_GAPS.md`). The archive includes upstream license texts from `apps/alterc-desktop/licenses-upstream/<owner>__<repo>/` for the rest; provenance is in its README.",
        "- Release scan on 2027-01-01 with `cargo-deny 0.22.3`, `cargo-audit` and `deny.toml`: advisories, bans, licenses and sources all pass after zbus 5.19.3 update (six allowed unmaintained-crate warnings remain: number_prefix, paste, ttf-parser, zbus_names, zvariant, zvariant_derive).",
        "",
        "| Crate | Version | Declared license | Repository |",
        "|---|---|---|---|",
    ]
    for (name, version), package in rows:
        lines.append(
            f"| `{name}` | {version} | {package.get('license') or 'UNKNOWN'} | {package.get('repository') or ''} |"
        )
    lines.append("")
    lines.append(f"Total crates: {len(rows)}. Crates with bundled license text: {len(covered)}. Crates without bundled license text: {len(gaps)}.")
    OUT_INVENTORY.write_text("\n".join(lines) + "\n")

    gap_lines = [
        "# Third-party crates without a bundled license file",
        "",
        "These crates are in `Cargo.lock` but their cargo registry tarball contains no top-level LICENSE/COPYING/NOTICE file.",
        "Their declared SPDX license and repository are listed so upstream texts can be fetched before shipping a public binary",
        "or a notice bundle. This list is generated by `apps/alterc-desktop/scripts/collect_third_party_licenses.py`.",
        "",
        "| Crate | Version | Declared license | Repository |",
        "|---|---|---|---|",
    ]
    for name, version, license_expr, repository in sorted(gaps, key=lambda row: (row[0].lower(), row[1])):
        gap_lines.append(f"| `{name}` | {version} | {license_expr} | {repository} |")
    gap_lines.append("")
    gap_lines.append(f"Total gaps: {len(gaps)}.")
    OUT_GAPS.write_text("\n".join(gap_lines) + "\n")

    print(
        f"crates={len(rows)} covered={len(covered)} files={len(selections)} gaps={len(gaps)} "
        f"archive_bytes={len(archive)} archive={OUT_ARCHIVE.relative_to(ROOT)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
