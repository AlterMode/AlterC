# AlterC 2.0.0 — Interactive Desktop Assistant

AlterC 2.0.0 turns the planner into a local interactive desktop session. It
keeps AGPL-3.0-or-later, the TinyASR-only speech stack, local-first defaults
and the same `~/Library/Application Support/AlterC` data locations and bundle
id (`xyz.altermode.alterc`). Requires macOS 14 Sonoma or newer on Apple
silicon.

## Highlights

- **One TCC identity, in-process permissions.** AX observation/actions, menu
  mining/actions, app launch waiting, microphone capture (16 kHz mono PCM16 via
  `cpal` + `AVCaptureDevice` authorization) and the Teach event tap all run
  inside AlterC.app. The bundled Swift `alterc-system` helper and the four
  `ui-*` sidecars are removed from the release bundle; no model weights
  (including the old Rocurium detector) are bundled. `NSMicrophoneUsageDescription`
  is in Info.plist, `LSMinimumSystemVersion` is 14.0, and the release build uses
  `--features gui-v2-native`.
- **Permissions Doctor.** Settings → Permissions shows executable/bundle
  identity, codesign authority/designated requirement, duplicate copies with
  the same bundle id and warnings for ad-hoc/bare-binary builds. Each service
  shows raw status plus an in-process probe (AX focused-app attribute,
  one-frame screen capture, 300 ms microphone probe only on explicit
  Refresh/Grant, input monitoring). Deep links include a fallback for newer
  macOS; **Reset & Re-grant** runs `tccutil reset` only for AlterC's own bundle
  id and relaunches. A new `AlterC Dev.app` (`xyz.altermode.alterc.dev`) keeps
  local testing separate from release TCC rows.
- **Executor v2 + AppMap.** `app_launch` uses bundle id/name/path and waits for
  AX readiness; `observe` resolves windows fresh from AX; `Action::Menu` and
  `app_actions` read/invoke the AX menu bar in-process; new predicates
  `WindowTitleMatches`, `ElementValue`, `ElementEnabled`, `ElementPresent`;
  bounded menu mining with cached `AppMap` JSON validated by app
  path/version/mtime; low-token `app_actions(app, query)`.
- **TaskSession, watchers and hands-free voice.** Task/session persistence with
  backward-compatible `history.json` migration, state machine (`Idle`,
  `Listening`, `Planning`, `Acting`, `Waiting`, `NeedsInput`,
  `NeedsConfirmation`, `Done`, `Failed`), event-driven watcher engine/spec
  (`WindowTitleMatches`, `AxElement`, `AppFrontmost`, `RegionStable`,
  `RegionChanged`, `Timer`, `Hotkey`), `session_wait` planner tool, and opt-in
  Settings → Voice → Hands-free sessions. The microphone opens only in
  `Listening`; while `Waiting` it stays closed and no planner model is called.
- **Hands-free Chess reference skill.** Built-in data-only `chess-play` skill
  and calibrated `chess` profile; local spoken move parser (`e2 to e4`,
  `e2 به e4`, `pawn e2 e4`, `e2e4`, Persian/Arabic digits) rejects ambiguous
  phrases with a clarification request; waits for opponent then user turn
  before announcing and listening again. Board geometry is not guessed:
  calibrate once with
  `AlterC --calibrate-chess <x> <y> <w> <h>` (normalized window-relative rect).
- **Teach by demo + skills library.** In-process event-tap recorder enriches
  clicks/keys with AX role/label/identifier, never records secure-field
  characters or screenshots, and redacts secrets before saving JSON traces.
  Local compile creates a `Draft` skill; only an independent Test & verify run
  with `VerifiedSuccess` and all-passing evidence promotes it to `Verified`.
  Settings → Skills (EN/FA/AR/ZH) lists builtin/taught skills, Export,
  Test & verify, Disable/Delete; History has `Run again` and `Teach from this`.
- **Privacy preserved.** Screenshots still require both
  `privacy.share_screenshots=true` and `provider.vision=true` plus an explicit
  `include_screenshot=true`; no screenshots are stored by Teach; no model
  weights or sidecar helpers are in `Contents/Resources`.

## Compatibility and signing

