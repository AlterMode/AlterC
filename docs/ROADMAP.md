# AlterC roadmap

Last updated: 2026-12-30. This is a working list, not a promise of dates.

## Remaining after v0.2.8 (2026-12-30)

v0.2.8 completes the local-first workflow-runtime refactor and is published at https://github.com/AlterMode/alterc/releases/tag/v0.2.8 with the free local `AlterC Local Signing` certificate. Developer ID signing and Apple notarization were explicitly deferred by the user on 2026-12-30, so the public assets are not notarized for other Macs.

### Still open
- Docs Pack coverage: 243 workflows (120 read-only inventory checks + 123 UI-action tasks) are verified by the release-bundle bench (253 total verified = 243 Docs Pack + 8 Settings panes + 2 appearance toggles; report `bench/docs-pack-bench.md`). Coverage is 123 UI tasks / 133 UI actions, within the lower part of the 100–200 range; anchors that redirected or did not navigate deterministically (Location Services/Home, Language & Region/Mouse/Game Controllers/CDs & DVDs) have no task, and pushing toward the upper end (200) remains open.
- A fresh GUI TCC reset/grant/relaunch persistence test on the installed bundle was not automated. Keychain provider-secret access persisted across two rebuilds with identical designated requirements and valid trust, and `alterc-system status` stayed `screen_capture:true accessibility:true`; full evidence in `bench/trust-persistence.md`.
- Developer ID signing and Apple notarization are deferred by explicit user decision; hardened runtime with the self-signed local certificate is off/untested in local mode. v0.2.8 public assets are locally signed (`AlterC Local Signing`), not notarized.
- Optional T1 router: `model2vec-rs 0.6.1` local-only runtime and pinned Blink model are opt-in in Settings → Recipes with revision/size/SHA-256 checks; measured 17-case hard-paraphrase corpus is 8/17 correct with 0/5 false local (load 1731 ms, p50 1.31 ms, p95 4.49 ms). Static Blink is not the default winner; comparing `multilingual-e5-small`/Granite on the larger Docs Pack corpus remains open. T0 works without it.
- Existing manual/device checks: real microphone `--levels` on a TCC-granted build; Apple Speech / Whisper / Shenava / Nemotron transcription and tiny-ava playback; Pinyin IME composition, 7-line CJK height and 100/125/150/200% display scale; real Ollama and downloaded speech models; real-provider Stop/Failed report check; real provider task from `docs/CHECKLIST-v0.2.md`.
- Learned recipes: confirmation memory outside Settings → Recipes and a safe test-run mode remain open (dock Confirm & run / Cancel and Settings Confirm are exercised/tested); MCP per-tool config allow-list and state predicates where meaningful remain open beyond the current `InputEnvelope → policy → runner` routing.
- Speculative `open -g`: 113 ms overlap saving measured with real-provider TTFT 2702 ms and app process-ready 113 ms (`bench/preopen-bench.md`); end-to-end UI-ready timing inside a real T2 loop and larger apps remain open.

