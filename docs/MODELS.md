# Speech and model notes

Last updated: 2026-12-30 for AlterC 1.0.0. License facts are a working note, not
legal advice; see [`LICENSING.md`](LICENSING.md) for the AGPL compatibility
table and distribution obligations.

## Speech recognition: TinyASR only

AlterC 1.0.0 removed Apple Speech, cloud transcription, Shenava Koochik,
Whisper Small, Whisper Large v3 Turbo and Nemotron Farsi from the app, UI and
config. The only speech-to-text engine is TinyASR.

- Code: `vendor/tinyasr` (Apache-2.0, pinned commit
  `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`; upstream changed the license
  label to Apache-2.0 in
  `ded454fb883c967cbb970a866170ada4b7f85fc9`).
- Models: https://huggingface.co/TelegramMessenger/TinyASR, pinned revision
  `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`, license Apache-2.0.
- Manifest and resolver: `crates/core/src/tinyasr_manifest.json` and
  `crates/core/src/tinyasr.rs`. Each pack entry records path, size, SHA-256 and
  the languages it covers.
- Kit (`tinylid.bin.gz` 3.9 MB, `silero_vad.onnx.gz` 1.9 MB,
  `tinypar.tpar.gz` 0.7 MB; 6.5 MB total) is always installed with the selected
  language packs.
- Packs are ~30–39 MB each. Persian `fa.tzf.gz` is 35.8 MB, `en-fa.tzf.gz` is
  30.1 MB, Arabic `ar.tzf.gz` is 31.3 MB, Chinese `zh.tzf.gz` is 37.2 MB. A
  shared pack such as `en-fa` is selected when both languages are requested.
- TinyASR does not guess a language during recognition: each call takes the
  installed language set. `tinylid` (after Silero VAD) picks the spoken language
  from the languages the user installed on every recording, with no sticky
  language between utterances. If the detected language has no pack, the worker
  returns a structured `unsupported_language` error and the UI shows a clear
  message with an **Install TinyASR from Settings → Voice** action; it never
  downloads or guesses automatically.
- Consecutive recordings can switch language: speaking Persian and then English
  a few minutes later re-runs detection on the second WAV. Verified on this M1
  with the `en-fa` pack and the release worker: `say` English sample →
  `language=en`, آوا/tiny-ava Persian sample resampled to 16 kHz →
  `language=fa`, English again → `language=en` (274 / 294 / 221 ms worker
  latency). The reproducible check is
  `apps/alterc-desktop/scripts/asr_language_switch_smoke.sh`; results are in
  `bench/tinyasr-bench.md`.
- Weights are never inside `AlterC.app` or this repository. The Install action
  downloads from
  `https://huggingface.co/TelegramMessenger/TinyASR/resolve/<revision>/models/<file>`,
  verifies SHA-256 against the manifest, stages into `models/tinyasr.installing`,
  then swaps atomically to `models/tinyasr` with a `.installed` marker. Cancel
  removes `.part` staging files.

Baseline measurements on this M1/8 GB machine are kept in
`bench/tinyasr-bench.md` (cold load, recognition latency, peak RSS, download
size). The worker prints one compact JSON object on stdout
(`{ok, language, text, latency_ms}` or a structured error) and keeps logs on
stderr.

## Text-to-speech: separate from ASR

The TTS catalog is independent from speech recognition. Settings → Voice →
Speech output has an optional **Read final report aloud** switch (default off)
and a voice/model row with Install / Remove / status. Only a successful final
report (`Finished`) is spoken; Stop and Failed stay silent, and no partial plan
or tool log is read.

### Shipped optional voice: آوا / tiny-ava v2

- Author: Mehdi Allahyari (mallahyari / mehdi-hf); voices Parisa, Mana/Voa,
  Maya; Persian + English; ~49 MB ONNX + G2P + lexicon.
- License: code/assets Apache-2.0; weights CC BY 4.0 (attribution written to
  the installed directory and shown in Settings/docs). Compatible with
  AGPL-3.0-or-later.
- Catalog: `crates/core/src/tts_manifest.json` (also embedded through
  `crates/core/src/tts.rs`) pins the code commit, weights revision, exact
  `uv` dependencies (`onnxruntime==1.32.0`, `numpy==2.6.0`) and SHA-256 for all
  six files. Downloaded only after Install by `scripts/voice_worker.py`
  (TTS-only worker), verified before install. The installed directory is
  `~/Library/Application Support/AlterC/models/tiny-ava`.

### Candidate evaluation (not installed by 1.0.0)

| Candidate | License | Size | Persian? | Assessment |
|---|---|---|---|---|
| macOS `say` / `AVSpeechSynthesizer` | System, zero download | 0 | No Persian voice on the reference Mac (English/Arabic/Chinese available) | Fast fallback for en/ar/zh if later exposed; no bundling or network |
| Piper (`piper-tts`) | Runtime MIT; **each voice checked separately** (e.g. `piper-fa_IR-amir-medium`, `piper-fa_IR-gyro-medium`, ~63 MB ONNX each) | ~63 MB per voice | Yes for several community voices | Compatible if the chosen voice card allows redistribution/use; evaluate voice quality offline and pin revision/SHA-256 before adding |
| Kokoro-82M | Apache-2.0 | ~310 MB | No | Clean license but no Persian voice; too heavy for a default; future evaluation |
| Supertonic-2/3 | Code MIT, weights **OpenRAIL-M** | ~100–400 MB | No | OpenRAIL-M field-of-use restrictions do not fit an AGPL default; do not install automatically; evaluation only |

No heavy model is installed without an explicit license check, checksum,
revision pin and benchmark. The catalog structure keeps future voices as
separate manifest entries.

## Other optional models

- **T1 recipe router** (Settings → Recipes): Blink multilingual 64M int8
  (`model2vec-rs 0.6.1` local-only), MIT, downloaded only after explicit Install
  with revision/size/SHA-256 checks; T0 never needs it. Install runs in the
  background across Settings section changes with live MB/% progress, a
  Verifying state, inline errors and a **Cancel download** action that aborts
  the request and cleans staging. Test on each recipe validates its Workflow IR
  inline under the row.
- **Rocuronium UI detector**: 5.2 MB Core ML model installed by
  `scripts/install.sh` from pinned Hugging Face commit, Apache-2.0. This is the
  only model file that may appear in the bundle.

## Evaluation checklist for any new model

1. Read the actual `LICENSE` and model card (weights vs code separately) and
   check AGPL compatibility.
2. Measure download size, peak RAM, cold/warm latency on this M1 8 GB machine.
3. Test real command phrases in Persian, Arabic, Chinese and English.
4. Confirm offline operation after download and no telemetry.
5. Pin exact revision/commit/checksum before release and keep weights out of
   git and the app bundle.
6. Document the license, attribution and removal path.
