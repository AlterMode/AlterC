# Benchmarks

`scan-bench.py` runs `ui-scan` several times and prints wall time, `ui-scan` stage times, element counts, output bytes and a rough token estimate (`bytes / 4`). It prints only the summary table; raw scan JSON stays inside the script. `flow-bench.py --file flow.json` does the same for a JSON list of command phases (for example `ui-ax`, `ui-app` and `ui-act` steps); see its docstring for the flow format and the 1.2.0 section below for a full example.

```bash
./bench/scan-bench.py --window-id 2004 --grep "web browser|Ardia" --compact --runs 5
./bench/scan-bench.py --app "System Settings" --runs 5
./bench/scan-bench.py --window-id 2004 --json
./bench/flow-bench.py --file flow.json
```

`est_tokens` is a rough estimate for tool output only. It does not include the model's reasoning tokens, the shell command echo, or the agent's own turns.

## Measured on Apple M1, 8 GB, macOS 27.3

System Settings → Desktop & Dock, 740×1249 window, 2026-12-28. The first warm run before these numbers loaded Vision; `ui-scan` process startup and capture are included in `wall_ms`.

| call | wall | capture | load | OCR | detect | elements | output | est. tokens |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| full JSON, no filter | ~0.9–1.0 s | ~270 ms | ~60 ms | ~500 ms | ~23 ms | 105–109 | 10.9 KB | ~2.7K |
| full-screen JSON for an open popup menu | 1.03 s | 373 ms | 53 ms | 525 ms | 33 ms | 124 | 13.0 KB | ~3.2K |
| `--grep "web browser\|Ardia" --json --compact` | 0.51–0.83 s (avg 0.62 s over 3 runs; 0.97 s cold-ish first run) | 191–269 ms | 30–60 ms | 251–466 ms | 16–19 ms | 2 of 109 | **252 B** | **~63** |

`--grep --compact` kept only the two matching elements and made the click target explicit: `Ardia.app` center `[646,986]`, `Default web browser` center `[326,986]`. Before the 1.1.0 merge fix, the wide row box produced `Ardia.app` center `[479,985]`, between the label and the value, and clicking it did not open the dropdown.

## Scripted flow example (default browser)

On the same page, with `ui-act` 1.1.0 `clickText` and full-screen polling for the native popup menu:

| flow | wall | steps output |
|---|---:|---:|
| click current value (`Ardia.app`) → pick `Google Chrome.app` in popup → wait | 3.07 s (2.18 s inside `ui-act`) | 217 B |
| click `Google Chrome.app` → pick `Ardia.app` in popup → wait | 2.48 s (2.00 s inside `ui-act`) | 213 B |

Each `clickText` found its match in one `ui-scan` pass (~0.77–0.84 s including scan and click). The earlier manual flow spent 3.55 s and three tool outputs on the same dropdown step because the menu had to be found with a separate full-screen scan and parsed by the agent.

## Finder flow: three nested folders, then delete one by one

Finder window on Desktop (1546×1249, window `2062`), macOS 27.3 on M1, 2026-12-28. The Desktop had no `folder x` before the run. Folders were created and removed only through Finder (`cmd+shift+n`, clipboard paste of `folder x`, `cmd+o`, `cmd+delete`, `cmd+up`); filesystem checks were read-only verification. Total `ui-act` elapsed is the timer printed by `ui-act`; wall includes process startup and the outer Python wrapper.

| phase | wall | `ui-act` elapsed | `ui-act` steps | output bytes |
|---|---:|---:|---:|---:|
| open Finder window at Desktop | 1.68 s | — | — | — |
| initial `ui-scan --window-id 2062 --json --compact` | 1.10 s | — | — | 7,641 B (115 elements) |
| create three nested `folder x` (two `cmd+o` navigations; last folder left selected) | 6.43 s | 6.01 s | 22 | 47 B |
| delete inner `folder x` (`cmd+delete`) | 1.01 s | 0.58 s | 2 | 45 B |
| go up, delete middle `folder x` (`cmd+up`, `cmd+delete`) | 1.57 s | 1.09 s | 4 | 46 B |
| go up, delete outer `folder x` (`cmd+up`, `cmd+delete`) | 1.58 s | 1.11 s | 4 | 46 B |
| final `ui-scan --grep '^folder x$' --json --compact` | 0.71 s | — | — | 118 B (0 of 132 elements) |

Create plus three deletes took **10.6 s wall** (8.8 s inside `ui-act`), and their model-visible stdout was **184 bytes total (~46 estimated tokens)**. The final scan confirmed no `folder x` left on Desktop (window title returned to `Desktop`).

Notes from the run:
- Finder enters rename mode for a new folder immediately after `cmd+shift+n`; paste the name right away (`"paste":true`) and then press Return. Unicode key typing did not land in the Finder rename field, and pressing Return before typing committed the default `untitled folder` name. Those two failed setup folders were removed through Finder before the clean run; items moved to Trash were left there rather than emptying the user's Trash.
- `cmd+up` leaves the child folder selected in the parent window, so the next `cmd+delete` removes the middle folder and then the outer one one by one without scanning again.

## Utterfinch: hidden menu-bar window and a persisted switch

Utterfinch (`com.utterfinch.mac`, `LSUIElement=true`, version 0.1.0) is a menu-bar app. After `open -a Utterfinch` its main window `w-2114` (1120×810) exists in `CGWindowListCopyWindowInfo([.optionAll])` but has no on-screen flag: `ui-scan --app Utterfinch` fails with “no capturable window”, while `ui-scan --window-id` still reads it through `screencapture -l`. Global pointer clicks from `ui-act` went to the desktop/Finder instead; native accessibility on the app (snapshot + click element ref) opened Settings and toggled the switch even while the window was off-screen. This is the case where AX is the right layer and `ui-scan` is the text/verification layer.

