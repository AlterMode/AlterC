# AlterC 1.0.0

This is AlterC's first public release. The repository is made public and
first-party code and documentation are relicensed to **AGPL-3.0-or-later** — a
pure free-software license with no dual license, no open-core edition and no
commercial-use reservation. The previous interim restricted license does not
apply to 1.0.0. The license change was made because AlterC now ships an
Apache-2.0 on-device speech engine (TinyASR) and the project is opening its
development in public.

## Highlights

- **TinyASR-only voice.** Apple Speech, cloud transcription, Shenava Koochik,
  Whisper Small, Whisper Large v3 Turbo and Nemotron Farsi are removed from the
  code, UI and config. TinyASR (Apache-2.0, pinned upstream commit and Hugging
  Face revision) runs on device from a small kit (`tinylid`, `silero_vad`,
  `tinypar`) plus selected language packs. The app bundle contains no model
  weights; downloads happen only after an explicit Install action with
  SHA-256 verification and atomic staging.
- **Language selection.** Install and onboarding pick languages natively; the
  resolver chooses the fewest packs and proposes shared packs such as `en-fa`
  when they cover the chosen languages. Spoken language is detected by
  `tinylid` only across installed packs; a missing pack shows a clear message
  and an install action instead of auto-downloading or guessing.
- **Four-step onboarding and global shortcut.** Welcome, Voice language
  selection with live sizes and progress, shortcut capture (⌥C / ⌃⌥C chips,
  reserved-combination checks, keycode + modifiers storage) and Done. Resumes
  safely if closed mid-way, bypasses bench/test mode, and can be rerun from
  Settings → General.
- **UI/UX polish.** Reliable Settings open from the mark menu, one localized X
  in report headers with Esc support, corrected section names and copy,
  report cards that follow the report language/direction while the host follows
  UI direction, renamed `Capture text from screen…` menu item, new Settings
  order (`01 General`, `02 Models`, `03 Voice`, `04 Recipes`, `05 Permissions`,
  `06 Agents & MCP`, `07 History & logs`, `08 About`), keyed four-language
  string catalog and glossary, localized accessibility labels, and About links
  to real destinations.
- **Optional read-aloud.** Settings → Voice → Speech output has a separate
  **Read final report aloud** switch (off by default) and the optional
  آوا/tiny-ava voice. Only successful final reports are spoken. Candidate TTS
  options (system voices, Piper per-voice review, Kokoro, Supertonic
  OpenRAIL-M evaluation) are documented and not installed by default.
- **CI and release automation.** `.github/workflows/ci.yml` runs locked tests,
  fmt, audit, deny, license bundle, ad-hoc bundle build and a no-model-in-bundle
  check on an arm64 runner. `.github/workflows/release.yml` publishes the ZIP,
  DMG, `SHA256SUMS-1.0.0.txt`, the AGPL corresponding source archive
  (`AlterC-1.0.0-source.tar.gz`), third-party license bundle, CycloneDX SBOM and
  build-provenance attestations. Actions are pinned to commit SHAs with minimal
  permissions and Dependabot.
- **Licensing and community files.** Full AGPL-3.0-or-later `LICENSE`,
  `NOTICE`, SPDX headers in first-party sources, `CONTRIBUTING.md` (inbound =
  outbound AGPL + DCO), `SECURITY.md`, rewritten `docs/LICENSING.md`, updated
  third-party notices (TinyASR Apache-2.0, Silero VAD MIT, YODAS v3 CC BY 3.0,
  tiny-ava, Rocuronium, Freya, Skia, fonts, optional router).

## Downloads

- `AlterC-1.0.0-macos-arm64.dmg`
- `AlterC-1.0.0-macos-arm64.zip`
- `SHA256SUMS-1.0.0.txt`
- `AlterC-1.0.0-source.tar.gz` — complete corresponding source from tag
  `v1.0.0` (AGPL-3.0-or-later requires source for the binary; the public
  repository at `https://github.com/AlterMode/alterc/tree/v1.0.0` is the same
  source).
