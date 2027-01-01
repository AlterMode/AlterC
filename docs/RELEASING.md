# Release checklist (first public release v1.0.0; current release v2.1.0)

This file documents the 1.0.0 first-release setup and remains the release
checklist. Current patch releases use their own notes file
(`docs/RELEASE-v<version>.md`) and the same commands with the new version.

The first public release, version 1.0.0, changed the license to
`AGPL-3.0-or-later`, makes the repository public, replaces all legacy speech
models with TinyASR-only voice, and adds first-run onboarding, a global
shortcut, optional read-aloud TTS, and GitHub Actions CI/release workflows.

## 1. Before building

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo deny check advisories bans licenses sources
cargo audit
```

The workspace version and crate lock must both read the release version (2.1.0 for the current release):

```bash
grep '^version' Cargo.toml
grep -A1 'name = "alterc-' Cargo.lock
```

`deny.toml` allows `AGPL-3.0-or-later` for the workspace and keeps the MIT
upstream exception for `model2vec-rs`. `vendor/tinyasr` is Apache-2.0 from the
pinned upstream commit recorded in `vendor/tinyasr/SOURCE.txt`.

## 2. License and notices

- `LICENSE`: full GNU AGPL v3.0 text with the AlterC notice at the top.
- `NOTICE`: copyright and license notice.
- `THIRD_PARTY_NOTICES.md`: TinyASR (Apache-2.0), Silero VAD (MIT), YODAS v3
  (CC BY 3.0), tiny-ava, Freya, Skia, fonts, optional router. Rocuronium/Core ML detector is no longer bundled; `scripts/install.sh` still downloads it only for legacy `ALTERC_LEGACY_UI=1` debugging and its license notice stays in `THIRD_PARTY_NOTICES.md`.
- `docs/LICENSING.md`: compatibility, distribution obligations and §13 notes.
- Regenerate the third-party license bundle after dependency changes:

```bash
python3 apps/alterc-desktop/scripts/collect_third_party_licenses.py
```

The script writes `docs/THIRD_PARTY_LICENSES.md`,
`docs/THIRD_PARTY_LICENSE_GAPS.md` and
`docs/third-party-license-texts.tar.gz` from `Cargo.lock`.

## 3. Build and sign

Local/self-signed identity (this Mac only):

```bash
apps/alterc-desktop/scripts/local_signing.sh
apps/alterc-desktop/scripts/bundle_macos.sh
```

`bundle_macos.sh` picks identities in this order: `ALTERC_SIGN_IDENTITY`,
`Developer ID Application`, `Apple Development`, the local
`AlterC Local Signing` identity, otherwise ad-hoc. In CI (no Apple secrets) the
build is ad-hoc: Gatekeeper requires right-click Open or allowing the app in
System Settings → Privacy & Security on first launch. Local signing is only for
the build Mac and must not be distributed. If `ALTERC_SIGN_IDENTITY` and
`ALTERC_NOTARY_PROFILE` are configured later, the same script performs
Developer ID signing and notarization/stapling.

```bash
ALTERC_SIGN_IDENTITY="Developer ID Application: Name (TEAMID)" \
  ALTERC_NOTARY_PROFILE=alterc-notary \
  apps/alterc-desktop/scripts/bundle_macos.sh
