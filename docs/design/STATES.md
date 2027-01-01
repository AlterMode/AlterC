# AlterC states, layout rules and acceptance

This file describes what the interface does, when, and how it is checked. Values come from `TOKENS.md` and are implemented in `mark.rs`, `motion.rs`, `main.rs` and `settings.rs`.

## State machine

```
                 type / voice / context
        ┌──────────────────────────────────────┐
        ▼                                      │
   ┌─────────┐  text non-empty  ┌──────────┐   │ empty or dismissed
   │  IDLE   │ ───────────────▶ │ COMPOSER │───┘
   │ dock 420│ ◀─────────────── │ 420↔560  │
   └─────────┘   cleared        └──────────┘
        │ mic                          │ Enter / Send
        ▼                              ▼
   ┌─────────┐  pause / helper   ┌──────────┐  180 ms   ┌──────────┐ 320 ms spring ┌──────┐
   │RECORDING│ ───────────────▶ │TRANS-     │           │COLLAPSING│ ────────────▶ │ PUCK │
   │ 420×56  │  cancel → IDLE   │CRIBING    │           └──────────┘               │  48  │
   └─────────┘                  └──────────┘                                      └──────┘
                                       │ fresh voice auto-sends; appends wait for send  │
                                       ▼                                               │ planner / local run
                                    COMPOSER                                           ▼
                                                                                  ┌──────────┐
                       ┌─────────────────────────────────────────────────────────│ WORKING  │
                       │ hover 120 ms / hold 250 ms                              │ k = 0..18│
                       ▼                                                         └──────────┘
                  ┌──────────┐  click puck / status                ┌──────────────┐   │
                  │   PEEK   │ ─────────────────────────────────▶ │ LIVE PANEL   │   │
                  │ 280×64/82│ ◀────────────── close ───────────── │ 420×132/150  │   │
                  └──────────┘                                       └──────────────┘   │
                                                                                      │
                 ┌────────────────────────────────────────────────────────────────────┘
                 │ Finished / Stopped / Failed
                 ▼
          ┌─────────────┐  close / Esc  ┌─────────────┐  hover  ┌──────────────┐
          │ REPORT CARD │ ────────────▶ │ FINAL PUCK  │ ──────▶ │ FINAL PEEK   │
          │ 420, ≤420   │ ◀──────────── │ done/stopped│ click   │ Done/Stopped │
          └─────────────┘  click puck   │ /error      │         │ /error       │
                 ▲                       └─────────────┘         └──────────────┘
                 │ local command (no flight), anchored top-centre of the dock
```

The mark menu (`Capture text from screen…`, `Settings`) is a popover directly under the dock on `surface-2` with a 1 px border, 16 px radius, 6 px padding, 44 px rows, a thin separator and a short footer helper line. It uses the same 420 px width and horizontal origin as the dock/composer in both directions, so it never hangs wider than the input. Esc, an outside click or choosing an item closes it. Up/Down move the keyboard selection and Enter activates it. Capture text uses `screencapture -i`, OCRs the selection, attaches up to 36 lines as the context chip, and never opens a separate picker window.

## Events and transitions

