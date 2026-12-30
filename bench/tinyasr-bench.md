# TinyASR baseline (M1, 8 GB)

Measured 2026-12-30 on this Apple silicon Mac (M1, 8 GB) with the vendored
Apache-2.0 crate at `vendor/tinyasr` (upstream commit
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`, TinyASR 0.1.0) and the pinned
Hugging Face revision `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`.

## Inputs

- Sample WAV: `say -v Samantha --file-format=WAVE --data-format=LEI16@16000 -o sample.wav "Open the appearance settings, please."`
  (75 KB, 2.33 s, PCM16 mono 16 kHz).
- Kit: `tinylid.bin.gz` 3,877,996 B, `silero_vad.onnx.gz` 1,936,861 B,
  `tinypar.tpar.gz` 714,826 B — 6,529,683 B total.
- Language pack: `en-fa.tzf.gz` 30,111,631 B (verified SHA-256
  `026ec5da…`). Download size kit + pack: 36,641,314 B (~34.9 MiB). Unpacked
  files on disk: `en-fa.tzf` 33 MB, `tinylid.bin` 4.2 MB,
  `silero_vad.onnx` 2.1 MB, `tinypar.tpar` 0.8 MB (~40 MB).
- All four downloaded files matched the SHA-256 values in
  `crates/core/src/tinyasr_manifest.json`.

## Recognition run

Pipeline: load `tinylid` + Silero VAD, detect language among `en`,`fa`
(Silero VAD filters non-speech), load `en-fa.tzf` + `silero_vad.onnx` +
`tinypar.tpar`, full-context transcription (`beam=4`), join words with
punctuation.

| Run | Wall | tinyasr load | detect | model load | recognize | Peak RSS | Result |
|---|---:|---:|---:|---:|---:|---:|---|
| 1 (first, cold OS cache) | 2.39 s | 46 ms | 66 ms | 168 ms | 71 ms | 88,326,144 B (~84.2 MiB) | `en`, confidence 0.738, `Open the appearance Settings, please.` |
| 2 (warm) | 0.31 s | 20 ms | 33 ms | 142 ms | 129 ms | 87,769,088 B (~83.7 MiB) | same text |
| 3 (warm) | 0.25 s | 22 ms | 36 ms | 139 ms | 74 ms | 87,867,392 B (~83.8 MiB) | same text |

Peak RSS is from `/usr/bin/time -l` for the whole standalone benchmark process
(including the Rust binary's own mappings). The release app worker adds the app
process overhead on top; the TinyASR model tensors themselves dominate the
delta.

Tooling note: the baseline binary lived in a temporary standalone crate with a
path dependency on `vendor/tinyasr` (release profile, no extra dependencies).
The same crate is compiled into `alterc-desktop` and exercised through the
`--tinyasr-worker <wav> --models-dir <dir>` JSON CLI and in-app worker
transcription path.

## Release bundle worker check (1.0.0 local build)

Same M1 8 GB Mac, `dist/AlterC.app/Contents/MacOS/AlterC --tinyasr-worker sample.wav --models-dir <temp tinyasr dir>`
(release profile, real TinyASR kit + `en-fa` pack, same `say` sample):

| Run | Wall | Worker `latency_ms` | Peak RSS | Result |
|---|---:|---:|---:|---|
| 1 (cold after bundle start) | 2.24 s | 361 | 92,536,832 B (~88.2 MiB) | `{"ok":true,"language":"en","text":"Open the appearance Settings, please."}` |
| 2 (warm) | 0.53 s | 523 | 84,967,424 B (~81.0 MiB) | same |
| 3 (warm) | 0.57 s | 562 | 83,263,488 B (~79.4 MiB) | same |

Missing-kit check on a nonexistent models dir returned one-line JSON
`{"ok":false,"code":"missing_kit","message":"TinyASR kit is not installed. Open Settings → Voice and install TinyASR.",...}`
with exit code 1. The local test bundle contained no `.tzf/.tpar/.bin.gz/.onnx.gz`
files under `Contents/Resources`.

## Speaker language switching check (2026-12-30)

Purpose: check that automatic language detection is re-run on each recording
when the same person speaks Persian and later switches to English, instead of
sticking to the first detected language.

Inputs (16 kHz mono PCM16 WAV):
- English: `say -v Samantha --file-format=WAVE --data-format=LEI16@16000 -o en.wav "Open the appearance settings, please."` (77 KB).
- Persian: آوا/tiny-ava `parisa` synthesized `"سلام، این یک آزمایش تشخیص خودکار زبان فارسی است"` (24 kHz), resampled with `afconvert -f WAVE -d LEI16@16000 -c 1` (135 KB).
- Models: real kit + `en-fa` pack in `~/Library/Application Support/AlterC/models/tinyasr` (no extra pack).

Command: `apps/alterc-desktop/scripts/asr_language_switch_smoke.sh target/release/alterc-desktop /tmp/en-test-samantha.wav /tmp/fa-test-tinyava-16k.wav "$HOME/Library/Application Support/AlterC/models/tinyasr"`

| Recording | Detected | Worker latency | Output |
|---|---|---:|---|
| 1. English | `en` | 274 ms | `Open the appearance Settings, please.` |
| 2. Persian (minutes later in real use; separate call here) | `fa` | 294 ms | `سلام، این یک آزمایش تشخیص خودکار زبان فارسی است.` |
| 3. English again | `en` | 221 ms | `Open the appearance Settings, please.` |

The worker builds `tinylid` and calls `detect()` inside each `transcribe_wav`
invocation, so there is no stored language between recordings. A separate
Majed Arabic sample returned `unsupported_language` (`language: ar`) with a
4,995 ms debug-build latency, confirming that an uncovered language is reported
instead of being forced into `en`/`fa`. Unit test
`tinyasr_worker::tests::consecutive_recordings_switch_language_without_sticky_state`
covers fa → en → fa with one `en-fa` pack and the fa-only + English case.
