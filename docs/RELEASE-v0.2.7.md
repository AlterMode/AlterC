# AlterC 0.2.7

The floating host is now one ink surface: dock, recorder, flight puck, peek, live panel and report. Settings follows the light/dark token tables.

## What changed

- Dock: mark, composer and one action button (mic / send / cancel). Typing opens the dock from 420 to 560 px once in 180 ms. The composer grows line by line up to seven visible lines and scrolls internally beyond that. The mark menu holds Pick Region and Settings.
- Recording: the dock becomes a recorder with a 28 px mark driven by real input levels, five signal bars and a tabular timer. The Swift helper takes `--levels` and writes `LV <0..1>` to stderr every 33 ms. Without levels it falls back to flat 4 px bars and a fixed 90° needle. Transcribing uses a 1.4 s needle orbit; the transcript only fills the composer.
- Tasks: on send, the dock gathers into the mark, flies with a 320 ms spring to the saved/corner puck, and works there. The puck shows 18 real planner ticks. Before the first `Step` the needle orbits; after a step it settles on that tick. Dragging the puck saves `mini.position`.
- Peek, live panel and report: hover 120 ms or hold 250 ms opens the 280 px peek; clicking opens the 420 px live panel. Success fills the ring and opens the report automatically without taking focus. Stopped and failed tasks keep their own needle/ring states and report bodies. Closing the report returns to the final puck; clicking it reopens the report. Double-clicking the final puck while the report is open, or pressing Esc on the final puck, returns to the dock.
- Settings: 880 × 620 window, 216 px numbered sidebar (01–07, separators after 01/03/05), active row with an 8 × 2 px signal tick, light/dark tokens, 32 px controls, flat table rows, and the 64 px mark on About. Add key uses the same tokens.
- Motion and OS layer: one ticker only while something moves or a live clock updates; idle has none. Reduce Motion follows `com.apple.universalaccess reduceMotion`. The macOS work area comes from `NSScreen.visibleFrame`; layout geometry in `host.rs` is platform-neutral. `agent.rs` and the planner protocol did not change.

## Files worth knowing

- `apps/alterc-desktop/src/host.rs` — logical-pixel geometry, layout and text measurement (11 tests).
- `apps/alterc-desktop/src/mark.rs` — dial geometry, optical sizes, ticks (4 tests).
- `apps/alterc-desktop/src/motion.rs` — durations, easing, spring, VU math (8 tests).
- `docs/design/IDENTITY.md`, `TOKENS.md`, `STATES.md` — the brief and the deviation log.
- `docs/design/screenshots/` — captured states from the ad-hoc build.

## Known limits

- Builds on this Mac are ad-hoc signed and not notarized; Screen Recording, Accessibility and Microphone grants reset after each rebuild.
- Settings sections keep their old internal row spacing in several places; not every row is exactly 52 px and switches still change state without the 140 ms knob travel.
- Real microphone levels, Apple Speech and Pinyin IME were not exercised in this environment; the `--levels` helper is compiled in the bundle, and unit tests cover layout, timing and direction rules.
- Real Ollama and the downloaded speech models were not installed on this build machine; the full task flow was checked against a local mock planner.

## Checks

`cargo test --workspace`: 16 core, 34 desktop binary, 9 MCP tests pass.