| From | Trigger | Duration / curve | To | What is drawn |
|---|---|---|---|---|
| Idle | first non-empty character | width 420 → 560 in 180 ms, once; then no tween | Composer | Mark, text, send button; 10 px gaps; no jumping buttons |
| Composer | text cleared | width 560 → 420 in 180 ms, once | Idle | Placeholder resumes when focused/idle |
| Either | Enter / send with text or a local command | immediate | Local command or submitting | Local commands do not collapse or fly |
| Idle/Composer | action button when empty | — | Recording | Dock stays 420 × 56; mark 28 px; bars/timer replace text; stop button |
| Recording | action button / Esc | immediate cancellation | Idle/Composer | Helper process killed; no report; notice cleared |
| Recording | helper finishes (pause/silence) | — | Transcribing | Orbit 1.4 s starts; timer/bars disappear; action hidden |
| Transcribing | transcript arrives | — | Composer | Fresh command auto-sends; appended to existing draft with notice and waits for Send |
| Transcribing | helper fails | — | Composer | Real error notice; empty text stays |
| Composer | send to planner | collapse 180 ms, flight 320 ms spring | Puck at saved/corner position | Content gathers to mark, spin, flight, 48 px tile |
| Puck (working, k = 0) | before first `Step` | orbit 2.4 s linear | Puck | Empty ticks, needle orbit, no fake step |
| Puck (working, k) | `AgentEvent::Step{step}` | needle 160 ms | Puck | Ticks 0..k-1 signal; needle on tick k; no orbit afterwards |
| Working | hover 120 ms or hold 250 ms | peek opens | Peek | Status from latest `Progress` (trim, newlines collapsed, middle truncation 160 chars, max 2 lines); empty → "Working…"; meta layers below |
| Peek | pointer leaves / release | closes after 200 ms | Puck | No state lost |
| Puck or Peek | click | 260 ms open | Live panel | Anchored to puck edge; same status; close returns to puck and work continues |
| Live panel / Peek | Stop | existing cancel path | Working → Stopped | Stop uses the same cancel token; no new confirmation |
| Working | `Finished` | 240 ms success, wait 160 ms, report opens 260 ms | Report → Final puck | Gap fills signal, pulse 1.0 → 1.06 → 1.0, needle snaps 45° (6–8% overshoot); report opens automatically from same anchor without focusing/activating; TTS keeps playing |
| Working | `Stopped` | needle 200 ms to 45°, wait 160 ms, report opens 260 ms | Report (`Stopped.`) → Final puck | Gap stays open; no success animation; no synthetic partial summary |
| Working | `Failed` | needle 240 ms to 135°, ring alpha 40%, wait 160 ms, report opens 260 ms | Report (real error text) → Final puck | Header/body real error + permission hint when present; no generic replacement |
| Working | Stop from Report/peek/live | — | Stopped path | Same as above |
| Report | Header X / Esc | close 120 ms | Final puck | Single 32 × 32 X at the header end edge (localized aria-label) or Esc; no footer Close outside pending confirmation |
| Final puck | hover/click | 260 ms | Final peek / Report | Done: "Done" + final time (+ "Step k of 18 · m:ss" when k ≥ 1); Stopped: "Stopped"; Failed: "Stopped — error", ring alpha 40%, needle 135°; click reopens same report |
| Any working puck | drag | live | New position | Position saved as `mini.position`; clamped to work area; changing Mini mode corner clears saved position |

The state machine lives in `main.rs`. The deterministic runner (`crates/core/src/runner.rs`) emits `RunEvent`s and a `TaskOutcome` (`verified_success | partial | failed | cancelled | needs_confirmation`); local T0 runs use the local report path above and keep the Step/Plan/Tool/Workflow evidence lines in Settings → History & logs. `agent.rs` and the planner protocol are not changed by this pass: async LLM work still consumes the existing `Progress`, `Plan`, `Step`, `ToolStarted`, `ToolFinished`, `AssistantText`, `Finished`, `Failed` and `Stopped` events.

## Peek meta layers

| Elapsed since task start | k | Text after the status line |
|---|---:|---|
| < 3 s | any | none (status + Stop only) |
| ≥ 3 s | any | `m:ss` |
| ≥ 10 s | k ≥ 1 | `Step k of 18 · m:ss` |
| ≥ 10 s | k = 0 | `m:ss` |

Digits are Latin, tabular and bidi-isolated. No percentage and no synthetic progress bar. The live panel shows the same status and meta with a 16 px gap, mark 24 px, title "Working…", close 28 × 28 and Stop 32 px.

## Final report and local commands

- The report body is only the final human-readable answer (`report_text`): a `Finished` summary, the `Stopped.` line, or the real error text. Interim narration, `Plan`, `Step`, tool output and logs are never drawn in the floating host. They are stored in `history.json`; Settings → History & logs shows them only when **Show request logs** is on.
- Report card: 420 px wide, max 420 px high, internal scrolling when longer, 12 px edge fades, no scrollbar. Title, buttons and X position follow the report's dominant language and direction (fallback `ui_dir`); the X is 32 × 32 at the header end edge. Footer is empty unless pending confirmation shows only Confirm & run / Cancel. No Activity toggle, planner step, tool call or log. No footer Close button.
- A task with a puck opens and closes the report from the same puck anchor, never by jumping to the top of the screen. If the puck is near a screen edge, the report is edge-aligned to the puck on the nearest side and clamped to the work area.
- Local commands (`help`, `about`, `scan <app>`, `open <url>`, `recipe list`, `recipe <name>`, `mode <…>`) and deterministic T0 workflows (`open appearance settings`, `dark mode`, `light mode`, pane deep links, open/focus installed apps) open a 420 px report card anchored at the horizontal centre of the dock at the top, with no flight and no puck. This happens even when a provider is ready, before any Keychain or network call. A successful T0 report comes from the workflow template only after the verifier (app frontmost/running, appearance setting) passes; a failed step or verify shows the real error and never the success template. Ambiguous local matches do not run: without a provider the report asks for confirmation, with a provider the prompt escalates to T2. `mode` / unknown input keeps the existing v0.2.6 behaviour.
- TTS: when **Read final report aloud** is enabled and آوا/tiny-ava is installed, only a successful `Finished` final report is read with `afplay`; Stop and Failed stay silent. Default is off.

