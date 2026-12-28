# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a local-first desktop command layer driven by keyboard, voice, and natural-language planning, with an optional MCP server for agent harnesses. The studio site is [altermode.xyz](https://altermode.xyz); its source lives in the private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz).

AlterC is in private preview. macOS comes first; Windows and Linux follow.

## What is in this repository today (v0.2.2)

| Part | State |
|---|---|
| `apps/alterc-desktop` | macOS app on Freya 0.5.4: paper-and-ink floating panel (Vazirmatn + Instrument Sans), smart-growing composer with multilingual fading prompts, mini mode, localized UI (EN/FA/AR/ZH), provider key manager, autonomous agent loop, voice hook, MCP toggle |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift helper: permission status, Apple Speech transcription, WAV recorder for cloud transcription |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | Stdio MCP server, disabled until enabled in Settings |
| `crates/core` | Config, modes, command parsing, recipes, text direction, summary helpers; 14 tests |
| `crates/llm` | OpenAI-compatible Chat Completions + Anthropic Messages clients, tool calling, cloud/local audio transcription, local TTS hook; 5 tests |
| `scripts/` — `ui-scan`, `ui-act`, `ui-ax`, `ui-app` | Working macOS sidecars (v1.2.0): Apple Vision OCR, 5.2 MB Core ML detector, scripted input, AX, app lifecycle |
| `apps/alterc-desktop/assets/fonts`, `vendor/freya-core`, `vendor/freya-edit` | Bundled Vazirmatn + Instrument Sans (SIL OFL 1.1); patched Freya 0.5.4 crates for RTL bidi base direction and editing fixes |
| `scripts/mehdi/asr_server.py` | Optional local Persian ASR server using Mehdi Allahyari's Nemotron Farsi model; no weights bundled |
| `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md` | Build checklist, roadmap, model notes, license options (TinyASR vs Mehdi models) |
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

Measured on an M1 8 GB with dependencies cached: release compile ~1m, bundle about 34 MB, zip about 16 MB (`dist/AlterC-0.2.2-macos-arm64.zip`). The two fonts add roughly 0.8 MB before compression.

## Using AlterC v0.2.2

### The panel

- A small borderless floating panel opens near the top-center of the screen; drag it by the separate logo block. The look is warm paper + ink with one vermilion signal colour, hard 2px offset shadows, and squircle corners (dark theme uses a separate warm-ink palette, not an inversion).
- Idle: logo block, one-line composer, mic/send button, pointer-pick button, settings. The empty composer is only a few words wide; it grows line by line into a text area up to seven visible lines, and the panel widens only while typing or working.
- Empty composer prompts fade/rotate every few seconds: Persian, English, Arabic, and Chinese phrases in System mode; only the chosen language when a language is fixed in Settings → General → Language.
- Typography: Vazirmatn for Persian/Arabic UI and text, Instrument Sans for Latin UI and text, with system CJK fallback. Enter sends, Shift+Enter adds a line.
- Persian/Arabic text aligns and orders right-to-left. Patched Freya adds an explicit Skia bidi base direction, swaps Left/Right arrows for RTL text, and fixes macOS's empty-selection Backspace bug (a click used to swallow the next Backspace/arrow).
- The trailing button is Mic when empty, Send when there is text, and Stop while running/recording. Clicking Stop during a provider call returns promptly.
- The UI is localized (System / English / فارسی / العربية / 中文). Persian and Arabic mirror the main row and the Settings sidebar.
- **Mini mode:** sending a prompt hides the log and shrinks the window into a small draggable puck in the chosen corner (Settings → General → Mini mode corner). Drag it anywhere; the position is saved and reused. Click the puck to expand while working; when the task finishes, AlterC expands by itself and shows a **Report** panel. The raw **Activity** log is collapsed by default and only opens when you press Activity.
- The secondary row appears when active: Voice and Model pickers, plus a screen-context chip after picking.

### Deterministic commands (no model needed)

