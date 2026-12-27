# local-eyes

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

Local text, control and native-accessibility helpers for macOS GUI agents. `ui-scan` reads a window with Apple Vision OCR and a 5.2 MB Core ML control detector and prints one compact list of elements with centers, boxes and text. `ui-act` runs a JSON list of clicks, typing, keys, waits and internal scans (`clickText`, `waitText`, `waitTitle`) against that window. `ui-ax` drives native accessibility (even off-screen menu-bar windows), and `ui-app` handles launch/quit/activate with real readiness waits. Routine flows finish in one shell call without sending screenshots to a model or keeping a daemon.

Built and tested on an Apple M1 (8 GB) under macOS 27.3. Runs only on macOS on Apple silicon.

## Install

You need Xcode Command Line Tools (`xcode-select --install`), `curl`, and Screen Recording permission for the terminal or agent host. `ui-act` also needs Accessibility permission.

```bash
git clone https://github.com/mortezabahmani/local-eyes.git local-eyes
cd local-eyes
./scripts/install.sh
```

The installer compiles `ui-scan`, `ui-act`, `ui-ax` and `ui-app` into `~/.local/bin`, downloads the Apache-2.0 [`kageroumado/rocuronium-ui-detector`](https://huggingface.co/kageroumado/rocuronium-ui-detector) at commit `ea555c18`, checks SHA-256 sums, compiles it for Core ML and keeps `~/.local/share/local-eyes/model.mlmodelc` (5.2 MB). No launch agent, daemon or background process is installed.

## Use

```bash
# one window, text output
ui-scan --app "Server Box"

# machine-readable output for one window id
ui-scan --window-id 251 --json

# an existing screenshot, OCR only (no model needed)
ui-scan --image shot.png --no-detect

# restrict a crop; coordinates stay in the cropped image
ui-scan --app "Server Box" --crop 700,60,1348,1190 --json

# only the elements you need, compact JSON or short lines
ui-scan --window-id 251 --grep "save|add" --json --compact
ui-scan --grep "Ardia" --compact

# native accessibility and app lifecycle (works for off-screen windows too)
ui-ax windows --app Utterfinch
ui-ax dump --app Utterfinch --role switch
ui-ax click --app Utterfinch --role button --name Settings
ui-ax wait --app Utterfinch --role switch --name "Help improve Persian speech" --value 1 --timeout 2
ui-app launch "/Applications/Utterfinch.app" --wait-ax
ui-app quit "/Applications/Utterfinch.app"
```

Example output from a 2048×1250 ServerBox window:

```text
# window Server Box id=251 bounds=2048x1250 2048x1250 55 elements scan=0.25s (ocr=224ms detect=23ms detect=on)
1 control "ServerBox"       | c=1022,17 | box=967,4,110,27  | conf=0.57
2 control "Save"            | c=2009,55 | box=1975,40,68,30 | conf=0.73
6 control "1/8 / Status"    | c=88,61   | box=3,45,170,33   | conf=0.73
9 control "Name / testab"   | c=780,118 | box=501,95,559,46 | conf=0.58
```

- `control` is a detector box. Its `text` holds the OCR lines inside it joined by ` / `; an empty `text` means an icon-only or unlabeled control. Its `c` follows the OCR text inside the box, not the geometric center of a wide row, so a dropdown value is clicked at the value, not between label and value.
- `text` is an OCR line outside every control box. When a detector box contains horizontally separated items (label left, value right), each item is also emitted as its own `text` element with its own clickable center.
- `c=cx,cy` is the center in window pixels (origin top-left). That is the coordinate to click.
- `box=x,y,w,h` is the element rectangle in the same coordinate space.
- `--json` prints `{width, height, ms, count, total, elements:[{i, kind, text, center, box, conf}]}`; `--json --compact` drops `box` and `conf` from each element. `total` is the element count before `--grep`.

Run `ui-scan --help` for flags (`--min-conf`, `--limit`, `--max-text`, `--lang`, `--no-ocr`, `--no-detect`, `--grep`, `--compact`, `--model`, `--compile-only`). `--grep` takes a case-insensitive regular expression over element text; `--compact` shortens text lines and JSON elements.

### Scripted input

```bash
ui-act --window-id 251 --steps '[
  {"click":[2026,52]},
  {"wait":0.5},
  {"click":[1844,91]},
  {"wait":0.8},
  {"click":[780,118]},
  {"type":"home"},
  {"click":[672,405]},
  {"type":"localhost"},
  {"click":[2009,55]},
  {"wait":1.0}
]'
```

Steps are `click` (optionally `"count":3`), `type` (clipboard paste by default, restoring the previous text clipboard; use `"mode":"unicode"` or `"paste":false` for Unicode key events — the default matters because Finder's inline new-folder rename rejected synthetic Unicode events), `fill` (explicit paste alias), `key` (`cmd+v`, `escape`, `BackSpace`, `return`, arrows, letters/digits), `wait` in seconds, and `waitTitle` (poll the window title until it contains text; useful after Finder navigation). Two steps do their own scanning so you do not have to parse coordinates between model turns:

- `{"clickText":"Ardia.app"}` scans the window with the sibling `ui-scan`, polls until the text matches (default timeout 1.5 s), and clicks the matched center. Add `"screen":true` to scan the whole screen; this is what works for native popup menus, which are not part of the app window. `"regex":true` treats the pattern as a case-insensitive regex and `"exact":true` requires a full-text match.
- `{"waitText":"Saved"}` polls for the text without clicking.

```bash
# choose the next default browser from the open Desktop & Dock dropdown
ui-act --window-id 2004 --steps '[
  {"clickText":"Google Chrome.app"},
  {"clickText":"Ardia.app","screen":true,"timeout":2}
]'
```

`clickText` and `waitText` print one short line per match (`clickText "Ardia.app" -> ... scans=1 wall=828ms`), so the model sees the result rather than a whole scan dump.

`ui-act` brings the target app's windows to the front and moves the pointer. It needs Accessibility permission and should not run while the user is using the mouse. On this setup, headless window-target `CGEventPostToPid` mouse events did not reach Flutter widgets, while global tap events did; that is why `ui-act` uses global events. System confirmation dialogs (such as `CoreServicesUIAgent` when changing the default browser) are ordinary windows with their own window id; popup menus need a full-screen scan.

### Native AX and hidden windows

Route first by accessibility layer: if the app has a rich native AX tree (Finder, System Settings, Utterfinch in these tests), use `ui-ax`/`ui-app`. They work without OCR, can wait on exact values, and still act when a menu-bar app's window is off-screen. `ui-ax` commands:

- `windows --app NAME` lists all windows (including `onscreen=0`) with id, bounds and title;
- `dump --app NAME [--role R] [--name S] [--value V] [--json]` lists matching AX nodes; role `switch` also matches raw `AXCheckBox` toggles;
- `click --app NAME [--role R] --name S [--exact] [--index N]` performs AXPress on the match;
- `set --app NAME ... --value V` attempts AXValue assignment;
- `wait --app NAME ... [--value V] [--timeout 2]` polls every 50 ms until the node exists and value matches (measured 69–89 ms for a Utterfinch switch after launch);
- `ui-app launch PATH --wait-ax` waits for process and AX readiness, `ui-app quit PATH` falls back to the standard Apple Event if `terminate()` does not finish, and `ui-app status NAME` prints pid, bundle, AX state and window on-screen flag.

If a window is off-screen, pointer clicks cannot reach it. Use `ui-ax` for native controls and `ui-scan --window-id` only to read text (`screencapture -l` captures it). `ui-scan --app` now falls back to the largest off-screen layer-0 window with a warning when no on-screen window is found.

### As an agent skill

The repository root is an Agent Skill (`SKILL.md`). Copy or link this folder into your agent's skills directory; for OpenCode that is `~/.config/opencode/skills/local-eyes`. The skill explains routing (DOM/accessibility first, local-eyes for weak accessibility trees), batching a flow into one call, and verification rules.

## What it costs and how fast it is

Measured on the test machine (M1, 8 GB, 2048×1250 window, 50–52 elements):

| stage | warm time |
|---|---|
| window capture | ~0.2–0.4 s (`screencapture`) |
| Core ML model load | 30–60 ms |
| Apple Vision OCR (accurate, en-US/fa-IR) | 200–330 ms |
| detector inference | 20–40 ms |
| `ui-scan` total | ~0.25–0.37 s after capture |

Output is 4.0 KB of text or 5.7 KB of JSON for about 50 elements on a ServerBox window; a `--grep` plus `--compact` query on System Settings returned 252 bytes for 2 matches out of 109 elements (~63 estimated tokens) in 0.51–0.83 s wall over three runs. Nothing is uploaded. Disk footprint after install is 5.2 MB for the model plus four small Swift binaries (each roughly 84–168 KB). Each run is a short-lived process, so idle RAM is zero. `bench/scan-bench.py` repeats scan timing and `bench/flow-bench.py` measures multi-phase flows from a JSON file (wall, `ui-act` elapsed, bytes and rough token estimate).

The first OCR after a cold boot or a Vision language-asset update took about 27 seconds on the test machine while macOS loaded language assets; later calls were fast. Do a warm scan before timing-sensitive work.

A step-by-step ServerBox server-add flow spent about 160 of its 184 seconds waiting between model turns rather than executing tools. Scripting with the helpers removes most of those turns; measured after the 1.2.0 changes: the Utterfinch launch/Settings/toggle/quit/relaunch persistence flow finished in **4.81 s total tool wall** with **511 bytes (~128 estimated tokens)** of phase output, and the Finder create-three-nested-folders + delete-one-by-one flow dropped from **10.6 s to 8.95 s wall** (creation 5.64 s, deletion 3.31 s, 282 bytes total) using default paste and `waitTitle`.

## Limits

- The detector proposes boxes of one class (`UIElement`). It does not classify buttons versus fields versus tabs or report states. `ui-scan` attaches OCR text by geometry only.
- Small or dense controls can merge or drop. Raise `--min-conf` for fewer boxes or lower it for more; the detector was trained at 640 px input.
- The detector was trained on desktop screenshots from 87 apps in GroundCUA. Web pages and mobile layouts are outside its main distribution and should be checked before relying on it.
- Coordinates are window pixels from `screencapture -l`. If a different capture path applies scaling, box centers will be off.
- Native popup menus (dropdown lists, context menus) are separate windows or overlay surfaces and are not captured by `ui-scan --window-id` / `--app`; use full-screen `ui-scan` or `{"clickText":"...","screen":true}`. System confirmation dialogs such as `CoreServicesUIAgent` have their own capturable window id.
- Menu-bar apps (`LSUIElement=true`, e.g. Utterfinch) may launch with an off-screen main window. `ui-scan --app` falls back to the largest off-screen layer-0 window with a warning; `ui-ax windows` shows `onscreen=0/1`. Use `ui-ax` for native controls and `ui-scan --window-id` for text; pointer clicks do not reach off-screen windows.
- `ui-scan --app` selects the largest visible layer-0 window whose owner or title matches the name, case-insensitively; without an on-screen candidate it falls back to the largest off-screen layer-0 window (height ≥ 100). Use `--window-id` when multiple windows exist.
- `ui-scan` reads text with Vision OCR; it is not a document parser for multi-page PDFs or handwriting-heavy forms.

## Files

- `scripts/ui-scan.swift` — capture, Vision OCR, Core ML detector, merge, text/JSON output.
- `scripts/ui-act.swift` — click/type/key/wait/waitTitle runner plus `clickText`/`waitText` scanning.
- `scripts/ui-ax.swift` — native accessibility helper (`windows`, `dump`, `click`, `set`, `wait`), including off-screen windows.
- `scripts/ui-app.swift` — launch/quit/activate/status with real readiness waits.
- `scripts/install.sh` — pinned download, checksum verification, compilation of the four binaries.
- `bench/scan-bench.py`, `bench/flow-bench.py`, `bench/README.md` — repeatable scan/flow timing, bytes and rough token-estimate benchmark.
- `SKILL.md` — agent-facing instructions and routing rules.
- `README.md`, `README.fa.md`, `README.zh-CN.md` — English, Persian and Simplified Chinese docs.
- `THIRD_PARTY_NOTICES.md` — model source and licenses.

## License

First-party code and documentation are licensed under the Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0, see `LICENSE`). This is a source-available license, not an OSI-approved open source license: non-commercial use is allowed with attribution, while commercial use is reserved to Morteza Bahmani.

- You may use, copy, modify and share the code for non-commercial purposes and evaluation, as long as you keep `LICENSE`, credit "Morteza Bahmani (@mortezabahmani)" and link to https://github.com/mortezabahmani/local-eyes in your README/documentation and in copied or modified source files (or a NOTICE/CREDITS file). State whether you changed files.
- You may not use the Software, in whole or in part, in or for any commercial product or service (sold, licensed for a fee, monetized, or internal business use) unless you are Morteza Bahmani or have prior written permission and a separate commercial agreement from him. Ask through GitHub @mortezabahmani.
- Suggested notice: `Based on local-eyes by Morteza Bahmani (@mortezabahmani) — https://github.com/mortezabahmani/local-eyes — used under LERCL-1.0; commercial use requires permission.`
- The Rocuronium detector weights are Apache-2.0 and are downloaded from Hugging Face by the installer; they are not committed here. Third-party materials remain under their own licenses. See `THIRD_PARTY_NOTICES.md`.
