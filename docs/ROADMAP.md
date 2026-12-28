# AlterC roadmap

Last updated: 2026-12-28. This is a working list, not a promise of dates.

## Done in the first milestone (private preview)

- Brand, org, and domain: AlterMode, `altermode.xyz`, GitHub org `AlterMode`.
- Site source split into its private repo `AlterMode/altermode.xyz`; site live behind Cloudflare on the `Websites USA` origin.
- macOS sidecars `ui-scan`, `ui-act`, `ui-ax`, `ui-app` (v1.2.0) in `scripts/`; detector bundled into the app for the initial build.
- Rust workspace: `crates/core` (modes, command parsing, recipes, tests) and `apps/alterc-desktop` (Freya 0.5.4).
- macOS build `AlterC.app` v0.1.0: four-mode console, command bar, quick commands, built-in recipe list, `open <url>`, and `scan <app>` wired to `ui-scan`. Ad-hoc signed and zipped, not notarized.

## Next: make the macOS app worth using daily

- Recipe playback: record a short sequence of scan/click/type/wait steps; store and edit recipes as plain files; run with visible progress and cancel.
- Command history and keyboard-first navigation; Enter-to-run already works in the command bar, add shortcuts for modes and focus.
- Voice mode: push-to-talk UI, permission prompts, and an explicit opt-in download for a small Persian/English speech pack (no silent downloads).
- First-run setup: explain Screen Recording and Accessibility permissions, show sidecar status, and verify the bundled detector/model path.
- App packaging: Developer ID signing, notarization, universal or explicit arm64-only labeling, versioned releases, and an update check that respects privacy.
- More tests around command execution and sidecar output parsing; keep the core crate UI-free.

## Open decision (deferred 2026-12-28): optional TinyASR download in the UI

TinyASR (`TelegramMessenger/TinyASR`) is technically strong but GPL-3.0-or-later for both the Rust library and the weights. We are not deciding this now.

- Do **not** bundle or link it under ACRCL-1.0 or a planned FSL-1.1-MIT release.
- Keep the idea on the roadmap: a UI option that lets the user choose and download a speech model later.
- Before implementing anything, pick one path with legal review:
  1. whole AlterC under GPL-3.0-or-later, which makes TinyASR straightforward;
  2. an external "bring your own engine" runner that the app never distributes, downloads, or loads as a library; or
  3. skip TinyASR and use an Apache-2.0 Persian pack (Shenava is the current candidate).
- Whatever happens, default installs stay model-free and the user must opt in with the license and size shown.

## Cross-platform

- Windows: native WinRT OCR + UI Automation platform crate; bundle equivalent of the sidecars; build and sign on Windows.
- Linux: AT-SPI and X11/Wayland paths, Tesseract or ONNX OCR, and the small detector; verify packaging per distro.
- Share command/recipe format and core logic across platforms; do not promise identical OCR results across OSes.

## Agents and MCP

- CLI entry point (`cmd/alterc`) over the same core.
- Optional MCP server, off by default: stdio first, loopback HTTP with a session token and consent screen later.
- Tools mirror the sidecar skills: `scan_window`, `ax_dump`, `ax_click`, `ax_wait`, `app_launch`, `run_recipe`, `bench_scan`.
- The app must remain fully useful with MCP disabled.

## Models and privacy

- Persian ASR default candidate: Shenava Apache-2.0 release; high-accuracy opt-in tier later. TTS/G2P: tiny-ava v2 and persian-g2p-tiny.
- Every download shows license, size, source, and checksum; models run offline after install.
- No bundled online planner; any cloud planner is a separate explicit switch.

## Release and licensing

- Decide the final public license before opening the repo (FSL-1.1-MIT with CLA and trademark policy, MIT/Apache, or GPL-3.0-or-later if TinyASR becomes core).
- Publish releases from GitHub with checksums; keep the website repo and product repo separate.