### Done in v0.2.8
- Workflow IR (`crates/core`: `workflow.rs`, `policy.rs`, `intent.rs`, `slot.rs`, `learned.rs`), strict validation, deterministic runner with retries/fallback/structured outcomes, appearance snapshot/restore on failure, file-backed registry, T0/T1 routing, ten built-in workflows.
- Settings → Recipes (08): list/validate/toggle/edit triggers+params with validation/rollback/atomic save, export redacted local JSON, import local JSON as pending Learned, learned Confirm/Remove.
- Learned recipes: successful T2 traces normalize via `normalize_t2_trace` for appearance/settings/click/wait/type/press/open_url/app_launch with real verifiers (`setting_equals`, `app_running`, `text_present`, `app_frontmost`, `default_browser_frontmost`), observation tools dropped, unsupported traces skipped; redacted/pending/disabled atomic save; export/import; dock Confirm & run / Cancel exercised in UI (temp `ALTERC_DATA_DIR`; Cancel no history, Confirm verified `Confirm demo completed and verified.`); fixed `authorize_once()` Learned validation status; live-provider replay `--bench-learn-replay` succeeded (`bench/learn-replay-bench.md`).
- Runner/native: read-only parallel DAG with real `std::thread::scope` fan-out for `native.inspect`; AX-first/OCR-fallback relocalization with persisted `SelectorStore`, 3-scan retry, direct-center OCR click/bullet stripping, `prefer_left` leftmost sidebar row; Notification/ExtensionKit/Privacy pane deep-link mappings; `TextPresent`, `WindowTitleContains`, `AppFrontmost`, `DefaultBrowserFrontmost`, `native.wait_setting`, `native.wait_frontmost`, `native.type_text`, `native.press_key`, `native.open_url`.
- T2: stable intent tool subset (12 tools/4787 bytes → 4/2133), one-repair cap, lazy Keychain cache, explicit `workflow_ir` `{workflow, slots, confidence}` with strict validation and `{}` parameterless handling; optional `TokenUsage`/`ttft_ms`/`elapsed_ms` with OpenAI `stream_options.include_usage` retry and Anthropic usage merge. Real-provider `--bench-t2` verified (commandcode/deepseek-v4-flash, OpenAI): 3 tools/1942 bytes, ttft 2702 ms, elapsed 3367 ms, usage 1037/106/1143, IR `set-appearance-dark slots={} confidence=0.98` (`bench/t2-bench.md`); mock row verified. Speculative detached `open -g` measured 113 ms overlap (`bench/preopen-bench.md`).
- Docs Pack: 243 workflows (120 inventory + 123 UI-action tasks) including sidebar clicks/VPN, deterministic Privacy & Security root with `prefer_left`, appearance Dark/Light clicks with snapshot restore, 5 result-verified Settings searches, 24 Calculator arithmetic interactions, 29 built-in app launches, Settings/Privacy/ExtensionKit deep links and users/groups; release-bundle bench 253 verified, 0 failed, 0 skipped (`bench/docs-pack-bench.md`); core trigger uniqueness test.
- MCP: all sidecar tools wrapped in `InputEnvelope` → one-step Workflow IR policy allow-list → `run_workflow` with `McpBackend`; unknown tools rejected, sidecar errors fail; `run_local_workflow`/first `app_launch` use `--t0`; stdio tested (scan lines + verified zip check).
- Local signing/trust: user approved `ALTERC_LOCAL_TRUST=1 local_signing.sh`; valid identity; two consecutive rebuilds kept identical designated requirement, passed `codesign --verify --deep --strict`, real `--bench-t2` and `--bench-learn-replay` succeeded without Keychain prompts; `bench/trust-persistence.md`.
- Release scans: `cargo-audit 0.23.0` installed/run (exit 0, no vulnerabilities, 6 unmaintained warnings; `bench/cargo-audit.txt`); `cargo-deny 0.22.3` advisories/bans/licenses/sources all pass; license bundle 566/566 crates, 1046 files, 0 gaps (`docs/third-party-license-texts.tar.gz`, `docs/THIRD_PARTY_LICENSES.md`).
- Tests: 49 core + 61 desktop (1 ignored router benchmark) + 3 MCP + 12 llm = 125 passing.

## Done in v0.2.7 (2026-12-29)

- One ink host for dock, recorder, flight puck, peek, live panel and report in `main.rs`, with geometry in `host.rs` and render math in `mark.rs` / `motion.rs`. Dock idle 420×56, active 560, optional chip/notice rows, 7-line internal scroll, 4200 ms prompt timer; mark menu with Pick Region and Settings.
- Flight and puck: 180 ms collapse plus 320 ms spring flight to saved `mini.position` or the mini corner; 48 px puck with 18 real step ticks, 2.4 s orbit before the first `Step`, 160 ms needle move per step, drag-to-save position. Peek (hover 120 ms / hold 250 ms), live panel, and report follow the same anchor and close back to the puck.
- Outcomes: success fills the ring signal, pulses the mark and snaps the needle to 45° with 7% overshoot before the report auto-opens after 160 ms without focus; Stopped and Failed use their own needle/ring states and real report bodies. Final puck hover shows Done / Stopped / Stopped — error; click reopens the report. Double-click on the final puck while the report is open, or Esc on the final puck, returns to the dock.
- Recording: Swift helper `--levels` emits `LV <0..1>` at 30 Hz on stderr; Rust smooths 60 ms samples into five bars and VU needle. No levels means the documented static fallback (4 px bars, 90° needle) with no invented data. Transcribing uses a 1.4 s orbit and never auto-sends.
- Settings: 880×620 window, 216 px numbered sidebar (01–07, separators after 01/03/05), active 8×2 px signal tick, light/dark token palette, 32 px controls, 6 px permission dots, 64 px mark on About, flat table helpers and an ink-free light mark (Settings text + light signal, never `#FF7A3D`). Add key uses the same tokens.
- Motion/resources: one ticker only while animating, recording or a live m:ss clock needs it; idle has no frame ticker. Reduce Motion is read once from macOS and disables spring/orbit/pulse/overshoot. macOS work area comes from `NSScreen.visibleFrame`; `host.rs` stays platform-neutral. `agent.rs` and planner protocol unchanged.
- Docs and captures: `docs/design/{IDENTITY,TOKENS,STATES}.md` plus nine state screenshots in `docs/design/screenshots/`. Tests: 16 core, 34 desktop bin, 9 MCP. Full task flow, live panel, report, final peek and Settings dark/light RTL were checked with a local mock planner.

