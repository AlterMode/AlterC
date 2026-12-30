# AlterC roadmap

Last updated: 2026-12-30 for AlterC 1.0.0. This is a working list, not a
promise of dates.

## 1.0.0 (first public release)

AlterC 1.0.0 is the first public release. The repository is public, first-party
code and documentation are licensed under `AGPL-3.0-or-later` (no dual license,
no open-core, no commercial restriction), and speech recognition is TinyASR-only
with no weights in the app bundle.

### Shipped in 1.0.0

- **License and release:** full AGPL-3.0-or-later `LICENSE`, `NOTICE`, SPDX
  headers, `CONTRIBUTING.md` (inbound = outbound + DCO), `SECURITY.md`,
  `docs/LICENSING.md`, release assets with corresponding source
  (`AlterC-1.0.0-source.tar.gz`), `SHA256SUMS-1.0.0.txt`, third-party license
  bundle, SBOM and build-provenance attestations.
- **TinyASR voice:** vendored Apache-2.0 crate from pinned commit `c2e03f26`,
  manifest with pinned Hugging Face revision and per-file SHA-256, kit
  (`tinylid`, `silero_vad`, `tinypar`) plus 38 language packs, resolver picking
  the fewest packs (shared `en-fa` preferred when both languages are selected),
  a Rust worker producing one-line JSON (`{ok, language, text, latency_ms}` or a
  structured error), atomic download → verify → install, and no model archives
  in `Contents/Resources`.
- **Removed legacy ASR:** Apple Speech, cloud transcription, Shenava Koochik,
  Whisper Small, Whisper Large v3 Turbo, Nemotron Farsi and the old ASR catalog
  are gone from code, UI, config and docs; config migration is
  backward-compatible and keeps all other fields. Settings → Voice shows the
  kit, installed languages, per-pack Install/Update/Remove, Install missing
  language, auto language detect and a separate TTS section. An optional
  Remove legacy speech models button cleans old directories only on click.
- **UI/UX:** Settings opens reliably from the menu (launch before hiding the
  dock, released flag on failure, focus when already open); single localized
  32 × 32 X in the report header with Esc; no footer Close outside pending
  confirmation; corrected section names/copy; About rewritten without preview
  labels and with real links; single-language placeholders; new Settings order
  (`01 General`, `02 Models`, `03 Voice`, `04 Recipes`, `05 Permissions`,
  `06 Agents & MCP`, `07 History & logs`, `08 About`) with separators after 01,
  04, 06; report card follows the report's dominant language/direction while
  the host follows UI direction; technical values stay LTR isolated; the dial
  never mirrors; mark menu item renamed `Capture text from screen…` with crop
  icon, surface-2 background, 1 px border, 36 px rows, separator and keyboard
  navigation; keyed four-language string catalog and glossary with a missing-key
  test; localized aria-labels, 32 px targets (24 px peek Stop), Reduce Motion,
  non-color-only states, 100/125/150/200% checks.
- **Onboarding and global shortcut:** four-step onboarding window
  (`onboarding.rs`, `config.onboarding`) with resumable atomic state, welcome,
  voice language selection (default interface language + English, live size,
  shared-pack suggestion, progress bar, Skip, Retry, Cancel cleanup), shortcut
  capture (⌥C and ⌃⌥C chips, ⌃⌥C lower-risk label, reserved-combination checks,
  keycode + modifiers storage) and Done. `Run welcome again` in Settings →
  General. Bench/test modes bypass onboarding. Global shortcut uses Carbon
  hotkey registration, summons/focuses the host with `InputEnvelope`
  `source=hotkey`, and is editable/clearable in Settings.
- **Optional TTS:** separate Speech output section with `Read final report
  aloud` (default off), آوا/tiny-ava install/remove via pinned TTS-only worker,
  only successful final reports are spoken; candidate evaluation (macOS
  voices, Piper per-voice review, Kokoro, Supertonic OpenRAIL-M) documented in
  `docs/MODELS.md`.
- **CI and release workflows:** arm64 CI with locked tests, fmt, audit, deny,
  license bundle, ad-hoc bundle build, no-model-archive check; release workflow
  for tags/manual dispatch with source archive, checksums, SBOM, attestations,
  pinned action SHAs, minimal permissions and Dependabot.
- **Bench evidence:** real-measured TinyASR baseline, mock/downloader tests,
  Docs Pack release-bundle bench, T2/learned replay/preopen benches from the
  v0.2.8 line rerun where applicable (see `bench/`).

### Still open / deferred

- Developer ID signing and Apple notarization are deferred; CI builds are
  ad-hoc and Gatekeeper requires Open Anyway/right-click Open on first run.
