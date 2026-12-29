# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a local-first desktop command layer driven by keyboard, voice, and natural-language planning, with an optional MCP server for agent harnesses. The studio site is [altermode.xyz](https://altermode.xyz); its source lives in the private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz).

AlterC is in private preview. macOS comes first; Windows and Linux follow.

## What is in this repository today (v0.2.6)

| Part | State |
|---|---|
| `apps/alterc-desktop` | macOS app on Freya 0.5.4: borderless ink-dock panel (Vazirmatn + Instrument Sans), growing composer with rotating multilingual prompts, mini mode, localized UI (EN/FA/AR/ZH), RTL-safe Settings, opt-in Ollama, on-device speech models, streaming autonomous agent loop, MCP toggle |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift helper: permission status, Apple Speech transcription, WAV recorder for local/cloud transcription |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | Stdio MCP server, disabled until enabled in Settings |
| `crates/core` | Config, modes, command parsing, recipes, text direction, summary helpers; 16 tests |
| `crates/llm` | Streaming + non-streaming OpenAI-compatible Chat Completions and Anthropic Messages clients, tool calling, cloud audio transcription, Ollama model listing; 9 tests |
| `scripts/` — `ui-scan`, `ui-act`, `ui-ax`, `ui-app` | Working macOS sidecars (v1.2.0): Apple Vision OCR, 5.2 MB Core ML detector, scripted input, AX, app lifecycle |
| `apps/alterc-desktop/assets/fonts`, `vendor/freya-*` | Bundled Vazirmatn + Instrument Sans (SIL OFL 1.1); patched Freya 0.5.4 crates (core, edit, components) for RTL bidi base direction, layout-independent Cmd/Ctrl shortcuts and editing fixes |
| `scripts/voice_worker.py` | Embedded worker for the opt-in speech catalog (Shenava Koochik, Whisper Large v3 Turbo, Whisper Small, Nemotron Farsi, آوا/tiny-ava); downloads only from Settings → Voice and never ships weights |
| `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md` | Build checklist, roadmap, model notes, license options and model recommendations |
| Site source | Private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

## Build the macOS app

Requirements: Apple silicon, Xcode Command Line Tools (`xcode-select --install`), Rust stable, ImageMagick (`magick`) for the icon, and the Swift sidecars installed once.

```bash
# one-time: compile ui-scan/ui-act/ui-ax/ui-app into ~/.local/bin + download the 5.2 MB detector
./scripts/install.sh

cargo test --workspace
cargo run -p alterc-desktop --bin alterc-desktop

# Release .app + zip + dmg under dist/
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app

# Publish dist/AlterC-<version>-macos-arm64.{dmg,zip} as a GitHub Release
apps/alterc-desktop/scripts/release_github.sh
```

The bundle script compiles `alterc-desktop` and `alterc-mcp`, compiles `alterc-system` with `swiftc`, copies the sidecars and detector, generates `AppIcon.icns`, writes `Info.plist` (`xyz.altermode.alterc`), then writes `dist/AlterC-<version>-macos-arm64.zip` and `dist/AlterC-<version>-macos-arm64.dmg`.

### Signing and notarization

`bundle_macos.sh` picks the first available code-signing identity in this order: `ALTERC_SIGN_IDENTITY`, a `Developer ID Application` identity, an `Apple Development` identity, otherwise ad-hoc.

```bash
# Stable signing keeps TCC grants across rebuilds when a certificate exists.
ALTERC_SIGN_IDENTITY="Developer ID Application: Name (TEAMID)" \
  ALTERC_NOTARY_PROFILE=alterc-notary \
  apps/alterc-desktop/scripts/bundle_macos.sh
```

With `ALTERC_NOTARY_PROFILE` (a `xcrun notarytool store-credentials` profile) the script submits the app, waits, staples the ticket, and validates it before writing the zip and DMG. This repository's published preview builds are still ad-hoc signed because no Developer ID identity is installed on the build Mac; an ad-hoc rebuild changes the CDHash and macOS asks for Screen Recording / Accessibility again.

## Using AlterC v0.2.6

### The panel

- A borderless floating **ink dock** opens near the top-center of the screen; drag it by the mark. It is one solid rounded capsule with no outer border, margin, or shadow. Settings uses flat, borderless tonal sections.
- Idle: logo, compact composer, mic/send button, pointer-pick button, settings. The composer grows line by line up to seven visible lines and the panel widens only while typing, showing a notice/context, or while expanded during work.
- Empty prompts rotate every few seconds without a fade animation: Persian, English, Arabic, and Chinese phrases in System mode; only the chosen language when one is fixed in Settings → General → Language.
- Typography: Vazirmatn for Persian/Arabic UI, Instrument Sans for Latin, system CJK fallback. Enter sends, Shift+Enter adds a line.
- Persian/Arabic text aligns and orders right-to-left. Patched Freya sets an explicit Skia bidi base direction, swaps Left/Right arrows for RTL text, fixes macOS click-then-Backspace selection, and keeps the caret on the correct side inside RTL runs.
- **Reports show only the final human-readable answer.** Interim narration, planner steps, and tool output are not shown under the panel; they are saved with the request and appear in Settings → History & logs when **Show request logs** is on. That option is off by default.
- **Mini mode:** sending a prompt shrinks the window to a draggable corner puck (Settings → General → Mini mode corner); the position is saved. Click the puck to expand while working and see a live streamed status line. When the task finishes AlterC expands and shows the final report.
- If a request fails, the report shows the real error instead of an interim plan, and failed UI tools include a precise permission hint.

