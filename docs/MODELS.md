# Speech and model notes

Checked 2026-12-29. This page records what AlterC downloads or uses from macOS, and which permissively licensed models fit Persian plus the other UI languages (Arabic, Chinese, English). License facts are a working note, not legal advice; re-check upstream `LICENSE` files before a release. License options are in [`LICENSING.md`](LICENSING.md).

## What ships without a download

AlterC works with zero speech models installed. Keyboard commands and recipes run locally. macOS perception uses Apple Vision, Accessibility, and Core ML. The 5.2 MB Rocuronium control detector is the only bundled weight file.

Speech and language models are optional. Nothing is fetched at first launch. Settings → Voice shows the size and license for each model and downloads only after **Install**; Remove deletes `~/Library/Application Support/AlterC/models/<id>`.

## Recommendation: multilingual and Persian speech

| Model | Size / runtime | Languages | License | Status in AlterC |
|---|---|---|---|---|
| **Whisper Large v3 Turbo** (`mlx-community/whisper-large-v3-turbo-q4`) | ~464 MB, MLX 4-bit (`mlx-whisper` via `uv`) | 99 languages incl. Persian, Arabic, Chinese, English | MIT (OpenAI Whisper large-v3-turbo; quantized MLX conversion) | **Downloadable in Settings → Voice.** Verified install, Persian and English transcription, and language auto-detect on 2026-12-29 (~5 s per short clip including `uv` startup). Recommended multilingual default. |
| **Shenava Koochik v1.0** (`Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx`) | ~460 MB ONNX + tokens, `sherpa-onnx` | Persian | Apache-2.0 | Downloadable; verified install and worker pipeline (v0.2.3). Good lightweight Persian-only choice. |
| **Whisper Small** (`mlx-community/whisper-small-mlx`) | ~481 MB, MLX | Multilingual | MIT | Downloadable; install allow-list fixed in v0.2.6 to include `weights.npz` (earlier allow-list skipped the actual weights). Lower accuracy than Large v3 Turbo for the same size; keep as fallback. |
| **Nemotron Farsi ASR** (`mehdi-hf/nemotron-asr-streaming-farsi`) | ~2.5 GB, `transformers` + `torch` | Persian | Training repo Apache-2.0; HF card `other` because NVIDIA base weights carry their own terms | Downloadable high-accuracy Persian option; read NVIDIA terms before redistributing. Not downloaded in tests. |
| **Qwen3-ASR 0.6B** (`Qwen/Qwen3-ASR-0.6B`, MLX 4-bit `mlx-community/Qwen3-ASR-0.6B-4bit`) | ~708 MB 4-bit MLX; `mlx-audio` runtime | 30 languages + 22 Chinese dialects incl. Persian, Arabic, Chinese, English | Apache-2.0 | **Not wired in yet.** Strong alternative to evaluate next: clean Apache-2.0, newer and multilingual, but larger than Whisper Turbo and needs the heavier `mlx-audio` runtime. |

Why this settles the multilingual gap without TinyASR: Whisper Large v3 Turbo is MIT, ~464 MB (same size class as the Persian-only Shenava download), handles Persian/Arabic/Chinese/English, and runs on Apple silicon through MLX. It is larger than TinyASR's ~34 MB per-language INT4 pack and not comparable in RAM, but it is the closest permissively licensed model with broad language coverage that we can ship as an optional download today. Qwen3-ASR 0.6B is the next candidate if we want Apache-2.0 and stronger multilingual accuracy at ~708 MB.

## Text-to-speech

**آوا / tiny-ava v2** (ONNX + Persian G2P + English lexicon ~49 MB; code/assets Apache-2.0, weights CC BY 4.0; Parisa/Mana/Maya) is in Settings → Voice → SPEECH OUTPUT. `scripts/voice_worker.py speak` ports the repo's `demo/worker.js` to ONNX Runtime + numpy and writes a local WAV; Use/ON reads completed reports through `afplay` (Parisa for Persian, Maya for English). **persian-g2p-tiny** (8.4 MB ONNX, MIT) is downloaded inside the tiny-ava install. Avoid `Cilla Mini`, `Cilla Lite`, and `pocket-tts-farsi-v2` as defaults: CC BY-NC 4.0 does not fit a product that may be commercial.

## How Settings → Voice resolves Automatic

The spoken-language selector now offers Auto, فارسی, English, العربية, 中文. **Automatic** picks the best installed local model first, then falls back to Apple Speech only when no local model fits:

- Persian UI/locale: Shenava Koochik → Whisper Large v3 Turbo → Nemotron Farsi → Whisper Small.
- English: Whisper Large v3 Turbo → Whisper Small → Apple Speech (en-US) if no local model is installed.
- Arabic/Chinese: Whisper Large v3 Turbo → Whisper Small; Apple Speech is not used for these locales.
- Installing a model no longer silently changes the selected model; the installed row shows **Use**.

Apple Speech on the reference Mac reports en-US on-device support but no fa-IR. Previous versions treated `language=auto` as Apple English when en-US existed, even with Shenava installed; v0.2.6 fixes that ordering.

## Speech-model catalog (v0.2.4+)

`scripts/voice_worker.py` is embedded in the app and run through `uv run --no-project --python 3.12 --with ...`; weights land only after Install. The worker returns one JSON object on stdout. `whisper-large-v3-turbo` and `whisper-small` both use `mlx_whisper.transcribe` on the local model directory; `whisper-large-v3-turbo` accepts `fa`, `en`, `ar`, `zh`, or no language hint for auto-detect.

## Mehdi Allahyari's models

Suggested by the user and reviewed in [`LICENSING.md`](LICENSING.md): `nemotron-asr-streaming-farsi` (Persian), `tiny-ava`/آوا (TTS), `persian-g2p-tiny` (G2P), `zir-o-zebar` (optional Persian vowel aid, code MIT/fonts OFL), `ghalatyab` (spelling aid, code MIT/fonts OFL). None are bundled.

## TinyASR review (TelegramMessenger/TinyASR)

TinyASR is technically strong: Rust library + INT4 packs (~30–38 MiB per language, ~46 MB loaded RAM), streaming + full-context pass, 75 languages, punctuation/timestamps/VAD. Author-reported Persian results: 5.5 WER / 1.9 CER on FLEURS, 11.7 WER / 3.1 CER on Common Voice 17. Those numbers are not independently reproduced here.

**License: GPL-3.0-or-later** for the library, quantized packs, and float32 checkpoints. The author has declined closed-source exceptions.

### Verdict

Do **not** bundle or link TinyASR into AlterC while AlterC uses ACRCL-1.0 (or a planned FSL/BUSL/proprietary license). Running it in a separate process or an external user-installed runner is lower risk but still needs counsel review. The practical permissive path is the downloadable catalog above: **Whisper Large v3 Turbo (MIT, multilingual)** + **Shenava Koochik (Apache-2.0, Persian)** + optional Qwen3-ASR 0.6B (Apache-2.0) evaluation. If the final decision is to ship TinyASR, the combined app distribution must be GPL-3.0-or-later. See [`LICENSING.md`](LICENSING.md).

## Evaluation checklist for any new model

1. Read the actual `LICENSE` and model card (weights vs code separately).
2. Measure download size, peak RAM, cold/warm latency on this M1 8 GB machine.
3. Test real command phrases in Persian, Arabic, Chinese, and English, not only FLEURS.
4. Confirm it runs offline after download and does not phone home.
5. Pin the exact revision/commit and record checksums before a release.
6. Confirm redistribution terms or download from the original host only after the user asks.
