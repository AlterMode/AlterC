# AlterC roadmap

Last updated: 2026-12-28. This is a working list, not a promise of dates.

## Done in v0.2.2 (2026-12-28)

- New visual identity: warm paper + ink + one vermilion signal colour, 2px hard offset shadows, squircle geometry, separate ink logo tile, editorial Report panel with a 3px accent tick and mono captions. Dark theme has its own warm-ink palette.
- Fonts: bundled Vazirmatn (Regular/Medium/SemiBold/Bold) for Persian/Arabic and Instrument Sans for Latin, both SIL OFL 1.1; system CJK fallback. Persian/Arabic and Latin text pick their family per script.
- RTL editing: local Freya patches (`vendor/freya-core`, `vendor/freya-edit`) set an explicit Skia bidi base direction on labels/paragraphs (fixes mixed Persian/English reordering), swap Left/Right arrows for RTL, and drop the synthetic empty selection caused by macOS mouse-up so the first Backspace/arrow after a click works.
- Composer: compact default width (552 px idle, 700 px active), grows line by line up to seven visible lines; rotating fading prompts across Persian/English/Arabic/Chinese (40 phrases, 3.9 s each); locked to one language when chosen. UI localized in EN/FA/AR/ZH; Persian/Arabic mirror the main row, menu alignment, and Settings sidebar.
- Mini mode: sending a task hides the log and shrinks to a draggable corner puck (Top/Bottom × Left/Right, saved drag position, click to expand, Stop on the puck). On completion AlterC auto-expands into a Report panel; Activity log is collapsed by default and never auto-opens. Stop now checks the cancel flag while a provider request is in flight.
- Providers: card list by provider name with Add; Add opens a dedicated window (title, API key, Base URL, model) and stores the secret in Keychain under `provider::key-id`. Multiple keys per provider with masked hint, Use / Test / Remove; legacy single keys migrate without moving secrets.
- Voice: Cloud transcription provider independent from planner; new Local · Nemotron Farsi engine using Mehdi Allahyari's Apache-2.0 training repo through `scripts/mehdi/asr_server.py`; optional read-aloud hook for tiny-ava TTS; raw-WAV local protocol.
- Docs: `docs/LICENSING.md` answers the TinyASR/Telegram GPL question with four concrete options and recommends Nemotron Farsi + tiny-ava for a proprietary AlterC; `docs/MODELS.md` lists Mehdi Allahyari's models and licenses; `THIRD_PARTY_NOTICES.md` covers fonts and patched Freya.
- Verified live with a local OpenAI-compatible mock: send → mini mode at selected corner → delayed reply → auto-expand Report → Activity toggle → Stop path; Add-key dialog save + list rendering; Persian/English UI, light/dark, and mid-string deletion/backspace; unit tests `alterc-core` + `alterc-llm` + i18n module.

## Done in v0.2.0 (2026-12-28)

- Floating borderless panel with a separate logo block, expanding multiline composer, auto RTL/LTR, Enter/Shift+Enter, mic/send/stop trailing action, inline model/voice menus, and session timeline.
- Settings window with seven functional sections: General, Models & Providers, Voice, Permissions & Safety, Agents & MCP, History & Privacy, About.
- Two provider protocols (OpenAI-compatible Chat Completions, Anthropic Messages) with tool calling, presets for OpenAI/OpenRouter/OpenCode/CommandCode/Anthropic/Custom, Keychain-backed keys, connection test, and editable base URL/model.
- Autonomous planner loop with 12-step limit and Stop; tools scan_window, ax_windows, app_launch, click_text, type_text, press_key, wait_text, open_url, list_recipes.
- Voice path: Swift `alterc-system` status/listen/record, Apple Speech for supported locales (en-US on-device; fa-IR is not supported by macOS here), OpenAI-compatible `/audio/transcriptions` cloud path for Persian, transcript inserted into composer without auto-send.
- Pointer pick: interactive screencapture region + ui-scan OCR attached as context.
- Local history with save toggle/clear; MCP stdio server (`alterc-mcp`) gated by the Agents & MCP toggle.
- macOS bundle v0.2.0 with Swift helper, MCP binary, sidecars, detector, icon, ad-hoc signing; 33 MB app / 16 MB zip.
- Verified with unit tests (18 total), live UI runs, and an end-to-end OpenAI-compatible mock server exercising tool calls and history. Voice capture and pointer selection still need manual TCC permission tests.

## Done in the first milestone (v0.1, private preview)

- Brand, org, and domain: AlterMode, `altermode.xyz`, GitHub org `AlterMode`.
- Site source split into its private repo `AlterMode/altermode.xyz`; site live behind Cloudflare on the `Websites USA` origin.
- macOS sidecars `ui-scan`, `ui-act`, `ui-ax`, `ui-app` (v1.2.0) in `scripts/`; detector bundled into the app for the initial build.
- Rust workspace: `crates/core` (modes, command parsing, recipes, tests) and `apps/alterc-desktop` (Freya 0.5.4).
- macOS build `AlterC.app` v0.1.0: four-mode console, command bar, quick commands, built-in recipe list, `open <url>`, and `scan <app>` wired to `ui-scan`. Ad-hoc signed and zipped, not notarized.

## Next after v0.2

- Verify live microphone capture and interactive pointer selection with TCC permissions on a clean account; add a first-run onboarding sheet if prompts are confusing.
- Recipe playback: record a short sequence of scan/click/type/wait steps; store/edit recipes as plain files; run with visible progress and cancel.
- Session UX: auto-scroll the timeline, and a global hotkey for show/hide (done in v0.2.2: collapsible Activity, Report panel, Stop-aware in-flight request polling).
- Voice: wire tiny-ava v2 into a local WAV HTTP server (hook exists in v0.2.2), check the Nemotron Farsi HF card's `other` license terms, add Shenava as a lighter Apache option, and verify live microphone/TCC flow end to end.
- Provider polish: model picker/refresh from `/models`, protocol choice for custom endpoints, and per-provider test history.
- App packaging: Developer ID signing, notarization, Check for Updates that respects privacy, and a real release channel.
- More integration tests around tool dispatch and sidecar output parsing; keep core/llm crates UI-free.

## Open decision (deferred 2026-12-28): optional TinyASR download in the UI

TinyASR (`TelegramMessenger/TinyASR`) is technically strong but GPL-3.0-or-later for both the Rust library and the weights. We are not deciding this now.

- Do **not** bundle or link it under ACRCL-1.0 or a planned FSL-1.1-MIT release. The full options table is in [`LICENSING.md`](LICENSING.md); v0.2.2's shipped alternative is Local · Nemotron Farsi + optional tiny-ava TTS.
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