### Deterministic commands (no model needed)

`help`, `about`, `scan <app>` (default Finder), `open <url>`, `recipe list`, `recipe <name>`, and `mode <keys|voice|recipe|agents>` run locally through the sidecars or built-in content. When a planner provider is configured (cloud key or enabled Ollama model), every prompt goes to the planner; local parsing is the no-planner fallback.

### Models: Ollama is opt-in, cloud providers need keys

Settings → Models starts with an **Ollama (local)** card that is **off by default**. While off, AlterC never probes a local Ollama server and does not show its address or port. Press **Enable** to reveal the server URL (default `http://127.0.0.1:11434/v1`, editable) and the installed models listed from `/api/tags`; pick one with Use — no API key. Turning it off again removes any active Ollama planner selection.

Cloud providers follow: each provider is listed by name with an **Add** button. Add opens a small dialog (title, API key, Base URL, model); Save writes the secret to Keychain and metadata to config. Each provider lists its keys with masked tail, model, URL, and **Use / Test / Remove** actions; the first key added when no planner is active becomes active.

| Preset | Protocol | Default base URL |
|---|---|---|
| OpenAI | OpenAI-compatible | `https://api.openai.com/v1` |
| OpenRouter | OpenAI-compatible | `https://openrouter.ai/api/v1` |
| OpenCode | OpenAI-compatible | `https://opencode.ai/inference/openai/v1` |
| CommandCode | OpenAI-compatible | `https://api.commandcode.ai/provider/v1` (sends `CommandCode-Session-Id`) |
| Anthropic | Anthropic Messages | `https://api.anthropic.com` |
| Ollama (local) | OpenAI-compatible | `http://127.0.0.1:11434/v1` (no key, opt-in) |
| Custom | OpenAI-compatible | `http://127.0.0.1:11434/v1` |

- Keys go only to macOS Keychain (`service = xyz.altermode.alterc`, account = `<provider>::<key-id>`, with the legacy bare-provider account recognized and migrated). Config lives at `~/Library/Application Support/AlterC/config.json` and stores only title, URL, model, and a 4-character hint.
- Free text starts an **autonomous** loop (up to 18 steps) with streaming planner replies. Tools: `scan_window`, `ax_windows`, `app_launch`, `click_text`, `type_text`, `press_key`, `wait_text`, `open_url`, `open_settings`, `set_appearance`, `list_recipes`.
- Reliability and speed: transient network/timeout/HTTP 408/429/5xx errors retry three times with backoff; a provider that rejects streaming falls back to a normal JSON response; before the first UI sidecar AlterC checks Screen Recording/Accessibility and fails fast with the exact Grant instructions; window ids from a scan are reused by click/type/key calls; repeated scans are cached until the next mutating action; independent read-only tool calls in one planner turn run concurrently.
- `set_appearance` switches macOS light/dark through System Events; if Automation permission is missing the error explains how to grant it and the planner can fall back to `open_settings(pane="appearance")` plus clicks.

### Voice

- Settings → Voice lists speech-to-text models instead of ports or URLs: Automatic, Apple Speech, Cloud transcription, and downloadable local models with Install / Use / Remove.
- Downloadable speech-to-text models:
  - **Whisper Large v3 Turbo** (~464 MB, MIT, 4-bit MLX) — multilingual for Persian, Arabic, Chinese, English and ~95 more languages; verified locally with Persian and English audio.
  - **Shenava Koochik v1.0** (~460 MB, Apache-2.0, Persian, sherpa-onnx CTC).
  - **Whisper Small** (~481 MB, MIT, multilingual MLX; install allow-list fixed to include `weights.npz`).
  - **Nemotron Farsi** (~2.5 GB, Mehdi Allahyari; Apache-2.0 training repo, NVIDIA base terms).
