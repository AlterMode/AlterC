# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a local-first desktop command layer driven by keyboard, voice, and natural-language planning, with an optional MCP server for agent harnesses. The studio site is [altermode.xyz](https://altermode.xyz); its source lives in the private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz).

AlterC is in private preview. macOS comes first; Windows and Linux follow.

## What is in this repository today (v0.2.1)

| Part | State |
|---|---|
| `apps/alterc-desktop` | Initial macOS app on Freya 0.5.4: borderless floating panel, expanding composer with RTL/LTR, settings window, providers, autonomous agent loop, voice hook, MCP toggle |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift helper: permission status, Apple Speech transcription, WAV recorder for cloud transcription |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | Stdio MCP server, disabled until enabled in Settings |
| `crates/core` | Config, modes, command parsing, recipes, text direction, summary helpers; 13 tests |
| `crates/llm` | OpenAI-compatible Chat Completions + Anthropic Messages clients, tool calling, audio transcription; 5 tests |
| `scripts/` — `ui-scan`, `ui-act`, `ui-ax`, `ui-app` | Working macOS sidecars (v1.2.0): Apple Vision OCR, 5.2 MB Core ML detector, scripted input, AX, app lifecycle |
| `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md` | Build checklist, roadmap (TinyASR decision is open), model/license notes |
| Site source | Private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

## Build the macOS app

Requirements: Apple silicon, Xcode Command Line Tools (`xcode-select --install`), Rust stable, ImageMagick (`magick`) for the icon, and the Swift sidecars installed once.

```bash
# one-time: compile ui-scan/ui-act/ui-ax/ui-app into ~/.local/bin + download the 5.2 MB detector
./scripts/install.sh

cargo test -p alterc-core -p alterc-llm
cargo run -p alterc-desktop --bin alterc-desktop

# Release .app + zip under dist/
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

The bundle script compiles `alterc-desktop` and `alterc-mcp`, compiles `alterc-system` with `swiftc`, copies the four sidecars and the detector, generates `AppIcon.icns` from `apps/alterc-desktop/assets/icon.svg`, writes `Info.plist` (`xyz.altermode.alterc`, microphone and speech usage strings), and ad-hoc signs everything. It is not Developer ID signed or notarized yet.

Measured on an M1 8 GB with dependencies cached: release compile ~1m03s, bundle 33 MB, zip 16 MB (`dist/AlterC-0.2.1-macos-arm64.zip`).

## Using AlterC v0.2

### The panel

- A small borderless floating panel opens near the top-center of the screen; drag it by the separate logo block.
- Idle: logo block, one-line composer, mic/send button, pointer-pick button, settings.
- Typing expands the panel width to 800 px and the composer up to six lines; the panel centers itself around its current position.
- Enter sends, Shift+Enter adds a newline. Persian/Arabic text right-aligns and uses RTL alignment from the first strong character; Latin stays LTR.
- The trailing button is Mic when the composer is empty, Send when there is text, and Stop while the planner is running.
- The secondary row appears when active: Voice and Model pickers, plus a screen-context chip after picking.
- Sessions expand below the composer as a compact timeline (user, assistant text, tool calls with results) and collapse when cleared.

### Deterministic commands (no model needed)

`help`, `about`, `scan <app>` (default Finder), `open <url>`, `recipe list`, `recipe <name>`, and `mode <keys|voice|recipe|agents>` (mode metadata) run locally through the sidecars or built-in content. When a planner provider has a stored key, every prompt goes to the planner — including sentences that start with `open` or `scan`; local parsing is only the no-key fallback.

### Autonomous planner and providers

Settings → Models & Providers holds one editable card per provider:

| Preset | Protocol | Default base URL |
|---|---|---|
| OpenAI | OpenAI-compatible | `https://api.openai.com/v1` |
| OpenRouter | OpenAI-compatible | `https://openrouter.ai/api/v1` |
| OpenCode | OpenAI-compatible | `https://opencode.ai/inference/openai/v1` |
| CommandCode | OpenAI-compatible | `https://api.commandcode.ai/provider/v1` (sends `CommandCode-Session-Id`) |
| Anthropic | Anthropic Messages | `https://api.anthropic.com` |
| Custom | OpenAI-compatible | `http://127.0.0.1:11434/v1` |

- Base URL and model are editable per provider; one provider is the active planner and another (default OpenAI) can be selected for cloud voice transcription. Keys are read back from Keychain with real error reporting, not silently treated as missing.
- Keys go only to macOS Keychain (`service = xyz.altermode.alterc`, account = provider id). Config lives at `~/Library/Application Support/AlterC/config.json` and never stores secrets.
- Test connection makes one real chat call with your endpoint, key, and model.
- Free text starts an **autonomous** loop: the planner calls tools directly without per-step confirmation until it finishes, the user presses Stop, or the 12-step limit hits. Tools: `scan_window`, `ax_windows`, `app_launch`, `click_text`, `type_text`, `press_key`, `wait_text`, `open_url`, `list_recipes`.
- Stop sets a cancellation flag; it interrupts after the current HTTP or tool call completes. Permission failures stop the run and appear in the session log.