## Recording, VU and transcribing

- Swift helper (`swift/alterc_system.swift`) gets an optional `--levels` flag for `record` and `listen`. Without changing the final JSON output, it writes `LV <0..1>` lines to stderr roughly every 33 ms (level derived from the input RMS, same audio tap as recording).
- Rust spawns the helper with piped stderr for recording and reads `LV` lines. Level smoothing: 60 ms moving average at 30 Hz. Needle angle = `90 + (level × 2 − 1) × 50` degrees; bars use five consecutive 60 ms samples, each height `4 + 14 × level` px, bars 2 px wide with 4 px gap, signal fill.
- If a real level cannot be read for a path (helper not emitting, permission denied, Apple listen path without levels), the fallback is honest and static: five bars at 4 px height and the needle fixed at 90°. No fake movement and no invented levels. The fallback is documented in the deviation log below.
- Timer `0:07` is 13/18, tabular, LTR and centred. Stop/cancel button sits where the action button is, shows the stop square, and cancels recording (not "finish"). Esc during recording also cancels. A completed recording auto-sends when the composer was empty; if draft text already exists the transcript is appended and reported with the existing "Transcript added to the composer." notice so the user can edit before sending.
- While transcribing, the mark needle orbits once per 1.4 s and the label is "Transcribing…". No partial/fake transcript is drawn.

## Layout, anchoring and OS layer

- Default dock position: horizontally centred on the monitor containing the cursor, 12 px below the top of that monitor's work area. The mark is the drag handle; drag distance over 4 px separates dragging the window from a click that opens the mark menu.
- The mark, mark menu and dial are never mirrored in RTL. Dock children mirror: mark on the right, text right-aligned, action button on the left.
- Saved puck position (`mini.position`) wins over the `MiniCorner` preset and is clamped inside the work area. Changing the corner in Settings clears the saved position. Dragging the puck saves its new physical position when released. A saved position that no longer intersects a display falls back to the chosen corner preset with 16 px margin (and the existing top clear offset so it never falls under the menu bar).
- Peek placement: 280 px wide, on the side of the puck nearest the horizontal centre of the screen, vertically centred on the puck, 8 px gap, clamped inside the work area. It flips side when there is not enough room.
- Live panel and report: 420 px wide. The card edge nearest the puck (or the previously open panel) aligns to that puck edge horizontally and vertically, then the rectangle is clamped inside the work area. Opening/closing from the anchor is 260 ms / 120 ms.
- Scale: logical sizes × monitor `scale_factor`; test 100 / 125 / 150 / 200%. Layout code uses logical pixels; window geometry converts to physical pixels only at the OS boundary.
- Work area: monitor position + size minus the OS reserved bands (macOS menu bar ~26 px; taskbar/panel on Windows/Linux later). The geometry helpers take work-area rectangles and do not import macOS-only types; the macOS-first implementation resolves the work area from winit/AppKit and keeps the clamp functions platform-neutral and unit-tested.
- Window flags: always on top, borderless, transparent background, no shadow, no activation on automatic report opening. Hover, peek, live panel, report and final puck never take keyboard focus from the user's app.
- No new tray/menu-bar icon, no global hotkey listener, no auto-pause on input, no in-peek confirmation and no mode switcher in this pass.

## Input and focus rules

- Enter sends; Shift+Enter inserts a newline; while an IME composition is active, Enter/Backspace/Esc belong to the IME, not the app.
- Esc priority when the AlterC window is focused: close the mark menu, then peek, then live panel/report back to puck; during recording Esc cancels; during IME Esc goes to the IME. No global Esc listener.
- Clicking outside the mark menu closes it. In Settings, clicking outside a destructive armed control disarms it.
- Focus is taken only when the user clicks the composer or Settings. Auto-opening a report never calls activate/focus; it only changes the window geometry and content.
- Reduce Motion: flight → 120 ms fade at destination (no spring, no overshoot); no permanent orbit; no pulse; height/angle changes step without tween; peek uses a 120 ms fade. Text and shape still carry every state.

## Settings states

