# AlterC v0.2 implementation checklist

Status after v0.2.1 fixes (free-text routing, hide main while Settings is open, direct TCC checks + Relaunch button, dedicated transcription provider, minimal floating UI). `[x]` means implemented and checked; notes call out anything that still needs a manual permission test.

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
- [x] Composer expands (width + height) while typing, width change keeps window centered around its current position
- [x] Auto direction and alignment (Persian/Arabic RTL, Latin LTR) verified with Persian typing
- [x] Trailing button switches Mic (empty) <-> Send (with text) <-> Stop (running/recording)
- [x] Enter sends, Shift+Enter inserts newline (Input multiline mode)
- [x] Context dropdowns under composer (voice engine/language, active model), only when active
- [x] Session panel opens below after send, auto-sizes, shows autonomous steps, clear control, Stop via trailing button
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
