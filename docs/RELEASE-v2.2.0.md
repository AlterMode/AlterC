# AlterC 2.2.0 — event-driven interaction runtime for live apps

AlterC 2.2.0 builds on 2.1.0 with a general multi-turn interaction runtime for
live apps. "Chess" is no longer the special case: a WaitSet, stable window
target, control ownership, action ledger, change classification, event-driven
wakeups and separate active/waiting time work for chat, uploads, 2FA,
shared documents, popups and any other live window. AGPL-3.0-or-later,
TinyASR-only voice, local-first defaults, bundle id `xyz.altermode.alterc`, the
stable signing identity/designated requirement, data paths and
`ALTERC_DATA_DIR` are unchanged. No model weights, judge runtime or helper
binaries are in the app bundle.

## What changed

### General interaction core (`crates/core/src/interaction.rs`)

- **Ownership and phases.** `ControlOwner` (`Assistant`/`User`/`External`) and
  `InteractionPhase` (`Planning`, `Acting`, `WaitingExternal`, `WaitingUser`,
  `Paused`, `NeedsConfirmation`, `Done`, `Failed`) are stored in a defaulted
  `TaskSession.interaction` field; old config/history files load without reset.
  Waiting cannot jump to Acting: wake returns through Planning or
  NeedsConfirmation/Paused. Actions require Assistant ownership and a valid
  phase/snapshot.
- **WaitSet.** Recursive `WaitExpr` (`Condition`, `Any`, `All`, max 16 leaves,
  depth 4) with targeted window-title/AX/focus, app frontmost, window
  appear/disappear, region stable/changed (existing Screen Recording and
  privacy opt-in gate), timer, hotkey, user-input and external-change
  conditions. Leaves/groups support `stable_for_ms` and `debounce_ms`; the
  effective hold is the maximum so transient frames do not wake. Legacy
  `WatchSpec` maps via `WaitSet::from_watch_spec`; old `WatchEngine` stays
  compatible.
- **Wake reasons.** `PredicateMet { index, detail }`, `ExternalChange`,
  `UserInput`, `Timeout`, `Cancelled`, `BackendUnavailable`.
- **Stable target windows.** `WindowTarget` keeps app/bundle id, optional
  window id/title hint and an anchor label. Re-resolution checks the exact id,
  title and anchor; a missing or mismatched target yields a clear NeedsInput/
  Paused error instead of guessing the frontmost window.
- **State cards, changes and idempotency.** `StateCard` is versioned and
  contains snapshot, app/target/title, phase/owner, focused/actionable
  elements, delta, active wait/reason, last wake, active time and last
  action/change; render is bounded, escaped and `<ui-data>` fenced, with no
  secure values. `ChangeClass` is `Expected`/`External`/`Mixed`/`NoChange`.
  `ActionLedger` tracks planned/started/succeeded/failed/unknown side effects;
  a succeeded signature cannot replay and an unresolved started/unknown attempt
  needs verification before retry. Read-only observes may repeat.
- **Active time vs waiting time.** `InteractionState` counts active time only
  in Planning/Acting and waiting time separately. The planner soft/hard time
  budget uses active time, no-progress counts only active rounds, and wake
  resets the active baseline; wait timeout uses the WaitSet deadline. Waiting
  never burns the soft time budget or triggers no-progress.
- **Generic prerequisites and native-first structure.** Skills declare
  `prerequisites` (`Permission`, `Calibration`, `AppAvailable`, `Custom`);
  missing prerequisites return NeedsInput before microphone or actions. The
  `CapabilityRegistry` descriptor supports registering native intent providers
  (EventKit Reminders remains the existing route); no new app-specific special
  branch was added in `main.rs`, and typed/hands-free Chess behavior remains
  regression-safe.

### Event-driven runtime (`apps/alterc-desktop/src/interaction_runtime.rs`)

- The planner `session_wait` tool is suspended by an async tokio wait instead
  of a blocking tool dispatch. `WaitSet` JSON accepts legacy `condition` plus
  `conditions` with `mode: any|all`, target, stability/debounce, timeout, poll
  and reason. On wake the runtime re-observes the target/app and returns a
  fresh state card plus `wake_reason`, `elapsed_ms`,
  `planner_calls_during_wait=0 microphone=closed`; pre-wake refs are stale.
  Timeout/backend/permission/target loss enters Paused/NeedsInput with
  Continue; cancel stops cleanly; external changes set the change class.