- Eight sections in order: `01 General`, `02 Models`, `03 Voice`, `04 Recipes`, `05 Permissions`, `06 Agents & MCP`, `07 History & logs`, `08 About`, with 1 px separators after 01, 04 and 06. About is always last. Same-language terms: Models (providers), Recipes (workflow IR), Agent, Planner, Provider. Recipes validates with Test, enables/disables or confirms learned entries and removes user files; nothing is uploaded.
- Window 880 × 620, min 760 × 540; sidebar 216 px; content max 640 px with 32 px padding. Switching sections resets scroll to the top. No cards/shadows/gradients/hero headers; data is in table-like rows with 52 px height and hairlines.
- Controls: switches 34 × 20 with a 16 px knob and 140 ms travel; inputs/segmented buttons 32 px; focus border 2 px signal with no glow; hover 140 ms; primary/secondary button styles as in `TOKENS.md`.
- Destructive actions (`Clear history`, `Remove model`, `Remove key`, etc.) use a secondary button. First click arms it and the label becomes `Sure? {label}` (Persian: `مطمئنی؟ {label}`); second click executes; outside click, Esc or 3 s without action disarms. No modal confirmation.
- General: Appearance, Language (`System` + native names), Mini mode corner with the saved-drag reset note, Launch at login, composer description. Behaviour unchanged.
- Models: Ollama is a table row and **off by default** (`ollama_enabled = false`). While off there is no probe and no URL/port shown; Enable reveals an editable URL (default `http://127.0.0.1:11434/v1`) and installed models from `/api/tags` with Use. Disable clears an active Ollama planner. Cloud providers with Add; keys stay in Keychain; each key row shows model/URL/masked key and Use/Test/Remove. Add key stays a separate 560 × 560 window.
- Voice: TinyASR kit card (Apache-2.0, 6.5 MB, revision), installed languages, preferred-language chips with live suggested packs/total size, **Install missing language**, all 38 language packs with Install/Update/Remove, a 4 px progress bar with real bytes/percent, Cancel/Retry/Dismiss, and automatic language detection across installed packs with tinylid + Silero VAD. A detected language without a pack returns a structured error and an install action in the dock notice; no auto-download. A separate SPEECH OUTPUT section has the **Read final report aloud** switch (off by default) and آوا/tiny-ava Install/Remove. **Remove legacy speech models** cleans old model directories only on click. No Whisper/Shenava/Nemotron/Apple/Cloud entries remain.
- Permissions: status = 6 px dot + text word (never colour alone) + existing Grant/Relaunch buttons; status refreshes when the app becomes active; Screen Recording needs Relaunch.
- Agents & MCP: Enable is off by default; copyable `mcpServers` snippet; no listening port.
- History & logs: two switch rows, `Save local history` and `Show request logs` (off by default); explicit note that the floating panel shows only the final report; count + data path; Clear history with in-place arming; the request list is shown only when both history saving and Show request logs are on. Log blocks are bordered, content-aware panels: technical lines use Menlo/LTR, Persian/Arabic lines and transcript paragraphs use Vazirmatn + right alignment with isolated Latin tokens, long tokens wrap instead of clipping, and entries are capped at 120 visible lines with a note for the remainder stored in `history.json`.
- About: mark 64 px + AlterC 1.0.0, short product paragraph, AGPL-3.0-or-later copyright line, links to real destinations only: Website, Release, Changelog, Licenses, Third-party notices, Source. The mark aligns to the start edge (right in RTL), link rows mirror order in RTL, and no preview labels or build-stack copy appear.
- Recipes (08): flat table of local workflows from the built-in registry and `Application Support/AlterC/recipes`; id, source, enabled state, side effect, trigger/step counts; Test validates the IR; non-built-ins can be toggled, confirmed (learned) or removed. Each row keeps a flexible text column; single actions sit at the row end, while multi-action rows put the actions on their own line so ids and meta never collapse into a narrow vertical column. Import uses a split row with a flexing input and fixed Import button. Trigger/param editing and a real test-run mode remain open (see `docs/ROADMAP.md`).

## v0.2.6 behaviour that must keep working

Report-only floating panel; logs in Settings behind Show request logs (default off); clicking a working puck opens the live panel; finishing opens the report automatically from the puck anchor without taking focus; mini mode position persists and corner preset resets it; recording cancel by second click/window button, pause/silence finish, fresh voice command auto-sends, existing draft appends without auto-send; Capture text from screen via `screencapture -i` + OCR context chip attached to the next prompt (reachable from the mark menu, not a dock button); `MAX_STEPS = 18`, retry/backoff, streaming → JSON fallback, per-task permission preflight, scan cache, parallel read-only tool calls, real errors and permission hints; Ollama off/no probe; keys only in Keychain; MCP off; launch at login; Add key window; TTS playback.

