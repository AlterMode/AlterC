# Developing AlterC

This file covers building, testing, packaging and releasing the app. For the contributor rules (DCO sign-off, license of new dependencies) see [`CONTRIBUTING.md`](CONTRIBUTING.md). Release signing and notarization steps live in [`docs/RELEASING.md`](docs/RELEASING.md); why permissions, Keychain and models survive upgrades is in [`docs/SIGNING_AND_UPDATES.md`](docs/SIGNING_AND_UPDATES.md); Homebrew tap install/update automation is in [`docs/HOMEBREW.md`](docs/HOMEBREW.md). End-user guides are in the [AlterC Wiki](https://github.com/AlterMode/alterc/wiki).

## Requirements

- Apple silicon Mac (arm64)
- Xcode Command Line Tools: `xcode-select --install`
- Rust stable
- ImageMagick (`magick`) for icon generation
- The macOS sidecar helpers, installed once with `./scripts/install.sh`

## Build, run and test

```bash
# one-time: build ui-scan/ui-act/ui-ax/ui-app into ~/.local/bin
# and download the 5.2 MB Core ML detector
./scripts/install.sh

cargo test --workspace
cargo test -p alterc-desktop --features gui-v2 --locked
cargo check -p alterc-gui --features macos-native --target aarch64-apple-darwin
cargo run -p alterc-desktop --bin alterc-desktop

cargo fmt --all -- --check
cargo audit
cargo deny check advisories bans licenses sources
```

Use a temporary `ALTERC_DATA_DIR` when testing app state so your real config and history stay untouched. GUI checks that need TCC permissions or downloaded speech packs are manual; see [`docs/CHECKLIST-v0.2.md`](docs/CHECKLIST-v0.2.md).

## Optional GUI v2 spike

`crates/gui` holds a backend-neutral observation/action contract, a deterministic `MockDesktop` for CI and an optional macOS adapter (`computer-use-rs = "=0.3.3"` behind the `macos-native` feature). The desktop app exposes the `observe` and `act` planner tools only when built with `--features gui-v2` (or `--features gui-v2-native` to include the macOS adapter); a default release build keeps the existing sidecar tools unchanged. Multimodal screenshots default off: `PrivacyConfig.share_screenshots` and `ProviderConfig.vision` are both `false`, and images are attached only when both are true and `include_screenshot=true`.

The contract, stale-reference rule, secure-field masking and known limits are in [`docs/GUI_BACKEND.md`](docs/GUI_BACKEND.md); the real-macOS smoke is `scripts/gui-smoke.sh` with results in [`bench/gui-smoke.md`](bench/gui-smoke.md).

## UI auditor

The visual auditor launches AlterC against isolated temporary HOME/data fixtures, captures every onboarding step and Settings section in EN/FA/AR/ZH and light/dark, scans each PNG with `ui-scan`, and checks margins, clipping, sidebar alignment and RTL/LTR geometry:

```bash
cargo build -p alterc-desktop
apps/alterc-desktop/scripts/ui_ux_audit.py \
  --binary target/debug/alterc-desktop \
  --mode full \
  --out /tmp/alterc-ui-audit
```

It writes `report.md` and a contact sheet to the output directory and never touches your real config or history. `--mode quick` covers EN/FA onboarding plus General, Models and History. The latest saved full pass is under [`docs/design/audits/`](docs/design/audits/).

## Package the app

```bash
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
```

`bundle_macos.sh` compiles `alterc-desktop` and `alterc-mcp`, compiles `alterc-system` with `swiftc`, copies the sidecars and the Rocuronium detector, generates `AppIcon.icns`, writes `Info.plist` (`xyz.altermode.alterc`) and creates `dist/AlterC-<version>-macos-arm64.{zip,dmg}`. Speech packages never enter the app bundle.

## Signing and Gatekeeper

Public builds are **not notarized**. From 1.0.3 the release workflow signs with a stable self-signed `AlterC Release Signing` identity stored in repository secrets, so future releases share the same designated requirement; when those secrets are absent the build falls back to ad-hoc. Gatekeeper still blocks the first launch: use System Settings → Privacy & Security → **Open Anyway**, or right-click `AlterC.app` → **Open**.

Upgrading from ad-hoc 1.0.0–1.0.2 builds to 1.0.3 changes the code requirement once. Config, history, recipes, downloaded models and Keychain items are preserved, but macOS may ask for one final permission grant and one Keychain **Allow** prompt. Developer ID signing and Apple notarization remain the fully trusted path and can be enabled later with `ALTERC_SIGN_IDENTITY` and `ALTERC_NOTARY_PROFILE` without changing the build. The local `AlterC Local Signing` certificate created by `apps/alterc-desktop/scripts/local_signing.sh` is for the build Mac only and is never used in CI or shipped in release assets. See [`docs/SIGNING_AND_UPDATES.md`](docs/SIGNING_AND_UPDATES.md).

## CI and release

- `.github/workflows/ci.yml` runs on pushes to `main`, pull requests and manual dispatch on a `macos-15` arm64 runner: version/toolchain checks, `cargo test --workspace --locked`, GUI v2 mock agent tests (`cargo test -p alterc-desktop --features gui-v2 --locked`), a compile check of `alterc-gui --features macos-native` for `aarch64-apple-darwin`, `cargo fmt --check`, `cargo audit`, `cargo deny check advisories bans licenses sources`, license bundle regeneration, an ad-hoc bundle build, a check that `Contents/Resources` contains no `.tzf.gz`/`.bin.gz`/`.onnx.gz`, and a smoke artifact.
- `.github/workflows/release.yml` runs on `v*` tags or manual dispatch. It verifies that the tag matches `Cargo.toml`/`Cargo.lock`, runs the same tests and compile check, builds and signs the bundle on a `macos-15` arm64 runner (stable release identity when secrets are configured, ad-hoc otherwise), and publishes the ZIP, DMG, `SHA256SUMS-<version>.txt`, `AlterC-<version>-source.tar.gz`, the third-party license bundle, a CycloneDX SBOM and build-provenance attestations when a runner is available. Actions are pinned to commit SHAs and the workflow uses minimal permissions.

## Repository layout

| Path | Contents |
|---|---|
| `apps/alterc-desktop/` | macOS app on Freya 0.5.4 (`src/main.rs`, `host.rs`, `mark.rs`, `motion.rs`, `settings.rs`, `agent.rs`, `sidecars.rs`, `voice_models.rs`, `palette.rs`, `icons.rs`, `config_store.rs`), Swift helper `swift/alterc_system.swift`, stdio MCP server `src/bin/alterc-mcp.rs`, app assets, bundle/release/audit scripts under `scripts/` |
| `crates/core/` | Config and onboarding state, modes, command parsing, recipes, text direction, Workflow IR, deterministic runner, policy/outcomes, learned-recipe compiler, Docs Pack, TinyASR manifest and resolver |
| `crates/gui/` | Feature-gated GUI v2 spike: snapshot/action contract, `MockDesktop` backend, optional macOS adapter behind `macos-native` (`docs/GUI_BACKEND.md`) |
| `crates/llm/` | Streaming and non-streaming OpenAI-compatible Chat Completions and Anthropic Messages clients, tool calling, Ollama model listing, optional token usage/TTFT metrics, multimodal tool results |
| `scripts/` | macOS sidecars (`ui-scan`, `ui-act`, `ui-ax`, `ui-app`), `install.sh`, `gui-smoke.sh`, and the TTS-only `voice_worker.py` with pinned downloads and `uv` dependencies |
| `vendor/tinyasr/` | TinyASR 0.1.0 (Apache-2.0), pinned to upstream commit `c2e03f26`; on-device speech recognition |
| `docs/` | Design source of truth (`docs/design/`), release history, roadmap, checklist, model notes, GUI backend and signing/update notes, licensing and third-party license texts |
| `bench/` | Benchmarks, GUI smoke evidence and timing reports |
| `.github/workflows/` | CI and release automation |
| `SKILL.md` | Agent skill for choosing and driving the macOS sidecars |

User-facing setup and usage guides are not stored here; they live in the [wiki](https://github.com/AlterMode/alterc/wiki) so the README stays a short landing page.

## License

First-party code and documentation are licensed under `AGPL-3.0-or-later` (see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)). Third-party materials keep their own licenses; see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Every binary release ships with the corresponding source archive from the same tag.
