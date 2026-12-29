# AlterC v0.2 implementation checklist

Status after v0.2.7 (living-dial host + recording VU + flight/puck/peek/live/report + light/dark Settings + Reduce Motion; built on v0.2.6 Settings RTL + opt-in Ollama + History & logs + Whisper Large v3 Turbo + streaming/preflight/cache/parallel tools). `[x]` means implemented and checked; notes call out anything that still needs a manual permission, hardware or real-provider test.

## v0.2.7 additions
- [x] Living-dial host: dock (420/560), 7-line composer with internal scroll, 4200 ms prompt rotation, mark menu with Pick Region and Settings, chip/notice rows, RTL layout mirroring without mirroring the dial
- [x] Recording / transcribing: `alterc-system --levels` emits `LV` on stderr, Rust 60 ms smoothing, five bars + VU needle, timer, cancel, honest static fallback, Transcribing orbit, transcript only fills composer
- [x] Flight and puck: 180 ms collapse + 320 ms spring, saved `mini.position` / corner fallback, 48 px puck with 18 real ticks, orbit before first Step, needle move per step, drag-to-save
- [x] Peek / live panel / report: hover and hold dwell, peek meta layers, live Stop/close, success ring fill + pulse + 45° snap, report auto-open without focus, Stopped/Failed states, final peek and click-to-reopen
- [x] Settings redesign: 880×620, 216 px numbered sidebar with separators, light/dark tokens, 32 px controls, flat rows, 64 px About mark, Settings-coloured light mark, Add key tokens
- [x] Reduce Motion from macOS preference, real NSScreen work area, platform-neutral layout helpers, one ticker that stops when idle
- [x] Docs (`docs/design/`), nine screenshots, 34 desktop tests incl. geometry/motion/mark; mock planner end-to-end UI checks; local release bundle 0.2.7
- [ ] Real microphone recording with `--levels` on a TCC-granted build (permission + helper levels not exercised; old helper fallback showed no speech)
- [ ] Real Apple Speech / Whisper / Shenava transcription + TTS playback in the final bundle
- [ ] Pinyin IME composition typing and Enter/Backspace/Esc ownership in the real bundle
- [ ] CJK 7-line height (236 px) and 100/125/150/200% scale checks on real displays
- [ ] Live Stop click and Failed/Stopped report check on a real provider (mock success path verified; Stop/Failed covered by code/unit directions only)
- [ ] Settings section row heights to 52 px everywhere and 140 ms switch travel (currently legacy spacing and instant switch)
- [ ] Re-grant Screen Recording / Accessibility / Microphone for the ad-hoc 0.2.7 bundle and retest ServerBox snippet with real provider
- [ ] Developer ID signing + notarization end to end (no identity on this Mac)
- [ ] Publish GitHub Release v0.2.7 from `docs/RELEASE-v0.2.7.md` after the checks above
- [ ] Install real Ollama and real Whisper Large v3 Turbo / Nemotron Farsi models on this Mac (mock endpoints only)
- [ ] Evaluate Qwen3-ASR 0.6B (Apache-2.0) as next multilingual model

## v0.2.6 additions
- [x] Request/step logs live in Settings → History & logs behind Show request logs (default off); floating panel shows final report only; Failed event shows real error
- [x] Fixed old-config deserialize regression (missing `privacy.show_logs` no longer resets language/provider); regression test added
- [x] Settings RTL layout rebuilt and visually verified for all 7 sections in Persian; scroll resets on section change; badges/text no longer overlap
- [x] Ollama opt-in default off; off card never probes or shows URL; enabling reveals URL and models; disabling clears active Ollama planner
- [x] Whisper Large v3 Turbo (MIT, ~464 MB, MLX 4-bit) added and verified with Persian + English WAVs; Whisper Small allow-list fixed; auto spoken-language prefers installed local models; Arabic/Chinese language choices; install no longer switches model
- [x] Streaming OpenAI/Anthropic SSE + fallback JSON; mock SSE end-to-end UI run verified final-report-only and PLAN/STEP/TOOL log lines with metrics
- [x] Permission preflight, window-id reuse, scan cache, parallel read-only tool calls; timing metrics saved
- [x] Signing identity detection + optional notarization in bundle script; DMG + GitHub release v0.2.6
- [ ] Re-grant TCC for this build and retest ServerBox snippet task with real provider
- [ ] Install a Developer ID identity and run the notarization path end to end (no identity on current Mac)
- [ ] Evaluate Qwen3-ASR 0.6B (Apache-2.0) as next multilingual model