## Acceptance checks

- Dock: idle 420 × 56 with three permanent children; Settings/Pick only in the mark menu; chip/notice per height formulas; default position top-centre + 12 px below work area; mark 24 px, button 36 px.
- Typing: width changes 420 ↔ 560 once per transition in 180 ms; 1 → 2 and 2 → 7 lines grow/collapse smoothly; 7-line cap with 12 px top/bottom scroll fades and no scrollbar; CJK 24 px line height yields 236 px at 7 lines; RTL/LTR do not jump; Pinyin IME; Enter/Shift+Enter correct.
- Prompt: 4200 ms instant swap, only focused + empty + idle, Auto cycles only the resolved system language (English if unsupported), locked language stays, at most one timer.
- Recording: real VU 30 Hz / 60 ms smoothing; cancel via button; pause/silence finish; real transcribing orbit 1.4 s; fresh voice auto-sends, existing draft does not; no fake data/text.
- Send planner: 180 ms collapse + 320 ms spring flight, total < 500 ms to the saved/corner puck; drag/save; clamp; no overlap with menu bar/taskbar.
- Puck: 18 real ticks; before first Step orbit 2.4 s; with Step ticks signal and needle on tick k in 160 ms; done gap fill + pulse + 45° snap with 6–8% overshoot in 240 ms; no fake percentage/ticks.
- Peek: 280 × 64/82, hover 120 ms / hold 250 ms, 8 px gap, closes 200 ms, real status max 2 lines + Stop 24 px; meta layers 0–3 / 3–10 / > 10 s; no Activity/log.
- Live panel: click working puck → 420 × 132/150 from anchor; close → puck; Stop → Stopped report; finish → report; automatic 260 ms report without focus; report card 420 px, max 420 px, report-only, internal scroll, Close, back to final puck, correct final peek; Stopped is exactly `Stopped.`; Failed shows real message + ring 40% + needle 135°; TTS continues.
- Local commands: report 420 from top-centre dock anchor, no flight; scan/open/help/recipe/about work. Deterministic T0 also handles exact macOS output-volume requests (`set volume to 60%`, `صدای مک رو ۶۰ کن`, Arabic and Chinese forms) with `native.set_volume`: direct `osascript` audio control, no Terminal window and no System Settings click replay; the observed volume is read back and verified, and failures restore the snapshot.
- Settings: seven sections with current names/logic; 880 × 620 / 760 × 540; sidebar 216; numbering/separators; rows 52; controls 32/8/34 × 20; hover/focus/armed; History & logs defaults; Ollama off/no probe; separate Add key; no cards/shadows/gradients/new danger colour.
- Preserved features: pointer pick + chip, MCP, Keychain, launch at login, voice catalog + TTS, tool permissions, retries/cache/parallel, real error messages, System/locked language, mini corner + drag position.
- Multilingual/accessibility: EN/FA/AR/ZH + pseudo-locale +40% + mixed report + RTL mid-string typing/deleting + 100/125/150/200%; contrast table; click targets ≥ 24 px (peek Stop) and 28/32 px elsewhere; no colour-only state; the eight direction checks in `TOKENS.md`.
- Resources: idle has no frame ticker (one 4200 ms sleep only); while working/recording one ticker; transitions smooth on M1 8 GB; no blur/shadow/heavy assets.
- Tests: `cargo test --workspace` green, with unit tests for mark angles/tick count, height formulas, spring/easing/reduce-motion, palette contrast and direction/line-height rules.

## 1.0.0 additions and deviations

- The report header X is 32 × 32 (15 px icon) while the live panel keeps 28 × 28; footer Close is removed outside pending confirmation. Report cards follow the report dominant language (`report_card_lang`, fallback UI) for title/buttons/X position.
- Settings section order is 01 General, 02 Models, 03 Voice, 04 Recipes, 05 Permissions, 06 Agents & MCP, 07 History & logs, 08 About, separators after 01/04/06.
- The mark menu uses `surface-2`, 1 px border, 16 px radius, 44 px rows, 16 px icons, a separator and a 34 px helper line; it matches the dock/composer width (420 px). `Pick Region` became `Capture text from screen…` with the crop icon. Up/Down/Enter/Esc work while the menu is open.
- The composer placeholder only rotates in the resolved interface language (no four-language demo mixing). Auto resolves from macOS preferred language with English fallback.
- Voice auto-detection is re-run for every recording with `tinylid` + Silero VAD against the installed packs (no sticky language across utterances). Real-sample check `asr_language_switch_smoke.sh` verifies English → Persian → English re-detection with the `en-fa` pack; when a later utterance is a language with no installed pack, the worker returns `unsupported_language` instead of forcing the old language. Results are in `bench/tinyasr-bench.md`.
- Icon-only buttons use `.a11y_alt(localized label)` through the patched Freya Button (`vendor/freya-components`). The four-language catalog/glossary lives in `src/catalog.rs` with a missing-key test.
- Settings row heights remain legacy spacing and switches use instant state changes instead of 140 ms travel; this deviation is unchanged from v0.2.7.