- `EventBackendProbe` observes at most once per window per predicate tick and
  clears cache on `begin_tick`. Idle event-driven waits do not probe at all;
  unsupported/disconnected streams fall back to adaptive polling (starts at
  `poll_ms`, doubles to 2 s). Skill `SessionIo::wait` uses the same
  `WaitSet`/`WaitEngine` path through `RealSessionIo`.
- Live Pause/TakeOver/Continue/cancel is wired through `RunControl`; pauses
  happen at step/tool boundaries, waiting sessions respond to pause/takeover/
  user input, no action runs under User/External ownership, and takeover does
  not focus or move any window.

### Native and mock event sources (`crates/gui`)

- `DesktopBackend` gains optional `subscribe_events`, `list_windows` and
  `frontmost_app_name`. `DesktopEvent`, `DesktopEventKind`, `EventInterest` and
  `DesktopEventStream` use monotonic `seq`, bounded/coalesced queues and
  non-blocking `drain`; `recv_timeout` is only for background/skill threads.
- `MockDesktop` now scripts external actors with `schedule_mutation`
  (`SetTitle`, `SetElementValue`, `SetElementEnabled`, `SetElementFocused`,
  `AddElement`, `RemoveElement`, `SetFrontmost`, `ExternalChange`, `AddPopup`,
  `RemovePopup`, `SetPrimaryVisible`), virtual clock, burst coalescing,
  popup/non-frontmost windows, `inject_event`, and
  `set_event_transport(Unsupported|PermissionDenied|Disconnected)` plus
  observe-call/dropped-event counters. No real sleeps are used in tests.
- `MacDesktop::subscribe_events` uses a dedicated AXObserver CFRunLoop thread
  plus NSWorkspace frontmost polling (250 ms) and `AXIsProcessTrusted`;
  callbacks only enqueue compact events and never call observe or take the
  `MacDesktop` mutex. Cleanup joins the thread and releases the observer.
  `CGWindowList` was not added: existing AX observation/window resolution and
  AXWindowCreated events cover target discovery without a new dependency or
  extra Screen Recording title requirements; popup/listing behavior is
  documented as a native fallback limitation.

### UI and History

- Live panel/peek status now reflects interaction phase and owner: waiting for
  an app/window change, waiting for the user, paused, or needs input, with the
  wait reason/target, active time separated from waiting time, last wake
  reason, external-change notice and steer hint. The live footer adds localized
  focusable **Pause/Continue**, **Take over** and **Stop** buttons; peek keeps
  its 24 px Stop. Sending while running still steers the active task and is
  labelled as such.
- Settings → History & logs shows a compact wait/wake/change/route/paused
  timeline in recent replies and request logs, and a separate **Resume** action
  for paused/waiting/needs-input sessions. Resume restores the persisted
  interaction state (including the action ledger and wake history), starts a
  fresh active budget/no-progress baseline and adds a resume state-card note;
  terminal sessions only offer **Run again**. Strings are in EN/FA/AR/ZH with
  RTL/LTR and light/dark support.
- The 2.2.0 UI audit fixture was extended with wait/wake/change timeline lines
  and a paused session so the auditor captures the new History timeline and
  Resume control.

### Model / judge / downloader decision

No local judge model is shipped. The 2.2.0 benchmark was not run, so
`DecisionJudge` remains `NoJudge` (always abstains), `judge.mode` stays `off`,
and there is no optional-model onboarding/Settings card or fake UI. No new
model/downloader UI was added; the existing pinned Blink opt-in router
download behavior is unchanged. No weights or runtime dependencies were added
to the bundle.

## Measured behavior (virtual-clock mock benchmarks)

These are actual assertions from the 2.2.0 tests, not estimates from a live
model:

- 9,000 ms title wait with a 250 ms poll interval and event-driven source:
  **2 observes** (baseline + wake) in the mock; the old 250 ms polling loop
  would issue **37 probe ticks** (0, 250, …, 9000 ms). Wake latency was exact
  virtual time 9,000 ms.
- 400 title notifications scheduled 10 ms apart coalesced into a bounded burst
  (asserted < 400, single coalesced event in the fixture) with monotonic seq.
- 2,000 ms waiting interval left `active_elapsed_ms` unchanged at **1,500 ms**
  in scenario 8; waiting time accumulated separately; no-progress stayed at
  zero during waiting.
- Waiting test paths contain no planner/LLM client; `session_wait` result
  reports `planner_calls_during_wait=0 microphone=closed`; wake produces one
  fresh state card for the next planner turn.
