# Speech and model notes

This page records what AlterC should download, link, or use from the operating system, and why. It is a working note, not a commitment to ship any particular model. License and benchmark facts below were checked on 2026-12-28; re-check them before a release. Licensing options for Telegram's TinyASR versus these models are in [`LICENSING.md`](LICENSING.md).

## What ships without a download

AlterC works with zero models installed. Keyboard commands and recipes run locally. On macOS, perception uses Apple Vision, Accessibility, and Core ML; Windows uses WinRT OCR and UI Automation; Linux uses AT-SPI and Tesseract where available. The 5.2 MB Rocuronium control detector is the only bundled weight file today.

Speech and language models are optional. The app asks before downloading one, shows the size, and never fetches a model at first launch just to make a mode look complete.

## Shortlist for Persian speech

| Candidate | Size | License | Where it fits | Caveat |
|---|---|---|---|---|
| Shenava Koochik v1.0 sherpa-onnx | ~460 MB | Apache-2.0 | Default downloadable Persian model in Settings → Voice | Verified install + worker pipeline in v0.2.3 |
| Nemotron Farsi streaming (`mehdi-hf/nemotron-asr-streaming-farsi`) | ~2.5 GB | Repo Apache-2.0; HF card `other` | High-accuracy downloadable option | Base NVIDIA terms need review before redistributing weights |
| Whisper Small MLX | ~481 MB | MIT | Multilingual downloadable option | Verify MLX wheel/deps support on the user’s Python via uv |
| Shenava-Koochik v1.5 RNNT int8 | ~137 MB | Apache-2.0 | Future default light Persian ASR, if quality holds on our command vocabulary | Re-check the exact checkpoint and LICENSE in its repository |
| Shenava-Rizeh v1.6 int8 | ~70 MB | GPL-3.0 in v1.6 | Ultra-light mode only if GPL is acceptable | v1.0 and v1.5 were Apache-2.0; pin an Apache release or ask the authors |
| Nemotron Farsi int8 | ~670 MB | Hugging Face `other` / NVIDIA terms | High-accuracy opt-in pack | Larger than we want as a default; read the model agreement before redistribution |
| Taraneh models | varies | Apache for Q0.6B; check WBase/WLarge | Alternative Persian ASR | Verify each variant separately |
| Whisper tiny/base (English) | ~75–145 MB | MIT | English voice commands | Not the first choice for Persian |

For text-to-speech, **آوا / tiny-ava v2** (ONNX + G2P + lexicon ~49 MB, weights CC BY 4.0, code Apache-2.0) is now in the Voice catalog; **persian-g2p-tiny** (8.4 MB ONNX, MIT) is bundled inside the tiny-ava download as `g2p_encoder.onnx`/`g2p_decoder.onnx`. Avoid making `Cilla Mini`, `Cilla Lite`, or `pocket-tts-farsi-v2` defaults: they are CC BY-NC 4.0, which does not fit a product that may be commercial.

## Speech-model catalog (v0.2.4)

Settings → Voice lists speech-to-text models and manages download/install/remove itself; no ports or URLs are exposed. `scripts/voice_worker.py` is embedded in the app and run through `uv run --with ...`; weights land in `~/Library/Application Support/AlterC/models/<id>` only after the user presses Install. The same page covers Mehdi Allahyari's models (https://github.com/mallahyari) suggested for Persian + English; none of their weights are bundled.

