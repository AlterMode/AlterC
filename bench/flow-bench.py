#!/usr/bin/env python3
"""Run a JSON list of command phases and report wall time and output size.

Flow file example:
{
  "phases": [
    {"name": "launch", "argv": ["ui-app", "launch", "/Applications/Utterfinch.app", "--wait-ax"]},
    {"name": "open settings", "argv": ["ui-ax", "click", "--app", "Utterfinch", "--name", "Settings"]},
    {"name": "verify", "argv": ["ui-ax", "wait", "--app", "Utterfinch", "--role", "switch", "--name", "Help improve Persian speech", "--value", "1"]}
  ]
}

Arguments may use ~ and bare executable names (resolved with PATH and ~/.local/bin).
Only the summary table is printed; raw phase stdout/stderr are captured.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time


def resolve_exe(name: str) -> str:
    p = os.path.expanduser(name)
    if os.path.sep in p:
        return p
    found = shutil.which(p)
    if found:
        return found
    home_bin = os.path.expanduser(os.path.join("~/.local/bin", p))
    return home_bin if os.path.exists(home_bin) else p


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--file", required=True, help="flow JSON file, or - for stdin")
    ap.add_argument("--keep-going", action="store_true", help="continue after a failing phase")
    ap.add_argument("--json", action="store_true", help="print rows as JSON")
    a = ap.parse_args()
    text = sys.stdin.read() if a.file == "-" else open(os.path.expanduser(a.file), encoding="utf-8").read()
    flow = json.loads(text)
    phases = flow.get("phases", flow if isinstance(flow, list) else [])
    rows = []
    for n, phase in enumerate(phases, 1):
        name = phase.get("name", f"phase {n}")
        argv = phase.get("argv")
        if not isinstance(argv, list) or not argv:
            sys.stderr.write(f"flow-bench: phase {name!r} needs a non-empty argv list\n")
            return 2
        argv = [resolve_exe(str(argv[0]))] + [os.path.expanduser(str(x)) for x in argv[1:]]
        t0 = time.perf_counter()
        proc = subprocess.run(argv, capture_output=True, text=True)
        wall_ms = int((time.perf_counter() - t0) * 1000)
        out_bytes = len(proc.stdout.encode("utf-8"))
        err_bytes = len(proc.stderr.encode("utf-8"))
        m = re.search(r"elapsed=(\d+)ms", proc.stdout)
        row = {
            "phase": name,
            "rc": proc.returncode,
            "wall_ms": wall_ms,
            "elapsed_ms": int(m.group(1)) if m else "",
            "stdout_bytes": out_bytes,
            "stderr_bytes": err_bytes,
            "est_tokens": round(out_bytes / 4),
            "out": proc.stdout.strip().replace("\n", " | ")[:120],
        }
        rows.append(row)
        if proc.returncode != 0 and not a.keep_going:
            sys.stderr.write(f"flow-bench: phase {name!r} failed rc={proc.returncode}: {proc.stderr.strip()[:240]}\n")
            break
    if a.json:
        print(json.dumps(rows, indent=2))
        return 0 if all(r["rc"] == 0 for r in rows) else 1
    cols = ["phase", "rc", "wall_ms", "elapsed_ms", "stdout_bytes", "stderr_bytes", "est_tokens"]
    print(f"{'phase':<26} " + " ".join(f"{c:>12}" for c in cols[1:]))
    for r in rows:
        print(f"{r['phase'][:26]:<26} " + " ".join(f"{str(r[c]):>12}" for c in cols[1:]))
        if r["out"]:
            print(f"    {r['out']}")
    total_ms = sum(r["wall_ms"] for r in rows)
    total_bytes = sum(r["stdout_bytes"] for r in rows)
    print("-" * 100)
    print(f"total wall_ms={total_ms} stdout_bytes={total_bytes} est_tokens={round(total_bytes / 4)} phases={len(rows)}")
    return 0 if all(r["rc"] == 0 for r in rows) else 1


if __name__ == "__main__":
    raise SystemExit(main())
