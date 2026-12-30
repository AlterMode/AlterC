# AlterC v0.2 checklist

Historical checklist for the 0.2.x preview line. Current release status is in
`docs/ROADMAP.md` and `docs/RELEASE-v1.0.0.md`; checks that still apply to the
public 1.0.0 build are listed at the end.

## 1.0.0 additions

- [x] AGPL-3.0-or-later license conversion: LICENSE/NOTICE/SPDX, Cargo metadata,
  deny.toml, README×3, About×4, THIRD_PARTY_NOTICES, docs/LICENSING,
  CONTRIBUTING/SECURITY, license bundle regeneration
- [x] TinyASR catalog manifest (revision/sha256/kit/packs) and minimum-pack
  resolver with tests; vendored Apache-2.0 crate pinned; baseline measured
- [x] TinyASR-only Rust worker (WAV → VAD → tinylid → language → text), JSON
  result/structured errors, no downloads without explicit Install
- [x] Removal of Apple Speech, cloud transcription, Shenava, Whisper, Nemotron
  from code/UI/config; config migration keeps other fields
- [x] Settings → Voice kit/pack management, Install missing language, legacy
  cleanup button; separate Speech output with Read final report aloud (off by
  default) and tiny-ava optional install
- [x] UI/UX P0/P1: Settings menu-open fix + smoke test, single X in report
  header, copy/localization fixes, About, single-language placeholder, section
  order 01–08 with separators after 01/04/06, report-language direction,
  Capture text from screen menu, keyed string catalog/glossary, a11y QA,
  design docs synced
- [x] Four-step onboarding + global shortcut (keycode + modifiers, conflict
  validation, Settings edit/clear, resume, bench bypass)
- [x] GitHub Actions CI/release workflows, Dependabot, badges, SECURITY,
  CONTRIBUTING, public hygiene audit, release assets with AGPL source archive
- [x] Unit/integration tests: 198 passing / 2 ignored (61 core + 91 desktop +
  3 MCP + 12 llm + 31 tinyasr) including manifest/resolver, config migration,
  onboarding/downloader/checksum, hotkey formatting/conflicts/persistence,
  Carbon register (ignored manual), TTS toggle, i18n keys/glossary/geometry/
  RTL/motion and release hygiene grep
- [ ] Manual-only: TCC reset/grant/relaunch on installed bundle; real mic
  `--levels`; real TinyASR speech samples for fa/en/ar/zh on a TCC-granted
  bundle; Pinyin IME; CJK 7-line height; 100/125/150/200% displays; real
  Ollama; real-provider Stop/Failed report; Developer ID signing/notarization
  (deferred by user decision)

## v0.2.7 additions
- [x] Living-dial host: dock (420/560), 7-line composer with internal scroll,
  4200 ms prompt rotation, mark menu, chip/notice rows, RTL layout mirroring
  without mirroring the dial
- [x] Recording/transcribing: `alterc-system --levels`, Rust 60 ms smoothing,
  five bars + VU needle, timer, cancel, honest static fallback, Transcribing
  orbit, transcript only fills composer
- [x] Flight and puck: 180 ms collapse + 320 ms spring, saved `mini.position` /
  corner fallback, 48 px puck with 18 real ticks, orbit before first Step,
  needle move per step, drag-to-save
- [x] Peek/live panel/report: hover/hold dwell, peek meta layers, live Stop/close,
  success ring fill + pulse + 45° snap, report auto-open without focus,
  Stopped/Failed states, final peek and click-to-reopen
- [x] Settings redesign: 880×620, 216 px numbered sidebar with separators,
  light/dark tokens, 32 px controls, flat rows, 64 px About mark, Add key tokens
- [x] Reduce Motion, real NSScreen work area, platform-neutral layout helpers,
  one ticker that stops when idle
- [x] Docs (`docs/design/`), nine screenshots, geometry/motion/mark tests;
  local release bundle 0.2.7
- [ ] Settings section row heights to 52 px everywhere and 140 ms switch travel
  (unchanged in 1.0.0; design deviation logged in STATES.md)
- [ ] Developer ID signing + notarization (deferred)

## v0.2.6 additions
- [x] Request/step logs in Settings → History & logs behind Show request logs
  (default off); floating panel final report only; Failed shows real error
- [x] Fixed old-config deserialize regression (missing `privacy.show_logs`);
  regression test
- [x] Settings RTL layout rebuilt; scroll resets on section change
- [x] Ollama opt-in default off; no probe while off
- [x] Legacy speech models (removed in 1.0.0), streaming SSE + JSON fallback,
  permission preflight, window-id reuse, scan cache, parallel read tools
- [x] Signing identity detection + optional notarization in bundle script;
  DMG + GitHub release v0.2.6

## v0.2.5 / v0.2.4 / v0.2.3 / v0.2.2 / foundation (preview history)
- [x] Placeholder timer, retries/backoff, Failed report, MAX_STEPS 18,
  open_settings/set_appearance, ink dock, Persian caret fix, TCC APIs,
  physical-key shortcuts, sidecars, settings, providers/keychain, mini puck,
  MCP stdio server, first app bundle; details in the dated `docs/ROADMAP.md`
  summary and `docs/RELEASE-v0.2.7.md`.

## Still needed on hardware / manual

- [ ] Real microphone recording with `--levels` on a TCC-granted build
- [ ] Real TinyASR recognition for installed fa/en/ar/zh samples in the release
  bundle (English `say` sample baseline recorded in `bench/tinyasr-bench.md`)
- [ ] Real آوا/tiny-ava read-aloud on a successful final report
- [ ] Pinyin IME composition and Enter/Backspace/Esc ownership in the bundle
- [ ] CJK 7-line height (236 px) and 100/125/150/200% scale on real displays
- [ ] Real-provider Stop/Failed report check and real provider task
- [ ] Real Ollama server run (mock endpoints only in tests)
- [ ] Developer ID signing + notarization end to end (no identity on this Mac)
