# AlterC 1.0.1

AlterC 1.0.1 is a bug-fix release for the 1.0.0 public release. It keeps
`AGPL-3.0-or-later`, the TinyASR-only speech stack, and the same bundle layout.

## Fixes

- **Voice language grid in RTL.** Settings → Voice now uses a fixed four-column
  equal-width language grid. Rows mirror cleanly in Persian/Arabic (start at
  the right, empty cells stay on the left), instead of ragged pills packed
  against the wrong edge.
- **Permissions stop going stale.** The Permissions page polls Screen
  Recording, Accessibility, and Microphone status while it is open and still
  refreshes when AlterC becomes active. Microphone now has a real **Grant
  Microphone** action that asks macOS and updates the row; Accessibility and
  Screen Recording explain that a Relaunch is needed if macOS keeps caching the
  old denial. The Relaunch button reports an error instead of silently doing
  nothing when the app is not running from a bundle.
- **T1 router install.** The optional Blink router now downloads in a
  window-scoped background task with a live 4 px progress bar (real MB,
  percent, and Verify state), a Cancel download button that aborts the request
  without waiting for the next network chunk, and inline errors. Switching
  Settings sections no longer cancels the download or hides its progress.
  The HTTP client timeout was raised to 300 seconds and staging is cleaned on
  failure or cancel.
- **Recipe Test feedback.** Clicking Test on a recipe now renders its
  validation result inline under that exact row (`Workflow valid: …`) instead
  of writing to a notice that could be above the viewport.
- **Download card cleanup.** Onboarding progress no longer exposes internal
  archive names (`*.tzf.gz`, engine ids, pack ids); it shows the human phase
  and real byte/percent progress only.
- **Mark menu.** The mark menu matches the 420 px composer width, with a 16 px
  radius, 44 px rows, 16 px icons, and a footer helper line. Icons stay on the
  start edge in RTL. The window position is re-applied shortly after launch so
  the dock cannot remain at the OS default bottom-left position.
- **Layout and bidi fixes.** Recipes rows no longer collapse into vertical
  one-character columns; About mirrors the 64 px mark and links in RTL; History
  logs are bordered, content-aware panels with wrapping instead of horizontal
  overflow; Models key rows have fixed action groups; General uses hairline
  tables with mirrored segmented controls; onboarding capability rows,
  mirrored header, language grid and keycap shortcut picker were rebuilt.
- **macOS volume requests.** Deterministic T0 handling for exact volume
  requests in English/Persian/Arabic/Chinese uses `native.set_volume` directly
  (no Terminal, no System Settings click replay), reads the level back, and
  restores the snapshot on failure.
- **Spoken language switching.** Every recording re-runs `tinylid` + Silero VAD
  against installed packs with no sticky language. Real-sample smoke check:
  English → Persian → English on one `en-fa` pack (`language=en`, `language=fa`,
  `language=en`); a language without a pack returns `unsupported_language`.
- **UI/UX auditor.** Added `apps/alterc-desktop/scripts/ui_ux_audit.py` (ممیز)
  covering onboarding steps, mark menu and all eight Settings sections in
  EN/FA/AR/ZH, RTL/LTR, light/dark, with geometry checks and saved reports.

## Downloads

- `AlterC-1.0.1-macos-arm64.dmg`
- `AlterC-1.0.1-macos-arm64.zip`
- `SHA256SUMS-1.0.1.txt`
- `AlterC-1.0.1-source.tar.gz` — complete corresponding source from tag
  `v1.0.1`.
- `third-party-license-texts.tar.gz`, `AlterC-1.0.1-sbom.cdx.json`

## Signing and Gatekeeper

Public assets are **ad-hoc signed and not notarized** (same deferred Developer
ID status as 1.0.0). On first launch Gatekeeper may block the app; use
System Settings → Privacy & Security → Open Anyway, or right-click `AlterC.app`
and choose Open. The `AlterC Local Signing` certificate is for the build Mac
only and is never included in release assets.

Note on TCC: macOS ties Screen Recording, Accessibility and Microphone grants
to the app's code signature. Rebuilt ad-hoc bundles can reset those grants; the
in-app permissions page now refreshes continuously, offers the real Grant
Microphone prompt, and tells you when a Relaunch is required. Developer ID
signing remains the long-term fix for preserving grants across updates.

## Verification in this release

- `cargo test --workspace`: 61 core + 94 desktop + 3 MCP + 12 LLM + 31 TinyASR
  tests passed (2 ignored manual benchmarks); `cargo fmt --all -- --check` and
  `check_release_hygiene.sh` pass.
- UI auditor full run on the 1.0.1 release binary: 80 captures across onboarding
  (EN/FA/AR/ZH, light/dark) and mark menu + all Settings sections; 0 errors,
  0 warnings (normal scroll-cutoff rows are recorded as info). Report:
  `docs/design/audits/2026-12-30-ui-ux-full.md`.
- TinyASR language-switch smoke: `en` (274 ms) → `fa` (294 ms) → `en` (221 ms)
  with real kit + `en-fa` pack; results in `bench/tinyasr-bench.md`.
- Volume T0: real GUI prompt `set volume to 61%` changed output volume 60 → 61
  and showed `Mac output volume set to 61% and verified.`; Persian
  `صدای مک رو ۴۳ کن` changed 60 → 43 and verified in the release worker; both
  test volumes were restored afterwards.
- Router install: progress/cancel verified in the Settings UI; the optional
  model benchmark (`router_benchmark_corpus`) downloads, SHA-256 verifies and
  activates the model end to end.
