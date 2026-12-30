# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

[![CI](https://github.com/AlterMode/alterc/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/AlterMode/alterc/actions/workflows/ci.yml)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a
local-first macOS command layer driven by keyboard shortcuts, voice, and
natural-language planning. Press a shortcut, type, or speak; AlterC turns it
into verified actions on your Mac.

- **Latest release:** [AlterC v1.0.1](https://github.com/AlterMode/alterc/releases/tag/v1.0.1)
  (macOS Apple silicon, `.dmg` and `.zip`); first public release was
  [v1.0.0](https://github.com/AlterMode/alterc/releases/tag/v1.0.0).
- **License:** free software under [AGPL-3.0-or-later](LICENSE). The repository
  is public and first-party code/documentation is licensed under
  `AGPL-3.0-or-later`; see [`NOTICE`](NOTICE),
  [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) and
  [`docs/LICENSING.md`](docs/LICENSING.md).
- **Source for this release:** the tag
  [`v1.0.1`](https://github.com/AlterMode/alterc/tree/v1.0.1) and the
  `AlterC-1.0.1-source.tar.gz` release asset (build scripts, vendored patches
  and license texts included).

The studio site is [altermode.xyz](https://altermode.xyz). Website, Docs & Wiki
and site design work live outside this repository and are tracked separately.

## What is in this repository (1.0.1)

| Part | State |
|---|---|
| `apps/alterc-desktop` | macOS app on Freya 0.5.4: living-dial ink host (dock → recorder → flight puck → peek / live panel / report), localized UI (EN/FA/AR/ZH), light/dark token Settings, four-step onboarding, global shortcut, TinyASR-only voice, optional TTS, opt-in Ollama, streaming agent loop, T0 workflow runtime, MCP toggle |
| `apps/alterc-desktop/swift/alterc_system.swift` | Swift helper: permission status and 16 kHz mono WAV recording with `--levels` RMS meter on stderr (Apple Speech removed) |
| `apps/alterc-desktop/src/bin/alterc-mcp.rs` | Stdio MCP server, disabled until enabled in Settings |
| `crates/core` | Config + onboarding state, modes, command parsing, recipes, text direction, Workflow IR, deterministic runner, policy/outcomes, learned-recipe compiler, Docs Pack (243 workflows), TinyASR manifest/resolver |
| `crates/llm` | Streaming + non-streaming OpenAI-compatible Chat Completions and Anthropic Messages clients, tool calling, Ollama model listing, optional token usage / TTFT metrics |
| `scripts/ui-scan`, `ui-act`, `ui-ax`, `ui-app` | macOS sidecars: Apple Vision OCR, 5.2 MB Core ML detector, scripted input, AX, app lifecycle |
| `vendor/tinyasr` | TinyASR 0.1.0 (Apache-2.0) pinned at upstream commit `c2e03f26`; speech recognition runs on the device |
| `scripts/voice_worker.py` | TTS-only worker for optional آوا/tiny-ava read-aloud; pins every download and `uv` dependency |
| `docs/design/` | Source of truth for identity, tokens, states, and screenshots |
| `.github/workflows/` | CI (arm64 tests, checks, ad-hoc bundle smoke) and release (tag → assets, source archive, license bundle, SBOM, attestations) |

## Build

Requirements: Apple silicon, Xcode Command Line Tools (`xcode-select --install`),
Rust stable, ImageMagick (`magick`) for the icon, and the Swift sidecars
installed once.

```bash
./scripts/install.sh
cargo test --workspace
cargo run -p alterc-desktop --bin alterc-desktop

# Release .app + zip + dmg under dist/
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

For a visual RTL/LTR pass, run the UI auditor against a debug build:

```bash
cargo build -p alterc-desktop
apps/alterc-desktop/scripts/ui_ux_audit.py --binary target/debug/alterc-desktop --mode full --out /tmp/alterc-ui-audit
```

It launches isolated temporary configs, captures onboarding and Settings in
EN/FA/AR/ZH and light/dark, scans each PNG with `ui-scan`, and writes
`report.md` plus a contact sheet. The check does not touch your real config or
history. The latest full pass (80 captures, 0 errors) is recorded in
`docs/design/STATES.md`.

`bundle_macos.sh` compiles `alterc-desktop` and `alterc-mcp`, compiles
`alterc-system` with `swiftc`, copies the sidecars and the 5.2 MB Rocuronium
detector, generates `AppIcon.icns`, writes `Info.plist`
(`xyz.altermode.alterc`), and creates
`dist/AlterC-<version>-macos-arm64.{zip,dmg}`. It checks model files only at
the places listed in `docs/RELEASING.md`; speech packages never enter the app.

### CI and release

- `.github/workflows/ci.yml` runs on `main` pushes, pull requests and manual
  dispatch on an arm64 macOS runner: version/toolchain checks, `cargo test
  --workspace --locked`, `cargo fmt --check`, `cargo audit`, `cargo deny check
  advisories bans licenses sources`, license bundle regeneration, an ad-hoc
  bundle build, a check that `Contents/Resources` has no `.tzf.gz`/`.bin.gz`/
  `.onnx.gz`, and a smoke artifact.
- `.github/workflows/release.yml` runs on `v*` tags (latest `v1.0.1`) or manual
  dispatch, verifies the tag matches `Cargo.toml`/`Cargo.lock`, builds the
  bundle on an arm64 runner, and publishes the ZIP, DMG, `SHA256SUMS-1.0.1.txt`,
  `AlterC-1.0.1-source.tar.gz`, the third-party license bundle, a CycloneDX
  SBOM and build-provenance attestations when a runner is available. Actions are
  pinned to commit SHAs and the workflow uses minimal permissions.

### Signing, Gatekeeper, and source

Builds from CI are **ad-hoc signed and not notarized**. On first launch macOS
Gatekeeper will block the app; open System Settings → Privacy & Security and
click **Open Anyway**, or right-click `AlterC.app` → **Open**. This is expected
for the first public release; Developer ID signing and Apple notarization are
deferred and can be enabled later with `ALTERC_SIGN_IDENTITY` and
`ALTERC_NOTARY_PROFILE` without changing the build.

The local `AlterC Local Signing` certificate is for the build Mac only and is
never used in CI or distributed. See [`docs/RELEASING.md`](docs/RELEASING.md)
for signing modes and release steps.

AlterC is AGPL-3.0-or-later: every binary release ships with a corresponding
source archive from the same tag (`AlterC-1.0.1-source.tar.gz`) and a link to
the source tree. If you distribute a modified build, keep the same license and
notices and provide its source.

## First run: four-step onboarding

On a fresh config, AlterC opens a short four-step onboarding window in the same
design tokens as the app (EN/FA/AR/ZH, full RTL, Reduce Motion, keyboard
navigation). It never runs in bench/test mode (`ALTERC_DATA_DIR` or `--bench*`)
and does not open again after completion. You can rerun it from Settings →
General → **Run welcome again**. Choices and the completed version are saved
atomically, so closing mid-way resumes at the saved step.

1. **Welcome** — a short product summary and four capabilities: on-device voice
   with TinyASR, Recipes/Workflow, OCR/AX actions, optional BYOK/MCP.
2. **Voice** — choose the languages you speak. Defaults are your interface
   language plus English. Native-language chips show each option's size and the
   live kit + packs total; shared packs such as `en-fa` are proposed when they
   cover the chosen languages. The kit (`tinylid`, `silero_vad`, `tinypar`) and
   selected packs download only after **Download**, with a 4 px progress bar
   (real bytes/percentage, indeterminate only until content-length arrives),
   checksum verification, atomic install, Retry on error and Cancel/close
   cleanup of `.part` staging files. **Skip for now** is available; the later
   mic action then points to Settings → Voice.
3. **Shortcut** — record the global shortcut to summon AlterC. Two suggested
   chips are ⌥C and ⌃⌥C; ⌃⌥C is labelled lower-risk because ⌥C can produce
   `ç`/dead-key characters on some layouts. The user can record any combination
   or skip. Reserved macOS combinations (⌘Space, ⌃Space, ⌥⌘Space, ⌘Tab) are
   rejected or warned about. The shortcut is stored as keycode + modifiers, not
   as a character, so it works under Persian/Arabic keyboards. Edit or clear it
   later in Settings → General.
4. **Done** — summary of the installed/skipped voice languages and shortcut,
   then **Open AlterC** saves the onboarding version, closes the window, shows
   the host and displays `Welcome to AlterC — press ⌃⌥C or type a command.`

## Using AlterC

### The host and global shortcut

- The floating host is always ink (`#0C1415`) in both themes. It starts as a
  420 × 56 dock, horizontally centred on the monitor under the cursor. The mark
  is the drag handle; clicking it opens the mark menu with **Capture text from
  screen…** (crop icon; runs `screencapture -i`, OCRs the selection with
  `ui-scan --image`, and attaches up to 36 lines as a context chip) and
  **Settings**. The menu is a 420 px popover matching the composer width,
  using surface-2 with a 1 px border, 44 px rows, 16 px icons, a thin
  separator, a footer helper line, and Up/Down/Enter/Esc keyboard navigation.
- The default global shortcut summons/focuses the host and records an
  `InputEnvelope` with `source = hotkey`. It can be changed or cleared in
  Settings → General.
- The dock has three permanent children: the mark, the composer and a 36 px
  circular action button (mic when empty, send with text, cancel while
  recording). Typing widens the dock once from 420 to 560 px in 180 ms; the
  composer grows line by line up to seven visible lines, then scrolls
  internally with 12 px edge fades.
- The composer placeholder rotates only in the resolved interface language:
  in Auto mode it uses the resolved system language (English if unsupported),
  and a locked language rotates only that language's pool.
- **Recording and transcription:** the mic records a 16 kHz mono WAV with live
  `--levels` RMS feedback; the Rust worker runs Silero VAD, `tinylid` language
  detection over the installed TinyASR packs, then recognition. The transcript
  fills the composer and is never auto-sent. If the TinyASR kit or a detected
  language pack is missing, the notice explains it and offers **Install TinyASR
  from Settings → Voice**. Missing models never trigger a Keychain prompt or an
  automatic download.
- **Tasks:** sending a planner prompt collapses into the mark and flies to the
  saved mini position/corner as a 48 px puck with an 18-tick dial. Hover/hold
  opens the peek; click opens the live panel with Stop; success fills the ring
  and opens the report. Report cards follow the report's dominant language and
  direction (title, buttons and the single X at the end of the header), while
  dock/menu/Settings follow the UI direction. The dial, needle, arc and ticks
  never mirror. Technical values (URLs, paths, masked keys, JSON, logs) stay
  LTR and isolated. The report header has one localized X (32 × 32, 14–16 px
  icon) and Esc also closes; pending confirmation shows only **Confirm & run /
  Cancel** in the footer.
- **Read final report aloud (optional):** in Settings → Voice → Speech output,
  off by default. When enabled and the آوا/tiny-ava model is installed, the
  final successful report is spoken locally via `afplay`/`voice_worker.py
  speak`; Stop/Failed are silent.
- **Tasks: T0 first.** Local workflows and commands (`open appearance settings`,
  `dark mode`, `light mode`, `open privacy settings`, pane deep links, app
  open/focus) run locally with real verifiers before any provider or Keychain
  read. Failed verification shows the real error and never a success template.
  Unmatched input goes to the configured BYOK planner (or Ollama if enabled).

### Voice and TTS settings

Settings → **03 Voice** contains:

- **TinyASR kit** status and the language packs table with installed state,
  language coverage, size, and Install / Update / Remove per pack plus
  **Install missing language**.
- **Auto language detect**: the worker detects the spoken language from the
  installed packs on every recording, with no sticky language between
  utterances; a detected language without a pack returns a structured error
  with the install action. Real English → Persian → English re-detection is
  checked by `apps/alterc-desktop/scripts/asr_language_switch_smoke.sh` (see
  `bench/tinyasr-bench.md`).
- A separate **Speech output** section with **Read final report aloud** (default
  off), voice/model selection, Install/Remove and status.
- An optional **Remove legacy speech models** button that deletes old model
  directories only when clicked. Legacy engines and model files are no longer
  part of the app.

TinyASR models are Apache-2.0; the app bundles no weights. Downloads go to
`~/Library/Application Support/AlterC/models/tinyasr` only after Install and
verify the pinned revision and SHA-256 in
`crates/core/src/tinyasr_manifest.json`. The model files are not in the repo or
the `.app`.

### Settings

Opened from the mark menu (single instance; launch happens before the dock is
hidden, focus is reused if already open, and a failed launch resets the open
flag). Window 880 × 620 (minimum 760 × 540): 216 px sidebar, content max 640 px
with 32 px padding. Eight sections in this order:

`01 General`, `02 Models`, `03 Voice`, `04 Recipes`, `05 Permissions`,
`06 Agents & MCP`, `07 History & logs`, `08 About`

Separators appear after 01, 04 and 06. Models labels the provider list
(labeled **مدل‌ها / النماذج / 模型** in other languages); Recipes labels the
workflow section (**دستورها / الوصفات / 配方**). Help texts and confirmation
copy use those real section names. About always sits last and links only to
existing destinations: Website, Release, Changelog, Licenses, Third-party
notices and Source.

- **Models:** Ollama is off by default and probes nothing while off; cloud
  providers use Keychain (`service = xyz.altermode.alterc`). Add key opens a
  separate 560 × 560 window. Keys never enter `config.json`.
- **Voice:** described above.
- **Recipes:** Workflow IR entries (built-in, user, learned, Docs Pack),
  validate with Test, toggle, confirm learned entries, remove user files,
  export/import redacted local JSON. The optional T1 Blink router installs
  only on request.
- **Permissions:** status dot + word + Grant/Relaunch buttons; refreshes when
  AlterC becomes active.
- **Agents & MCP:** off by default; copyable `mcpServers` snippet; stdio only.
- **History & logs:** `Save local history` and `Show request logs` (off by
  default); text is locale-aware with ICU plurals, while timers and step
  readouts stay Latin tabular; empty states are action-oriented.
- **About:** version 1.0.1, AGPL-3.0-or-later, no preview labels, links above.

### Accessibility and languages

EN/FA/AR/ZH, RTL/LTR, light/dark/system themes, Reduce Motion, keyboard
navigation, localized `aria-label` on icon buttons, 32 px minimum targets (peek
Stop 24 px per spec), non-color-only states, and 100/125/150/200% scale are part
of the QA matrix in `docs/design/STATES.md`. The four-language string catalog
and glossary in `apps/alterc-desktop/src/catalog.rs` keep Models, Recipes,
Agent, Planner and Provider terms consistent; a test fails when a key is missing
in any language.

### Deterministic commands (no model required)

`help`, `about`, `scan <app>` (default Finder), `open <url>`, `recipe list`,
`recipe <name>`, and `mode <keys|voice|recipe|agents>` run locally. Numeric
macOS volume requests in English, Persian, Arabic or Chinese (for example
`set volume to 60%` or `صدای مک رو ۶۰ کن`) run locally through
`native.set_volume`, read back the observed level, and never open Terminal. `help` and
`about` include the version, AGPL notice and source link; MCP exposes the same
license/source information.

## Privacy and limits

- Local-first: no telemetry, no upload, no auto-update endpoint. T0 works with
  no provider, Keychain or network. T2 uses the configured BYOK provider.
- API keys live only in macOS Keychain; config stores title, URL, model and a
  4-character hint.
- No model weights in the repo or app. Rocuronium (5.2 MB) is the only bundled
  weight for the sidecars; TinyASR, tiny-ava, the optional router and future
  voices download only after explicit Install with pinned revision/checksum.
- v1.0.1 targets macOS arm64. CI and the public release are ad-hoc signed and not notarized; Gatekeeper
  requires Open Anyway / right-click Open on first launch.
- Autonomous tasks perform real clicks and typing; keep Stop handy. Screen
  Recording and Accessibility must be granted to AlterC; some workflows also
  need Automation permission.

## License

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode.
Licensed under **AGPL-3.0-or-later**. There is no dual license, no open-core
edition and no commercial restriction in 1.0.x. Third-party materials keep
their own permissive licenses; see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)
and [`docs/LICENSING.md`](docs/LICENSING.md). Contributions use inbound =
outbound AGPL-3.0-or-later with DCO sign-off ([`CONTRIBUTING.md`](CONTRIBUTING.md)).
Security issues: [`SECURITY.md`](SECURITY.md).
