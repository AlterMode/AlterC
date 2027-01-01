# Developing AlterC

This file covers building, testing, packaging and releasing the macOS app. Contributor rules (DCO sign-off, dependency licenses) are in [`CONTRIBUTING.md`](CONTRIBUTING.md). Signing and notarization steps are in [`docs/RELEASING.md`](docs/RELEASING.md); upgrade/TCC/Keychain details are in [`docs/SIGNING_AND_UPDATES.md`](docs/SIGNING_AND_UPDATES.md); Homebrew automation is in [`docs/HOMEBREW.md`](docs/HOMEBREW.md); sessions, watchers, skills and Teach mode are in [`docs/SESSIONS_AND_SKILLS.md`](docs/SESSIONS_AND_SKILLS.md). End-user guides live in the [wiki](https://github.com/AlterMode/alterc/wiki).

## Requirements

- Apple silicon Mac (arm64), macOS 14 Sonoma or newer for the GUI v2 backend
- Xcode Command Line Tools (`xcode-select --install`)
- Rust 1.97.0 (CI pins `1.97.0`; the workspace uses edition 2024)
- ImageMagick (`magick`) for icon generation
- No sidecar install is required for normal development. `./scripts/install.sh` only builds the legacy `ui-*` helpers and downloads the Rocuronium detector for `ALTERC_LEGACY_UI=1` debugging; release bundles contain neither the helpers nor the weights.

## Build, test and run

```bash
cargo test --workspace --locked
cargo test -p alterc-desktop --features gui-v2 --locked
cargo check -p alterc-gui --features macos-native --target aarch64-apple-darwin
cargo check -p alterc-desktop --features gui-v2-native --target aarch64-apple-darwin

# The release feature set: in-process AX/menu/input/microphone
cargo build -p alterc-desktop --features gui-v2-native --bin alterc-desktop --bin alterc-mcp
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

Workspace tests run without `gui-v2`, so `alterc-desktop` still compiles and passes with the old feature-off behavior. CI also runs the `gui-v2` mock-tool tests and a compile check with `gui-v2-native`, which pulls in `computer-use-rs = "=0.3.3"`, `cpal`, and the Objective-C AVFoundation bindings.

Use `ALTERC_DATA_DIR=/tmp/alterc-dev-data` when running a bare debug binary so your real config and history stay untouched. A bare binary cannot own TCC grants reliably: macOS attributes Accessibility, Screen Recording, Input Monitoring and Microphone to the responsible process, which is the terminal when you run `target/debug/alterc-desktop` directly. For permission work launch a signed `.app` bundle with `open`.

Unit tests never call TCC or a real microphone: audio resampling/WAV/VAD tests use synthetic buffers, doctor tests use temporary `.app` fixtures, and backend tests use `MockDesktop`. Real TCC checks are manual.

## Dev bundle and TCC identity

```bash
# Creates dist/AlterC Dev.app with bundle id xyz.altermode.alterc.dev
ALTERC_DEV=1 apps/alterc-desktop/scripts/bundle_macos.sh

# A debug profile implies the dev bundle automatically
ALTERC_PROFILE=debug apps/alterc-desktop/scripts/bundle_macos.sh
open "dist/AlterC Dev.app"
```

The dev bundle uses the local `AlterC Local Signing` certificate if it exists (create/trust it once with `apps/alterc-desktop/scripts/local_signing.sh`), otherwise ad-hoc with a warning. Its display name is **AlterC Dev** and its bundle id is `xyz.altermode.alterc.dev`, so it never shares TCC rows or Keychain items with an installed `xyz.altermode.alterc` build in `/Applications`. Do not install the dev bundle over the release app. If an old copy with the same bundle id exists on disk or old TCC rows remain, Settings → Permissions shows the duplicate path and warning; remove the old copy or use **Reset & Re-grant** for that service (the button runs `tccutil reset <Service> <own bundle id>` and relaunches the app). `ALTERC_RELEASE=1` makes `bundle_macos.sh` fail if the resulting signature is ad-hoc.

The microphone is captured in-process with `cpal` and `AVCaptureDevice` authorization (`src/audio.rs`); `Info.plist` carries `NSMicrophoneUsageDescription`. Accessibility, Screen Recording, Input Monitoring and menu actions also run in-process (`crates/gui/src/macos.rs`, `src/teach.rs`). The old `ui-scan`/`ui-act`/`ui-ax`/`ui-app` tools are hidden from the planner unless `ALTERC_LEGACY_UI=1`; do not use them to validate TCC because they are separate signed executables with their own identifiers. `alterc-system` was removed. The bundle contains no `Contents/Resources/bin` helpers and no model weights.

## In-process GUI backend

`crates/gui` holds the backend-neutral observation/action contract, `MockDesktop` for CI, and the macOS adapter `MacDesktop` over `computer-use-rs = "=0.3.3"`. The release bundle is built with `gui-v2-native`; `tool_specs()` then hides the legacy sidecar tools and exposes `observe`, `act`, `app_actions`, `app_launch` and `session_wait`. `app_launch` launches by bundle id/name/path with `/usr/bin/open` and polls the AX tree (8 s default) before returning; `observe` resolves the window from AX, reports its frame and refreshes snapshots. `Action::Menu` and `app_actions` use in-process AX menu-bar traversal with a bounded node walk; `Predicate` includes `WindowTitleMatches`, `ElementValue`, `ElementEnabled` and `ElementPresent`.

Screenshots remain off by default: both `privacy.share_screenshots` and the active provider's `vision` must be true, and `include_screenshot=true` must be requested. `backend_skill_backend` only asks for a screenshot for an explicit region check and only when both flags are true. See [`docs/GUI_BACKEND.md`](docs/GUI_BACKEND.md) for the contract and known limits.

## Planner budget, context and routing (2.1)

`crates/core/src/budget.rs` owns the planner budget and repair limits. Defaults are 14 base steps, 4-step extensions up to 4 automatic extensions, hard cap 40, 90 s soft / 60 s extension / 600 s hard time, token cap off, no-progress pause after 2 unchanged state cards, repairs 5 total and 2 per `ErrorClass`, and `auto_continue=false`. `agent.rs` emits `AgentEvent::Usage` (persisted as `USAGE ...` log lines) and `AgentEvent::Paused`; the host UI wires the notice to `RunControl::request_continue`, and the planner waits without polling the provider until Continue or cancel. Non-interactive callers with no `RunControl` stop cleanly on a soft limit. Do not remove the hard caps when adding tools.

`observe` returns a delta/state card after the first observation of an app/window unless `full=true`; unchanged refs are intentionally omitted and the card says so. Do not assume an old ref survives a new snapshot. `compact_turns_for_context` keeps assistant tool calls paired with their tool results, keeps the newest UI observation readable, caps one result at 6,000 characters, and caps total tool-result text at 36,000 characters. `repair_hint` classifies errors and returns class-specific fallback guidance; stale snapshots must re-observe, never replay the old plan. `crates/gui/src/macos.rs` retries AXError -25200/`CannotComplete` presses with pointer delivery before Return/Space.

Deterministic, callback-free intent rules live in `apps/alterc-desktop/src/router.rs` (`rule_workflow_id` / `route_rules`). They are the primary T1 path for parameterless settings/appearance paraphrases in EN/FA/AR/ZH and need no model. The optional Blink static router loads only when installed and logs `ROUTER_ROUTE source=...`. Native Reminders parsing is in `crates/core/src/reminder.rs`; EventKit creation and its fake-store tests are in `apps/alterc-desktop/src/reminders.rs`. Reminder prompts never call the planner.

The local judge scaffold (`crates/core/src/judge.rs`) is `NoJudge` only in 2.1.0; `JudgeConfig` defaults to `Off`. See [`docs/JUDGE_BENCHMARK.md`](docs/JUDGE_BENCHMARK.md) before adding any model, runtime or download. Do not add judge weights to the bundle.

## Sessions, skills and Chess calibration

`docs/SESSIONS_AND_SKILLS.md` describes `TaskSession`, watcher conditions, the JSON skill schema (`Draft`/`Verified`/`Disabled`), Teach mode, verify-before-store, and the hands-free Chess loop. A few practical notes:

- History files from 1.0.3 load unchanged; missing fields default and old sessions upgrade to `TaskSession` views. `privacy.save_history=false` prevents writes.
- Skills live in `~/Library/Application Support/AlterC/skills/*.json`; demos in `traces/`; AppMap caches in `appmaps/`; calibrated profiles in `profiles/`. Secure fields are never recorded as text and demo traces are redacted before saving.
- Hands-free sessions are opt-in: Settings → Voice → **Hands-free sessions**. The microphone opens only in `Listening`; while `Waiting` it is closed and no planner model is called. The transcript is parsed locally for moves like `e2 to e4`, `e2 به e4`, `pawn e2 e4`; an unsupported phrase returns a clarification request instead of acting.
- Typed Chess routing is independent of `voice.hands_free`. A concrete move runs the calibrated `chess-play` `BoardMove` once with no microphone and no planner call; a play request without a move answers with the calibrated skill state or the calibration command. If Chess exposes AX piece labels (`white pawn, e2`), the source square and side to move are checked before dragging; absent labels keep the calibrated geometry path. Hands-free voice remains opt-in.
- Chess geometry is not guessed. Until you calibrate the board, the Chess profile has `regions.board: null` and Chess reports that calibration is required. Calibrate once with the measured normalized window-relative board rect:

```bash
"dist/AlterC.app/Contents/MacOS/AlterC" --calibrate-chess 0.12 0.14 0.76 0.76
```

The command writes `profiles/com.apple.Chess.json` under the app data directory (or `ALTERC_DATA_DIR`). Use your actual measured rect; the values above are syntax examples, not defaults.

## Permissions Doctor

Settings → Permissions shows the executable path, bundle id, version, whether it runs inside a `.app`, the codesign identifier/authorities/Team ID/designated requirement, duplicate copies of the same bundle id, and warnings (bare binary, ad-hoc signature, duplicates). Each service row shows the raw API status and a real in-process probe:

- Accessibility: `AXIsProcessTrusted` plus an `AXUIElementCopyAttributeValue` probe on the focused application.
- Screen Recording: `CGPreflightScreenCaptureAccess` plus a one-frame `CGDisplayCreateImage` capture.
- Microphone: `AVCaptureDevice.authorizationStatus` plus a 300 ms capture probe on explicit Refresh/Test or right after granting; background polling never opens the microphone.
- Input Monitoring: `CGPreflightListenEventAccess` and `CGRequestListenEventAccess` for Teach mode.
- Reminders: `EKEventStore.authorizationStatusForEntityType(Reminder)` in-process (full access or write-only counts as writable; not-determined requests access once from a blocked task; denied/restricted show a clear **Open Permissions** notice). The Info.plist carries `NSRemindersFullAccessUsageDescription`, `NSRemindersUsageDescription` and `NSAppleEventsUsageDescription`; the AppleScript fallback passes title and minutes via argv, never string interpolation, and is skipped when permission is denied.

Buttons open deep links (`x-apple.systempreferences:...Privacy_Accessibility`, etc.) with a fallback to the Privacy & Security root if macOS rejects a pane URL, and **Reset & Re-grant** runs `tccutil reset` only for the app's own bundle id before relaunching. Status and probes refresh on a 900 ms timer and whenever the app becomes active; do not rely on pane titles across macOS 27+.

## UI auditor

The visual auditor launches AlterC against isolated temporary HOME/data fixtures, captures onboarding and the nine Settings sections (including Skills and the Reminders row in Permissions) in EN/FA/AR/ZH and light/dark, scans each PNG with `ui-scan`, and checks margins, clipping, sidebar alignment and RTL/LTR geometry. Run `--mode full` after any UI change and keep the report under `docs/design/audits/`; the gate is 0 errors and 0 warnings:

```bash
cargo build -p alterc-desktop
apps/alterc-desktop/scripts/ui_ux_audit.py \
  --binary target/debug/alterc-desktop \
  --mode full \
  --out /tmp/alterc-ui-audit
```

`--mode quick` covers EN/FA onboarding plus General, Models and History. Earlier saved reports are under [`docs/design/audits/`](docs/design/audits/).

## Package and release

`bundle_macos.sh` builds with `--features gui-v2-native`, writes `Info.plist` (`LSMinimumSystemVersion` 14.0, bundle id `xyz.altermode.alterc` or `xyz.altermode.alterc.dev` for dev), builds `AppIcon.icns`, signs (explicit `ALTERC_SIGN_IDENTITY`, Developer ID, Apple Development, local identity, or ad-hoc fallback), optionally notarizes, and writes `dist/AlterC-<version>-macos-arm64.{zip,dmg}`. It never copies sidecars or model weights. `ALTERC_RELEASE=1` rejects ad-hoc output.

Public builds are not notarized with an Apple Developer ID yet. 1.0.3+ release builds use the stable self-signed `AlterC Release Signing` identity from repository secrets, so the designated requirement stays the same across releases; Gatekeeper still requires System Settings → Privacy & Security → Open Anyway or right-click Open. Upgrading from ad-hoc 1.0.0–1.0.2 to 1.0.3 changes the requirement once (config, history, models and Keychain items stay; one permission/Keychain prompt may appear). The local `AlterC Local Signing` identity is for this Mac only and is never used in CI release assets. Details: [`docs/SIGNING_AND_UPDATES.md`](docs/SIGNING_AND_UPDATES.md) and [`docs/RELEASING.md`](docs/RELEASING.md).

## CI and release automation

- `.github/workflows/ci.yml` runs on pushes to `main` (documentation/screenshot-only changes are skipped), pull requests and manual dispatch on a `macos-15` arm64 runner: format, `cargo test --workspace --locked`, `cargo test -p alterc-desktop --features gui-v2 --locked`, `cargo check` for `alterc-gui --features macos-native` and `alterc-desktop --features gui-v2-native`, `cargo audit`, `cargo deny check advisories bans licenses sources`, release hygiene, license regeneration, an ad-hoc bundle build, a check that `Contents/Resources` contains no model archives/weights or bare helpers in `bin/`, and a smoke artifact. No sidecars are installed.
- `.github/workflows/release.yml` runs on `v*` tags or manual dispatch, runs the same checks, imports the optional signing certificate, builds with `ALTERC_RELEASE=1` when signing secrets are configured, checks the non-adhoc designated requirement, and publishes the ZIP, DMG, checksums, source archive, license bundle, SBOM and build-provenance attestations. Release signing/upgrade notes are in [`docs/RELEASING.md`](docs/RELEASING.md).

## Repository layout

| Path | Contents |
|---|---|
| `apps/alterc-desktop/` | Freya 0.5.4 app: `main.rs`, `session_runtime.rs`, `reminders.rs` (EventKit), `audio.rs`, `teach.rs`, `sidecars.rs`, `settings.rs`, `agent.rs`, `router.rs`, `voice_models.rs`, `config_store.rs`, `native.rs`, `palette.rs`, `icons.rs`, assets and scripts; `alterc-mcp.rs` stdio server |
| `crates/core/` | Config/onboarding, policy/outcomes, session/watch models (including Paused), budget/repair manager, reminder parser, judge scaffold, skill schema/runtime/compiler, Chess profile/move parser, AppMap/menu parser, pattern matcher, recipes, workflow runner, learned compiler, TinyASR/TTS manifests |
| `crates/gui/` | Observation/action contract, `MockDesktop`, macOS adapter (`macos.rs` + in-process AX menu helpers), examples and smoke script support |
| `crates/llm/` | Streaming/non-streaming OpenAI-compatible and Anthropic clients, tool calling, images, Ollama listing, usage metrics |
| `scripts/` | Legacy local-eyes sidecars (`ui-*`), `install.sh` for `ALTERC_LEGACY_UI=1`, `gui-smoke.sh`, TTS-only `voice_worker.py` |
| `vendor/` | TinyASR, local Freya patches |
| `docs/` | Design notes, release history, signing, GUI backend, sessions/skills, licenses and audits |
| `.github/workflows/` | CI and release automation |

First-party code and documentation are AGPL-3.0-or-later; third-party notices are in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and generated license texts in [`docs/THIRD_PARTY_LICENSES.md`](docs/THIRD_PARTY_LICENSES.md). Every binary release ships the matching source archive.


## Interaction runtime and native events (2.2.0)

`crates/core/src/interaction.rs` holds the pure runtime model (`WaitSet`,
`WaitEngine`, `WindowTarget`, `StateCard`, `ChangeClass`, `ActionLedger`,
`InteractionState`, `Prerequisite`, `CapabilityRegistry`). New tests there use
only virtual clocks and fake probes. `apps/alterc-desktop/src/interaction_runtime.rs`
adapts it to `DesktopBackend`/`DesktopEventStream`; `EventBackendProbe` clears
its per-tick cache and observes at most once per window per predicate tick, and
event-driven waits skip probes on idle slices. The planner calls `session_wait`
through `wait_for_wait_set_async` (tokio timers plus blocking predicate ticks);
the old single-condition `wait_for_watch` helper remains only for legacy
compatibility tests and is not on the planner/skill main path.

The eight virtual-clock scenarios live in
`interaction_runtime::tests::scenario_1..8` and cover turn-based external
changes, coalesced chat bursts, upload progress/error/timeout/cancel, 2FA
external change then Continue, shared-document conflict + ledger replay guard,
pause/steer/takeover without focus stealing, multi-window popup/non-frontmost/
target-lost behavior, and wait timeout vs active budget/no-progress. The
long-wait test asserts a 9 s title wait uses at most 2 observes (baseline+wake)
instead of 37 polling ticks at 250 ms.

`MockDesktop::schedule_mutation` and `MockEventTransport` let tests script
external actors and transport failures without sleeping. The native adapter is
`MacDesktop::subscribe_events` in `crates/gui/src/macos.rs`: AXObserver on a
dedicated CFRunLoop thread plus NSWorkspace frontmost polling and lightweight
callbacks. CI compiles it with `cargo check -p alterc-gui --features
macos-native --target aarch64-apple-darwin --locked`; real TCC/event smoke is a
manual checklist and is not run in CI. Run the full UI auditor after any of
the live-panel/History changes; the 2.2.0 report is in
`docs/design/audits/`.

Resume from History passes the persisted interaction state (ledger, wake
history) into the new planner run with a fresh active budget baseline and a
state-card note; completed side-effect signatures stay blocked by the ledger.
