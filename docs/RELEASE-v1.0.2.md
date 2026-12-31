# AlterC 1.0.2

AlterC 1.0.2 is a patch release after 1.0.1. It keeps
`AGPL-3.0-or-later`, the TinyASR-only speech stack, and the same macOS bundle
layout. The app UI and default feature behavior are unchanged; the new work
is a feature-gated GUI automation spike and multimodal plumbing for it.

## Changes

- **GUI v2 contract (`crates/gui`, `alterc-gui`).** New workspace crate with
  snapshot-based observation/action types, `DesktopBackend`, prompt-safe
  `<ui-data>` rendering, and a deterministic `MockDesktop` used by CI tests.
  Mock tests cover stale `ElementRef` rejection with expected/current ids,
  secure-field masking and `SecureField` errors, virtual-clock `WaitFor`,
  paging/truncation, external mutation, and cancel-with-partial outcomes.
- **Optional macOS adapter.** `MacDesktop` uses pinned
  `computer-use-rs = "=0.3.3"` behind `alterc-gui`'s `macos-native` feature.
  Default input is AX/background; `FocusedBackground`/SkyLight is opt-in via
  `MacOptions` or `ALTERC_GUI_PRIVATE_SKYLIGHT=1`. The real-macOS 10-task
  smoke (`scripts/gui-smoke.sh`, evidence in `bench/gui-smoke.md`) passes
  10/10 in 2405 ms on the release build. Decision, limits and risks are in
  `docs/GUI_BACKEND.md`.
- **Agent tools behind `gui-v2`.** `observe` and `act` are appended to
  `tool_specs` only when `--features gui-v2` is enabled; the existing 13 tool
  specs and sidecar workflow are unchanged. `ProviderRuntime.backend` accepts
  an injected `DesktopBackend`; `ALTERC_GUI_BACKEND=mock` selects the mock for
  manual/dev builds. `act` runs serially, stale errors go back to the planner
  without an automatic retry, and permission/cancel paths report clearly.
- **Multimodal tool results and privacy gate.** `crates/llm` accepts
  `ImageAttachment` data on `Turn::ToolResult`, keeps the historical string
  wire shape for text-only results, and serializes images as OpenAI
  `image_url` data URLs or Anthropic base64 image blocks. Validation caps
  images at 5 MiB each, 4 per tool result, and checks media type and magic
  bytes. `PrivacyConfig.share_screenshots` and `ProviderConfig.vision` both
  default to `false`; screenshots are captured/attached only when both are
  true and `include_screenshot=true`.
- **CI and licenses.** CI and release workflows now run the `gui-v2` mock
  agent tests and compile-check `alterc-gui` with `macos-native` on arm64.
  Hosted workflows target `macos-15` after `macos-26` jobs repeatedly sat
  queued until timeout. The third-party license bundle was regenerated with
  all features: 584 crates, 0 license gaps.

## Downloads

- `AlterC-1.0.2-macos-arm64.dmg`
- `AlterC-1.0.2-macos-arm64.zip`
- `SHA256SUMS-1.0.2.txt`
- `AlterC-1.0.2-source.tar.gz` — complete corresponding source from tag
  `v1.0.2`.
- `third-party-license-texts.tar.gz`, `AlterC-1.0.2-sbom.cdx.json`

## Signing and Gatekeeper

Public assets are **ad-hoc signed and not notarized** (same deferred Developer
ID status as 1.0.0/1.0.1). On first launch Gatekeeper may block the app; use
System Settings → Privacy & Security → Open Anyway, or right-click `AlterC.app`
and choose Open. The local `AlterC Local Signing` certificate is for the build
Mac only and is never included in release assets. Release assets are built on
GitHub Actions with build-provenance attestations when the hosted runner
succeeds.

## Verification in this release

- `cargo test --workspace --locked`: core 62, desktop 94 (+2 ignored), MCP 3,
  gui 22, llm 17, tinyasr 31 tests passed.
- `cargo test -p alterc-desktop --features gui-v2 --locked`: desktop 100
  (+2 ignored), MCP 3 passed.
- `cargo test -p alterc-gui --features macos-native --target
  aarch64-apple-darwin`: 25 gui tests passed.
- `cargo check -p alterc-gui --features macos-native --target
  aarch64-apple-darwin` and `cargo check -p alterc-desktop --features
  gui-v2-native --target aarch64-apple-darwin`: passed.
- `cargo fmt --all -- --check`, `cargo deny check advisories bans licenses
  sources`, `cargo audit` (allowed unmaintained warnings), license bundle
  regeneration, and `check_release_hygiene.sh`: passed.
- Real macOS smoke: 10/10 GUI v2 tasks in 2405 ms (release) and 2260 ms
  (debug), documented in `bench/gui-smoke.md`.

## Known limits

The GUI v2 path remains opt-in. `computer-use-rs 0.3.3` does not expose
`AXSubrole`, so secure-field detection in the macOS adapter is heuristic until
upstream subrole support exists; the dependency also retains private SkyLight
paths internally for screenshot fallback and command shortcuts. See
`docs/GUI_BACKEND.md` for the full security and workflow notes.