```

Neither model weights nor bare TCC helpers may be inside the app bundle:

```bash
find dist/AlterC.app/Contents/Resources -type f
find dist/AlterC.app/Contents/Resources -type f \( -name '*.tzf*' -o -name '*.bin.gz' -o -name '*.onnx.gz' -o -name '*.mlmodel*' -o -name '*.mlpackage' \)
du -sh dist/AlterC.app dist/AlterC-1.0.0-macos-arm64.zip dist/AlterC-1.0.0-macos-arm64.dmg
```

No model weights or sidecar helpers are expected in the bundle at all: the
release build uses the in-process `gui-v2-native` backend and the Rocuronium
detector is no longer copied. The only files under `Contents/Resources/` are
`AppIcon.icns` (and nothing under `bin/` or `models/`); speech packages and
TTS weights stay under `~/Library/Application Support/AlterC/models/` and are
downloaded only after explicit Install/onboarding confirmation. CI/release
checks reject `*.mlmodel*`, `*.mlpackage`, `*.onnx*`, `*.bin*`, `*.tzf*`,
`*.tpar`, `*.safetensors`, `*.gguf` and any file in `Contents/Resources/bin/`.
`ALTERC_RELEASE=1` makes `bundle_macos.sh` fail instead of producing an ad-hoc
signature; the release workflow sets it when signing secrets are configured.
The release workflow also checks that `cargo check -p alterc-desktop
--features gui-v2-native --target aarch64-apple-darwin` succeeds and builds the
bundle after `cargo test --workspace --locked` and the gui-v2 mock tests.

## 4. Tests that stay local

Docs Pack bench (needs Screen Recording/Accessibility and a desktop session):

```bash
cargo run -p alterc-desktop --bin alterc-desktop -- --bench-docs --run
```

The bench is isolated with `ALTERC_DATA_DIR` and writes a temp report. On
2026-12-30 v0.2.8 verified 253/253 workflows in 507,609 ms; the v1.0.0 local
release bundle verified 253/253 (243 Docs Pack + 8 Settings panes + 2
appearance toggles), 0 failed, 0 skipped in 482,655 ms (`bench/docs-pack-bench.md`).
The bundle smoke test `apps/alterc-desktop/scripts/menu_settings_smoke.sh`
passed on the v1.0.0 bundle (mark menu -> Settings window). For 2.1.0 the full
UI audit is saved at `docs/design/audits/2027-01-01-ui-ux-v2.1.md` (85 screens,
0 errors, 0 warnings);
the release bundle must still pass `check_release_hygiene.sh`, the UI audit and
the `gui-v2-native` compile check. See `docs/RELEASE-v2.1.0.md` for the test
counts and deferred items (real TCC Reminders/Chess checks and the unrun local
judge benchmark).

TinyASR baseline and release-bundle checks are recorded in
`bench/tinyasr-bench.md`. Tests never download real models in CI; the mock
downloader tests cover progress, checksum mismatch, retry, cancel and staging
cleanup. Onboarding is skipped automatically when `ALTERC_DATA_DIR` is set or
any `--bench*` mode is active.

## 5. GitHub Actions and release

Workflows live in `.github/workflows/ci.yml` and `.github/workflows/release.yml`.
They target the standard arm64 `macos-15` runner label and assert
`uname -m == arm64` before doing anything. Hosted macOS arm64 capacity is
shared and intermittent: failed runs in the Actions history before
2026-12-31 were primarily jobs that sat queued for the 15-minute hosted-runner
acquisition limit (the job status shows `cancelled`/`Not acquired by Runner`),
not test failures. Recent v2.0.0/v1.0.3 runs acquired runners in a few minutes; the
release workflow completed in 5m30s of job time plus queue wait. For a stuck
queue, wait for the 15-minute expiry or cancel, then use **Run workflow** with
`runner_label` set to `macos-15`, `macos-26`, or `xcode-27` (all standard arm64
labels; Intel labels are rejected). Do not classify runner-queue expiry as a
code/build bug before checking the job annotation.

All actions are pinned to commit SHAs, `permissions` are minimal, and PR runs
never receive secrets. CI skips documentation/screenshot-only changes
(`**.md`, `docs/**`, images) via `paths-ignore`, cancels superseded main-branch
runs through concurrency, checks `uname -m == arm64`, runs formatting, tests,
`gui-v2` mock tests, the macOS adapter compile check, audit/deny/hygiene and
license regeneration, builds the bundle in ad-hoc mode, checks that no model
archives are in `Resources`, and uploads a smoke artifact. Release workflow
runs on `v*` tags (first: `v1.0.0`) or manual dispatch with a tag input,
optional `runner_label`, and `dry_run=true` to build/upload workflow artifacts
without attestation or publishing. The job no longer sets a deployment
environment because the old empty `release` environment had no secrets or
protection rules; add a protected environment back when signing secrets or
approvals exist. The workflow verifies the tag matches
`Cargo.toml`/`Cargo.lock`, runs the checks (including `gui-v2` mock tests,
the macOS adapter compile check and release hygiene), builds the bundle, and
publishes:

- `AlterC-1.0.0-macos-arm64.zip`
- `AlterC-1.0.0-macos-arm64.dmg`
- `SHA256SUMS-1.0.0.txt`
- `AlterC-1.0.0-source.tar.gz` (corresponding source from the same tag)
- third-party license bundle (`third-party-license-texts.tar.gz`)
- SBOM (`AlterC-1.0.0-sbom.cdx.json` generated from `cargo metadata`)
- build provenance attestations for the ZIP/DMG when the repository is public

The release workflow also updates the public Homebrew tap
(`AlterMode/homebrew-alterc`, `Casks/alterc.rb`) from the verified DMG SHA-256
using the `HOMEBREW_TAP_TOKEN` secret; the tap's hourly Sync workflow reconciles
it if that step is skipped. See `docs/HOMEBREW.md` for tap layout, Homebrew 7
`brew trust` requirements and manual verification commands.

The source archive is required by AGPL-3.0-or-later: it contains the tagged
source, build scripts, vendored patches, `LICENSE`, `NOTICE` and
`THIRD_PARTY_NOTICES.md`; the release body also links
`https://github.com/AlterMode/alterc/tree/v1.0.0`.

Local fallback (`gh` authenticated):

```bash
RELEASE_NOTES="$(cat docs/RELEASE-v1.0.0.md)" apps/alterc-desktop/scripts/release_github.sh
```

`release_github.sh` uses `gh release create/upload` when the workflow is not
used, and also builds the tag's source tarball, copies the license bundle,
generates the CycloneDX SBOM and writes `SHA256SUMS-1.0.0.txt`.

Optional Developer ID secrets for the release workflow: `ALTERC_SIGN_IDENTITY`
(and optionally `ALTERC_NOTARY_PROFILE`), plus `ALTERC_SIGN_P12_BASE64`,
`ALTERC_SIGN_P12_PASSWORD` and `ALTERC_KEYCHAIN_PASSWORD` to import the
certificate into a temporary runner keychain. Without them the workflow builds
ad-hoc; local self-signed trust is never used in CI.

Since 1.0.3 the repo secrets hold the stable self-signed `AlterC Release
Signing` identity (same four variables) so consecutive GitHub releases share
one designated requirement for TCC and Keychain ACLs. This is a bridge until
an Apple Developer ID/notarization identity is configured in the same secrets;
see `docs/SIGNING_AND_UPDATES.md`. The release build prints and checks the
designated requirement (ad-hoc `cdhash` requirements are rejected when signing
secrets are present).

### Repository visibility

The GitHub repository was made public with release 1.0.0. Before flipping
visibility, run the hygiene audit:

```bash
git ls-files | grep -Ei '(^|/)(\.env|.*secret.*|.*\.p12|.*\.cer|.*\.key|selectors\.json|models/.*\.(tzf|bin|onnx))'
git log --all --stat -- '**/*.p12' '**/*.cer' '**/*.key' '**/.env*' '**/models/*.tzf*' '**/models/*.onnx*' '**/models/*.bin*'
git status --ignored --porcelain | head
```

`.gitignore` excludes `target/`, `dist/`, `.DS_Store`, `.env*`, credentials,
certificates, model weights and `*.part` staging files. No secret, key,
certificate or TinyASR weight is in the history at the v1.0.0 tag.

## 6. Post-release checks

- Release page has all assets with uploaded state; GitHub digests match local
  `shasum -a 256` files and `SHA256SUMS-1.0.0.txt`.
- `gh attestation verify AlterC-1.0.0-macos-arm64.zip --repo AlterMode/alterc`
  succeeds when attestations were issued.
- README/release notes/about links resolve on the public repository.
- `apps/alterc-desktop/scripts/check_release_hygiene.sh` passes.
