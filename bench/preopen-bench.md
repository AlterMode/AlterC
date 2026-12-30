# Speculative `open -g` benchmark

Command: `dist/AlterC.app/Contents/MacOS/AlterC --bench-preopen --ttft-ms 2702` on macOS 27.3 (26C62), Apple M1, 2026-12-30.

The planner TTFT value comes from the real-provider `--bench-t2` run recorded in `bench/t2-bench.md` (commandcode / deepseek/deepseek-v4-flash: ttft 2702 ms) on the same Mac/session; the Keychain prompt is per rebuilt binary, so this run reuses the measured value and measures the app launch fresh. `speculative_preopen` now spawns `/usr/bin/open -g -a <App>` detached (0 ms spawn on this run) so the planner starts immediately while the app boots in the background. Readiness is process-running (`app_running` via lsappinfo), not full window-interactive readiness, so this is a conservative estimate.

```text
AlterC speculative open -g benchmark
mode: --bench-preopen
elapsed_ms: 184

ttft source: --ttft-ms 2702 (measured real-provider TTFT from bench/t2-bench.md on this Mac/session)
  planner_ttft_ms: 2702
app: Calculator (com.apple.calculator)
  open_spawn_ms: 0 (detached `open -g -a`, planner starts immediately)
  app_ready_ms: 113 (process running, background `open -g`)
  sequential_total_ms (planner TTFT then launch): 2815
  speculative_total_ms max(spawn+TTFT, ready): 2702
  overlap_saving_ms: 113

Notes: app readiness is process running, not window-interactive; measured on this Mac only. The planner call never executes a workflow.

```