| step | wall | output / result |
|---|---:|---|
| first launch (`open -a`) to capturable window list entry | 1.54 s | — |
| `ui-scan --window-id 2114 --json --compact` (home) | 1.01 s (capture 391 ms, load 53 ms, OCR 463 ms, detect 17 ms) | 3,327 B, 48 elements |
| AX snapshot + click `Settings` | click result 833 ms; Settings switch visible in 1.34 s | switch `Help improve Persian speech` value `0` |
| AX click switch ON | 0.93 s including 0.5 s settle | value `1`, states `checked`; click result 429 B |
| quit, relaunch (`osascript quit` + `open -a`) | quit 0.98 s; launch to AX home 1.44 s | new window id `w-2155` |
| AX click `Settings` and check switch | 1.34 s | value still `1`, `checked` — ON persisted |
| AX click switch OFF | 1.19 s including 0.5 s settle | value `0`; click result 429 B |
| quit, relaunch, open Settings and check again | quit 0.98 s; launch 1.51 s; Settings 1.33 s | value still `0` — OFF persisted |
| `ui-scan --window-id 2165 --grep "Help improve Persian speech" --json --compact` | 0.86 s (capture 289 ms, load 75 ms, OCR 454 ms, detect 20 ms) | 295 B, 1 of 57 elements; row text includes the 7-day local recording note |

The two toggles, two Settings opens, four launch/quit cycles and final scan ran in roughly 12–13 seconds of tool time once the window/ref discovery was solved. Each `agent-desktop click` result is 429 bytes (~107 estimated tokens); AX snapshots were parsed inside the shell script and not pasted into the model context. `ui-scan` reading was useful for locating and verifying the text row, but cannot press a switch in an off-screen window.

## 1.2.0 measured improvements: AX layer, lifecycle waits, paste default, waitTitle

`bench/flow-bench.py` runs a JSON list of command phases and prints wall, elapsed, stdout bytes and a rough token estimate. The 1.2.0 changes add `ui-ax` (native AX dump/click/set/wait/windows), `ui-app` (launch/quit/activate/status with real readiness waits), `ui-act` default clipboard paste + `waitTitle`, and `ui-scan --app` fallback for off-screen windows.

### Utterfinch full persistence flow (launch → Settings → verify ON → toggle OFF → verify → quit → relaunch → verify OFF)

Run with `bench/flow-bench.py` on the same app/machine. Starting state was ON (from the previous test) so the relaunch verified that ON persisted, then the switch was turned OFF and OFF persistence was verified after the second relaunch.

| phase | wall | tool output |
|---|---:|---|
| `ui-app launch /Applications/Utterfinch.app --wait-ax` | 1.21 s | 77 B |
| `ui-ax click --app Utterfinch --role button --name Settings` | 1.10 s | 33 B |
| `ui-ax wait ... --role switch --name "Help improve Persian speech" --value 1` | 0.13 s (waited 89 ms) | 69 B |
| `ui-ax click ... --role switch --name "Help improve Persian speech"` | 0.34 s | 54 B |
| `ui-ax wait ... --value 0` | 0.10 s (waited 71 ms) | 69 B |
| `ui-app quit /Applications/Utterfinch.app` | 0.57 s (terminate fallback to Apple Event) | 31 B |
| `ui-app launch ... --wait-ax` (relaunch) | 0.72 s | 76 B |
| `ui-ax click ... --name Settings` | 0.53 s | 33 B |
| `ui-ax wait ... --value 0` (persisted OFF) | 0.11 s (waited 73 ms) | 69 B |
| **total** | **4.81 s** | **511 B (~128 est. tokens)** |

The old manual run took roughly 12–13 s and ~1–2 KB of agent-visible output. `ui-ax wait` polled real AX state in 69–89 ms; `ui-app quit` needed the standard Apple Event fallback because `NSRunningApplication.terminate()` did not finish for this background app. `ui-ax windows --app Utterfinch` exposes `onscreen=0/1`; when the window was off-screen only `ui-ax` could toggle it, while `ui-scan --window-id` could still read text.

### Finder nested-folder flow after default paste + waitTitle

Same create-three-nested-folders and delete-one-by-one flow (Finder, Desktop, clean start with no `folder x`), now using `ui-act` default clipboard paste for the inline rename and `waitTitle` after Finder navigation.

| phase | wall | note |
|---|---:|---|
| open Finder window at Desktop | 1.18 s | `open -a Finder ~/Desktop`; window `w-2225` |
| create three nested `folder x` in one `ui-act` call | 5.64 s (4.45 s inside `ui-act`) | output 98 B; includes one `waitTitle "folder x"` (74 ms); two target folders navigated with `cmd+o` |
| delete inner | 0.90 s | 45 B |
| delete middle (`cmd+up`, `cmd+delete`) | 1.42 s | 45 B |
| delete outer (`cmd+up`, `waitTitle "Desktop"` 72 ms, `cmd+delete`) | 1.00 s | 94 B |
| **create + three deletes** | **8.95 s wall** (was 10.59 s) | **282 B (~71 est. tokens)** |

Default paste removed the need for an explicit `"paste":true`, `waitTitle` waited on the real window title after navigation, and pointer clicks still worked because Finder was on-screen. No `folder x` remained on Desktop after the run; deleted test folders stayed in Trash.

These numbers are a snapshot, not a guarantee. Screen size, number of OCR lines, whether the Vision language assets are hot, and whether the app is already frontmost all move the result.
