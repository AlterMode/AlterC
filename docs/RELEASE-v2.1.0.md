# AlterC 2.1.0 — long-running tasks, leaner planning, native Reminders and typed Chess

AlterC 2.1.0 keeps the v2.0.0 base: AGPL-3.0-or-later, TinyASR-only speech,
local-first defaults, the same bundle id (`xyz.altermode.alterc`), signing
identity, designated requirement, data paths and `ALTERC_DATA_DIR`. The app
still requires macOS 14 Sonoma or newer on Apple silicon and ships no model
weights, judge model, or helper binaries in `Contents/Resources`.

## Highlights

- **Adaptive planner budget and explicit pause/continue.**
  `planner_budget` defaults are 14 base planner steps, 4 steps per extension,
  up to 4 automatic extensions, a 40-step hard cap, 90 s soft time budget with
  60 s extensions, 600 s hard time cap, optional total-token cap (off by
  default), no-progress pause after 2 unchanged rounds, and automatic continue
  off. The planner emits `USAGE` log lines from provider-reported tokens
  (including reasoning/cached details and stream timing). A soft limit or
  no-progress round emits a paused notice with a **Continue** action; the
  planner waits on `RunControl` instead of spinning, adds an explicit compact
  state card on resume, and never exceeds the hard caps. Non-interactive
  callers stop cleanly at the soft limit instead of hanging.
- **Multi-step repairs with class limits and no blind retries.**
  Failed tool calls are classified (`StaleSnapshot`, `ElementMissing`,
  `AxFailure`, `Disabled`, `SecureField`, `Permission`, `AppNotFound`,
  `Timeout`, `Cancelled`, `Network`, `Other`). Each class gets up to 2 repair
  hints and the task up to 5 total (both configurable); cancellation never
  repairs. A stale snapshot still returns expected/current ids and guidance to
  observe fresh, never retry the old plan. AX press failures caused by
  AXError -25200 / `CannotComplete` fall back in order to background pointer
  click, global pointer click, background double-click, then Return/Space.
- **Leaner planner context and observations.**
  `observe` returns a compact delta/state card by default after the first
  observation of an app/window, with `full=true` to restore the full tree;
  delta cards state that unchanged element refs are omitted. `act` accepts an
  ordered multi-step plan and returns the focused state plus delta instead of
  duplicating the whole tree. Tool results are compacted to a 6,000-character
  per-result cap and a 36,000-character planner-context cap while preserving
  tool-call/tool-result pairing and the newest UI observation. `app_actions`
  explicitly says when no menu actions matched.
- **Provider transport tuning, caching and usage.**
  `ProviderConfig.tuning` supports `max_tokens`, `max_completion_tokens`,
  `reasoning_effort`, `disable_thinking`, `temperature` and validated
  non-structural `extra_body` fields. OpenAI-compatible payloads send
  `max_completion_tokens`/`max_tokens`, `reasoning_effort`, temperature and
  `think:false` when requested; Anthropic payloads honour max tokens,
  temperature, `thinking.type=disabled` and ephemeral `cache_control` on the
  system prompt and last tool. Existing configs load with defaults preserving
  their old payload shape.
- **Local intent routing without a new model.**
  Parameterless settings/appearance intents in English, Persian, Arabic and
  Chinese now route through deterministic local rules before the optional
  Blink static router. Rules need no download and work with no model installed;
  Blink remains the optional fallback only after an explicit Install. Routing
  logs `ROUTER_ROUTE source=rule|blink|none ...` without logging the prompt.
- **Native Reminders route (no planner).**
  Prompts such as «یه ریمایندر برای ۱۵ دقیقه برام ایجاد کن», “remind me in 20
  minutes to call Ali” or title reminders route locally and create the reminder
  in-process through EventKit (`NSRemindersFullAccessUsageDescription` and
  `NSRemindersUsageDescription` are in Info.plist). If EventKit cannot save and
  permission was not denied, an AppleScript fallback receives the title and
  minutes through argv, never string interpolation. Denied/restricted access
  stops with a clear message and **Open Permissions** deep link (no GUI loop).
  Absolute/ambiguous times ask for a relative time instead of guessing. The
  event title is capped at 180 characters. Settings → Permissions adds a
  Reminders row and reset button; the permission doctor reports the EventKit
  status. Tests use a fake store and never touch real Reminders/TCC.
- **Typed Chess is deterministic and independent of hands-free voice.**
  Chess prompts are classified whether or not `voice.hands_free` is on. A move
  like `e2 to e4` / `e2 به e4` launches Chess and runs one calibrated typed
  skill action with no microphone and no planner call; a play request without
  a move shows the calibrated skill state or the one-time
  `AlterC --calibrate-chess` instruction instead of sending the prompt to the
  planner. When Chess `BoardMove` can read AX piece labels, the source square
  and side to move are validated first; missing labels keep the calibrated
  geometry fallback. Hands-free sessions remain opt-in under Settings → Voice.