Release assets continue signing with the stable self-signed
`AlterC Release Signing` identity (not notarized without an Apple Developer
ID), so the designated requirement stays unchanged from 1.0.3; TCC grants,
Keychain items, config, history and downloaded models are preserved. Gatekeeper
still needs **Open Anyway** on first launch of public builds. Upgrading from an
ad-hoc 1.0.0–1.0.2 build still has the one-time 1.0.3 transition caveat
documented in `docs/SIGNING_AND_UPDATES.md`. The release bundle no longer
contains helper binaries or model weights; the Homebrew cask is updated
automatically after the release and requires macOS 14 Sonoma (`depends_on
macos: :sonoma`).

## Downloads

- `AlterC-2.0.0-macos-arm64.dmg`
- `AlterC-2.0.0-macos-arm64.zip`
- `SHA256SUMS-2.0.0.txt`
- `AlterC-2.0.0-source.tar.gz` — complete corresponding source from tag
  `v2.0.0`.
- `third-party-license-texts.tar.gz`, `AlterC-2.0.0-sbom.cdx.json`

## Verification in this release

- `cargo test --workspace --locked`: core 92, desktop 111 (+2 ignored), MCP 13,
  gui 24, llm 17, tinyasr 31, tinyasr doctests 2 — all passed.
- `cargo test -p alterc-desktop --features gui-v2 --locked`: desktop 123
  (+2 ignored), MCP 13 — passed.
- `cargo check` for `alterc-gui --features macos-native` and
  `alterc-desktop --features gui-v2-native` on arm64 — passed.
- `cargo fmt --all -- --check`, `cargo clippy` default and `gui-v2-native`
  (rc 0; existing non-blocking warnings), `cargo deny check advisories bans
  licenses sources` (all ok), `cargo audit` (rc 0 after zbus 5.19.3 update; 6
  allowed unmaintained warnings), `check_release_hygiene.sh` OK.
- License collector: 600 crates, 600 covered, 1136 files, 0 gaps; generated
  license bundle deterministic (`docs/third-party-license-texts.tar.gz`).
- UI/UX auditor full run (85 screens across EN/FA/AR/ZH, light/dark, RTL/LTR,
  onboarding + nine Settings sections including Skills): 0 errors, 0 warnings;
  report at `docs/design/audits/2027-01-01-ui-ux-v2.md` (+ `.json`), on build
  commit `6a03e67` before the version-string-only bump to 2.0.0.
- Functional mock/integration evidence: chess hands-free loop (2 listens, 4
  watcher waits, 1 say, moves `e2e4`/`d2d4`, microphone closed in every wait,
  cancel ends `Done(Cancelled)`); unrecognized phrase returns `NeedsInput`;
  Draft verification promotion truth table; redaction of secure fields/demo
  traces; verify-before-store; stale snapshot/menu/predicate/watch tests.
- Bundle smoke: dev bundle (`dist/AlterC Dev.app`, id
  `xyz.altermode.alterc.dev`, `AlterC Local Signing`, Resources only
  `AppIcon.icns`); release bundle (`dist/AlterC.app`, id
  `xyz.altermode.alterc`, DMG checksum valid, Resources only `AppIcon.icns`);
  `--permission-doctor` reports bundle/signature/designated requirement and
  detects duplicate `/Applications/AlterC.app`; `--calibrate-chess` saves a
  valid profile and rejects an out-of-range rect.

## Known limitations / deferred

- Real-game Chess calibration/hands-free smoke on the user's Chess window was
  not performed; the bundled profile intentionally requires
  `--calibrate-chess` and uses no guessed coordinates. Mock loop tests cover
  the protocol and privacy invariants.
- The live Teach-by-demo run in Notes was not performed in this environment
  (requires real Accessibility/Input Monitoring and user interaction); the
  recorder, redaction/compiler, UI controls and verify-before-store tests are
  in place, and Demo compilation/verification remains user-confirmed.
- Eye Pack/vision grounding, model-based VAD (Silero), board/FEN recognition
  and a login agent keeping watchers alive after quit are deferred; no such
  weights are bundled.
- TCC fresh-install/upgrade and Reset & Re-grant were not executed against the
  user's real System Settings rows to avoid disturbing existing grants;
  Doctor, bundle identity and duplicate/reset guard were verified by tests and
  live bundle CLI.
