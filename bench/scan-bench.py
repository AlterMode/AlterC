#!/usr/bin/env python3
"""Small repeatable benchmark for ui-scan: wall time, stage times, output bytes.

Usage:
  ./bench/scan-bench.py --app "System Settings" --runs 5
  ./bench/scan-bench.py --window-id 2004 --grep "web browser|Ardia" --compact --runs 5
  ./bench/scan-bench.py --window-id 2004 --json
"""
import argparse
import json
import os
import subprocess
import sys
import time


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    src = ap.add_mutually_exclusive_group(required=True)
    src.add_argument("--app")
    src.add_argument("--window-id", type=int)
    src.add_argument("--image")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--grep")
    ap.add_argument("--compact", action="store_true")
    ap.add_argument("--min-conf", type=float, default=0.25)
    ap.add_argument("--ui-scan", default=os.path.expanduser("~/.local/bin/ui-scan"))
    ap.add_argument("--json", action="store_true", help="print one JSON array instead of a table")
    a = ap.parse_args()

    rows = []
    for n in range(1, a.runs + 1):
        cmd = [a.ui_scan, "--json", "--min-conf", str(a.min_conf)]
        if a.app:
            cmd += ["--app", a.app]
        elif a.window_id:
            cmd += ["--window-id", str(a.window_id)]
        else:
            cmd += ["--image", a.image]
        if a.grep:
            cmd += ["--grep", a.grep]
        if a.compact:
            cmd += ["--compact"]
        t0 = time.perf_counter()
        proc = subprocess.run(cmd, capture_output=True, text=True)
        wall_ms = int((time.perf_counter() - t0) * 1000)
        if proc.returncode != 0:
            sys.stderr.write(proc.stderr or "ui-scan failed\n")
            return proc.returncode
        data = json.loads(proc.stdout)
        ms = data.get("ms", {})
        bytes_out = len(proc.stdout.encode("utf-8"))
        row = {
            "run": n,
            "wall_ms": wall_ms,
            "capture_ms": ms.get("capture", 0),
            "load_ms": ms.get("load", 0),
            "ocr_ms": ms.get("ocr", 0),
            "detect_ms": ms.get("detect", 0),
            "elements": len(data.get("elements", [])),
            "total": data.get("total", len(data.get("elements", []))),
            "bytes": bytes_out,
            "est_tokens": round(bytes_out / 4),
        }
        rows.append(row)

    if a.json:
        print(json.dumps(rows, indent=2))
        return 0

    cols = ["run", "wall_ms", "capture_ms", "load_ms", "ocr_ms", "detect_ms", "elements", "total", "bytes", "est_tokens"]
    print(" ".join(f"{c:>10}" for c in cols))
    for r in rows:
        print(" ".join(f"{r[c]:>10}" for c in cols))
    avg = {c: sum(r[c] for r in rows) / len(rows) for c in cols if c != "run"}
    print("-" * (11 * len(cols)))
    print(f"{'avg':>10} " + " ".join(f"{avg[c]:>10.1f}" for c in cols[1:]))
    print("note: est_tokens = output bytes / 4; excludes model reasoning and command echo.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
