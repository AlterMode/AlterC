# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a local-first desktop command layer driven by keyboard, voice, and natural-language planning, with an optional MCP server for agent harnesses. The studio site is [altermode.xyz](https://altermode.xyz); its source lives in the private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz).

AlterC is in private preview. macOS comes first; Windows and Linux follow.

Release: [AlterC v0.2.8](https://github.com/AlterMode/alterc/releases/tag/v0.2.8) (macOS arm64, locally signed; Developer ID/notarization deferred).

## What is in this repository today (v0.2.8)

| Part | State |
|---|---|
| `apps/alterc-desktop` | macOS app on Freya 0.5.4: one ink host (dock → recorder → flight puck → peek / live panel / report), 18-tick dial, localized UI (EN/FA/AR/ZH), light/dark token Settings, opt-in Ollama, on-device speech models, streaming autonomous agent loop, T0 deterministic workflow runtime, Settings 08 Recipes, MCP toggle; 61 desktop tests |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift helper: permission status, Apple Speech transcription, WAV recorder for local/cloud transcription, `--levels` RMS meter on stderr |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | Stdio MCP server, disabled until enabled in Settings |
| `crates/core` | Config, modes, command parsing, recipes, text direction, summary helpers, Workflow IR, deterministic runner, policy/outcomes, file registry, learned-recipe compiler, Docs Pack; 49 tests |
| `crates/llm` | Streaming + non-streaming OpenAI-compatible Chat Completions and Anthropic Messages clients, tool calling, cloud audio transcription, Ollama model listing, optional token usage / TTFT metrics; 12 tests |
| `scripts/` — `ui-scan`, `ui-act`, `ui-ax`, `ui-app` | Working macOS sidecars (v1.2.0): Apple Vision OCR, 5.2 MB Core ML detector, scripted input, AX, app lifecycle |
| `apps/alterc-desktop/assets/fonts`, `vendor/freya-*` | Bundled Vazirmatn + Instrument Sans (SIL OFL 1.1); patched Freya 0.5.4 crates (core, edit, components) for RTL bidi base direction, layout-independent Cmd/Ctrl shortcuts, editing fixes, input line height, hiding the scrollbar and an IME preedit guard |
| `scripts/voice_worker.py` | Embedded worker for the opt-in speech catalog (Shenava Koochik, Whisper Large v3 Turbo, Whisper Small, Nemotron Farsi, آوا/tiny-ava); downloads only from Settings → Voice and never ships weights |
| `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md`, `docs/design/` | Build checklist, roadmap, model notes, license options, the living-dial brief (`IDENTITY`, `TOKENS`, `STATES`) and captured states in `docs/design/screenshots/` |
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

With `ALTERC_NOTARY_PROFILE` (a `xcrun notarytool store-credentials` profile) the script submits the app, waits, staples the ticket, and validates it before writing the zip and DMG. On a Mac without any Apple identity, `apps/alterc-desktop/scripts/local_signing.sh` creates a self-signed `AlterC Local Signing` certificate in the login keychain; `bundle_macos.sh` then signs with it (`--timestamp=none`, no notarization) so rebuilds keep one designated requirement. This identity works only on that Mac; public distribution still needs a paid Developer ID and notarization. See `docs/RELEASING.md`.

## Using AlterC v0.2.8

### The host

- The floating host is always ink (`#0C1415`), in both light and dark themes. It starts as a 420 × 56 dock, horizontally centred on the monitor under the cursor, 12 px below the work area. The mark is the drag handle; a click opens the small menu with **Pick Region** and **Settings**.
- The dock has three permanent children: the mark, the composer and a 36 px circular action button (mic when empty, send with text, cancel while recording). Typing widens the dock once from 420 to 560 px in 180 ms. The composer grows line by line up to seven visible lines, then scrolls internally with 12 px edge fades and no scrollbar.
- Empty prompts rotate every 4200 ms without animation while the dock is focused and idle: Persian, English, Arabic and Chinese in System mode, or only the fixed language from Settings → General → Language. Enter sends, Shift+Enter adds a line; IME composition keys stay with the input method.
- Typography: Vazirmatn for Persian/Arabic, Instrument Sans for Latin, system CJK fallback. Text direction follows the first strong character of typed text and report paragraphs; layout direction follows the UI language and mirrors dock order and Settings rows. The dial itself never mirrors.
- **Recording:** clicking the mic turns the dock into a recorder. The 28 px mark needle follows real input levels (`90 + (level × 2 − 1) × 50`); five 2 px bars use 60 ms smoothed samples and a tabular timer shows `m:ss`. The Swift helper takes `--levels` and writes `LV <0..1>` to stderr every 33 ms. If no levels arrive, the bars stay at 4 px and the needle at 90°. The square button or Esc cancels; pause or silence finishes and shows **Transcribing…** with a 1.4 s orbit. The transcript fills the composer and is never auto-sent. See `docs/design/STATES.md` for the levels/fallback details.
- **Tasks:** sending a planner prompt collapses the dock into the mark in 180 ms, then flies it to the saved `mini.position` or the chosen corner as a 48 px puck with a 320 ms spring. The puck shows the 18-step dial: empty ticks and an orbiting needle until the first `Step`, then `k` signal ticks and a needle on tick `k`. Drag the puck to move it; the position is saved and clamped to the work area.
- **Peek, live panel and report:** hover 120 ms or hold 250 ms opens the 280 px peek with the latest `Progress` status and meta layers (`m:ss`, then `Step k of 18 · m:ss` when real steps exist). Click the puck or peek text while working to open the 420 px live panel; close returns to the puck while work continues, Stop cancels. Success fills the ring, snaps the needle to 45° with a 7% overshoot and opens the report automatically after 160 ms without taking focus. Stopped and failed tasks use their own needle/ring states and report bodies. The report shows only the final answer. Closing it returns to the final puck; clicking the puck reopens it; hovering shows Done/Stopped/error. Double-clicking the final puck while the report is open, or pressing Esc on the final puck, returns to the dock.
- **Safety valve for the brief:** the original living-dial brief had no path from the final puck back to a fresh dock. The Esc/double-click return is the only addition; every other puck click stays on the report.
- Local workflows run before the provider even when a cloud key is configured: `open appearance settings`, `dark mode`, `light mode`, pane deep links and `open <installed app>` use deterministic Runner checks (app running/frontmost, appearance reader) and open a verified report above the dock without collapse/flight or a Keychain read. If verification fails, the real error is shown instead of the success template. Unmatched text still goes to the planner; see `docs/ROADMAP.md` for which runtime phases are still open.
- If a request fails, the report shows the real error instead of an interim plan, and failed UI tools include a permission hint. Interim narration, planner steps and tool output live only in Settings → History & logs behind **Show request logs** (off by default).

### Workflow runtime, Docs Pack and learned recipes (v0.2.8)

`crates/core` contains the Workflow IR (`workflow.rs`, `policy.rs`, `intent.rs`, `slot.rs`, `learned.rs`), the deterministic runner, file-backed recipe registry and predicates. T0 runs local workflows before any provider or Keychain call; verification always reads real state and a failed verify shows the real error. Settings section **08 Recipes** lists workflows, validates with Test, edits triggers/params with validation + atomic save, toggles/removes, exports redacted local JSON and imports local JSON as a disabled pending learned recipe.

The **Docs Pack** (`crates/core/docs_pack.json`) holds 243 workflows — 120 read-only environment checks plus 123 original UI-action tasks (Settings panes, sidebar clicks incl. VPN and deterministic Privacy & Security root, appearance Dark/Light clicks with snapshot restore, 5 search tasks, 24 Calculator arithmetic interactions, 29 built-in app launches, Privacy/ExtensionKit deep links). `alterc-desktop --bench-docs --run` runs the safe allow-list in a temporary `ALTERC_DATA_DIR`, restores appearance, closes only apps it opened, and writes the report to a temp file; the latest release-bundle run verified 253/253 (243 Docs Pack + 8 Settings panes + 2 appearance toggles), 0 failed, 0 skipped (`bench/docs-pack-bench.md`). `--t0 "<prompt>"` is the same headless orchestrator entry used by MCP.

Successful T2 tool traces can compile into local learned recipes: observation-only tools are dropped, supported planner tools map to deterministic `native.*` tools with real verifiers, secret-like args are redacted, and the result is saved disabled, pending confirmation. The dock report shows **Confirm & run / Cancel** for a pending routed recipe; Confirm executes a one-shot in-memory copy without changing the registry. Learned recipes can be exported/imported as local JSON only. `--bench-learn-replay` exercises a live-provider trace → pending recipe → deterministic replay (`bench/learn-replay-bench.md`). The opt-in router `--bench-t2` and speculative `open -g` measurements are in `bench/t2-bench.md` and `bench/preopen-bench.md`.

### Deterministic commands (no model needed)

`help`, `about`, `scan <app>` (default Finder), `open <url>`, `recipe list`, `recipe <name>`, and `mode <keys|voice|recipe|agents>` run locally through the sidecars or built-in content. These local commands and the T0 workflows above run first even when a planner is configured; unmatched text goes to the planner.

### Optional workflow models

`apps/alterc-desktop/assets/models.json` pins optional model revisions, licenses, dependencies and SHA-256 for router model files. The Blink multilingual router (`minishlab/blink-multilingual-64M-int8`, 64 MB int8 + 11.6 MB tokenizer, MIT) has an opt-in local `model2vec-rs 0.6.1` runtime with explicit **Install / Remove router model** in Settings → Recipes before any lazy T1 routing; downloads check revision, size and SHA-256 before an atomic swap. The measured 17-case hard-paraphrase benchmark scored 8/17 with 0/5 false local (load 1731 ms, p50 1.31 ms, p95 4.49 ms), so T1 is opt-in and conservative; T0 needs no model. Voice downloads from `scripts/voice_worker.py` are pinned to fixed Hugging Face revisions and exact `uv` versions. Nothing is downloaded on first launch.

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

**Pick Region** in the mark menu runs `screencapture -i` so you can drag over a screen region. AlterC OCRs that image with `ui-scan --image --no-detect` and attaches the text as screen context to the next prompt (shown as a chip). Selection needs Screen Recording permission for AlterC.

### Settings window

Opened from the mark menu (single instance; the host hides while Settings is open and returns on close). The window is 880 × 620 (minimum 760 × 540): a 216 px sidebar numbered 01–08 with separators after 01, 03 and 05, and a content column capped at 640 px with 32 px padding. Eight sections: General, Models, Voice, Permissions, Agents & MCP, History & logs, About, Recipes. **Recipes (08)** lists Workflow IR entries from the built-in registry and `Application Support/AlterC/recipes`, validates them with Test, confirms learned entries and removes user files; nothing is uploaded. Settings follows `config.theme` with the light/dark token tables, 32 px controls, flat table rows and no cards, shadows or gradients; the rest of the host stays ink. Switching sections resets scroll to the top. Changing the mini corner clears the saved puck position.

**History & logs** stores prompts, final replies, plan text, planner-step timings, and tool calls with durations locally. **Show request logs** is off by default; turn it on to see each saved request with its full step log and timing metrics. Clearing history removes both.

In Permissions, **Grant Screen Recording** and **Grant Accessibility** call the macOS request APIs from the AlterC.app process and open the exact System Settings pane; status refreshes when AlterC becomes active, and Screen Recording needs **Relaunch AlterC** after toggling.

### Agents & MCP

`alterc-mcp` is a stdio JSON-RPC server at `AlterC.app/Contents/MacOS/alterc-mcp`. It refuses requests until **Enable MCP server** is turned on in Settings → Agents & MCP. `run_local_workflow` and the first `app_launch` attempt call the desktop `--t0` orchestrator (Workflow IR, policy allow-list, runner, real verifiers). Sidecar tools (`scan_window`, `ax_windows`, `click_text`, `type_text`, `press_key`, `wait_text`, `open_url`, `app_launch` fallback) are wrapped in an `InputEnvelope` → one-step Workflow IR policy allow-list → deterministic runner via `McpBackend`; unknown tools are rejected and sidecar errors fail the step. Sidecar tools use `verify: [always]` because their exit status/output is the evidence, not a state verifier. Settings shows a copyable `mcpServers` JSON snippet; no network port is opened.

## macOS sidecars (from local-eyes 1.2.0)

`ui-scan` reads a window with Apple Vision OCR plus the 5.2 MB Rocuronium Core ML detector and prints compact elements; `ui-act` runs scripted clicks/typing/keys/waits/`clickText`/`waitText`; `ui-ax` drives native accessibility including off-screen windows; `ui-app` handles launch/quit/activate/status with readiness waits. `SKILL.md` has the full routing rules; `bench/` reproduces timings. Measured on this M1, a warm `ui-scan` takes ~0.4–0.55 s (model load is only ~30–56 ms), so the app caches scans and reuses window ids instead of keeping a warm daemon that would save little.

## Files

- `Cargo.toml`, `Cargo.lock` — Rust workspace.
- `apps/alterc-desktop/` — Freya UI (`src/main.rs`, `host.rs`, `mark.rs`, `motion.rs`, `settings.rs`, `agent.rs`, `sidecars.rs`, `voice_models.rs`, `palette.rs`, `icons.rs`, `config_store.rs`), `swift/alterc_system.swift`, `src/bin/alterc-mcp.rs`, icon, `scripts/bundle_macos.sh`, `scripts/release_github.sh`.
- `crates/core/`, `crates/llm/` — shared logic and provider clients.
- `scripts/` — Swift sidecars, `install.sh`, `voice_worker.py`.
- `bench/` — timing benchmarks; `SKILL.md` — agent skill.
- `docs/CHECKLIST-v0.2.md`, `docs/ROADMAP.md`, `docs/MODELS.md`, `docs/LICENSING.md`.
- Site source: `AlterMode/altermode.xyz` (private).

## Limits

- v0.2.8 is macOS arm64 only. It is signed with the free local `AlterC Local Signing` certificate (trusted on this Mac; Keychain access persisted across two rebuilds) and is not Developer ID signed or notarized — Developer ID/notarization were explicitly deferred by the user on 2026-12-30, so first launch on another Mac may require right-click Open or allowing it in System Settings → Privacy & Security. `ALTERC_SIGN_IDENTITY`/`ALTERC_NOTARY_PROFILE` remain available for official Apple signing/notarization. Local speech models require `uv`; weights are never bundled.
- The bundled app needs Screen Recording and Accessibility permissions granted to AlterC itself before `scan`/`click_text`/pointer pick work inside the bundle.
- Autonomous mode performs real clicks and typing without confirmation; use it on a screen you are watching and keep Stop handy.
- The planner needs tool-calling support on the chosen OpenAI-compatible/Anthropic model.
- No speech/TTS model weights are bundled. **Whisper Large v3 Turbo** (MIT, ~464 MB) is the recommended multilingual download for Persian/Arabic/Chinese/English; **Shenava Koochik** (Apache-2.0) is the lightweight Persian option. Qwen3-ASR 0.6B (Apache-2.0) is a strong alternative listed in `docs/MODELS.md` but not wired into the catalog yet.
- TinyASR GPL-3.0-or-later is **not bundled or linked**; see `docs/LICENSING.md` for the recommendation and the options if you decide to adopt it.

## License

First-party code and documentation are licensed under the **AlterC Restricted Commercial License 1.0 (ACRCL-1.0, see `LICENSE`)**, the renamed continuation of LERCL-1.0. It is source-available, not OSI-approved open source: non-commercial use/modification/sharing with attribution is allowed; commercial use is reserved to Morteza Bahmani (@mortezabahmani). The final public license (for example FSL-1.1-MIT or MIT) is still open.

Third-party materials keep their own licenses. Freya is MIT; Skia via `skia-safe` is BSD-3-Clause; Rocuronium weights are Apache-2.0; Whisper weights are MIT; downloaded speech models keep their upstream licenses. See `THIRD_PARTY_NOTICES.md` and `docs/LICENSING.md`.