## First-run onboarding and global shortcut (1.0.0)

- Onboarding is an independent 560 × 600 window (min 520 × 540) in the Settings tokens, four languages, RTL and Reduce Motion. It opens only when `config.onboarding.version` is empty (fresh install or explicit Run welcome again) and never in bench/test mode (`ALTERC_DATA_DIR` or any `--bench*`, `--t0`, `--tinyasr-worker` arg). A completion at any prior release skips the wizard after an update, preserving languages, models, shortcut, permissions and config. Closing mid-way keeps `step` and resumes at the saved middle step; a stale version-empty Done step resets to Welcome, and closing on Done completes the wizard.
- Step 1 Welcome: 64 px mark, product sentence, four capability rows (TinyASR voice, Recipes/workflow, OCR/AX actions, optional BYOK/MCP), Continue.
- Step 2 Voice: interface language + English selected by default; native-language chips show each pack size and mirror row by row in RTL; live kit+packs total (without internal pack ids); Download verifies SHA-256 and stages atomically; progress is the shared 4 px capsule with a human phase line and real bytes/percent only (`6.5 / 36.6 MB · 17%`); internal archive names (`*.tzf.gz`) and engine ids are not shown in the card. Cancel/close removes `.part` staging; errors show the real message with Retry; Skip is available until install completes; after install Skip is removed, Installed ✓ and ready languages show, primary button becomes Next.
- Step 3 Shortcut: two keycap suggestion cards ⌥C (Option+C, warning about ç/dead keys) and ⌃⌥C (Control+Option+C, labelled lower-risk) plus a custom capture field that toggles recording on click or Esc; any recorded combination accepted unless reserved (⌘Space, ⌃Space, ⌥⌘Space, ⌘Tab rejected with a message); stored as keycode + modifiers; Skip sets no shortcut. Settings → General → Global shortcut shows the current keycaps and has Record/Cancel and Clear actions, rejecting reserved combos. Runtime registration uses Carbon RegisterEventHotKey, never registers twice for the same combo, unregisters on config change, and a press summons/focuses the host with an `InputEnvelope { source: hotkey }`.
- Step 4 Done: summary of install/skip and shortcut (or skipped), permissions hint, Open AlterC writes `onboarding.version = 1.0.0`, closes the window, shows/focuses the host and shows `Welcome to AlterC — press ⌃⌥C or type a command.` (or the no-shortcut variant). Run welcome again in Settings → General reopens onboarding from step 1.

## Implementation status and deviation log

Updated as phases land.

| Phase | Scope | Status |
|---|---|---|
| 0 | Skills installed; code read; `docs/design/{IDENTITY,TOKENS,STATES}.md`; role-based `palette.rs` tokens + contrast tests | done |
| 1 | `mark.rs` geometry/ticks/optical variants + `motion.rs` timing/easing/spring/ticker primitives + tests | done |
| 2 | Dock three-element layout, mark menu, optional rows, multiline growth/scroll, prompt timing, recording VU (`--levels`) and transcribing | done |
| 3 | Collapse/flight, puck/peek/live panel/report state machine, anchoring, drag/save, final puck | done |
| 4 | Report card, Settings redesign, Add key window, Reduce Motion, work-area/scale layer | done |
| 5 | Visual/multilingual/performance checks, `impeccable` critique/delight/distill/polish, screenshots, deviation report | done (screenshots under `docs/design/screenshots/`) |

Known deviations and decisions:

- Flight spring (`k = 320, c = 26, m = 1`) is underdamped (~3.6% overshoot). For long flight distances that exceeds 4 px, so `motion::spring_flight` clamps the overshoot to 4 px. If zero overshoot is required instead, set damping to `2 * sqrt(320) ≈ 35.78`; the brief's numbers are kept and the clamp is the minimal deviation to honour both constraints.
- Settings light muted contrast is 5.07 : 1 by standard sRGB luminance (the brief lists 4.82 : 1); both are above 4.5 : 1 and the brief's hex values are used unchanged.
- Work area and scale helpers stay platform-neutral. On macOS `Screen` comes from `NSScreen.visibleFrame` (real work area, including menu bar/Dock), while non-macOS builds fall back to a fixed default screen until their platform resolver lands. No tray, global hotkey, mode switcher or global input listener was added.
- CJK uses the system fallback font (`PingFang SC` is registered as a fallback in `main.rs`; other OS fallbacks are selected by Skia font matching).
- Gradients are forbidden by the brief, so the 12 px edge fades on long reports and on the 7-line composer cap are four 3 px flat ink strips with decreasing alpha (stacked solid fills — no LinearGradient).
- Freya's `line_height` is a multiplier of the font size, not pixels. `label_ui` / `label_content` divide the token's pixel line height by the font size, and `vendor/freya-components/src/input.rs` receives the same ratio plus `show_scrollbar`.
- The mark menu is a real focus/click surface while compositing: the composer `Input` is disabled while the menu is open so the first click outside closes the menu instead of being swallowed by the input; the second click edits. Hover rows use `Button` hover fills.
- The brief defines no way to start a second task once the final puck is reached: report Close/Esc returns to the final puck and clicking it only reopens the report. As a small escape hatch, double-clicking the final puck while the report is open, or pressing Esc with the host focused on the final puck, returns to the idle dock. Everything else stays on the final puck.
- Settings and Add key now use the light/dark token tables, the 216 px numbered sidebar with 8×2 px signal tick and separators after 01/03/05, flat table helpers, 32 px controls, 6 px status dots and the 64 px About mark. The legacy v0.2.6 section bodies were not individually re-measured row by row to exactly 52 px, and switch knobs keep the existing instant state change instead of a 140 ms travel animation. All seven sections, saved values and behaviours are unchanged.
- `swift/alterc_system.swift --levels` records a 16 kHz mono WAV and emits `LV <0..1>` on stderr every 33 ms; when no LV line arrives the dock draws the documented static fallback (five 4 px bars and a 90° needle) and never invents movement. Apple Speech and cloud transcription are removed in 1.0.0; TinyASR runs in the Rust worker. Real microphone/VU levels still need a TCC-granted run on each machine.
- `vendor/freya-components/src/input.rs` carries three small patches: `line_height` / `show_scrollbar` builders and an IME guard that ignores Enter/Backspace/Esc while a composition preedit is active (`has_preedit()`), keeping composition keys with the input method.

## 2026-12-30 UI/UX remediation verification

The visual auditor `apps/alterc-desktop/scripts/ui_ux_audit.py` launches isolated temporary HOME/data fixtures, drives the real mark menu, onboarding and Settings windows, captures every state, scans each PNG with `ui-scan --json`, and checks edge margins, clipping/overflow, sidebar crossings, text overlap, RTL/LTR start alignment, mirrored sidebar numbers, segmented-row start alignment, and mark-menu width/height. Its `--mode full` matrix covers onboarding steps 0–3 in EN (LTR), FA (RTL light + dark), AR (RTL), ZH (LTR), plus the mark menu and all eight Settings sections in those languages/themes (75+ captures with scrolled General, Models and History states; the menu is captured for each language/theme).

Run it with:

```bash
cargo build -p alterc-desktop
apps/alterc-desktop/scripts/ui_ux_audit.py --binary target/debug/alterc-desktop --mode full --out /tmp/alterc-ui-audit
```

Latest local 1.0.1 release-binary run: 80 captures, 0 errors, 0 warnings. The raw markdown/JSON report is saved at `docs/design/audits/2026-12-30-ui-ux-full.{md,json}`; representative refreshed captures live in `docs/design/screenshots/` with the `ui-` prefix. Normal scrollable content continuing below the viewport is reported as info (`scroll_cutoff`), not an error.

Related smoke checks:
- `apps/alterc-desktop/scripts/asr_language_switch_smoke.sh <binary> <en.wav> <fa.wav> [models-dir]` — real TinyASR worker, English → Persian → English with the same installed kit + `en-fa` pack; latest release-profile run on this M1/8 GB Mac returned `language=en`, `language=fa`, `language=en` with 274 / 294 / 221 ms worker latencies.
- `--t0 "set volume to 42%"` / `--t0 "صدای مک رو ۶۰ کن"` — deterministic `native.set_volume` workflow; locally observed volume changed 60 → 42 and read-back verified, then restored to 60 by the test command.
- `apps/alterc-desktop/scripts/menu_settings_smoke.sh` — mark menu → Settings open path on a built bundle (update click coordinates if the menu height changes again).

