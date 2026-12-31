# AlterC 1.0.3

AlterC 1.0.3 is a UX and reliability patch after 1.0.2. It keeps
`AGPL-3.0-or-later`, the TinyASR-only speech stack, the GUI v2 spike behind
its opt-in features, and the same bundle layout and data locations.

## Fixes

- **Global shortcut works after onboarding and when hidden.** Hotkey
  registration now syncs from `config_store` independently of window redraws
  (previously it only ran inside the main window's render side effect), and the
  summon path unhides, activates, unminimizes and re-shows the host. The
  Settings/onboarding shortcut flows test registration before saving and show a
  real conflict/error message instead of swallowing it.
- **Always above other windows, including full-screen Spaces.** The host
  window sets `NSWindowCollectionBehavior::CanJoinAllSpaces |
  FullScreenAuxiliary | Stationary | IgnoresCycle` and uses the status window
  level via the native window handle, with `hidesOnDeactivate(false)` and
  `canHide(false)`.
- **Onboarding upgrades no longer replay, and stale Done cannot trap first
  run.** A completed onboarding at any release skips the wizard on later
  versions; model packs, config, hotkey, Keychain items and history stay in
  `Application Support`/Keychain. The broken 1.0.2 state (`version=""`,
  `step=3`) resets to Welcome once, closing on Done completes the wizard, and
  onboarding now reads real TinyASR package readiness and installed languages
  from disk instead of trusting `voice_state`.
- **Voice commands run automatically.** A fresh voice transcript (empty
  composer) is submitted automatically; if draft text already exists it is
  appended and waits for Send as before. Voice errors when a language pack is
  missing point to Settings → Voice with the real missing/mismatched state.
- **Conversation continuity and steering.** Previous accepted exchanges are
  sent as history for follow-up prompts (last six exchanges), and text/voice
  submitted while a task is running is queued as a steering instruction and
  injected into the next planner step (or before a final answer is accepted).
- **Report text no longer shows raw Markdown markers.** Inline `**bold**`,
  `__bold__`, backticks and heading prefixes are cleaned for the plain report
  card (Persian and English screenshots both showed literal `**`).
- **Sidecar permission/error handling.** `ui-app launch/activate` now unhides,
  activates, unminimizes AX windows and waits for an on-screen window;
  `--wait-ax` checks Accessibility up front and fails with an actionable
  message. `ui-scan` checks Screen Recording separately and stops with a clear
  error for hidden/minimized/other-Space windows instead of selecting an
  off-screen window and blaming permissions. `app_launch` is permission-
  preflighted and waits for a window.
- **Full ↔ mini morph.** Fixed the transition bug where `Collapsing → Flying`
  discarded the real start tile (`from: target`) and teleported the window;
  flight now starts at the dock mark and lands smoothly at the saved puck
  position. Returning to the dock now runs the reverse spring flight plus an
  expanding dock-card morph instead of snapping straight to `Dock`.
- **Update/signing hygiene for non-App-Store distribution.** See
  `docs/SIGNING_AND_UPDATES.md`: stable release signing identity, why ad-hoc
  builds reset TCC/Keychain, what is preserved across 1.0.0 → 1.0.3, and the
  one-time transition caveat from old ad-hoc signatures.

## Downloads

- `AlterC-1.0.3-macos-arm64.dmg`
- `AlterC-1.0.3-macos-arm64.zip`
- `SHA256SUMS-1.0.3.txt`
- `AlterC-1.0.3-source.tar.gz` — complete corresponding source from tag
  `v1.0.3`.
- `third-party-license-texts.tar.gz`, `AlterC-1.0.3-sbom.cdx.json`

## Signing and Gatekeeper

Public assets are **not notarized** (no Apple Developer ID configured). From
1.0.3 the GitHub release workflow signs with the stable self-signed
`AlterC Release Signing` identity stored in repository secrets, so future
updates share the same code requirement; Gatekeeper still requires Open Anyway
on first launch. Upgrading from the earlier ad-hoc 1.0.0/1.0.1/1.0.2 builds
changes the requirement once: settings, API-key metadata, Keychain items,
history and downloaded models are preserved, but macOS may require one final
permission grant/relaunch and at most one Keychain Allow prompt. Developer ID
signing and notarization remain the fully trusted path when an Apple Developer
account is available.

## Verification in this release

- `cargo test --workspace --locked`: core 63, desktop 99 (+2 ignored), MCP 3, gui 22, llm 17, tinyasr 31 tests passed.
- `cargo test -p alterc-desktop --features gui-v2 --locked`: desktop 107 (+2 ignored), MCP 3 passed (includes steering/history and GUI v2 mock tests).
- `cargo test -p alterc-gui --features macos-native --target
  aarch64-apple-darwin`: 25 tests (unchanged contract).
- Format, audit, deny, license bundle regeneration and release hygiene: run in
  the GitHub release workflow.
- UI/UX auditor (ممیز) full matrix on the 1.0.3 debug build: 80 captures across EN/FA/AR/ZH onboarding and all Settings sections (light/dark, LTR/RTL including scrolled General/Models/History): 0 errors, 0 warnings; report at `docs/design/audits/2026-12-31-ui-ux-v103.md` (+ `.json`).
- Upgrade smoke on a temporary HOME: a completed 1.0.0 config opens the 420×56
  dock (no onboarding) and the `⌃⌥C` global shortcut reveals/activates it;
  stale `version=""`/`step=3` resets to Welcome; `ui-app activate` restored a
  hidden/minimized Chrome window and `ui-scan` captured it successfully.