## v0.2.5 additions
- [x] Removed continuous placeholder fade and PulseDot animations; placeholder timer pauses when unfocused/busy
- [x] Retry transient provider network/429/5xx errors with backoff; Failed event with full error report; tool output/activity truncation raised; permission hints on failed UI tools; MAX_STEPS 18
- [x] open_url system-preferences scheme fix; open_settings and set_appearance tools; Appearance pane URL verified
- [ ] Re-grant TCC after this ad-hoc rebuild and retest ServerBox snippet task with real provider
- [ ] Long-term stable signing (Developer ID or local identity) so TCC survives rebuilds

## v0.2.4 additions
- [x] Borderless shadowless ink dock; no window margin; report/activity/notice live in same surface as tonal blocks; Settings cards/sidebar divider/shadows removed
- [x] RTL caret drawn from bidi runs (fixes caret one-char-left inside Persian text, wrong-side typing/deletion); verified arrows, click-middle Backspace, mid-word insert
- [x] آوا / tiny-ava v2 in Voice → SPEECH OUTPUT: install (~49 MB), ON/OFF toggle, Remove; worker ports ONNX Runtime G2P+TTS pipeline; app speaks completed reports via afplay (Parisa/Maya)
- [x] tiny-ava install + Persian/mixed WAV synthesis tested through worker; app-triggered TTS subprocess completed after mock Ollama report
- [ ] User retest of Persian typing in the final bundle after granting TCC

## v0.2.3 additions
- [x] Single paper panel with soft shadow; hard-offset per-element shadows and Voice/Model chip selectors removed from the main panel
- [x] Placeholder moved into Input (fade via placeholder colour) so caret sits at the start; no caret-after-placeholder glitch
- [x] Ink segmented controls in Settings; Settings cards border-only; Voice model list + Models page layouts
- [x] Direct TCC checks fixed (AXIsProcessTrusted as u8); `CGRequestScreenCaptureAccess` + `AXIsProcessTrustedWithOptions` prompt APIs called from the app process; status refreshes on focus; Grant buttons open the exact System Settings pane; Relaunch button retained
- [x] Screen Recording prompt + Screen & System Audio Recording pane verified from bundled AlterC.app
- [x] Cmd/Ctrl shortcuts mapped by physical key; unhandled Cmd/Ctrl chars are not inserted (Persian layout Cmd+V / Cmd+A verified)
- [x] Voice model catalog: Automatic, Apple Speech, Cloud, Shenava Koochik, Whisper Small, Nemotron Farsi with Install/Use/Remove; embedded `voice_worker.py` + uv runtime; no URL/port fields
- [x] Shenava Koochik install verified from HF (~438 MB on disk), sherpa-onnx worker transcribe pipeline ran, UI showed INSTALLED, UI Remove deleted the model directory
- [x] Ollama (local) preset added, `/api/tags` listing + Use + keyless planner flow verified with a mock Ollama server; existing configs merge the preset on launch
- [ ] Real Ollama install (not installed on this Mac during tests)
- [ ] Real Whisper Small and Nemotron Farsi download/transcribe runs (same worker path; only Shenava was downloaded in full)
- [ ] Real Persian microphone transcription with the installed profile after user grants TCC
- [ ] Manual drag of the mini puck on the new panel size

## v0.2.2 additions
- [x] Vazirmatn + Instrument Sans bundled (SIL OFL 1.1); Persian/Arabic script picks Vazirmatn, Latin picks Instrument Sans, UI language drives chrome font
- [x] RTL bidi base direction set in patched freya-core; mixed Persian/English order stays stable while editing
- [x] RTL arrow keys swapped in patched freya-edit; macOS click-then-Backspace/arrow empty-selection bug fixed (verified mid-string click + Backspace deletes the intended character)
- [x] Composer starts as a short single line and grows line by line up to seven lines; idle 552 px / active 700 px window widths
- [x] Rotating placeholder: 10 prompts × 4 languages (FA/EN/AR/ZH), 3.9 s cycle, per-phrase fade animation, locked language pool when selected
- [x] Localized main panel + Settings (General, Providers, Voice, Permissions, MCP, Privacy, About) in Persian/English/Arabic/Chinese; Persian RTL mirrors the main row, menus, and Settings sidebar
- [x] Mini mode puck: auto-enter on task start, corner picker (4 corners), drag with saved position, click to expand while running, Stop on puck
- [x] Task finish auto-expands into Report; Activity log stays collapsed by default and toggles on demand; local commands show reports too
- [x] Providers: name + Add list, dedicated Add-key window (title/key/URL/model), multiple keys per provider with masked hint + Use/Test/Remove, legacy key migration, first key auto-activates
- [x] Voice: Local · Nemotron Farsi engine via `scripts/mehdi/asr_server.py` raw-WAV endpoint; independent cloud provider; optional tiny-ava read-aloud hook (both opt-in, no bundled weights)
- [ ] Live local ASR server run with real Nemotron weights (requires `uv` download; script syntax checked only)
- [ ] Live tiny-ava TTS endpoint (hook client verified by compile/tests only; repo exposes ONNX/JS rather than a Python server)
- [ ] Drag mini puck by hand and relaunch to confirm saved custom position is reused (save on exit verified; drag path needs manual pointer test)
- [ ] Live microphone + interactive region capture after TCC grants (unchanged from v0.2.1)
- [ ] Real CommandCode call with the user's key in the bundled build (mock OpenAI-compatible path verified end to end)