## Done in v0.2.6 (2026-12-29)

- Settings → **History & logs**: request/step logs moved out of the floating panel. The panel now shows only the final human-readable report; interim plan text, tool calls, errors, and step timings are saved with history and shown only when **Show request logs** is enabled (off by default). Failure reports show the real provider error instead of the interim plan. Fixed a config migration bug where a missing `privacy.show_logs` field made the entire old `config.json` fail to parse and reset UI language/provider selection to defaults.
- Settings RTL/layout rebuild: sidebar, headers, rows, segmented controls, and action buttons mirror for RTL; text blocks use flex/min-width wrapping; long labels no longer overlap buttons. Fixed squeezed badges in provider key rows and Voice rows, tightened permission row status grouping, reset scroll position when switching sections, and aligned mixed English/Persian log lines per paragraph. Verified General/Models/Voice/Permissions/Agents & MCP/Privacy/About visually in Persian.
- **Ollama is opt-in** (`ollama_enabled`, default false). While off, Settings shows an Off card with Enable, probes nothing, and hides the URL/port; enabling mounts the server URL + `/api/tags` model list. Disabling clears an active Ollama planner. Old configs without the field stay offline.
- Voice: added **Whisper Large v3 Turbo** (~464 MB, MIT, MLX 4-bit, multilingual fa/ar/zh/en + 95 languages); fixed Whisper Small's broken allow-list (missing `weights.npz`); added Arabic and Chinese spoken-language options; installing no longer silently switches the selected model, installed rows show Use. **Automatic** now prefers installed local models (fixes Persian auto being routed to Apple English), and Apple Speech is only a fallback when no local model fits.
- Agent reliability/perf: streaming planner responses over SSE (OpenAI-compatible + Anthropic, with automatic JSON fallback), retries with backoff, live status line while working, scan-result cache until the next UI mutation, window-id reuse from scan headers, concurrent execution of independent read-only tool calls, per-task permission preflight before spawning UI sidecars (fail-fast with Grant guidance), and step/tool timing metrics saved to history. Tool list now includes `open_settings` and `set_appearance`.
- Packaging/signing: DMG + ZIP release script (v0.2.5 onward). `bundle_macos.sh` now auto-selects `ALTERC_SIGN_IDENTITY` → Developer ID → Apple Development → ad-hoc, supports hardened runtime, and optional notarization/stapling with `ALTERC_NOTARY_PROFILE`. Still ad-hoc on this Mac because no identity is installed.
- Recommended multilingual/license path documented: Whisper Large v3 Turbo (MIT) + Shenava (Apache-2.0) + optional Qwen3-ASR 0.6B (Apache-2.0, not wired yet); TinyASR GPL remains unbundled unless the whole distribution moves to GPL-3.0-or-later.
- Note: a warm persistent sidecar daemon was intentionally not added. Measured `ui-scan` warm model load is only ~30–56 ms while capture+OCR dominates (~0.4–0.55 s), so per-task scan caching, window-id reuse, and preflight give most of the benefit without a resident process.

## Done in v0.2.5 (2026-12-28)

- Performance: removed per-frame placeholder fade animation (it re-rendered the entire main app at 60 fps for 460 ms every 3.9 s, including large Report/Activity trees) and replaced it with a 4.2 s timer that only runs while the window is focused and idle. Replaced the infinite 60 fps PulseDot animation with a static accent dot. Window resizing and report layout remain event-driven.
- Agent reliability: provider calls retry transient network/timeout/HTTP 408/429/5xx failures three times with backoff; a real `Failed` event now produces a clear failure report and saves history instead of showing the interim assistant plan as the answer. Tool output cap raised from 500 to 2200 chars and Activity lines from 96 to 140; permission hints are appended to failed UI tool results; MAX_STEPS raised 12 → 18 for multi-step tasks like adding a ServerBox snippet.
- Tool fixes: `normalize_open_target` no longer turns `x-apple.systempreferences:` links into `https://x-...`; open_url passes system-preferences URLs through; new `open_settings` tool opens exact macOS panes (Appearance URL verified); new `set_appearance` tool switches light/dark via System Events with a clear Automation-permission fallback message. System prompt directs the planner to these tools.
- Release packaging: `bundle_macos.sh` now also builds `dist/AlterC-<version>-macos-arm64.dmg` (drag-to-Applications), and `release_github.sh` publishes DMG + ZIP to GitHub Releases (`v0.2.5` release created with both assets).
- Note: TCC permissions still reset whenever an ad-hoc signed bundle is rebuilt; Grant + Relaunch is required until a stable Developer ID/local signing identity is used.