- `third-party-license-texts.tar.gz`, `AlterC-1.0.0-sbom.cdx.json`
- Build provenance attestations: `release.yml` supports them and will attach
  them when a hosted macOS runner is available. The initial 2026-12-30 tag run
  was blocked by GitHub Actions degraded macOS capacity, so the ZIP/DMG
  currently attached were built locally ad-hoc from tag `af3a35b` with the
  same bundle script and match `SHA256SUMS-1.0.0.txt`; no attestation is
  attached to those two files yet.

## Signing and Gatekeeper

The CI build is **ad-hoc signed and not notarized**. Developer ID signing and
Apple notarization are deferred. On first launch Gatekeeper may block the app;
open System Settings → Privacy & Security and choose **Open Anyway**, or
right-click `AlterC.app` and choose **Open**. The local `AlterC Local Signing`
certificate is only for a developer's own Mac and is not distributed.

## Validation (2026-12-30)

- Unit/integration tests: 198 passed, 2 ignored (61 core + 91 desktop with
  router/Carbon manual benchmarks ignored + 3 MCP + 12 llm + 31 TinyASR);
  `cargo fmt --all -- --check`, `cargo-audit 0.23.0`, `cargo-deny 0.22.3`
  (advisories, bans, licenses, sources) and the third-party license bundle
  (576/576 registry crates, 1065 files, 0 gaps) pass.
- GitHub Actions CI passed on an arm64 macOS runner (workflows now target
  `macos-26` and assert `uname -m == arm64`; the initial dry-run ran on
  `macos-15`); the release workflow dry-run (tag/version check, locked tests,
  fmt, audit, deny, license bundle, ad-hoc bundle, no-model-archive check,
  source archive, SBOM, checksums and dry-run artifact upload) passed in
  3m16s. When a hosted runner is available, real tag runs additionally attest
  the ZIP/DMG and publish the six assets.
- Final tag publishing hit GitHub Actions degraded performance on 2026-12-30:
  the tag-triggered `release.yml` could not acquire a hosted macOS arm64
  runner before the 15-minute acquisition timeout. The six release assets were
  therefore built locally ad-hoc from the same tag `af3a35b` with the same
  bundle script, checksum-verified against `SHA256SUMS-1.0.0.txt`, and uploaded
  to release `v1.0.0`; re-running `release.yml` when runner capacity is
  available will refresh the assets with CI build provenance.
- Bundle smoke: `dist/AlterC.app` mark menu → Settings opened successfully
  (`menu_settings_smoke.sh`); the bundle has no `.tzf/.tpar/.bin.gz/.onnx.gz`
  under `Contents/Resources`; local sizes are 43 MB `.app`, 20 MB ZIP,
  21 MB DMG (CI ad-hoc builds may differ slightly).
- Docs Pack bench on the 1.0.0 local release bundle: 253/253 verified, 0 failed,
  0 skipped in 482,655 ms with temporary `ALTERC_DATA_DIR`
  (`bench/docs-pack-bench.md`).
- TinyASR worker on M1 8 GB with the `say` sample: release bundle
  `{ok:true,language:"en",text:"Open the appearance Settings, please."}`,
  worker latency 361–562 ms, warm wall 0.53–0.57 s, peak RSS 79–88 MiB; one-line
  `missing_kit` error on a missing models dir (`bench/tinyasr-bench.md`).

## Known limitations and manual checks

- macOS Apple silicon only in 1.0.0.
- A fresh GUI TCC reset/grant/relaunch persistence test on the installed public
  bundle was not automated; Keychain persistence and stable designated
  requirement were verified locally for v0.2.8
  (`bench/trust-persistence.md`).
- Real microphone `--levels`, real TinyASR samples for Persian/Arabic/Chinese
  in a TCC-granted bundle (English baseline is recorded in
  `bench/tinyasr-bench.md`), Pinyin IME, CJK line-height and
  100/125/150/200% display checks remain manual items.
- Docs Pack is at 243 workflows (120 inventory + 123 UI tasks / 133 UI actions;
  v0.2.8 release-bundle bench 253/253 verified). Optional T1 router comparison
  with e5/Granite remains open; T0 is unaffected.
- Website, Docs & Wiki and site design work happen outside this repository
  after this release.