## 1.0.1 patch fixes (2026-12-31)

- **Voice language chips:** fixed four-column equal-width grid. Cells share width and rows mirror per row in RTL: in Persian/Arabic row 1 reads فارسی، English، العربية، 中文 from the right, and the single Korean cell in the last row sits in the rightmost column with empty cells on the left. The old ragged intrinsic-pill left alignment is gone.
- **Permissions:** the section polls `permission_doctor_with_mic_probe(false)` every 900 ms and refreshes on app focus, showing bundle identity/signature/duplicate warnings, raw status and in-process probes for Screen Recording, Accessibility, Microphone and Input Monitoring. `AVCaptureDevice.requestAccess` runs on the main queue in the app process (`audio::request_microphone_async`); the 300 ms microphone probe runs only on explicit Refresh/Grant, never idle polling. Each service has **Open System Settings** with a fallback deep link and **Reset & Re-grant** that calls `tccutil reset` only for the app's own bundle id and relaunches. No Swift/helper sidecar owns TCC.
- **Recipes:** Test validation feedback is rendered inline directly under the clicked workflow row (`Workflow valid: …`) so it is visible even when the list is scrolled. Other row actions (toggle, confirm, export, edit save) also report inline; destructive removal/import notices stay in the list banner.
- **T1 optional router:** install runs in a window-scoped task and publishes a global watch progress (`RouterPhase`: Downloading / Verifying / Installed / Failed / Cancelled). Settings shows a real 4 px progress bar with decimal MB and percent, disables the install button while busy, survives switching sections, shows SHA-256 verification state and failures inline, and offers **Cancel download**. Cancellation interrupts both the HTTP response wait and streaming loop, removes the staging directory and returns the UI to an installable state. The client timeout is 300 s and the router benchmark still verifies the full download → SHA-256 → atomic activation path.
- **Permissions TCC caveat:** ad-hoc rebuilds change the app's code signature, so macOS may reset Screen Recording / Accessibility / Microphone grants for that copy. Release 1.0.3 uses a stable self-signed release identity (`AlterC Release Signing`) stored in GitHub Actions secrets so future updates share one designated requirement; Developer ID signing/notarization remains the trusted long-term path. See `docs/SIGNING_AND_UPDATES.md`.


## Interaction runtime states (2.2.0)

The floating host now reads the active `StateCard` from `AgentEvent::Interaction` and overlays interaction state without adding a modal:

- **Live panel / peek** — While the planner works, the status line shows the
  phase: active planning/acting, “Waiting for change in {app}…”, “Waiting for
  you…”, “Paused — press Continue”, or “Needs input — press Continue”. The
  meta line shows active time separately from waiting time, the wait target,
  last wake reason, an external-change notice (“external change seen;
  re-reading”), and the steer hint. Waiting time never counts as active time.
  Live panel footer has localized **Pause** (turns into **Continue** when paused
  or needing input), **Take over**, and **Stop**; peek keeps the existing 24 px
  Stop button while inheriting the same status/meta text. All controls are
  focusable buttons with localized labels and hit areas ≥ 24 px; labels still
  carry state without relying on colour alone.
- **Steer vs new request** — Sending while a task is running queues a steer
  instruction for the next planner step (existing behavior) and the composer
  notice says the message is steering the running task; the active session
  meta also shows “send a message to steer”. Stop ends the task; a fresh prompt
  after it starts a new task. Take over releases control without focusing or
  moving the target window.
- **History timeline** — Settings → History & logs shows a compact timeline
  derived from persisted `WAIT started`, `WAKE reason`, `CHANGE class`, `ROUTE`
  and `PAUSED` lines, plus a **Resume** button for paused/waiting/needs-input
  sessions (separate from **Run again**). Resume queues the same prompt with a
  resume state-card note, restored interaction ledger/wake history and a fresh
  active budget baseline; terminal sessions only offer Run again.
- **Reduce Motion / RTL / LTR** — No new animation is required for these
  states; existing 120 ms fade/reduced-motion rules apply. Persian/Arabic mirror
  the button row and status alignment; English/Chinese stay LTR. Long status
  text wraps at the existing two-line cap and is normalized/truncated instead
  of resizing the overlay. The full auditor captures the History timeline and
  Resume control; live-panel controls are covered by compile/unit checks and
  manual review because the auditor's static fixture matrix does not start a
  live planner task.
