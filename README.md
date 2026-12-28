# AlterC

[English](README.md) | [فارسی](README.fa.md) | [简体中文](README.zh-CN.md)

**AlterC** is the first product from [AlterMode](https://altermode.xyz): a local-first desktop command layer driven by keyboard, voice, and recipes, with an optional MCP server for agent harnesses. The studio site is [altermode.xyz](https://altermode.xyz); its source lives in the private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz), and this repository is the source of truth for the app and the macOS sidecars it grew out of.

AlterC is in private preview. macOS comes first; Windows and Linux follow the same native-first approach.

## What is in this repository today

| Part | State |
|---|---|
| `apps/alterc-desktop` | Initial macOS app (v0.1.0, Freya 0.5.4): four-mode console, command bar, built-in recipes, `scan` / `open` actions, and a macOS `.app` bundler |
| `crates/core` | Platform-independent command parsing, modes, and recipes, with tests |
| `scripts/` — `ui-scan`, `ui-act`, `ui-ax`, `ui-app` | Working macOS sidecars (v1.2.0): Apple Vision OCR, the 5.2 MB Core ML control detector, scripted input, native accessibility, and app lifecycle |
| `docs/MODELS.md`, `docs/ROADMAP.md` | Speech/model shortlist and TinyASR license review; roadmap including the deferred TinyASR decision |
| `SKILL.md` | Agent Skill describing when and how to use the macOS sidecars |
| `bench/` | Repeatable scan and flow benchmarks for the macOS sidecars |
| Site source | Private repository [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz) |

The sidecars are the perception and input layer that AlterC is built on. The Rust workspace wraps them now; voice capture, real recipe playback, and the optional MCP server are still ahead (see `docs/ROADMAP.md`).

## Build the macOS app

This first build is a native Freya 0.5 shell for Apple silicon. It includes the four-mode console, command bar, built-in recipes, a fake-free local `open <url>`, and a `scan <app>` action that calls the `ui-scan` sidecar.

```bash
# one-time sidecar install (compiles ui-* into ~/.local/bin and the 5.2 MB detector)
./scripts/install.sh

cargo test -p alterc-core
cargo run -p alterc-desktop

# Release .app + zip under dist/
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

The bundle script builds `dist/AlterC.app` and `dist/AlterC-0.1.0-macos-arm64.zip`, embeds the four sidecars and the detector, generates `AppIcon.icns` from `apps/alterc-desktop/assets/icon.svg` (needs `magick`/ImageMagick together with macOS `sips` and `iconutil`), writes `Info.plist` (`xyz.altermode.alterc`), and ad-hoc signs the result. It is not Developer ID signed or notarized yet. If `ui-scan` gets a Screen Recording error inside the bundle, grant Screen Recording to AlterC in System Settings; until then the rest of the app still works. The build was measured at ~1m41s for the release compile on an M1 8 GB with the crate cache warm, and produces a 27 MB `.app` / 14 MB zip.

## Install the macOS sidecars

Requirements: Apple silicon, Xcode Command Line Tools (`xcode-select --install`), `curl`, Screen Recording permission for the terminal or agent host, and Accessibility permission for `ui-act` and `ui-ax` input.

```bash
git clone https://github.com/AlterMode/alterc.git alterc
cd alterc
./scripts/install.sh
```

The installer compiles `ui-scan`, `ui-act`, `ui-ax`, and `ui-app` into `~/.local/bin`. It downloads the Apache-2.0 [Rocuronium UI detector](https://huggingface.co/kageroumado/rocuronium-ui-detector) at commit `ea555c18`, verifies SHA-256 sums, compiles it for Core ML, and keeps `~/.local/share/local-eyes/model.mlmodelc` (5.2 MB). No launch agent, daemon, or background process is installed.

The `~/.local/share/local-eyes` data path and `LOCAL_EYES_*` environment variables are kept from the original sidecar release so existing installs upgrade in place. They are implementation names, not the product name.

## Use the sidecars

```bash
# one window, compact text output
ui-scan --app "Server Box"
ui-scan --window-id 251 --json

# restrict to a crop, or ask only for matching elements
ui-scan --app "Server Box" --crop 700,60,1348,1190 --json
ui-scan --window-id 251 --grep "save|add" --json --compact
```

`ui-scan` prints `control` boxes from the detector (with the OCR text inside each box) and standalone `text` lines, each with a clickable center in window pixels. `--json --compact` drops box and confidence fields and is the cheap format for an agent loop. Run `ui-scan --help` for every flag.

`ui-act` runs a whole flow in one shell call instead of one model turn per click:

```bash
ui-act --window-id 251 --steps '[
  {"click":[2026,52]},
  {"type":"home"},
  {"waitTitle":"Documents"},
  {"clickText":"Save"},
  {"waitText":"Saved","timeout":2}
]'
```

Steps are `click`, `type` (clipboard paste by default; `"mode":"unicode"` or `"paste":false` for synthetic key events), `fill`, `key`, `wait` in seconds, `waitTitle`, `clickText`, and `waitText`. `clickText` and `waitText` run an internal scan and return one short line per match. Add `"screen":true` for popup menus, which are separate windows. `ui-act` brings the target window forward and moves the pointer, so do not run it while someone is using the mouse.

Native accessibility is cheaper when the app exposes a real AX tree. `ui-ax` lists windows (including off-screen ones), dumps or clicks elements by role, name, value or regex, waits for state, and works for menu-bar apps. `ui-app` handles `launch --wait-ax`, `activate`, `status`, and `quit`. See `SKILL.md` for the full routing rules and command list.

Measured on an M1 8 GB reference machine with a 2048×1250 window: a warm `ui-scan` takes roughly 0.25–0.37 s after capture; a `--grep --compact` query returned 252 bytes for 2 matches in 0.51–0.83 s wall. The first warm-up after a cold boot can take ~27 s while macOS loads Vision language assets. `bench/scan-bench.py` and `bench/flow-bench.py` reproduce these numbers.

The sidecars use only system frameworks (Vision, CoreML, AppKit, CoreGraphics, Foundation). Nothing is uploaded, and no model weights are sent to a server.

## Site

The [altermode.xyz](https://altermode.xyz) source lives in its own private repository, [AlterMode/altermode.xyz](https://github.com/AlterMode/altermode.xyz). It moved out of this monorepo on 2026-12-28. It is plain HTML, CSS, and a small mode-selector script with no external fonts, analytics, or cookies; deployment notes, Cloudflare/DNS details, and the nginx origin live in that repository's README.

## Models

AlterC starts without a speech or language model download. The macOS sidecars bundle only the 5.2 MB Rocuronium detector. The shortlist for Persian speech, the TinyASR review, and the licensing rules for future model packs are in [`docs/MODELS.md`](docs/MODELS.md). The open decision about a user-selectable TinyASR install is tracked in [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Files

- `Cargo.toml`, `Cargo.lock` — Rust workspace.
- `apps/alterc-desktop/` — Freya 0.5 desktop app, icon, `src/sidecars.rs`, and `scripts/bundle_macos.sh`.
- `crates/core/` — command parsing, modes, recipes, and tests.
- `scripts/ui-scan.swift` — capture, Vision OCR, Core ML detector, merge, text/JSON output.
- `scripts/ui-act.swift` — click/type/key/wait/waitTitle runner plus `clickText`/`waitText` scanning.
- `scripts/ui-ax.swift` — native accessibility helper (`windows`, `dump`, `click`, `set`, `wait`), including off-screen windows.
- `scripts/ui-app.swift` — launch/quit/activate/status with real readiness waits.
- `scripts/install.sh` — pinned download, checksum verification, compilation of the four binaries.
- `bench/scan-bench.py`, `bench/flow-bench.py`, `bench/README.md` — repeatable timing, bytes, and rough token-estimate benchmarks.
- `docs/MODELS.md` — model due diligence; `docs/ROADMAP.md` — what is next.
- `SKILL.md` — agent-facing instructions and routing rules.
- `README.md`, `README.fa.md`, `README.zh-CN.md` — English, Persian, and Simplified Chinese docs.
- `THIRD_PARTY_NOTICES.md` — model source and licenses.
- Site source: `AlterMode/altermode.xyz` (private).

## Limits

- The detector labels every box as one class (`UIElement`); it does not know button versus field versus tab. OCR text is attached by geometry.
- Very small or dense controls can merge or drop. Raise `--min-conf` for fewer boxes or lower it for more.
- Native popup menus are separate windows; use `ui-scan` without `--window-id` or `clickText` with `"screen":true`.
- Menu-bar apps may have an off-screen main window; `ui-ax` still works, while pointer clicks do not. `ui-scan --app` falls back to the largest off-screen layer-0 window with a warning.
- Apple Vision padding and OCR accuracy differ from the ONNX/Tesseract path planned for Windows and Linux; do not assume identical results across platforms.

## License

First-party code and documentation are licensed under the **AlterC Restricted Commercial License 1.0 (ACRCL-1.0, see `LICENSE`)**, the renamed continuation of the original LERCL-1.0. It is a source-available license, not an OSI-approved open source license: non-commercial use, modification, and sharing are allowed with attribution, while commercial use is reserved to Morteza Bahmani (@mortezabahmani). A final license decision for the public release (for example FSL-1.1-MIT or MIT) is still open.

- Keep `LICENSE`, credit "Morteza Bahmani (@mortezabahmani)", and link to https://github.com/AlterMode/alterc in your README or documentation and in copied or modified source files (or a NOTICE/CREDITS file). State whether you changed files.
- Commercial use of the Software, in whole or in part, in any product, app, or service is reserved to Morteza Bahmani (@mortezabahmani) unless there is prior written permission and a separate commercial agreement.
- Suggested notice: `Based on AlterC by Morteza Bahmani (@mortezabahmani) — https://github.com/AlterMode/alterc — used under ACRCL-1.0; commercial use requires permission.`
- The Rocuronium detector weights are Apache-2.0 and are downloaded from Hugging Face by the installer; they are not committed here. Third-party materials remain under their own licenses. See `THIRD_PARTY_NOTICES.md`.
