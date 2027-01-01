# Sessions, watchers, skills and hands-free Chess

This note documents the v2 interactive assistant layer added on top of the
1.0.3 planner. Most of it lives in `crates/core` as pure state machines so it
can be tested without TCC, a microphone or a network provider.

## TaskSession and history migration

`crates/core/src/session.rs` defines `TaskSession`, `SessionState`
(`Idle`, `Listening`, `Planning`, `Acting`, `Waiting`, `NeedsInput`,
`NeedsConfirmation`, `Paused`, `Done(OutcomeStatus)`, `Failed`) and
`SessionTurn`. `Paused` can resume to `Planning`, `Listening`, `NeedsInput` or
`Idle`, and `can_resume()` includes it so a paused planner task stays
resumable in the same process without pretending it is terminal.
`transition_allowed` encodes the legal edges; in particular
`Waiting -> Acting` is rejected so a watcher trigger must go through
`Listening` or `Planning`. `Waiting` and `NeedsInput` are the only states
where `resume` is allowed in the same run; terminal sessions use
`run_again`, which creates a fresh session with the same prompt/skill.

`history.json` keeps the old `sessions` array. `HistorySession` adds defaulted
fields (`id`, `state`, `turns`, `wait`, `skill_id`, `outcome`); an empty
`v1.0.3` record still deserializes and upgrades to a `TaskSession` with a
synthetic Done(Partial) state, while the existing `summary` and `lines` stay
readable by the History UI. `config_store::upsert_task_session` respects
`privacy.save_history`; when it is false nothing is written. Secure-field
characters never enter `SessionTurn` because the recorder and skill compiler
drop them before persistence.

## Watchers

`crates/core/src/watch.rs` holds `WatchCondition` (`WindowTitleMatches`,
`AxElement`, `AppFrontmost`, `RegionStable`, `RegionChanged`, `Timer`,
`Hotkey`), `WatchSpec { condition, timeout_ms, poll_ms }`, a pure
`WatchEngine::tick(probe, now_ms, cancelled)` and a `WatchProbe` trait. The
engine is given monotonic time so tests use a virtual clock; it never calls a
model or audio code. `Region*` conditions return `None` from the probe when
Screen Recording or the screenshot privacy opt-ins are missing, and the
session reports a clear timeout/error instead of silently guessing.

`apps/alterc-desktop/src/session_runtime.rs` implements `BackendWatchProbe`
over `DesktopBackend` (one observe per poll, default 250 ms for Chess) and
`wait_for_watch` for background tasks. The planner also has a `session_wait`
tool that blocks locally with the same engine (default 120 s timeout).

## Skills

`crates/core/src/skill.rs` defines the JSON schema (`schema: 1`) with:

- `params` (`name`, `type: text|secret`, `description`, `required`, `example`;
  secret params may not carry an example),
- `preconditions` and per-state `expect` checks (`AxElement`,
  `WindowTitleMatches`, `AppFrontmost`, `MenuAvailable`, `RegionHash`),
- `states` with an optional action (`Press`, `SetValue`, `TypeText`, `Menu`,
  `Shortcut`, `Drag`, `BoardMove`, `Wait`, `Listen`, `Say`, `Goto`,
  `FallbackToPlanner`), ordered `next` transitions (`Match`, `Mismatch`,
  `Triggered`, `Failed`) and optional `wait_after`,
- `verify` independent checks, `source` (`Taught`, `CompiledFromTrace`,
  `Builtin`), `status` (`Draft`, `Verified`, `Disabled`) and version metadata.

Target selectors are an ordered ladder (`AxIdentifier` -> `RoleLabel` ->
`MenuPath` -> `Shortcut` -> `Ocr` -> `Geometry` -> optional `VisionGround`).
The runtime checks `expect` with a fresh observation before acting; a mismatch
or stale snapshot transitions to `__planner__`/fallback, never a blind retry of
an old ref. Reaching `__done__` runs `verify`; only all-passing evidence yields
`VerifiedSuccess`.

Built-in skills are data: `crates/core/skills/chess-play.json` is compiled
into the binary with `include_str!`. User skills live in
`~/Library/Application Support/AlterC/skills/*.json`; the store rejects
invalid schemas, duplicate built-in ids, dangling transitions and missing
verifiers. `SkillStore::record_verification` promotes a Draft to Verified only
when an independent `TaskOutcome` has `workflow_id == id`, status
`VerifiedSuccess` and non-empty all-true evidence; failed runs leave the Draft
untouched. `SkillStore::set_status` cannot mark a skill Verified without a
`last_verified_at` run. Export omits secret examples.

## Teach mode and demo compilation

