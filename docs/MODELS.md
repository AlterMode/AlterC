# Speech and model notes

This page records what AlterC should download, link, or use from the operating system, and why. It is a working note, not a commitment to ship any particular model. License and benchmark facts below were checked on 2026-12-28; re-check them before a release.

## What ships without a download

AlterC works with zero models installed. Keyboard commands and recipes run locally. On macOS, perception uses Apple Vision, Accessibility, and Core ML; Windows uses WinRT OCR and UI Automation; Linux uses AT-SPI and Tesseract where available. The 5.2 MB Rocuronium control detector is the only bundled weight file today.

Speech and language models are optional. The app asks before downloading one, shows the size, and never fetches a model at first launch just to make a mode look complete.

## Shortlist for Persian speech

| Candidate | Size | License | Where it fits | Caveat |
|---|---|---|---|---|
| Shenava-Koochik v1.5 RNNT int8 | ~137 MB | Apache-2.0 | Default light Persian ASR, if quality holds on our command vocabulary | Re-check the exact checkpoint and LICENSE in its repository |
| Shenava-Rizeh v1.6 int8 | ~70 MB | GPL-3.0 in v1.6 | Ultra-light mode only if GPL is acceptable | v1.0 and v1.5 were Apache-2.0; pin an Apache release or ask the authors |
| Nemotron Farsi int8 | ~670 MB | Hugging Face `other` / NVIDIA terms | High-accuracy opt-in pack | Larger than we want as a default; read the model agreement before redistribution |
| Taraneh models | varies | Apache for Q0.6B; check WBase/WLarge | Alternative Persian ASR | Verify each variant separately |
| Whisper tiny/base (English) | ~75–145 MB | MIT | English voice commands | Not the first choice for Persian |

For text-to-speech and Persian G2P, the clean candidates are **tiny-ava v2** (34.4 MB ONNX, CC BY 4.0) and **persian-g2p-tiny** (8.4 MB ONNX, MIT). Avoid making `Cilla Mini`, `Cilla Lite`, or `pocket-tts-farsi-v2` defaults: they are CC BY-NC 4.0, which does not fit a product that may be commercial.

## TinyASR review

[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) was checked because it looks unusually strong on paper. It is.

- **What it is:** a Rust library plus INT4 quantized ASR packs from the Telegram team (`dkaraush/tinyasr`). Created 2026-12-17, last modified 2026-12-23; 764 likes on Hugging Face at review time.
- **Size and speed:** roughly 30–38 MiB per language pack, around 46 MB loaded RAM, streaming plus a full-context second pass. The model card reports roughly 39× realtime on a Galaxy Z Fold7 and 120× realtime on an M5 Pro with four threads.
- **Persian result:** the 34.2 MiB Persian pack scores **5.5 WER / 1.9 CER on FLEURS** and **11.7 WER / 3.1 CER on Common Voice 17** in the author's benchmark table. The other columns are blank for Persian, so there is no third-party comparison in that table. Treat these as author-reported numbers, not our own measurements.
- **Features:** 75 languages, punctuation and capitalization, word timestamps, paragraph splitting, Silero VAD (MIT), a ~4 MB spoken language identifier (`tinylid`), a C API, and WebAssembly. Dependencies: none in `Cargo.toml`.
- **License:** **GPL-3.0-or-later**, for the library, the quantized packs in `models/`, and the float32 checkpoints. The model card says plainly that distributing an app with this library or these models means releasing the app's source code, commercial or not. The Rust crate metadata also says `GPL-3.0-or-later`.

### Verdict

TinyASR is a strong technical option, but **do not bundle it or link it into AlterC** while AlterC is distributed under a source-available or permissive license. A separate-process boundary does not make the licensing question go away, so that route also needs legal review first.

Keep it on the "revisit if" list:

1. the TinyASR authors relicense the code and weights, or publish a permissively licensed pack; or
2. AlterC itself moves to GPL-3.0-compatible licensing; or
3. a user-installed external runner becomes an explicit, clearly documented optional integration with counsel approval.

Until one of those happens, Shenava (Apache-2.0 release) is the practical Persian speech candidate, with Nemotron Farsi as the opt-in accuracy tier.

### Roadmap status (2026-12-28)

Whether to offer TinyASR as an optional, user-selected download inside the UI is deferred. It is tracked in [`ROADMAP.md`](ROADMAP.md) under "Open decision". Default installs still must not bundle or link it; any optional download/install UI needs the license analysis above and legal review first.

## Voice input in v0.2 (fact check)

On the reference macOS 27.3 machine, `alterc-system status` reports Apple Speech supports **en-US** with on-device recognition, but **does not list fa-IR** (supported locales include ar-SA but not Persian). v0.2 therefore keeps Apple Speech for English/supported locales and adds an OpenAI-compatible `/audio/transcriptions` cloud path (default model `whisper-1`, uses the active provider's base URL and Keychain key) for Persian and other unsupported locales. A local Persian speech pack from the shortlist above is still needed for fully offline Persian voice input and stays on the roadmap.

## Evaluation checklist for any new model

Before adding a model to `models/catalog.json`:

1. Read the actual `LICENSE` and model card. Note whether the restriction is on weights, code, or both.
2. Measure download size, peak RAM, and cold/warm latency on the M1 8 GB reference machine.
3. Test the command phrases people actually say to AlterC, not only FLEURS sentences.
4. Check that it runs offline after download and does not phone home.
5. Record the exact revision/commit and SHA-256 in the catalog.
6. Confirm the license allows redistribution or that the app downloads from the original host after asking the user.