| Model | Repo | Size / runtime | License | How AlterC uses it |
|---|---|---|---|---|
| **Nemotron Farsi ASR** (`mehdi-hf/nemotron-asr-streaming-farsi`) | [mallahyari/nemotron-asr-streaming-farsi](https://github.com/mallahyari/nemotron-asr-streaming-farsi) | 0.6B streaming Persian ASR, ~2.5 GB weights, `transformers` + `torch` runtime; install via Settings → Voice | Training repo Apache-2.0; HF model card lists `other` because the NVIDIA base carries its own terms — check before redistributing | Downloadable row in Settings → Voice; `voice_worker.py` runs it locally on the recorded WAV and returns JSON stdout (no server, no port) |
| **Shenava Koochik v1.0** (`Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx`) | HF `Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx` | ~460 MB ONNX + tokens, Persian, sherpa-onnx CTC | Apache-2.0 | Downloadable row in Settings → Voice (recommended Persian default); `voice_worker.py` uses `sherpa_onnx.OfflineRecognizer.from_nemo_ctc` plus optional Persian ITN |
| **Whisper Small** (`mlx-community/whisper-small-mlx`) | HF `mlx-community/whisper-small-mlx` | ~481 MB, multilingual (Persian + English), MLX runtime | MIT (Whisper weights/code; MLX port same terms) | Downloadable row in Settings → Voice; `voice_worker.py` uses `mlx_whisper.transcribe` on the local model directory |
| **آوا · tiny-ava v2** (`mehdi-hf/tiny-ava`) | [mallahyari/tiny-ava](https://github.com/mallahyari/tiny-ava) | ONNX model 36 MB + Persian G2P ONNX 8.4 MB + English lexicon 3.3 MB (~49 MB), 24 kHz, Persian + English, 4 voice IDs (Parisa, Mana, Maya) | Repo code/assets Apache-2.0; model weights CC BY 4.0 | Downloadable row in Settings → Voice → SPEECH OUTPUT. `scripts/voice_worker.py speak` ports the repo's `demo/worker.js` to ONNX Runtime (Python) and returns a local WAV; Use/ON makes completed reports play through `afplay` with Parisa for Persian and Maya for English. No server or port |
| **persian-g2p-tiny** | `mehdi-hf/persian-g2p-tiny` | 8.26M params, 8.4 MB ONNX int8 | MIT | Persian G2P companion for tiny-ava; not called directly by AlterC |
| **Zir o Zebar** | [mallahyari/zir-o-zebar](https://github.com/mallahyari/zir-o-zebar) | Two small neural nets + fonts; browser-only demo | Code MIT, fonts SIL OFL 1.1 | Roadmap: optional Persian vowel/diacritic reading aid |
| **Ghalatyab** | [mallahyari/ghalatyab](https://github.com/mallahyari/ghalatyab) | Rule fonts (no model download) that underline Persian spelling/half-space mistakes | Code MIT, fonts SIL OFL 1.1 | Roadmap: optional Persian writing aid; not bundled |

Why this is the preferred path over TinyASR: Shenava Koochik and the Nemotron training repo are Apache-2.0, Whisper is MIT, and AlterC stays model-free by default. These local models run only after Install in Settings → Voice; nothing is downloaded automatically and no audio leaves the machine. Verify the exact license files in each downloaded directory before redistribution.

## TinyASR review

[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) was checked because it looks unusually strong on paper. It is.

- **What it is:** a Rust library plus INT4 quantized ASR packs from the Telegram team (`dkaraush/tinyasr`). Created 2026-12-17, last modified 2026-12-23; 764 likes on Hugging Face at review time.
- **Size and speed:** roughly 30–38 MiB per language pack, around 46 MB loaded RAM, streaming plus a full-context second pass. The model card reports roughly 39× realtime on a Galaxy Z Fold7 and 120× realtime on an M5 Pro with four threads.
- **Persian result:** the 34.2 MiB Persian pack scores **5.5 WER / 1.9 CER on FLEURS** and **11.7 WER / 3.1 CER on Common Voice 17** in the author's benchmark table. The other columns are blank for Persian, so there is no third-party comparison in that table. Treat these as author-reported numbers, not our own measurements.
- **Features:** 75 languages, punctuation and capitalization, word timestamps, paragraph splitting, Silero VAD (MIT), a ~4 MB spoken language identifier (`tinylid`), a C API, and WebAssembly. Dependencies: none in `Cargo.toml`.
- **License:** **GPL-3.0-or-later**, for the library, the quantized packs in `models/`, and the float32 checkpoints. The model card says plainly that distributing an app with this library or these models means releasing the app's source code, commercial or not. The Rust crate metadata also says `GPL-3.0-or-later`.

### Verdict

TinyASR is a strong technical option, but **do not bundle it or link it into AlterC** while AlterC is distributed under a source-available or permissive license. A separate-process boundary does not make the licensing question go away, so that route also needs legal review first. See [`LICENSING.md`](LICENSING.md) for the license options table; the practical alternative in v0.2.3 is the downloadable speech-model catalog (Shenava Koochik, Whisper Small, Nemotron Farsi).

Keep it on the "revisit if" list:

1. the TinyASR authors relicense the code and weights, or publish a permissively licensed pack; or
2. AlterC itself moves to GPL-3.0-compatible licensing; or
3. a user-installed external runner becomes an explicit, clearly documented optional integration with counsel approval.

Until one of those happens, Shenava (Apache-2.0 release) is the practical Persian speech candidate, with Nemotron Farsi as the opt-in accuracy tier.

### Roadmap status (2026-12-28)

Whether to offer TinyASR as an optional, user-selected download inside the UI is deferred. It is tracked in [`ROADMAP.md`](ROADMAP.md) under "Open decision". Default installs still must not bundle or link it; any optional download/install UI needs the license analysis above and legal review first.

## Voice input in v0.2 (fact check)

On the reference macOS 27.3 machine, `alterc-system status` reports Apple Speech supports **en-US** with on-device recognition, but **does not list fa-IR** (supported locales include ar-SA but not Persian). v0.2.3 keeps Apple Speech for supported locales and shows a Speech-to-text model list in Settings → Voice: **Automatic** (Apple when supported, else the first installed local model), **Apple Speech**, **Cloud transcription** (OpenAI-compatible provider key from Models, default `whisper-1`, `POST /audio/transcriptions`), and downloadable local models (**Shenava Koochik**, **Whisper Small**, **Nemotron Farsi**) installed/removed in Settings. Auto mode never sends audio to a planner endpoint and never exposes a port/URL; local models are run as a one-shot `uv run voice_worker.py` subprocess on a recorded 16 kHz WAV.

## Evaluation checklist for any new model

Before adding a model to `models/catalog.json`:

1. Read the actual `LICENSE` and model card. Note whether the restriction is on weights, code, or both.
2. Measure download size, peak RAM, and cold/warm latency on the M1 8 GB reference machine.
3. Test the command phrases people actually say to AlterC, not only FLEURS sentences.
4. Check that it runs offline after download and does not phone home.
5. Record the exact revision/commit and SHA-256 in the catalog.
6. Confirm the license allows redistribution or that the app downloads from the original host after asking the user.
