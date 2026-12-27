# Benchmarks

`scan-bench.py` runs `ui-scan` several times and prints wall time, `ui-scan` stage times, element counts, output bytes and a rough token estimate (`bytes / 4`). It prints only the summary table; raw scan JSON stays inside the script.

```bash
./bench/scan-bench.py --window-id 2004 --grep "web browser|Ardia" --compact --runs 5
./bench/scan-bench.py --app "System Settings" --runs 5
./bench/scan-bench.py --window-id 2004 --json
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

These numbers are a snapshot, not a guarantee. Screen size, number of OCR lines, whether the Vision language assets are hot, and whether the app is already frontmost all move the result.