- Fresh GUI TCC reset/grant/relaunch persistence test on the installed public
  bundle was not automated; Keychain persistence and designated requirement
  were verified locally in v0.2.8 (`bench/trust-persistence.md`).
- Docs Pack coverage: 243 workflows (120 read-only inventory checks + 123
  UI-action tasks) verified in v0.2.8; pushing UI tasks toward 200 and adding
  non-deterministic Privacy/ExtensionKit anchors remains open.
- Optional T1 router comparison (`multilingual-e5-small`/Granite on the larger
  corpus) remains open; T0 is unaffected.
- Manual hardware/UI checks: real microphone `--levels` on a TCC-granted bundle,
  real Persian/Arabic/Chinese/English TinyASR speech samples, Pinyin IME,
  CJK 7-line height, 100/125/150/200% display scale, real Ollama, real-provider
  Stop/Failed check.
- Further TTS voices (system voices, Piper per-voice, Kokoro) need individual
  license/quality/benchmark review before catalog entries.
- Website, Docs & Wiki and site design work happen outside this repository
  after the v1.0.0 release.

## Earlier milestones (summary)

### v0.2.8 (2026-12-30, local-signed preview)
- Workflow runtime refactor: Workflow IR, deterministic runner, policy/outcomes,
  learned-recipe compiler, Docs Pack with 243 workflows, T0/T1 routing, ten
  built-in workflows.
- Settings → Recipes (then section 08): validate/toggle/edit/export/import,
  learned confirm/remove, optional Blink router.
- T2 stable tool subset, `workflow_ir` response, usage/TTFT metrics; real
  provider bench (`bench/t2-bench.md`), learned replay
  (`bench/learn-replay-bench.md`), speculative `open -g` (`bench/preopen-bench.md`).
- MCP sidecars through `InputEnvelope` → policy → runner; local signing trust
  and Keychain persistence; harness rows 566 crates, 0 gaps.
- Tests: 49 core + 61 desktop (1 ignored) + 3 MCP + 12 llm = 125 passing;
  release bundle Docs Pack 253/253 verified (`bench/docs-pack-bench.md`).

### v0.2.7 (2026-12-29, preview)
- Living-dial host: dock 420/560, 7-line composer, 4200 ms prompt timer, mark
  menu, recording VU (`--levels`), transcribing orbit, collapse/flight, puck
  with 18 real ticks, peek/live panel/report, drag-to-save position, Reduce
  Motion, NSScreen work area, light/dark Settings tokens.
- Documentation: `docs/design/{IDENTITY,TOKENS,STATES}.md`, screenshots.

### v0.2.6 (2026-12-29, preview)
- Report-only host; request/step logs in Settings → History & logs behind a
  toggle; failed reports show real errors; RTL Settings rebuild; opt-in Ollama;
  Speech catalog for the legacy engines (removed in 1.0.0); streaming planner
  with retries and preflight/cache/parallel tools; DMG + GitHub release.

### v0.2.5 (2026-12-28, preview)
- Placeholder timer instead of continuous repaint; retries/backoff, Failed
  event report, MAX_STEPS 18, open_settings/set_appearance tools, DMG release.

### v0.2.4 (2026-12-28, preview)
- Ink dock; Persian caret fix; tiny-ava TTS; verified worker install.

### v0.2.3 (2026-12-28, preview)
- Direct TCC APIs, Grant/Relaunch, physical-key Cmd/Ctrl mapping, legacy speech
  catalog, Ollama preset.

### v0.2.2 and earlier (2026-12-28, preview)
- Bundled Vazirmatn/Instrument Sans, RTL bidi, growing composer, Settings,
  mini puck, providers/keychain, sidecars, pointer pick, MCP stdio server,
  workspace crates, first app bundle.

## Cross-platform

- Windows: native WinRT OCR + UI Automation; bundle equivalent sidecars; build
  and sign on Windows.
- Linux: AT-SPI and X11/Wayland paths, OCR, small detector; package per distro.
- Share command/recipe/TinyASR manifest logic; verify OCR/UI per OS.

## Agents and MCP

- CLI entry point over the same core.
- Optional loopback HTTP MCP with session token/consent later; stdio stays.
- Per-tool allow-list configuration and richer state predicates.

## Release engineering

- Developer ID signing + notarization once credentials are provided (release
  workflow already supports `ALTERC_SIGN_IDENTITY`/`ALTERC_NOTARY_PROFILE`).
- Keep corresponding source, checksums, license bundle, SBOM and attestations
  on every release. Website repo remains separate.