- The eight generalized mock scenarios passed: turn-based external change,
  chat burst/coalescing, upload progress/done/error/timeout/cancel, 2FA
  external change + Continue, shared document conflict with stale-snapshot
  rejection + ledger replay block, pause/steer/takeover without focus theft,
  multi-window popup/non-frontmost/target-lost, and timeout/budget/idempotency.

## Verification in this release

- `cargo test --workspace --locked`: core 115, desktop 120 (+2 ignored), MCP 17, gui 24, llm 19, tinyasr 31, tinyasr doctests 2 — all passed.
- `cargo test -p alterc-desktop --features gui-v2 --locked`: desktop 143 (+2 ignored), MCP 17 — all passed (includes 9 interaction-runtime mock tests, the 8 generalized scenarios, prerequisite gating, and existing 2.1 regressions).
- Native compile checks for `alterc-gui --features macos-native` and
  `alterc-desktop --features gui-v2-native` on `aarch64-apple-darwin`:
  both passed.
- `cargo fmt --all -- --check`, clippy default/native, `cargo deny check
  advisories bans licenses sources`, `cargo audit`, and release hygiene:
  all passed (clippy rc 0 default and native; `cargo deny`: advisories/bans/licenses/sources ok; `cargo audit` rc 0 with 6 allowed unmaintained warnings; release hygiene OK).
- License collector: 603 crates, 603 covered, 1148 files, 0 gaps, 198,466 bytes (no dependency added; features only).
- UI/UX auditor full run on the final 2.2.0 debug binary: **85 screens, 0
  errors, 0 warnings** across EN/FA/AR/ZH onboarding and nine Settings sections
  (light, FA dark, scrolled History/models/general); report at
  `docs/design/audits/2027-01-01-ui-ux-v2.2.md` (+ `.json`). A sidebar brand
  spacing issue found as an OCR overlap in the Arabic History scroll capture
  was fixed (4 px between brand name and version) and the full audit rerun to
  0/0.
- Local release bundle built with `apps/alterc-desktop/scripts/bundle_macos.sh`
  (`gui-v2-native`, version 2.2.0, local `AlterC Local Signing`): 45 MB app,
  18 MB ZIP, 20 MB DMG; `Contents/Resources` contains only `AppIcon.icns`;
  EventKit/ApplicationServices linked; Info.plist version 2.2.0 and usage
  descriptions present; `codesign --verify --deep --strict` OK.
- Temp-data bundle smoke: `--permission-doctor` returned bundle id
  `xyz.altermode.alterc`, version 2.2.0, inside_app true, reminders raw 0
  ("EventKit Reminders permission not requested yet"); `--calibrate-chess`
  wrote `profiles/com.apple.Chess.json` with rc 0; no user TCC/data rows were
  modified.
- Native read-only event smoke (`macos_events_smoke` example) with this Mac's
  Accessibility and Screen Recording already true: Google Chrome window list
  returned one window id `106`, observe returned snapshot 2 with 80 elements,
  `subscribe_events` succeeded and stayed connected for 500 ms (0 events
  because no external UI change was triggered); Finder subscription also
  succeeded/connected with 0 events but its observe/window listing returned
  AppNotFound (no capturable window); Notes was not running. This verified
  backend init, AX observe, window list, AXObserver thread/subscription and
  clean close, not a live wake on a triggered notification.

## Known limitations / deferred

- Real macOS TCC Reminders grant/creation and real Chess calibration/drag play
  were not executed against the user's live data/windows in this environment
  (same deferral as 2.1.0); fake-store/unit/mock coverage remains.
- Native AXObserver/NSWorkspace event wake on a triggered live notification
  was not exercised in the read-only smoke (0 events arrived in 500 ms); the
  adapter init/subscription/cleanup and the mock event scenarios were tested.
  The poll-based fallback remains the compatibility path for apps with weak AX
  notifications. Native `list_windows` still wraps AX observation (no
  CGWindowList); popup/multi-window tests use MockDesktop.
- History Resume restores persisted interaction state/ledger into a fresh
  planner run with a resume note; it does not resume an in-memory Rust stack
  across an app restart, and the UI/Host still records it as a new history
  entry with the original prompt.
- The live-panel controls are exercised by compile/unit tests and manual
  review; the static UI auditor matrix captures onboarding and Settings
  (including the new History timeline/Resume) but does not start a live planner
  task to screenshot the floating live panel.
- The optional judge benchmark was not run; no judge model/runtime was added.
  No new generic resume downloader UI was shipped because no model was added.
