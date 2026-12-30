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
- Build provenance attestations for the ZIP and DMG (verify with
  `gh attestation verify <asset> --repo AlterMode/alterc`).

## Signing and Gatekeeper

The CI build is **ad-hoc signed and not notarized**. Developer ID signing and
Apple notarization are deferred. On first launch Gatekeeper may block the app;
open System Settings → Privacy & Security and choose **Open Anyway**, or
right-click `AlterC.app` and choose **Open**. The local `AlterC Local Signing`
certificate is only for a developer's own Mac and is not distributed.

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
