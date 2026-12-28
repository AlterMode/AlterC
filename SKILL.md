---
name: alterc
description: Read macOS app windows and scripted input locally with Apple Vision OCR, a 5.2 MB Core ML UI element detector, and click/type steps. Use for macOS GUI automation, apps with empty or unreliable accessibility trees (Flutter, custom-drawn UIs), finding clickable controls and icon-only buttons, reading on-screen text with coordinates, and running multi-step UI flows in one shell call without sending screenshots to a model or running a daemon.
---

# AlterC sidecars (macOS)

A local perception and input layer for macOS GUI agents, used by AlterC. `ui-scan` turns a window or image into one compact list of controls and text with centers and boxes. `ui-act` runs a short JSON list of clicks, typing and key presses against one window, so a whole routine flow stays in one shell call instead of one model turn per click.

Everything runs on the Mac. There is no server, no daemon, no telemetry, and no screenshot sent to a model. Disk cost is 5.2 MB for the Core ML detector plus two small binaries.

## When to use it

Use the AlterC sidecars when:

- the app exposes little or unreliable accessibility data (Flutter apps, Electron canvases, custom-drawn UIs);
- you need text coordinates, clickable boxes, margins, or icon-only buttons (save, back, plus, toolbar icons);
- a routine multi-step UI flow should finish in one command with few model round trips.

Route by accessibility layer first: if an app exposes a rich native AX tree (Finder, System Settings, and Utterfinch were tested), use `ui-ax` and `ui-app` directly; it also works when a menu-bar window is off-screen. Use `ui-scan`/`ui-act` when the tree is weak (ServerBox/Flutter) or when you need OCR text, detector boxes, or pointer clicks. Use a VLM only for pixels or semantics OCR and a box detector cannot answer (scene description, visual style, ambiguous glyphs).

## Install

Requirements: macOS on Apple silicon, Xcode Command Line Tools, `curl`, permission to record the screen, and Accessibility permission for clicking and typing.

From the repository root:

```bash
./scripts/install.sh
```

This compiles `ui-scan`, `ui-act`, `ui-ax` and `ui-app` into `~/.local/bin`, downloads the Apache-2.0 Rocuronium detector from Hugging Face at pinned commit `ea555c18`, verifies checksums, compiles it for Core ML, and keeps only `~/.local/share/local-eyes/model.mlmodelc`.

## Native AX and app lifecycle

`ui-ax` works on native apps without a screenshot and even when the window is hidden or off-screen (tested on Utterfinch, a menu-bar app whose window sometimes has no on-screen flag; Finder and System Settings also work). `ui-app` launches/quits/activates and waits on real process/AX/window state instead of fixed sleeps.

```bash
ui-ax windows --app Utterfinch                 # id, onscreen, bounds, title
ui-ax dump --app Utterfinch --role switch      # role "switch" also matches AXCheckBox
ui-ax click --app Utterfinch --role button --name Settings
ui-ax wait --app Utterfinch --role switch --name "Help improve Persian speech" --value 1 --timeout 2
ui-ax click --app Utterfinch --role switch --name "Help improve Persian speech"
ui-app status Utterfinch
ui-app launch "/Applications/Utterfinch.app" --wait-ax
ui-app quit "/Applications/Utterfinch.app"
```

- `ui-ax dump` lists matching nodes (`role "name" value=...`), `--json` outputs `{role,name,value}` records. `--role switch` accepts raw AXCheckBox toggles too.
- `ui-ax wait` polls every 50 ms until a node exists and, if `--value` is given, matches it; use it to verify persistence after relaunch instead of fixed waits. `--exact` forces an exact name match; otherwise exact matches win over substring matches.
- `ui-ax click` performs AXPress on the matching node; `set` tries AXValue assignment for non-pressable values.
- `ui-ax windows` includes off-screen windows (`onscreen=0`), so it finds hidden menu-bar app windows that `ui-scan --app` cannot see on screen.
- `ui-app launch ... --wait-ax` waits until the process and its AX tree are ready (1.2 s measured for Utterfinch; 0.72 s warm), `quit` falls back to the standard Apple Event if `terminate()` does not finish, and `status` reports pid, bundle id, AX state and window id/on-screen flag.

If a window is off-screen, do not use pointer-based `ui-act` on it: global clicks go to whatever is under the pointer. Use `ui-ax` for native controls and `ui-scan --window-id` only to read text (`screencapture -l` still captures off-screen windows).