## Foundation
- [x] Workspace deps and crates for config, direction detection, and LLM providers (`crates/core`, `crates/llm`)
- [x] Config file under `~/Library/Application Support/AlterC/` (created with defaults on first run)
- [x] API keys stored in macOS Keychain (`xyz.altermode.alterc`), never in config/logs
- [x] History store with save toggle, clear action, and privacy switch

## Providers and autonomous agent
- [x] OpenAI-compatible Chat Completions protocol with tool calling
- [x] Anthropic Messages protocol with tool use
- [x] Presets: OpenAI, OpenRouter, OpenCode, CommandCode, Anthropic, Custom (OpenAI-compatible)
- [x] Active planner selection and editable base URL/model per provider
- [x] Connection test button with real request feedback
- [x] OpenAI-compatible mock server test: autonomous tool calls + final answer + history verified end to end

## Main floating panel (new UI)
- [x] Borderless transparent floating panel with system/light/dark theme
- [x] Idle compact composer: separate logo block, input, mic/send, pointer-pick, settings
- [x] Composer expands (width + height) while typing, width change keeps window centered around its current position (superseded by v0.2.2 compact/growing behavior)
- [x] Auto direction and alignment (Persian/Arabic RTL, Latin LTR) verified with Persian typing
- [x] Trailing button switches Mic (empty) <-> Send (with text) <-> Stop (running/recording)
- [x] Enter sends, Shift+Enter inserts newline (Input multiline mode)
- [x] Context dropdowns under composer (voice engine/language, active model), only when active
- [x] Session panel opens below after send, auto-sizes, shows autonomous steps, clear control, Stop via trailing button (v0.2.2 replaces this with auto mini mode + Report panel + collapsed Activity)
- [x] Pointer pick captures a screen region and attaches OCR context (implementation; interactive selection needs a manual permission test)
- [x] Clear/collapse controls and state transitions

## Voice input
- [x] Swift sidecar `alterc-system` builds and reports permission/Apple locale status
- [x] Apple Speech recording helper with pause detection and JSON output; WAV recorder for cloud transcription
- [x] Mic click starts/cancels recording; transcript lands in composer without auto-send (live mic capture needs manual TCC test)
- [x] Permission errors shown in UI; settings buttons open System Settings panes
- [x] Persian cloud transcription path via OpenAI-compatible `/audio/transcriptions` (needs a configured provider with a key)

## Settings window (all sections)
- [x] Separate Settings window opened from gear, single instance, closes cleanly
- [x] Sidebar navigation and consistent section layout
- [x] General: theme System/Light/Dark, launch at login via LaunchAgent
- [x] Models & Providers: presets, base URL, model, API key, default planner, test
- [x] Voice: language Auto/fa-IR/en-US, engine Auto/Apple/Cloud, Apple Speech locale note, cloud model
- [x] Permissions & Safety: live status + open System Settings, autonomous mode info
- [x] Agents & MCP: toggle and copyable harness config
- [x] History & Privacy: save toggle, session count, clear action, recent list
- [x] About: version, links, license note, Quit

## Agents & MCP
- [x] `alterc-mcp` stdio server binary; refuses requests while disabled in settings
- [x] Tools: scan_window, ax_windows, app_launch, click_text, type_text, press_key, wait_text, open_url, list_recipes
- [x] MCP initialize, tools/list, tools/call, ping verified with a stdio test client

## Packaging and verification
- [x] App icon, Info.plist usage descriptions (microphone/speech), ad-hoc signing
- [x] Bundle sidecars, detector, speech helper, MCP binary
- [x] Unit tests: 13 in core + 5 in llm, all passing
- [x] Debug build launched + interactive UI tested (modes, typing, menus, settings sections, autonomous run)
- [x] Release build and `.app`/zip output tested (AlterC 0.2.0, 33 MB app / 16 MB zip)