- **No local judge yet.**
  `JudgeConfig` defaults to `Off`, `NoJudge` always abstains, and no judge
  weights/runtime/download ship in 2.1.0. The Phase 2 benchmark criteria and
  the not-run 2.1.0 decision are in `docs/JUDGE_BENCHMARK.md`.

## Compatibility and signing

The release continues using the stable self-signed `AlterC Release Signing`
identity (no Apple Developer ID/notarization), the same bundle id and
designated requirement as 2.0.0. Existing config, history, Keychain items,
TCC grants and downloaded voice/optional models remain valid. Gatekeeper still
requires **Open Anyway** on first launch of public builds. The Homebrew cask is
updated after the release and still requires macOS 14 Sonoma.

## Downloads

- `AlterC-2.1.0-macos-arm64.dmg`
- `AlterC-2.1.0-macos-arm64.zip`
- `SHA256SUMS-2.1.0.txt`
- `AlterC-2.1.0-source.tar.gz` — complete corresponding source from tag
  `v2.1.0`.
- `third-party-license-texts.tar.gz`, `AlterC-2.1.0-sbom.cdx.json`

## Verification in this release

- `cargo test --workspace --locked`: core 108, desktop 120 (+2 ignored), MCP 17,
  gui 24, llm 19, tinyasr 31, tinyasr doctests 2 — all passed.
- `cargo test -p alterc-desktop --features gui-v2 --locked`: desktop 133
  (+2 ignored), MCP 17 — passed. New mock tests cover delta/full observe,
  no-progress/soft-budget pause with explicit Continue, stale-snapshot repair
  guidance without blind retry, multi-step repair class limits, context
  compaction pairing, multilingual router rules, Reminders permission
  fake-store behavior, and typed/AX Chess validation.
- `cargo check -p alterc-gui --features macos-native --target
  aarch64-apple-darwin --locked` and `cargo check -p alterc-desktop --features
  gui-v2-native --target aarch64-apple-darwin --locked`: both passed.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --locked
  --all-targets` (rc 0, existing non-blocking warnings), `cargo deny check
  advisories bans licenses sources` (all ok).
- License collector: 603 crates, 603 covered, 1148 files, 0 gaps, archive
  198,466 bytes (`docs/third-party-license-texts.tar.gz`).
- UI/UX auditor full run (85 screens: EN/FA/AR/ZH onboarding + nine Settings
  sections across EN/FA/AR/ZH light and FA dark, with scrolled
  General/Models/History): **0 errors, 0 warnings**; report at
  `docs/design/audits/2027-01-01-ui-ux-v2.1.md` (+ `.json`), captured on the
  final 2.1.0 debug binary.
- Local release bundle built with `apps/alterc-desktop/scripts/bundle_macos.sh`
  (`gui-v2-native`, version 2.1.0, local `AlterC Local Signing`): DMG 19 MB,
  ZIP 18 MB, `Contents/Resources` contains only
  `AppIcon.icns` (no sidecars/weights), `otool -L` links EventKit, Info.plist
  has all four usage descriptions and version 2.1.0.
- Temp-data bundle CLI smoke: `--permission-doctor` returned bundle id
  `xyz.altermode.alterc`, version 2.1.0, inside_app true, `reminders` raw 0
  ("EventKit Reminders permission not requested yet") and all other service
  rows; `--calibrate-chess 0.12 0.14 0.76 0.76` with temp `ALTERC_DATA_DIR`
  wrote `profiles/com.apple.Chess.json` and exited 0. No real Reminders grant
  or user Chess/TCC row was touched.

## Known limitations / deferred

- The real macOS TCC Reminders prompt/grant and a live reminder creation in
  the user's Reminders list were **not** executed in this environment to avoid
  changing existing permissions/data. The EventKit API path compiles for
  macOS 14 arm64; the fake-store tests cover request-once, write-only/full
  access, denied/restricted messages and status mapping; the AppleScript argv
  fallback was not run live.
- Real Chess calibration and drag play against the user's Chess window were
  not rerun; typed move routing, calibration refusal, profile loading and
  AX-piece validation are covered by unit/mock tests, not a live game.
- The optional Blink model benchmark was not rerun/downloaded in this release;
  deterministic multilingual rules are tested locally, and Blink remains an
  opt-in existing install.
- The Phase 2 judge benchmark was not run, so no judge model/runtime ships;
  see `docs/JUDGE_BENCHMARK.md`.
- A failure in the optional AppleScript fallback (Automation permission) and
  its live error text were not tested against a real TCC row.