## Scan a window

```bash
ui-scan --app "Server Box"
ui-scan --window-id 251 --json
ui-scan --image shot.png --crop 700,60,1348,1190
ui-scan --app "Server Box" --no-detect --lang en-US,fa-IR
ui-scan --app "Server Box" --min-conf 0.3 --max-text 80 --limit 30
ui-scan --window-id 251 --grep "save|add" --json --compact
ui-scan --grep "Ardia" --compact
```

`--grep` is a case-insensitive regular expression over element text; `--compact` drops `box` and `conf` in JSON and shortens text lines. Use them together when an agent only needs the target: on a 105-element System Settings page, `ui-scan --grep "web browser|Ardia" --json --compact` returned 252 bytes for 2 matches instead of ~10.9 KB for the whole window.

Output is one line per element in window pixels:

```text
# window Server Box id=251 bounds=2048x1250 2048x1250 55 elements scan=0.25s (ocr=224ms detect=23ms detect=on)
1 control "ServerBox" | c=1022,17 | box=967,4,110,27 | conf=0.57
2 control "Save"      | c=2009,55 | box=1975,40,68,30 | conf=0.73
9 control "Name / testab" | c=780,118 | box=501,95,559,46 | conf=0.58
```

- `control` is a detector box (`box=x,y,w,h`). Its `text` is the OCR lines that fall inside it, joined with ` / `. No text means an icon-only or otherwise unlabeled control. Its center `c` follows the text inside the box (the centroid of the OCR line centers), not the geometric center of a wide row or dropdown; that is where clicking actually hits the label or value.
- `text` is an OCR line outside every control box, or one of the individual items when a detector box contains horizontally separated items (label on the left, value/dropdown on the right). In that split case each text center is clickable, so a dropdown value can be clicked without clicking the label between them.
- `c=cx,cy` is in window pixels with the origin at the top-left. That is the point to click for `ui-act` and for window-relative click tools.
- `--json` prints `{width,height,ms,count,total,elements:[{i,kind,text,center,box,conf}]}`; `--json --compact` drops `box` and `conf` from each element. `total` is the number of elements before `--grep` filtering.

Coordinates are window-relative. A screenshot captured with `screencapture -l <id>` is 1:1 with the window pixels on the tested M1 setup; verify scaling if you use a Retina display configuration or a different capture tool.

Flags:

| flag | default | meaning |
|---|---|---|
| `--app NAME` / `--window-id ID` / `--image PATH` | full screen | source window or image; `--app` picks the largest visible window of that app |
| `--crop x,y,w,h` | none | crop after capture; coordinates and boxes stay in the cropped image |
| `--lang a,b` | `en-US,fa-IR` | Vision recognition languages |
| `--min-conf F` | `0.25` | drop detector boxes below confidence `F` |
| `--max-text N` | `120` | truncate each element's text to `N` characters; `0` disables |
| `--limit N` | `0` | print only the first `N` elements after sorting by top-to-bottom, left-to-right |
| `--grep REGEX` | none | keep only elements whose text matches the case-insensitive regex; header shows matched/total |
| `--compact` | off | shorter text lines and compact JSON elements (`i,kind,text,center` only) |
| `--json` | off | JSON output |
| `--no-detect` | off | OCR only; never loads the Core ML model |
| `--no-ocr` | off | detector boxes only |
| `--compile-only` | off | compile/resolve `model.mlpackage` and exit |
| `--model PATH` | none | override model path (equivalent to `LOCAL_EYES_MODEL`) |

## Act in one call

`ui-act` brings the target app's windows to the front, moves the pointer, and runs a JSON list of steps. It targets one window id and uses that window's top-left origin for `click`. The pointer moves, so do not run it while the user is using the mouse.

```bash
ui-act --window-id 251 --steps '[
  {"click": [2026, 52]},
  {"wait": 0.5},
  {"click": [1844, 91]},
  {"wait": 0.8},
  {"click": [780, 118]},
  {"type": "home"},
  {"click": [672, 405]},
  {"type": "localhost"},
  {"click": [2009, 55]},
  {"wait": 1.0}
]'
```

Steps:

- `{"click":[x,y]}` left-click at window pixel `x,y`; add `"count":3` for triple-click.
- `{"clickText":"Save"}` scans with the sibling `ui-scan --json --grep ...`, polls until the text matches, and clicks the matched center. Useful when coordinates are unknown or a menu just appeared. Options: `"screen":true` scans the whole screen (needed for native popup menus, which are not part of the app window); `"timeout":1.5` seconds; `"regex":true` treats the string as a case-insensitive regex; `"exact":true` requires a full-text match. Each clickText prints a one-line result with the matched text, center and scans used.
- `{"waitText":"Saved"}` does the same polling without clicking; use it to verify a dialog closed or a row appeared instead of fixed `wait`.
- `{"type":"text"}` pastes the text through a temporary clipboard paste and restores the previous text clipboard. This is the default because native fields (Finder's new-folder rename, for example) rejected synthetic Unicode key events. Use `"mode":"unicode"` or `"paste":false` to force Unicode key events instead (works in Flutter fields). `{"fill":"text"}` is an explicit paste alias.
- `{"key":"cmd+v"}`, `{"key":"BackSpace"}`, `{"key":"escape"}`, `{"key":"return"}`, arrow keys. Single-character key names use a US layout map. Some Flutter fields ignore synthetic `cmd+a`; triple-click then `BackSpace` clears a line reliably.
- `{"wait":0.5}` sleeps for seconds; prefer `clickText`, `waitText`, `waitTitle` or `ui-ax wait` when waiting for UI.
- `{"waitTitle":"folder x","timeout":1.2}` polls the window title (60 ms interval) until it contains the text (or matches with `"exact":true`). Useful after navigation: Finder's title changes from `Desktop` to `folder x`.

Call `ui-scan` before editing the steps and after running them to verify the result. Keep a whole predictable flow in one `ui-act` call; split it only where an unexpected dialog or new screen needs a decision. Example for a native popup selection (System Settings → default web browser):

```bash
ui-act --window-id 2004 --steps '[
  {"clickText":"Google Chrome.app"},
  {"clickText":"Ardia.app","screen":true,"timeout":2}
]'
```

The first clickText opens the dropdown in the System Settings window; the second polls the full screen until the popup item appears and clicks it. In a measured run on M1 this took 2.0 s inside `ui-act` (2.48 s wall) and printed 213 bytes.

## Workflow rules for agents

1. Scan once per stable screen. Cache the element list in your working notes; do not re-scan after every click unless the screen changed. If the app is native (Finder, System Settings, Utterfinch), use `ui-ax` first and fall back to `ui-scan` only for text/coordinates.
2. Prefer one shell call that runs a scripted flow (or `ui-act`/`ui-ax`/`ui-app` phases, optionally measured by `bench/flow-bench.py`) over one agent turn per click. On a ServerBox add-server flow, the old step-by-step path spent about 160 seconds in model round trips; with scripted `ui-ax` phases a full Utterfinch launch/settings/toggle/quit/relaunch persistence test took 4.8 s and 511 bytes of tool output (~128 estimated tokens).
3. Act only on centers that came from the latest scan or an explicit image coordinate. Window-relative centers are not screen coordinates.
4. For a text-bearing control, `c` already follows the OCR text (or the row was split into separate text items); use the value item's center, not a label's center, for dropdowns and fields.
5. When a confirmation dialog appears, scan again before continuing. Declining an SSH host key or other security prompt is a decision for the user, not the script.
6. Never send a screenshot to a remote model when `ui-scan` output answers the question. Ask for an image only for pixels, canvas drawing, or semantics the scan cannot provide.
7. Do not script destructive actions without a confirmation step or a dry run. For settings toggles that affect privacy/recording (e.g. Utterfinch's Persian speech improvement switch), read the row text first, record the original state, and restore it at the end; verify persistence with `ui-ax wait --value ...` after relaunch.
8. Prefer piping `ui-scan --json` through `--grep`/`--compact` or parsing it inside the same shell script when only one target matters; do not paste 10 KB of scan JSON into the model context for a single click.

## Limits and gotchas

- First OCR after a cold boot or Vision language-asset update can take tens of seconds while macOS loads language assets (one measured cold call took about 27 seconds); the next calls take ~0.2–0.6 seconds. Run a warm scan before timing-sensitive work.
- The detector is a **single-class box proposer** (`UIElement`). It does not label roles, states, or text; `ui-scan` merges OCR text into boxes but does not infer whether a box is a button, field, or tab. `omni`-style role labels need a different model.
- Very small, very dense, or overlapping controls can merge or drop. `--min-conf` trades recall for fewer boxes. Icons without text are emitted as controls with empty `text`, so use their position/size/confidence to tell them apart.
- The detector was trained on desktop screenshots (GroundCUA, 87 desktop apps); web pages and mobile layouts are outside its main distribution. The model card says `640px` input, so tiny controls can be lost.
- Native popup menus (open dropdowns, context menus) are usually separate windows or layer-1 surfaces and are not captured by `ui-scan --window-id` / `--app`. Use full-screen `ui-scan` or `{"clickText":"...","screen":true}` to see and click their items. System confirmation dialogs such as `CoreServicesUIAgent` for changing the default browser do have their own capturable window id.
- Menu-bar apps (`LSUIElement=true`, e.g. Utterfinch) may launch with their main window off-screen (`ui-ax windows --app ...` shows `onscreen=0`). `ui-scan --app` now falls back to `optionAll` and warns when the selected window is off-screen; read it with `ui-scan --window-id`, but use `ui-ax` for native controls because pointer clicks do not reach an off-screen window.
- `ui-act` requires Accessibility permission. On this setup, window-target `CGEventPostToPid` mouse events did not reach Flutter, while global tap events did, so `ui-act` activates the app and moves the pointer. Headless alternatives such as `agent-desktop mouse-click --window-id` can be used when the pointer must not move.
- `ui-scan --app` picks the largest window-layer visible window for a case-insensitive owner/title match; if none is on screen it falls back to the largest off-screen layer-0 window (height ≥ 100). Pass `--window-id` when several windows match.
- Screen Recording permission is needed by the terminal or agent host that invokes `screencapture`, not by the Swift binaries themselves.
- The model and `ui-scan` run only on macOS. `--image` works with any PNG/JPEG file, but Core ML weights are compiled for Apple silicon; Intel Macs would need an ONNX/Core ML export of the detector.

## Files and model

- `scripts/ui-scan.swift` — OCR + detector + merge + JSON/text output.
- `scripts/ui-act.swift` — scripted click/type/key/wait runner plus `clickText`/`waitText`/`waitTitle` scanning.
- `scripts/ui-ax.swift` — native accessibility helper (`windows`, `dump`, `click`, `set`, `wait`), works on off-screen windows.
- `scripts/ui-app.swift` — app lifecycle helper (`launch --wait-ax`, `quit`, `activate`, `status`).
- `scripts/install.sh` — builds the four binaries and installs the pinned model.
- `bench/scan-bench.py`, `bench/flow-bench.py`, `bench/README.md` — repeatable scan/flow timing, bytes and rough token-estimate benchmarks.
- Detector weights come from `kageroumado/rocuronium-ui-detector` (Apache-2.0), trained on `ServiceNow/GroundCUA` (Apache-2.0). See `THIRD_PARTY_NOTICES.md`.
- Model search order: `--model`/`LOCAL_EYES_MODEL`, `~/.local/share/local-eyes/model.mlmodelc`, `~/.local/share/local-eyes/model.mlpackage`, then the older `~/.local/share/opencode/rocuronium/model.mlmodelc` path.

## License and attribution

First-party code and documentation in this repository are licensed under the AlterC Restricted Commercial License 1.0 (ACRCL-1.0, see `LICENSE`), the renamed continuation of LERCL-1.0. It is a source-available license, not an OSI-approved open source license.

- Non-commercial use, modification and sharing are allowed with attribution.
- Commercial use of the Software, in whole or in part, in any product, app or service is reserved to Morteza Bahmani (@mortezabahmani). Anyone else needs prior written permission and a separate commercial agreement.
- Anyone who uses any part of the code in a project or codebase must credit **Morteza Bahmani (@mortezabahmani)** and link to **https://github.com/AlterMode/alterc** in the project README or documentation and in the copied/modified source files or a NOTICE/CREDITS file. Keep `LICENSE` intact and state changes.
- Example notice: `Based on AlterC by Morteza Bahmani (@mortezabahmani) — https://github.com/AlterMode/alterc — used under ACRCL-1.0; commercial use requires permission.`
- The Rocuronium detector weights remain Apache-2.0 and are downloaded from Hugging Face by the installer. See `THIRD_PARTY_NOTICES.md`.