## Done in v0.2.4 (2026-12-28)

- UI rebuilt as a borderless, edge-to-edge **ink dock**: one solid rounded surface with zero outer border, margin or shadow; logo mark, multiline composer text, vermilion send, and ghost icon buttons share one capsule. Report/Activity/notice/context/running rows live inside the same dock as tonal blocks with no nested cards or borders; mini puck matches. Settings is flat and borderless: white/tonal sections on warm/dark canvas, no card borders/shadows, no sidebar divider.
- Persian editing caret fix: `measured_cursor_rect` in patched freya-core now computes the caret from logical bidi runs (grapheme direction, run start/end under paragraph base direction) instead of always using the next grapheme's left edge. Before, moving/clicking inside RTL text drew the caret one character to the left (wrong side) so typing/deleting looked like characters jumped. Verified arrow movement, click-middle + Backspace, and inserting a character mid-word restore the exact text with the caret on the correct edge.
- آوا / **tiny-ava v2** added to Settings → Voice under SPEECH OUTPUT: ONNX model + Persian G2P + English lexicon (~49 MB) installed by the embedded worker via `uv` (onnxruntime + numpy); `speak` command ports the repo's browser worker (G2P byte-level decode, Persian/English phonemization, ONNX voice synthesis, WAV writing). Use/ON reads completed reports aloud locally through afplay (Parisa for Persian, Maya for English); Remove deletes it. Verified worker install, Persian and mixed-language WAV synthesis, app-triggered speak subprocess on task completion, and ONNX Runtime playback.
- Tests remain 23 (15 core, 3 desktop, 5 llm); bundle rebuilt as v0.2.4.

## Done in v0.2.3 (2026-12-28)

- UI cleanup: one paper-sheet panel inside a transparent margin with a single soft shadow replaces scattered hard-offset shadows and the Voice/Model chip dropdowns; Settings cards are border-only; selected options use ink segmented controls instead of orange pills. Placeholder is rendered by the Input itself (caret at the text start, no caret-after-hint artifact). Report card lives inside the panel with the Activity log collapsed by default.
- Permissions: direct TCC checks use the correct C `bool`/`Boolean` return types (AXIsProcessTrusted read as u8); new `CGRequestScreenCaptureAccess()` and `AXIsProcessTrustedWithOptions(prompt=true)` wrappers add AlterC.app to the right System Settings pane from its own process; row buttons call them, status auto-refreshes on window focus, and a hint explains that Screen Recording needs Relaunch AlterC. Verified the Screen Recording prompt + System Settings pane open from the bundled app.
- Keyboard-layout bug: vendored freya-components maps physical KeyA/C/V/X/Z to US shortcut characters when Cmd/Ctrl is held, and freya-edit refuses to insert characters during unhandled Cmd/Ctrl combos. With the Persian keyboard layout Cmd+V previously inserted «ر» and Cmd+A failed to select all; both now work (verified by paste + Select All + Backspace and Cmd+A/V with Persian input).
- Speech models: Settings → Voice is now a model catalog with Install / Use / Remove and no port or URL fields: Automatic, Apple Speech, Cloud transcription, and downloadable **Shenava Koochik v1.0** (~460 MB, Apache-2.0), **Whisper Small** (~481 MB, MIT, MLX), **Nemotron Farsi** (~2.5 GB, Mehdi Allahyari). `scripts/voice_worker.py` (embedded in the app) runs via `uv run --no-project --python 3.12 --with ...`, installs model files under `Application Support/AlterC/models/<id>`, and transcribes a recorded WAV in a one-shot subprocess. Verified CLI install of Shenava (438 MB) and `sherpa_onnx` transcription pipeline, UI detection as INSTALLED, and UI Remove deleting the directory.
- Local text models: **Ollama (local)** preset added (`local: true`, keyless, default `http://127.0.0.1:11434/v1`); Settings lists models from `/api/tags` with Use, exposes the server URL only for this local case, and existing configs get the preset merged at startup. Verified listing and full chat/agent flow against a mock Ollama endpoint (selected qwen2.5:7b, submitted a Persian prompt, report returned).
- Main panel keeps only logo, composer, pointer-pick, settings; model/voice selection moved fully to Settings.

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
- Voice: live microphone/TCC flow with the installed model still needs a manual run on the bundle; evaluate Qwen3-ASR 0.6B (Apache-2.0) and verify Nemotron Farsi terms before any redistribution.
- Provider polish: model picker/refresh from `/models`, protocol choice for custom endpoints, and per-provider test history.
- App packaging: obtain a Developer ID identity, run `ALTERC_SIGN_IDENTITY=... ALTERC_NOTARY_PROFILE=... bundle_macos.sh`, then add Check for Updates that respects privacy and a real release channel.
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