`apps/alterc-desktop/src/teach.rs` runs a `CGEventTapCreate` session tap in
the app process (Accessibility + Input Monitoring). Click events are enriched
with an AX hit-test (`role`, `title`/`description`/`placeholder`, identifier,
secure/subrole check); key events use the AX focused element and
`CGEventKeyboardGetUnicodeString`, accumulating typing runs per focused field;
modified keys record canonical combos like `cmd+s`; app switches are recorded
when the frontmost app changes; scroll events are captured too. Secure fields
(role/subrole/label/identifier with `secure`, `password`, `passcode`, `secret`
or localized equivalents) never record characters: only a redacted Type marker
with `value: None`. No screenshots are stored.

`DemoTrace::from_json` and `to_json` redact secure values, secret-looking
labels/identifiers and token-shaped strings before saving. Tracing is stored
in `traces/demo-<epoch>.json`. `compile_demo_trace` is local/heuristic: typed
non-secret text becomes a `text_N` parameter with the value only as an
example, secure typing becomes `secret_N` with no example, stable AX/geometry
locators become rungs in the target ladder, and the final `FinalState` event
or explicit `final_checks` provides independent verification. A trace with no
action or no verifier returns `None` and is never stored. Every compiled skill
starts as `Draft`.

Settings → Skills exposes Start Teach, Stop & save demo, Compile demo to
Draft, Export, Test & verify and Disable/Delete. Test & verify is an explicit
user action; it runs the skill against the current `DesktopBackend` using
parameter examples, rejects secret parameters without an example, and calls
`record_verification`. It does not promote on failure.

## Hands-free Chess

The built-in Chess profile (`crates/core/profiles/chess.json`) is declarative
data: `bundle_id`, name, user/opponent window-title patterns, optional
normalized `regions.board`/`status`, board cols/rows/drag and capability tags.
The bundled profile ships with `calibration_required: true` and
`regions.board: null`; no geometry is guessed. Calibrate once with the measured
normalized window-relative board rect:

```bash
"dist/AlterC.app/Contents/MacOS/AlterC" --calibrate-chess <x> <y> <w> <h>
```

The command validates the rect, writes `profiles/com.apple.Chess.json` in the
app data directory (or `ALTERC_DATA_DIR`), and prints the saved path. Chess
intent is classified before the planner in all builds (`classify_chess_prompt`),
independently of `voice.hands_free`:

- A prompt with a concrete move (`e2 to e4`, `e2 به e4`, `شطرنج بازی کن e2 به
  e4`) launches Chess and runs one calibrated `BoardMove` with no microphone and
  no planner call. If Chess exposes AX piece labels (`white pawn, e2`), the
  source square and side to move are validated first; no labels leaves the
  calibrated geometry path unchanged. Missing calibration returns a clear
  `--calibrate-chess` message rather than sending the move to the planner.
- A play request without a move opens the calibrated skill message (or the
  calibration instruction) when hands-free is off. When `voice.hands_free=true`
  in Settings → Voice (off by default), it starts the hands-free session: it
  launches `com.apple.Chess` via the in-process backend, checks microphone
  authorization through `AVCaptureDevice.requestAccess`, and runs `chess-play`:

1. `listen` (max 8 s) is the only state that opens the microphone. The
   transcript is parsed locally by `parse_spoken_move`:
   `e2 to e4`, `e2 به e4`, `pawn e2 e4`, `e2e4`, Persian/Arabic digits; extra
   or ambiguous words return a clarification request instead of acting.
2. `BoardMove` turns `(from, to)` into two board cells with
   `move_rects` and a `Drag` using the window frame from the live observation.
   It requires a calibrated profile and a matching window title; otherwise it
   hands off to the planner with the concrete reason.
3. `wait_opponent` watches the title for `Black to Move|Thinking` (120 s
   timeout). While waiting, the microphone is closed and no planner call is
   made. It then waits for `White to Move` and says "Your turn" only when
   `voice.speak_replies` is enabled, then returns to `listen`.
4. Esc/Stop sets the session cancel flag; the watcher stops within one poll
   and an active recording is cancelled via the recorder's shared cancel flag.

The regression test `chess_hands_free_loop_keeps_mic_closed_while_waiting_and_uses_no_llm`
drives the full loop with a fake `SessionIo` and asserts: two listens, four
watcher waits, one announcement, spoken moves `e2e4`/`d2d4`, microphone closed
in every wait, state transitions through `Waiting` and `Listening`, and
cancellation ending in `Done(Cancelled)`. `unrecognized_utterance_returns_needs_input_instead_of_blind_action`
asserts an unsupported phrase produces `NeedsInput`/`NeedsConfirmation` and no
action. The pure `SkillRuntime` test in core covers verify failure and
watcher timeout fallback.

## Deferred for a later phase

- Eye Pack / board-FEN recognition and vision grounding (no VLM ships here).
- Model-based VAD (energy/RMS only in this release; Silero VAD is not bundled).
- Login agent that keeps a watcher alive after the user quits the app.
- Real-game Chess calibration and hands-free smoke on the user's Chess app were
  not performed in this build environment; the profile intentionally requires
  explicit calibration.


