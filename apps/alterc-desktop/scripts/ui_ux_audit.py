#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Visual UI/UX auditor ("ممیز") for AlterC.

Launches AlterC against isolated temporary HOME/data fixtures, captures real
windows for English/LTR, Persian/Arabic/RTL and Chinese/LTR onboarding steps
and Settings sections, scans every capture with local OCR/control detection
(ui-scan), and checks layout geometry: edge padding, clipping/overflow,
sidebar overlap, text overlap, RTL/LTR start alignment, mirrored sidebar, and
selected-control row alignment. It never reads or writes the user's real config
or history.

Requires the local sidecars (ui-scan, ui-act, ui-ax from ./scripts/install.sh),
`screencapture`, and optionally ImageMagick (`magick`) for trim-margin checks.

Usage:
  apps/alterc-desktop/scripts/ui_ux_audit.py --binary target/debug/alterc-desktop \
      --mode full --out /tmp/alterc-ui-audit

  --mode quick runs EN/FA onboarding + Settings General/Models/History.
  --mode full runs EN/FA/AR/ZH onboarding + all settings sections (light) and
  FA dark.
"""
from __future__ import annotations

import argparse
import ctypes
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

LANGS = {
    "en": {"config": "english", "rtl": False, "label": "English/LTR"},
    "fa": {"config": "persian", "rtl": True, "label": "Persian/RTL"},
    "ar": {"config": "arabic", "rtl": True, "label": "Arabic/RTL"},
    "zh": {"config": "chinese", "rtl": False, "label": "Chinese/LTR"},
}
SECTIONS = [
    ("general", "General", 156),
    ("models", "Models", 208),
    ("voice", "Voice", 260),
    ("recipes", "Recipes", 312),
    ("skills", "Skills", 364),
    ("permissions", "Permissions", 416),
    ("mcp", "MCP", 468),
    ("history", "History & logs", 520),
    ("about", "About", 572),
]
SIDEBAR_W = 216
TITLEBAR_H = 32


def app_version() -> str:
    root = Path(__file__).resolve().parents[3]
    for line in (root / "Cargo.toml").read_text().splitlines():
        if line.strip().startswith("version ="):
            return line.split('"')[1]
    return "1.0.0"


APP_VERSION = app_version()


@dataclass
class Issue:
    screen: str
    severity: str  # error | warning | info
    check: str
    detail: str


@dataclass
class ScreenResult:
    name: str
    path: str
    width: int
    height: int
    issues: list[Issue] = field(default_factory=list)
    metrics: dict = field(default_factory=dict)


def run(cmd: list[str], timeout: float = 20, env: dict | None = None, check: bool = False):
    proc = subprocess.run(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=timeout,
        env=env,
    )
    if check and proc.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed: {proc.stderr.strip() or proc.stdout.strip()}")
    return proc


def tool_path(name: str) -> str:
    local = os.environ.get("LOCAL_EYES_PREFIX") or os.environ.get("ALTERC_UI_BIN_DIR")
    candidates = []
    if local:
        candidates.append(Path(local) / name)
        candidates.append(Path(local) / "bin" / name)
    candidates.append(Path.home() / ".local" / "bin" / name)
    for candidate in candidates:
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    found = shutil.which(name)
    if found:
        return found
    raise SystemExit(
        f"ui_ux_audit: missing helper `{name}`. Run ./scripts/install.sh or set LOCAL_EYES_PREFIX."
    )


UI_SCAN = tool_path("ui-scan")
UI_ACT = tool_path("ui-act")
UI_AX = tool_path("ui-ax")
MAGICK = shutil.which("magick") or ("/opt/homebrew/bin/magick" if Path("/opt/homebrew/bin/magick").is_file() else None)
SCREENCAP = "/usr/sbin/screencapture" if Path("/usr/sbin/screencapture").is_file() else shutil.which("screencapture")

WIN_RE = re.compile(
    r"^w-(\d+)\s+onscreen=(\d+)\s+layer=\d+\s+x=(-?\d+)\s+y=(-?\d+)\s+w=(\d+)\s+h=(\d+)\s+title=\"(.*)\"$"
)


@dataclass
class Window:
    wid: str
    onscreen: bool
    x: int
    y: int
    w: int
    h: int
    title: str


def windows(pid: int) -> list[Window]:
    proc = run([UI_AX, "windows", "--app", str(pid)], timeout=8)
    out = []
    for line in proc.stdout.splitlines():
        m = WIN_RE.match(line.strip())
        if not m:
            continue
        out.append(
            Window(
                wid=m.group(1),
                onscreen=m.group(2) == "1",
                x=int(m.group(3)),
                y=int(m.group(4)),
                w=int(m.group(5)),
                h=int(m.group(6)),
                title=m.group(7),
            )
        )
    return out


def wait_window(pid: int, pred, timeout: float = 8.0) -> Window:
    deadline = time.time() + timeout
    last: list[Window] = []
    while time.time() < deadline:
        last = windows(pid)
        for win in last:
            if win.onscreen and pred(win):
                return win
        time.sleep(0.18)
    raise RuntimeError(f"window not found within {timeout}s; windows={last}")


def wait_file(path: Path, timeout: float = 2.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if path.is_file() and path.stat().st_size > 0:
            return
        time.sleep(0.05)
    raise RuntimeError(f"missing capture {path}")


def capture(wid: str, path: Path):
    if not SCREENCAP:
        raise RuntimeError("screencapture not available")
    path.parent.mkdir(parents=True, exist_ok=True)
    proc = run([SCREENCAP, "-l", wid, "-o", str(path)], timeout=10)
    if proc.returncode != 0 or not path.is_file():
        raise RuntimeError(f"screencapture failed for window {wid}: {proc.stderr.strip()}")
    wait_file(path)
    if path.stat().st_size < 300:
        raise RuntimeError(f"empty capture {path}")


def scan_image(path: Path) -> dict:
    proc = run([UI_SCAN, "--image", str(path), "--json"], timeout=20)
    if proc.returncode != 0:
        raise RuntimeError(f"ui-scan failed for {path}: {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def axis_box(win: Window, x: int, y: int, steps: list[dict] | None = None, wait: float = 0.45):
    payload = steps if steps is not None else [{"click": [x, y]}, {"wait": wait}]
    proc = run([UI_ACT, "--window-id", win.wid, "--steps", json.dumps(payload)], timeout=15)
    return proc


def status_from_scan(elem: dict) -> tuple[bool, str]:
    box = elem.get("box", [0, 0, 0, 0])
    return bool(box), str(elem.get("text", "")).strip()


def base_config(lang: str, theme: str, *, onboarding: bool, step: int = 0) -> dict:
    meta = LANGS[lang]
    cfg = {
        "theme": theme,
        "language": meta["config"],
        "voice": {
            "tinyasr_languages": ["fa", "en"] if lang == "fa" else ["en"],
            "tts_model": "tiny-ava",
            "speak_replies": False,
        },
        "mini": {"corner": "top_right", "position": None},
        "mcp": {"enabled": False},
        "privacy": {"save_history": True, "show_logs": True},
        "launch_at_login": False,
        "ollama_enabled": False,
        "hotkey": {"enabled": True, "keycode": 8, "modifiers": 6},
        "onboarding": {
            "version": "" if onboarding else APP_VERSION,
            "step": step if onboarding else 3,
            "voice_state": "pending" if onboarding else "installed",
            "shortcut_skipped": False,
            "languages": ["fa", "en"] if lang == "fa" else ["en"],
        },
    }
    if not onboarding:
        cfg.update(
            {
                "active_provider": "commandcode",
                "active_key": "legacy",
                "providers": [
                    {
                        "id": "openai",
                        "label": "OpenAI",
                        "protocol": "openai",
                        "base_url": "https://api.openai.com/v1",
                        "model": "gpt-4o-mini",
                        "keys": [],
                        "local": False,
                    },
                    {
                        "id": "commandcode",
                        "label": "CommandCode",
                        "protocol": "openai",
                        "base_url": "https://api.commandcode.ai/provider/v1",
                        "model": "deepseek/deepseek-v4.1-flash",
                        "keys": [
                            {
                                "id": "legacy",
                                "title": "Primary key",
                                "base_url": "https://api.commandcode.ai/provider/v1",
                                "model": "deepseek/deepseek-v4.1-flash",
                                "hint": "9X9X",
                            }
                        ],
                        "local": False,
                    },
                ],
            }
        )
    return cfg


def fixture_history() -> dict:
    now = int(time.time())
    sessions = []
    for i in range(4):
        prompt = "صدای مک رو ۶۰ کن" if i < 2 else "can you speak persian?"
        summary = "به ۶۰ رسید." if i < 2 else "بله، فارسی صحبت می‌کنم."
        lines = []
        for j in range(3):
            lines.append(f"STEP planner #{j + 1}: 4.05s")
            lines.append(
                'TOOL scan_window({"app":"Finder"}) -> error (0.34s): ui-scan exited with exit status: 1 | ui-scan: no capturable window for app \'Finder\' (hidden or not running?)'
            )
        lines.insert(0, 'WAIT started phase=waiting_external owner=External reason="waiting for a new message in Chat" target=Chat')
        lines.insert(1, 'WAKE reason="predicate_met:0: new message appeared" phase=planning owner=Assistant')
        lines.insert(2, 'CHANGE class=External phase=planning')
        lines.append("YOU: صدای مک رو ۶۰ کن")
        lines.append(
            "ALTREC: صدای مک روی ۶۰ تنظیم شد و بررسی شد. این یک گزارش طولانی فارسی برای بررسی شکستن خطوط و راست‌چین ماندن متن در بخش لاگ‌ها است."
        )
        record = {
            "at_epoch": now - i * 3600,
            "prompt": prompt,
            "summary": summary,
            "lines": lines,
            "elapsed_ms": 23150,
            "id": f"fixture-session-{i}",
        }
        if i == 0:
            record["state"] = "paused"
            record["interaction"] = {
                "phase": "paused",
                "owner": "user",
                "active_elapsed_ms": 8200,
                "waiting_elapsed_ms": 20000,
                "revision": 4,
            }
        sessions.append(record)
    return {"sessions": sessions}


class AppProcess:
    def __init__(self, binary: Path, env: dict, log_path: Path):
        self.log_path = log_path
        self.log = open(log_path, "w")
        self.proc = subprocess.Popen(
            [str(binary)],
            stdout=self.log,
            stderr=subprocess.STDOUT,
            env=env,
            start_new_session=True,
        )

    def close(self):
        try:
            os.killpg(self.proc.pid, signal.SIGTERM)
        except Exception:
            pass
        try:
            self.proc.wait(timeout=3)
        except Exception:
            try:
                os.killpg(self.proc.pid, signal.SIGKILL)
            except Exception:
                pass
        try:
            self.log.close()
        except Exception:
            pass


def launch_env(extra: dict) -> dict:
    env = os.environ.copy()
    env.setdefault("PATH", "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")
    env.update(extra)
    return env


def post_scroll_down(window: Window, lines: int = 5, repeats: int = 4):
    """Post real scroll-wheel events over the window center via CoreGraphics."""
    try:
        cg = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")

        class CGPoint(ctypes.Structure):
            _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]

        cg.CGEventCreateScrollWheelEvent.restype = ctypes.c_void_p
        cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
        cg.CGWarpMouseCursorPosition.argtypes = [CGPoint]
        cg.CGEventCreateScrollWheelEvent(
            ctypes.c_void_p(0), ctypes.c_uint32(1), ctypes.c_uint32(1), ctypes.c_int32(lines)
        )
        cg.CGWarpMouseCursorPosition(CGPoint(window.x + window.w / 2.0, window.y + window.h / 2.0))
        time.sleep(0.08)
        for _ in range(repeats):
            event = cg.CGEventCreateScrollWheelEvent(
                ctypes.c_void_p(0), ctypes.c_uint32(1), ctypes.c_uint32(1), ctypes.c_int32(lines * 2)
            )
            cg.CGEventPost(ctypes.c_uint32(0), event)
            time.sleep(0.05)
        return True
    except Exception:
        return False


# --- Geometry checks ---------------------------------------------------------


def trim_margins(path: Path, width: int, height: int) -> dict | None:
    if not MAGICK:
        return None
    body_h = height - TITLEBAR_H
    inset_x, inset_top, inset_bottom = 12, 4, 12
    crop_w = width - inset_x * 2
    crop_h = body_h - inset_top - inset_bottom
    if crop_w <= 20 or crop_h <= 20:
        return None
    # Sample the page background just under the titlebar (safe empty margin).
    sample = run(
        [MAGICK, str(path), "-format", f"%[hex:p{{{width // 2},{TITLEBAR_H + 6}}}]", "info:"],
        timeout=10,
    )
    if sample.returncode != 0 or not re.fullmatch(r"[0-9A-Fa-f]{6,8}", sample.stdout.strip()):
        return None
    hexc = sample.stdout.strip()
    rgb = "#" + hexc[:6]
    proc = run(
        [
            MAGICK,
            str(path),
            "-crop",
            f"{crop_w}x{crop_h}+{inset_x}+{TITLEBAR_H + inset_top}",
            "+repage",
            "-fuzz",
            "5%",
            "-fill",
            "black",
            "-opaque",
            rgb,
            "-fill",
            "white",
            "+opaque",
            "black",
            "-trim",
            "-format",
            "%wx%h%O",
            "info:",
        ],
        timeout=15,
    )
    if proc.returncode != 0:
        return None
    m = re.match(r"(\d+)x(\d+)([+-]\d+)([+-]\d+)", proc.stdout.strip())
    if not m:
        return None
    bw, bh, bx, by = map(int, m.groups())
    return {
        "left": inset_x + bx,
        "top": inset_top + by,
        "right": inset_x + (crop_w - (bx + bw)),
        "bottom": inset_bottom + (crop_h - (by + bh)),
        "box": [bx, by, bw, bh],
    }

def check_screen(
    name: str,
    path: Path,
    scan: dict,
    *,
    lang: str,
    rtl: bool,
    kind: str,
    section: str | None = None,
    theme: str = "light",
) -> ScreenResult:
    width = int(scan.get("width", 0))
    height = int(scan.get("height", 0))
    res = ScreenResult(name=name, path=str(path), width=width, height=height)

    def add(sev: str, check: str, detail: str):
        res.issues.append(Issue(name, sev, check, detail))

    elems = scan.get("elements", [])
    boxes = []
    for e in elems:
        box = e.get("box", [0, 0, 0, 0])
        if len(box) != 4:
            continue
        x, y, w, h = map(int, box)
        boxes.append((e, x, y, w, h))

    # 1. OCR/control boxes clipped outside the window or flush against edges.
    clipped = []
    edge_hits = []
    bottom_cut = []
    for e, x, y, w, h in boxes:
        if y < TITLEBAR_H:
            continue
        # Empty corner artifacts from the control detector are not UI text.
        if e.get("kind") == "control" and not str(e.get("text", "")).strip():
            if (x <= 24 or x + w >= width - 24) and y + h >= height - 14:
                continue
        x1, y1 = x + w, y + h
        if x < 0 or y < TITLEBAR_H or x1 > width + 2 or y1 > height + 2:
            clipped.append((e.get("text", ""), [x, y, w, h]))
        elif (
            x < 4
            or x1 > width - 4
            or (y < TITLEBAR_H + 4 and kind != "settings-scrolled")
            or y1 > height - 4
        ):
            if y1 >= height - 4 and kind.startswith("settings") and x >= 4 and x1 <= width - 4:
                bottom_cut.append((e.get("text", ""), [x, y, w, h]))
            elif y < TITLEBAR_H + 4 and kind == "settings-scrolled":
                pass
            else:
                edge_hits.append((e.get("text", ""), [x, y, w, h]))
    if clipped:
        add("error", "clipped", f"{len(clipped)} box(es) outside window bounds: {clipped[:3]}")
    if edge_hits:
        add("error", "edge_padding", f"{len(edge_hits)} box(es) within 4px of window edge: {edge_hits[:3]}")
    if bottom_cut:
        add("info", "scroll_cutoff", f"{len(bottom_cut)} row(s) continue below the scroll viewport (normal scroll): {bottom_cut[:2]}")

    # 2. Mark menu must stay the same width as the 420 px composer and open
    # below it (never a detached legacy context menu).
    if kind == "menu":
        res.metrics["menu_window"] = [width, height]
        if width != 420:
            add("error", "menu_width", f"mark menu window width is {width}px; expected the 420px composer width")
        if height < 180 or height > 260:
            add("error", "menu_height", f"mark menu window height {height}px is outside the expected popover range")

    # 3. Non-background ink margins (detect missing padding/clipping at window edges).
    margins = None if kind == "menu" else trim_margins(path, width, height)
    if margins:
        res.metrics["ink_margins"] = margins
        for side in ("left", "right", "top", "bottom"):
            if side == "top" and kind == "settings-scrolled":
                continue
            if margins[side] < 6:
                add(
                    "error",
                    "ink_padding",
                    f"content ink is {margins[side]}px from the {side} edge (<6px)",
                )

    # 3. Settings: no text/control box may cross the sidebar/content divider.
    if kind.startswith("settings"):
        boundary = SIDEBAR_W if not rtl else width - SIDEBAR_W
        crosses = []
        for e, x, y, w, h in boxes:
            if y < TITLEBAR_H:
                continue
            # Empty YOLO boxes sometimes merge background glyphs across the
            # divider; require a real OCR label and a meaningful crossing.
            label_text = str(e.get("text", "")).strip()
            if not label_text:
                continue
            if x + 6 < boundary < x + w - 6:
                crosses.append((label_text, [x, y, w, h]))
        if crosses:
            add("error", "sidebar_overlap", f"{len(crosses)} box(es) straddle the sidebar boundary: {crosses[:3]}")

    # 4. Text/text overlap (OCR duplicates can happen; report only meaningful overlap).
    texts = [(e, x, y, w, h) for e, x, y, w, h in boxes if e.get("kind") == "text" and w * h > 20]
    overlaps = []
    for i in range(len(texts)):
        _, ax, ay, aw, ah = texts[i]
        for j in range(i + 1, len(texts)):
            _, bx, by, bw, bh = texts[j]
            ix = max(0, min(ax + aw, bx + bw) - max(ax, bx))
            iy = max(0, min(ay + ah, by + bh) - max(ay, by))
            if ix <= 0 or iy <= 0:
                continue
            inter = ix * iy
            if inter > 0.38 * min(aw * ah, bw * bh):
                ta = str(texts[i][0].get("text", ""))
                tb = str(texts[j][0].get("text", ""))
                # The sidebar brand block (AlterC / version / Settings) is
                # sometimes detected as one tall OCR line; ignore that pair.
                in_brand_band = min(ay, by) < 120 and (ax > width - SIDEBAR_W - 20 or bx > width - SIDEBAR_W - 20 or max(ax, bx) < SIDEBAR_W + 20)
                if in_brand_band and ("AlterC" in ta or "AlterC" in tb):
                    continue
                overlaps.append((ta, tb))
    if overlaps:
        add("warning", "text_overlap", f"{len(overlaps)} overlapping OCR text pair(s): {overlaps[:2]}")

    # 5. Start-edge alignment of the topmost content header/title.
    if kind == "settings":
        if rtl:
            x0, x1 = 0, width - SIDEBAR_W - 4
            start_edge = width - SIDEBAR_W - 32
        else:
            x0, x1 = SIDEBAR_W + 4, width
            start_edge = SIDEBAR_W + 32
        top_candidates = []
        for e, x, y, w, h in boxes:
            cx = x + w / 2
            if not (x0 <= cx <= x1):
                continue
            if y < TITLEBAR_H + 18 or y > 140 or w < 18 or h < 9:
                continue
            # ignore tiny page-edge chrome
            top_candidates.append((y, -w * h, e, x, y, w, h))
        top_candidates.sort()
        if top_candidates:
            _, _, e, x, y, w, h = top_candidates[0]
            edge = (x + w) if rtl else x
            delta = (start_edge - edge) if rtl else (edge - start_edge)
            res.metrics["header_alignment"] = {
                "text": e.get("text", ""),
                "box": [x, y, w, h],
                "start_edge": start_edge,
                "delta_px": delta,
            }
            if abs(delta) > 55:
                side = "right" if rtl else "left"
                add(
                    "error",
                    "start_alignment",
                    f"top content title is not aligned to the {side} start edge (delta {delta}px, box={[x, y, w, h]})",
                )
        else:
            add("warning", "start_alignment", "could not identify the top content title box")

        # Sidebar orientation from recognized section numbers (restricted to the sidebar column).
        numbered = [
            (x, y, w, h, e.get("text", ""))
            for e, x, y, w, h in boxes
            if re.search(r"(?:^|\s)0[1-8](?:\s|$)", str(e.get("text", "")))
            and ((x + w / 2 > width - SIDEBAR_W) if rtl else (x + w / 2 < SIDEBAR_W))
        ]
        if numbered:
            res.metrics["sidebar_numbers"] = [t for *_, t in numbered]
        else:
            add("info", "sidebar_direction", "OCR did not recognize sidebar section numbers; verify sidebar placement in capture")

        # First segmented control row (General Appearance row) must hug the start edge.
        if section == "general" and not name.endswith("lower"):
            candidates = []
            for e, x, y, w, h in boxes:
                cx = x + w / 2
                cy = y + h / 2
                if not (x0 <= cx <= x1):
                    continue
                if 130 <= cy <= 205 and 30 <= w <= 125 and 22 <= h <= 42:
                    candidates.append((x, y, w, h))
            if len(candidates) >= 2:
                minx = min(c[0] for c in candidates)
                maxx = max(c[0] + c[2] for c in candidates)
                edge = maxx if rtl else minx
                delta = (start_edge - edge) if rtl else (edge - start_edge)
                res.metrics["segmented_alignment"] = {
                    "boxes": [list(c) for c in candidates],
                    "delta_px": delta,
                }
                if abs(delta) > 45:
                    add(
                        "error",
                        "segmented_alignment",
                        f"segmented control row is not aligned to the start edge (delta {delta}px, bbox={[minx, maxx]})",
                    )

    if kind == "onboarding":
        start_edge = (width - 28) if rtl else 28
        top = []
        for e, x, y, w, h in boxes:
            if y < TITLEBAR_H + 18 or y > 105 or w < 20 or h < 9:
                continue
            top.append((y, -w * h, e, x, y, w, h))
        top.sort()
        if top:
            _, _, e, x, y, w, h = top[0]
            edge = (x + w) if rtl else x
            delta = (start_edge - edge) if rtl else (edge - start_edge)
            res.metrics["header_alignment"] = {
                "text": e.get("text", ""),
                "box": [x, y, w, h],
                "delta_px": delta,
            }
            if abs(delta) > 48:
                side = "right" if rtl else "left"
                add(
                    "error",
                    "start_alignment",
                    f"onboarding header/title is not aligned to the {side} start edge (delta {delta}px)",
                )
        else:
            add("warning", "start_alignment", "could not identify onboarding header box")

    # 6. Informational ellipsis count (truncated labels are legal in long technical data).
    ell = [str(e.get("text", "")) for e, *_ in boxes if "…" in str(e.get("text", ""))]
    if ell:
        res.metrics["ellipsis_texts"] = ell[:8]
    return res


# --- Fixture runners ---------------------------------------------------------


def audit_onboarding(binary: Path, out: Path, lang: str, theme: str, step: int, keep: bool):
    meta = LANGS[lang]
    temp_home = Path(tempfile.mkdtemp(prefix=f"alterc-audit-onb-{lang}-{theme}-{step}-"))
    app_data = temp_home / "Library" / "Application Support" / "AlterC"
    app_data.mkdir(parents=True, exist_ok=True)
    cfg = base_config(lang, theme, onboarding=True, step=step)
    if step >= 2:
        cfg["hotkey"] = {"enabled": True, "keycode": 8, "modifiers": 6}
    if step == 3:
        cfg["onboarding"]["voice_state"] = "skipped"
        cfg["onboarding"]["shortcut_skipped"] = False
    (app_data / "config.json").write_text(json.dumps(cfg, ensure_ascii=False, indent=2))
    env = launch_env(
        {
            "HOME": str(temp_home),
            "ALTERC_SKIP_KEYCHAIN_MIGRATION": "1",
            # Audit fixtures intentionally open each onboarding step directly,
            # including the Done step (production resets stale Done-only state).
            "ALTERC_KEEP_ONBOARDING_STEP": "1",
        }
    )
    proc = AppProcess(binary, env, out / f"onboarding-{lang}-{theme}-{step}.log")
    name = f"onboarding-{lang}-{theme}-step{step}"
    try:
        win = wait_window(
            proc.proc.pid,
            lambda w: w.w >= 540 and w.w <= 580 and w.h >= 560,
            timeout=9,
        )
        time.sleep(0.55)
        # Re-query in case the window settled after first paint.
        wins = [w for w in windows(proc.proc.pid) if w.onscreen and 540 <= w.w <= 580]
        if wins:
            win = wins[0]
        path = out / f"{name}.png"
        capture(win.wid, path)
        scan = scan_image(path)
        res = check_screen(
            name,
            path,
            scan,
            lang=lang,
            rtl=meta["rtl"],
            kind="onboarding",
            theme=theme,
        )
        res.metrics["window"] = [win.x, win.y, win.w, win.h, win.title]
        return res
    finally:
        proc.close()
        if not keep:
            shutil.rmtree(temp_home, ignore_errors=True)


def open_settings(binary: Path, out: Path, lang: str, theme: str, keep: bool):
    meta = LANGS[lang]
    rtl = meta["rtl"]
    data = Path(tempfile.mkdtemp(prefix=f"alterc-audit-settings-{lang}-{theme}-"))
    cfg = base_config(lang, theme, onboarding=False)
    (data / "config.json").write_text(json.dumps(cfg, ensure_ascii=False, indent=2))
    (data / "history.json").write_text(json.dumps(fixture_history(), ensure_ascii=False, indent=2))
    env = launch_env(
        {
            "ALTERC_DATA_DIR": str(data),
            "ALTERC_SKIP_KEYCHAIN_MIGRATION": "1",
        }
    )
    proc = AppProcess(binary, env, out / f"settings-{lang}-{theme}.log")
    try:
        dock = wait_window(
            proc.proc.pid,
            lambda w: w.w == 420 and w.h in (56, 86) and w.title == "AlterC",
            timeout=9,
        )
        # Let the startup positioning settle, then re-read its final bounds.
        time.sleep(1.1)
        dock = [w for w in windows(proc.proc.pid) if w.onscreen and w.title == "AlterC"][0]
        mark_x = 396 if rtl else 24
        procact = axis_box(dock, mark_x, 28, [{"click": [mark_x, 28]}, {"wait": 0.7}], wait=0.7)
        if procact.returncode != 0:
            raise RuntimeError(f"mark-menu click failed: {procact.stderr.strip()}")
        time.sleep(0.35)
        menu_win = [w for w in windows(proc.proc.pid) if w.onscreen and w.title == "AlterC"][0]
        menu_res = None
        try:
            menu_path = out / f"menu-{lang}-{theme}.png"
            capture(menu_win.wid, menu_path)
            menu_scan = scan_image(menu_path)
            menu_res = check_screen(
                f"menu-{lang}-{theme}",
                menu_path,
                menu_scan,
                lang=lang,
                rtl=rtl,
                kind="menu",
                theme=theme,
            )
            menu_res.metrics["window"] = [menu_win.x, menu_win.y, menu_win.w, menu_win.h, menu_win.title]
        except Exception as exc:
            menu_res = ScreenResult(
                name=f"menu-{lang}-{theme}",
                path="",
                width=menu_win.w,
                height=menu_win.h,
                issues=[Issue(f"menu-{lang}-{theme}", "error", "capture", str(exc))],
            )
        # Menu window: dock + 6 gap + 139 menu. Row 2 (Settings) centre:
        row_y = dock.h + 6 + 6 + 44 + 1 + 22
        click_x = 300 if rtl else 120
        procact = axis_box(
            menu_win,
            click_x,
            row_y,
            [{"click": [click_x, row_y]}, {"wait": 1.2}],
            wait=1.2,
        )
        if procact.returncode != 0:
            raise RuntimeError(f"settings menu click failed: {procact.stderr.strip()}")
        settings = wait_window(
            proc.proc.pid,
            lambda w: w.onscreen and w.w == 880 and w.h >= 600 and w.title != "AlterC",
            timeout=8,
        )
        time.sleep(0.4)
        settings = [w for w in windows(proc.proc.pid) if w.onscreen and w.w == 880][0]
        return proc, data, settings, menu_res
    except Exception:
        proc.close()
        if not keep:
            shutil.rmtree(data, ignore_errors=True)
        raise


def audit_settings(
    binary: Path,
    out: Path,
    lang: str,
    theme: str,
    section_names: list[str],
    include_scrolled: bool,
    keep: bool,
):
    meta = LANGS[lang]
    rtl = meta["rtl"]
    out.mkdir(parents=True, exist_ok=True)
    proc, data, settings, menu_res = open_settings(binary, out, lang, theme, keep)
    results: list[ScreenResult] = []
    if menu_res is not None:
        results.append(menu_res)
    sidebar_x = 760 if rtl else 120
    try:
        for sec_name, _, row_y in SECTIONS:
            if sec_name not in section_names:
                continue
            procact = axis_box(
                settings,
                sidebar_x,
                row_y,
                [{"click": [sidebar_x, row_y]}, {"wait": 0.65}],
                wait=0.65,
            )
            if procact.returncode != 0:
                raise RuntimeError(f"section click {sec_name} failed: {procact.stderr.strip()}")
            time.sleep(0.3)
            path = out / f"settings-{lang}-{theme}-{sec_name}.png"
            capture(settings.wid, path)
            scan = scan_image(path)
            res = check_screen(
                f"settings-{lang}-{theme}-{sec_name}",
                path,
                scan,
                lang=lang,
                rtl=rtl,
                kind="settings",
                section=sec_name,
                theme=theme,
            )
            res.metrics["window"] = [settings.x, settings.y, settings.w, settings.h, settings.title]
            results.append(res)

            if include_scrolled and sec_name in ("general", "models", "history"):
                # Warp the pointer over content inside post_scroll_down; do
                # not click (a stray content click can activate controls).
                repeats = {"general": 4, "models": 3, "history": 4}[sec_name]
                if post_scroll_down(settings, lines=6, repeats=repeats):
                    time.sleep(0.4)
                    scroll_path = out / f"settings-{lang}-{theme}-{sec_name}-scroll.png"
                    capture(settings.wid, scroll_path)
                    scan2 = scan_image(scroll_path)
                    name2 = f"settings-{lang}-{theme}-{sec_name}-scroll"
                    # For scrolled pages, the section header is off-screen, so skip
                    # header alignment by calling a reduced check.
                    res2 = check_screen(
                        name2,
                        scroll_path,
                        scan2,
                        lang=lang,
                        rtl=rtl,
                        kind="settings-scrolled",
                        section=sec_name,
                        theme=theme,
                    )
                    # scrolled check still runs sidebar boundary if kind starts settings;
                    # start-alignment is skipped because kind != settings.
                    res2.metrics["window"] = [settings.x, settings.y, settings.w, settings.h, settings.title]
                    results.append(res2)
                    # Return to top for the next section.
                    post_scroll_down(settings, lines=-10, repeats=repeats)
                    time.sleep(0.2)
        return proc, data, results
    finally:
        proc.close()
        if not keep:
            shutil.rmtree(data, ignore_errors=True)


def write_report(out: Path, results: list[ScreenResult], mode: str, binary: Path):
    report = {
        "tool": "alterc ui_ux_audit (ممیز)",
        "mode": mode,
        "binary": str(binary),
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "summary": {
            "screens": len(results),
            "errors": sum(1 for r in results for i in r.issues if i.severity == "error"),
            "warnings": sum(1 for r in results for i in r.issues if i.severity == "warning"),
        },
        "screens": [
            {
                "name": r.name,
                "path": r.path,
                "width": r.width,
                "height": r.height,
                "metrics": r.metrics,
                "issues": [
                    {"severity": i.severity, "check": i.check, "detail": i.detail}
                    for i in r.issues
                ],
            }
            for r in results
        ],
        "issues": [
            {"screen": i.screen, "severity": i.severity, "check": i.check, "detail": i.detail}
            for r in results
            for i in r.issues
        ],
    }
    (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2))
    lines = [
        "# AlterC UI/UX audit (ممیز)",
        "",
        f"- mode: `{mode}`",
        f"- screens: {len(results)}",
        f"- errors: {report['summary']['errors']} · warnings: {report['summary']['warnings']}",
        "",
        "| Screen | Size | Margins L/T/R/B | Header Δ | Checks |",
        "|---|---:|---|---:|---|",
    ]
    for r in results:
        margins = r.metrics.get("ink_margins") or {}
        mstr = (
            f"{margins.get('left')}/{margins.get('top')}/{margins.get('right')}/{margins.get('bottom')}"
            if margins
            else "n/a"
        )
        header = r.metrics.get("header_alignment") or {}
        hdelta = f"{header.get('delta_px', 'n/a')}"
        errs = [i for i in r.issues if i.severity == "error"]
        warns = [i for i in r.issues if i.severity == "warning"]
        status = "PASS" if not errs else f"FAIL ({len(errs)})"
        if warns:
            status += f" +{len(warns)} warn"
        lines.append(f"| `{r.name}` | {r.width}×{r.height} | {mstr} | {hdelta} | {status} |")
    if report["issues"]:
        lines += ["", "## Findings", ""]
        for i in report["issues"]:
            lines.append(f"- **{i['severity'].upper()}** `{i['check']}` · `{i['screen']}`: {i['detail']}")
    else:
        lines += ["", "No geometry findings."]
    (out / "report.md").write_text("\n".join(lines) + "\n")
    return report


def build_matrix(mode: str):
    if mode == "quick":
        onboarding = [("en", "light"), ("fa", "light")]
        settings = [("en", "light", ["general", "models", "history"]), ("fa", "light", ["general", "models", "history"])]
        scrolled = True
    else:
        onboarding = [
            ("en", "light"),
            ("fa", "light"),
            ("fa", "dark"),
            ("ar", "light"),
            ("zh", "light"),
        ]
        settings = [
            ("en", "light", [s[0] for s in SECTIONS]),
            ("fa", "light", [s[0] for s in SECTIONS]),
            ("fa", "dark", [s[0] for s in SECTIONS]),
            ("ar", "light", [s[0] for s in SECTIONS]),
            ("zh", "light", [s[0] for s in SECTIONS]),
        ]
        scrolled = True
    return onboarding, settings, scrolled


def main() -> int:
    parser = argparse.ArgumentParser(description="AlterC visual UI/UX auditor (RTL + LTR)")
    parser.add_argument(
        "--binary",
        default=str(Path("target/debug/alterc-desktop").resolve()),
        help="AlterC binary (or bundle executable)",
    )
    parser.add_argument("--mode", choices=["quick", "full"], default="quick")
    parser.add_argument("--out", default="/tmp/alterc-ui-audit", help="output folder for captures + report")
    parser.add_argument("--keep-fixtures", action="store_true", help="do not delete temp HOME/data dirs")
    parser.add_argument("--no-onboarding", action="store_true")
    parser.add_argument("--no-settings", action="store_true")
    args = parser.parse_args()

    binary = Path(args.binary).expanduser().resolve()
    if not binary.is_file():
        raise SystemExit(
            f"ui_ux_audit: binary not found: {binary}. Build with `cargo build -p alterc-desktop`."
        )
    if not Path(SCREENCAP).is_file():
        raise SystemExit("ui_ux_audit: screencapture missing")

    out = Path(args.out).expanduser().resolve()
    out.mkdir(parents=True, exist_ok=True)
    onboarding_matrix, settings_matrix, scrolled = build_matrix(args.mode)
    results: list[ScreenResult] = []

    if not args.no_onboarding:
        for lang, theme in onboarding_matrix:
            for step in range(4):
                label = f"onboarding {lang}/{theme}/step{step}"
                print(f"[audit] {label} ...", flush=True)
                try:
                    res = audit_onboarding(binary, out, lang, theme, step, args.keep_fixtures)
                    results.append(res)
                    errs = [i for i in res.issues if i.severity == "error"]
                    print(f"  -> {res.width}x{res.height} {'PASS' if not errs else 'FAIL ' + str(len(errs))}")
                    for i in res.issues:
                        print(f"     {i.severity}: {i.check}: {i.detail}")
                except Exception as exc:
                    msg = str(exc)
                    print(f"  -> ERROR {msg}", flush=True)
                    results.append(
                        ScreenResult(
                            name=f"onboarding-{lang}-{theme}-step{step}",
                            path="",
                            width=0,
                            height=0,
                            issues=[Issue(f"onboarding-{lang}-{theme}-step{step}", "error", "capture", msg)],
                        )
                    )

    if not args.no_settings:
        for lang, theme, sections in settings_matrix:
            print(f"[audit] settings {lang}/{theme} ({len(sections)} sections) ...", flush=True)
            try:
                _, _, res_list = audit_settings(
                    binary, out, lang, theme, sections, scrolled, args.keep_fixtures
                )
                for res in res_list:
                    results.append(res)
                    errs = [i for i in res.issues if i.severity == "error"]
                    print(f"  -> {res.name}: {'PASS' if not errs else 'FAIL ' + str(len(errs))} ({res.width}x{res.height})")
                    for i in res.issues:
                        print(f"     {i.severity}: {i.check}: {i.detail}")
            except Exception as exc:
                msg = str(exc)
                print(f"  -> ERROR {msg}", flush=True)
                results.append(
                    ScreenResult(
                        name=f"settings-{lang}-{theme}",
                        path="",
                        width=0,
                        height=0,
                        issues=[Issue(f"settings-{lang}-{theme}", "error", "capture", msg)],
                    )
                )

    report = write_report(out, results, args.mode, binary)
    # Optional contact sheet for quick human review.
    if MAGICK:
        images = [r.path for r in results if r.path and Path(r.path).is_file()]
        if images:
            sheet = out / "contact-sheet.png"
            run(
                [
                    MAGICK,
                    "montage",
                    *images,
                    "-thumbnail",
                    "360x260",
                    "-tile",
                    "4x",
                    "-geometry",
                    "+10+10",
                    "-background",
                    "#E6EAE7",
                    str(sheet),
                ],
                timeout=30,
            )
    print(
        f"[audit] {len(results)} screens · {report['summary']['errors']} errors · {report['summary']['warnings']} warnings"
    )
    print(f"[audit] report: {out / 'report.md'} (and report.json)")
    return 1 if report["summary"]["errors"] else 0


if __name__ == "__main__":
    sys.exit(main())