`help`, `about`, `scan <app>` (default Finder), `open <url>`, `recipe list`, `recipe <name>`, and `mode <keys|voice|recipe|agents>` (mode metadata) run locally through the sidecars or built-in content. When a planner provider has a saved key, every prompt goes to the planner — including sentences that start with `open` or `scan`; local parsing is only the no-key fallback.

### Autonomous planner and providers

Settings → Providers lists each provider by name with an **Add** button. Add opens a small separate dialog where you enter a title, API key, Base URL, and Model; Save writes the secret to Keychain and the metadata to config. Each provider then lists its keys by title with masked tail, model, URL, and **Use / Test / Remove** actions. The first key added to a provider without a planner automatically becomes active.

| Preset | Protocol | Default base URL |
|---|---|---|
| OpenAI | OpenAI-compatible | `https://api.openai.com/v1` |
| OpenRouter | OpenAI-compatible | `https://openrouter.ai/api/v1` |
| OpenCode | OpenAI-compatible | `https://opencode.ai/inference/openai/v1` |
| CommandCode | OpenAI-compatible | `https://api.commandcode.ai/provider/v1` (sends `CommandCode-Session-Id`) |
| Anthropic | Anthropic Messages | `https://api.anthropic.com` |
| Custom | OpenAI-compatible | `http://127.0.0.1:11434/v1` |

- Keys go only to macOS Keychain (`service = xyz.altermode.alterc`, account = `<provider>::<key-id>`, with the legacy bare-provider account still recognized and migrated). Config lives at `~/Library/Application Support/AlterC/config.json` and stores only title, URL, model, and a 4-character hint.
- Legacy single keys (for example the existing CommandCode key) are folded into the key list on first launch without moving the secret.
- Free text starts an **autonomous** loop: the planner calls tools directly without per-step confirmation until it finishes, the user presses Stop, or the 12-step limit hits. Tools: `scan_window`, `ax_windows`, `app_launch`, `click_text`, `type_text`, `press_key`, `wait_text`, `open_url`, `list_recipes`.
- The report appears when the loop ends; Activity holds user/assistant/tool lines and stays closed unless you open it.

### Voice

- Settings → Voice: engine Auto / Apple Speech / Cloud / Local · Nemotron Farsi; spoken language Auto / فارسی / en-US; cloud transcription provider + model; local ASR URL; optional read-aloud via local tiny-ava TTS URL.
- Click the mic button; speak; pause. The transcript lands in the composer, **not auto-sent**. A second click cancels recording.
- Apple Speech on this macOS supports English (en-US, on-device) but **does not list Persian (fa-IR)**. Auto only uses Apple Speech when the locale is supported and never silently routes audio through a planner provider. For Persian pick either Cloud (default `whisper-1` through the dedicated transcription provider's Base URL and its own Keychain key) or Local.
- **Local:** run `uv run scripts/mehdi/asr_server.py` (Mehdi Allahyari's `mehdi-hf/nemotron-asr-streaming-farsi`; model weights download on first run, nothing is bundled). AlterC records a 16 kHz WAV and POSTs raw bytes to `http://127.0.0.1:8765/transcribe`.
- Read-aloud (off by default) posts finished replies to `http://127.0.0.1:8766/speak` and plays returned WAV with `afplay`; tiny-ava v2 is the suggested local engine.
- First use triggers macOS Microphone and Speech Recognition prompts. Settings → Permissions & Safety shows live statuses and opens the right System Settings pane.

### Pointer context

The crosshair button runs `screencapture -i` so you can drag over a screen region. AlterC OCRs that image with `ui-scan --image --no-detect` and attaches the text as screen context to the next prompt (shown as a chip). Selection needs Screen Recording permission for AlterC; it appears as a normal error notice otherwise.

### Settings window

Opened by the gear (single instance; the main panel hides while Settings is open and returns on close). Seven sections: General (appearance, language, mini corner + saved position, launch at login, composer info), Providers, Voice, Permissions & Safety, Agents & MCP, History & Privacy, About. Controls update config or Keychain immediately.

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
- `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md`.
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