## Native Reminders

Reminder prompts are parsed locally in `crates/core/src/reminder.rs`
(`parse_reminder_request`) and routed before T0/T1/T2. Supported requests carry
an explicit create word, a title marker or colon, and a relative time in
minutes/hours (Persian, Arabic and Chinese digits accepted). Missing time uses
the 15-minute default; absolute dates like “tomorrow” or ambiguous clock times
return a clarification instead of guessing; titles are capped at 180 characters.

`apps/alterc-desktop/src/reminders.rs` defines the `ReminderStore` trait and
`execute_reminder_request`: not-determined asks once, full access and
write-only create, denied/restricted return actionable errors with the
**Open Permissions** action. `MacReminderStore` uses EventKit in-process
(`EKEventStore`, default list, `EKReminder` due-date components in the local
timezone). Only when EventKit fails for a non-permission reason does it fall
back to `osascript` with the title and minutes passed through `argv` (never
string interpolation). Tests use `FakeStore`; real TCC rows are not touched by
tests. Settings → Permissions shows the raw EventKit status and reset action.


## Interaction Runtime (2.2.0)

`crates/core/src/interaction.rs` is a pure, clock-injected model for multi-turn
sessions with live apps. It does not touch threads, GUI, network or models.

- **Control and phase.** `ControlOwner` is `Assistant`, `User` or `External`.
  `InteractionPhase` distinguishes `Planning`, `Acting`, `WaitingExternal`,
  `WaitingUser`, `Paused`, `NeedsConfirmation`, `Done` and `Failed`; the old
  `SessionState` remains compatible and `TaskSession.interaction` is
  `#[serde(default)]`. Waiting never jumps directly to Acting: a wake returns
  through Planning (or NeedsConfirmation/Paused). Actions require
  `owner == Assistant` and a valid phase/snapshot.
- **WaitSet.** `WaitSet` wraps a recursive `WaitExpr` (`Condition`, `Any`,
  `All`, bounded to 16 leaves and depth 4). Conditions cover targeted window
  titles/AX elements/focus, app frontmost, window appear/disappear, region
  stable/changed (privacy-gated by the existing screenshot opt-ins), timer,
  hotkey, user input and external change. Every leaf/group supports
  `stable_for_ms` and `debounce_ms`; the effective hold is the maximum so an
  event must remain true rather than fire on a transient frame. Old
  `WatchSpec` maps losslessly with `WaitSet::from_watch_spec`; `WatchEngine`
  stays for old callers. `WaitEngine::tick` returns `WakeReason`
  (`PredicateMet{index,detail}`, `ExternalChange{detail}`, `UserInput{kind}`,
  `Timeout`, `Cancelled`, `BackendUnavailable{detail}`).
- **Stable target window.** `WindowTarget` stores app/bundle id, optional
  window id, title hint and anchor label. `resolve_target_observation` observes
  that exact window and verifies identity/anchor; if the title or anchor no longer
  matches it returns a clear error and the runtime moves to NeedsInput/Paused.
  It never guesses the frontmost window. Mock supports popups, non-frontmost
  windows and disappearing windows.
- **State card, changes, ledger.** `StateCard` is versioned with
  snapshot/phase/owner/focused/actionable elements/delta/wait/last wake/last
  action/last change and renders fenced, escaped `<ui-data>`. Secure values
  are never copied. `classify_change` returns `Expected`, `External`, `Mixed`
  or `NoChange`. `ActionLedger` records planned/started/succeeded/failed/
  unknown side effects with signature, snapshot and pre/postcondition; a
  succeeded signature cannot replay and an unresolved started/unknown attempt
  requires independent verification first. Read-only observe can repeat.
- **Active time vs waiting time.** `InteractionState::advance_clock` only
  increments `active_elapsed_ms` in Planning/Acting; waiting time is tracked
  separately in `waiting_elapsed_ms`. The planner soft/hard time budget is fed
  from `active_elapsed_ms`, no-progress fingerprints only count active rounds,
  and waking resets the active baseline. Wait timeout is handled by the
  WaitSet deadline, not the planner budget.
- **Prerequisites and native-first.** `Skill.prerequisites` accepts
  `Permission`, `Calibration`, `AppAvailable` and `Custom` entries with an
  actionable message. `run_skill_session` checks them before any action or
  microphone use; missing ones return NeedsInput. `CapabilityRegistry` is a
  descriptor-only registry for native-first intent providers (EventKit
  Reminders is the existing registered example); core does not branch on a
  specific app and no new app-specific route was added in `main.rs`.
- **Steering and takeover.** The UI sends Pause/TakeOver/Continue through
  `RunControl`; the planner pauses at a step/tool boundary, takeover releases
  control to the user without focusing any window, and Continue hands control
  back with a fresh state card and the ledger preserved. `session_wait`
  interrupts on pause/takeover/user input/cancel instead of waiting blindly.