### Voice

- Settings → Voice: engine Auto / Apple Speech / Cloud transcription, language Auto / فارسی / en-US, transcription provider, cloud model (default `whisper-1`).
- Click the mic button; speak; pause. The sidecar writes a JSON result and the transcript lands in the composer, **not auto-sent**. A second click cancels recording.
- Apple Speech on this macOS supports English (en-US, on-device) but **does not list Persian (fa-IR)**. Auto only uses Apple Speech when the locale is supported; it never silently calls a planner endpoint for audio. If you pick Cloud transcription explicitly, AlterC records a 16 kHz WAV with `alterc-system record` and calls `POST {selected transcription provider base}/audio/transcriptions` with that provider's own Keychain key and cloud model. Pick an audio-capable OpenAI-compatible provider in Settings → Voice (for example OpenAI with `whisper-1`); CommandCode and some other planner providers have no transcription endpoint.
- First use triggers macOS Microphone and Speech Recognition prompts. Settings → Permissions & Safety shows live statuses and opens the right System Settings pane.

### Pointer context

The crosshair button runs `screencapture -i` so you can drag over a screen region. AlterC OCRs that image with `ui-scan --image --no-detect` and attaches the text as screen context to the next prompt (shown as a chip). Selection needs Screen Recording permission for AlterC; it appears as a normal error notice otherwise.

### Settings window

Opened by the gear (single instance). Seven sections: General (System/Light/Dark, launch at login via LaunchAgent, composer info), Models & Providers, Voice, Permissions & Safety (autonomy info), Agents & MCP, History & Privacy, About. There are no placeholder toggles; controls update config or Keychain immediately.

### Agents & MCP

`alterc-mcp` is a stdio JSON-RPC server at `AlterC.app/Contents/MacOS/alterc-mcp`. It refuses requests until **Enable MCP server** is turned on in Settings → Agents & MCP. Tools mirror the sidecar actions (`scan_window`, `ax_windows`, `app_launch`, `click_text`, `type_text`, `press_key`, `wait_text`, `open_url`, `list_recipes`). Settings shows a copyable `mcpServers` JSON snippet. No network port is opened.

## macOS sidecars (from local-eyes 1.2.0)

`ui-scan` reads a window with Apple Vision OCR plus the 5.2 MB Rocuronium Core ML detector and prints compact elements; `ui-act` runs scripted clicks/typing/keys/waits/`clickText`/`waitText`; `ui-ax` drives native accessibility including off-screen windows; `ui-app` handles launch/quit/activate/status with readiness waits. `SKILL.md` has the full routing rules; `bench/` reproduces timings. The legacy `~/.local/share/local-eyes` data path and `LOCAL_EYES_*` env vars remain for upgrades.

## Files

- `Cargo.toml`, `Cargo.lock` — Rust workspace.
- `apps/alterc-desktop/` — Freya UI (`src/main.rs`, `settings.rs`, `agent.rs`, `sidecars.rs`, `palette.rs`, `icons.rs`, `config_store.rs`), `swift/alterc_system.swift`, `src/bin/alterc-mcp.rs`, icon, `scripts/bundle_macos.sh`.
- `crates/core/`, `crates/llm/` — shared logic and provider clients.
- `scripts/` — Swift sidecars + `install.sh`.
- `bench/` — timing benchmarks; `SKILL.md` — agent skill.
- `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`.
- Site source: `AlterMode/altermode.xyz` (private).

## Limits

- v0.2 is macOS arm64 only, ad-hoc signed, and not notarized.
- The bundled app needs Screen Recording and Accessibility permissions granted to AlterC itself before `scan`/`click_text`/pointer pick work inside the bundle.
- Autonomous mode performs real clicks and typing without confirmation; use it on a screen you are watching and keep the Stop button handy.
- The planner needs tool-calling support on the chosen OpenAI-compatible/Anthropic model. A plain text-only model can answer but cannot drive OS tools.
- No speech/TTS model is bundled. Apple Speech lacks fa-IR here; Persian voice requires cloud transcription through an OpenAI-compatible provider. TTS and local speech packs stay in the roadmap.
- TinyASR GPL-3.0-or-later is **not bundled or linked**; the optional download UI decision is open in `docs/ROADMAP.md`.

## License

First-party code and documentation are licensed under the **AlterC Restricted Commercial License 1.0 (ACRCL-1.0, see `LICENSE`)**, the renamed continuation of LERCL-1.0. It is source-available, not OSI-approved open source: non-commercial use/modification/sharing with attribution is allowed; commercial use is reserved to Morteza Bahmani (@mortezabahmani). The final public license (for example FSL-1.1-MIT or MIT) is still open.

Third-party materials keep their own licenses. Freya is MIT; Skia via `skia-safe` is BSD-3-Clause; Rocuronium weights are Apache-2.0; the remaining Rust dependencies follow `Cargo.lock`. See `THIRD_PARTY_NOTICES.md`.
