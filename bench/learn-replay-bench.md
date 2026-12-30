# Live-provider learned-recipe replay benchmark

Command: `dist/AlterC.app/Contents/MacOS/AlterC --bench-learn-replay` on macOS 27.3 (26C62), Apple M1, 2026-12-30.

Uses the configured real provider (commandcode / deepseek/deepseek-v4-flash, OpenAI) and Keychain secret through the release bundle; the agent loop offers only `open_settings` and `list_recipes`, captures the successful trace, compiles a pending Learned workflow in memory via `learned_workflow_from_trace` (never written to registry/disk), and replays an in-memory `authorize_once()` copy through the real Mac backend and deterministic runner.

```text
live-provider learned-recipe replay
mode: --bench-learn-replay
elapsed_ms: 12427

provider: commandcode model=deepseek/deepseek-v4-flash protocol=OpenAi
  prompt: Open the Appearance pane in System Settings.
  trace tools: ["open_settings"]
  learned: id=learned-open-the-appearance-pane-in-system-setti-901 source=Learned enabled=false requires_confirmation=true status=Some("pending-confirmation") tools=["native.open_settings"] verify=[AppRunning { bundle_id: "com.apple.systempreferences" }]
  replay: status=VerifiedSuccess duration_ms=535 report=Learned workflow completed and was verified. evidence=["precondition:always=true ", "native.open_settings=true pane=appearance", "app_running=true "]
  provider final summary: System Settings opened directly on the Appearance pane. You can now pick Light, Dark, or Auto for macOS appearance.

Notes: the learned recipe was never written to the registry or disk; replay used an in-memory authorize_once() copy through the real Mac backend (Settings pane open + app_running verify).

```