- Speech output adds **آوا / tiny-ava v2** (~49 MB, Mehdi Allahyari; code Apache-2.0, weights CC BY 4.0, 3 voices) in a separate SPEECH OUTPUT list. Use/ON reads completed reports aloud locally with `afplay` (Parisa for Persian, Maya for English).
- Install uses `uv` (https://docs.astral.sh/uv) to prepare the runtime and weights under `~/Library/Application Support/AlterC/models/<id>`; Remove deletes that directory. Installing a model does **not** switch to it automatically; the installed row shows **Use**.
- Spoken language options are Auto, فارسی, English, العربية, 中文. **Automatic** prefers the best installed local model (Whisper Large v3 Turbo for multilingual/auto, Shenava for Persian UI, Whisper Small as multilingual fallback) and uses Apple Speech only when no local model fits. Earlier builds routed language=auto to Apple's English recognizer even with Shenava installed, which made Persian auto mode weak.
- Click the mic, speak, pause. The transcript lands in the composer and is **not auto-sent**; click the mic again to cancel. No local server or port is involved: AlterC records a 16 kHz WAV, runs the embedded `voice_worker.py` via `uv run`, and reads its JSON stdout.

### Pointer context

The crosshair button runs `screencapture -i` so you can drag over a screen region. AlterC OCRs that image with `ui-scan --image --no-detect` and attaches the text as screen context to the next prompt (shown as a chip). Selection needs Screen Recording permission for AlterC.

### Settings window

Opened by the gear (single instance; the main panel hides while Settings is open and returns on close). Seven sections: General, Models, Voice, Permissions & Safety, Agents & MCP, History & logs, About. RTL layouts use mirrored rows, full-width wrapping text, and flexible content widths so long Persian labels do not overlap buttons; switching sections resets the scroll position to the top.

**History & logs** stores prompts, final replies, plan text, planner-step timings, and tool calls with durations locally. **Show request logs** is off by default; turn it on to see each saved request with its full step log and timing metrics. Clearing history removes both.

In Permissions, **Grant Screen Recording** and **Grant Accessibility** call the macOS request APIs from the AlterC.app process and open the exact System Settings pane; status refreshes when AlterC becomes active, and Screen Recording needs **Relaunch AlterC** after toggling.

### Agents & MCP

`alterc-mcp` is a stdio JSON-RPC server at `AlterC.app/Contents/MacOS/alterc-mcp`. It refuses requests until **Enable MCP server** is turned on in Settings → Agents & MCP. Tools mirror the sidecar actions plus `open_settings` and `set_appearance`. Settings shows a copyable `mcpServers` JSON snippet. No network port is opened.

## macOS sidecars (from local-eyes 1.2.0)

`ui-scan` reads a window with Apple Vision OCR plus the 5.2 MB Rocuronium Core ML detector and prints compact elements; `ui-act` runs scripted clicks/typing/keys/waits/`clickText`/`waitText`; `ui-ax` drives native accessibility including off-screen windows; `ui-app` handles launch/quit/activate/status with readiness waits. `SKILL.md` has the full routing rules; `bench/` reproduces timings. Measured on this M1, a warm `ui-scan` takes ~0.4–0.55 s (model load is only ~30–56 ms), so the app caches scans and reuses window ids instead of keeping a warm daemon that would save little.

## Files

- `Cargo.toml`, `Cargo.lock` — Rust workspace.
- `apps/alterc-desktop/` — Freya UI (`src/main.rs`, `settings.rs`, `agent.rs`, `sidecars.rs`, `voice_models.rs`, `palette.rs`, `icons.rs`, `config_store.rs`), `swift/alterc_system.swift`, `src/bin/alterc-mcp.rs`, icon, `scripts/bundle_macos.sh`, `scripts/release_github.sh`.
- `crates/core/`, `crates/llm/` — shared logic and provider clients.
- `scripts/` — Swift sidecars, `install.sh`, `voice_worker.py`.
- `bench/` — timing benchmarks; `SKILL.md` — agent skill.
- `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md`.
- Site source: `AlterMode/altermode.xyz` (private).

## Limits

- v0.2.6 is macOS arm64 only. Builds here are ad-hoc signed and not notarized because no Developer ID identity is installed; set `ALTERC_SIGN_IDENTITY` and `ALTERC_NOTARY_PROFILE` to use stable signing and notarization. Local speech models require `uv`; weights are never bundled.
- The bundled app needs Screen Recording and Accessibility permissions granted to AlterC itself before `scan`/`click_text`/pointer pick work inside the bundle.
- Autonomous mode performs real clicks and typing without confirmation; use it on a screen you are watching and keep Stop handy.
- The planner needs tool-calling support on the chosen OpenAI-compatible/Anthropic model.
- No speech/TTS model weights are bundled. **Whisper Large v3 Turbo** (MIT, ~464 MB) is the recommended multilingual download for Persian/Arabic/Chinese/English; **Shenava Koochik** (Apache-2.0) is the lightweight Persian option. Qwen3-ASR 0.6B (Apache-2.0) is a strong alternative listed in `docs/MODELS.md` but not wired into the catalog yet.
- TinyASR GPL-3.0-or-later is **not bundled or linked**; see `docs/LICENSING.md` for the recommendation and the options if you decide to adopt it.

## License

First-party code and documentation are licensed under the **AlterC Restricted Commercial License 1.0 (ACRCL-1.0, see `LICENSE`)**, the renamed continuation of LERCL-1.0. It is source-available, not OSI-approved open source: non-commercial use/modification/sharing with attribution is allowed; commercial use is reserved to Morteza Bahmani (@mortezabahmani). The final public license (for example FSL-1.1-MIT or MIT) is still open.

Third-party materials keep their own licenses. Freya is MIT; Skia via `skia-safe` is BSD-3-Clause; Rocuronium weights are Apache-2.0; Whisper weights are MIT; downloaded speech models keep their upstream licenses. See `THIRD_PARTY_NOTICES.md` and `docs/LICENSING.md`.
