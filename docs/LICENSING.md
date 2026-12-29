# Licenses: TinyASR (Telegram), speech models, and AlterC

Checked 2026-12-29. Product guidance, not legal advice. Have a lawyer review before shipping a commercial binary that contains any GPL code/weights or third-party models.

## Short answer for the multilingual + license decision

You do not need TinyASR to cover Persian, Arabic, Chinese, and English with a clean license. Keep AlterC's own license as it is (ACRCL-1.0 now; later FSL-1.1-MIT/MIT if you want) and use optional permissive downloads:

| Need | Model to use | Size | License | Bundle/link in app? |
|---|---|---|---|---|
| Multilingual + Persian (recommended) | **Whisper Large v3 Turbo** (`mlx-community/whisper-large-v3-turbo-q4`) | ~464 MB | **MIT** (OpenAI Whisper large-v3-turbo) | No — downloaded only when the user presses Install; already wired in Settings → Voice and verified with Persian + English audio |
| Persian-only lightweight | **Shenava Koochik v1.0** (`Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx`) | ~460 MB | **Apache-2.0** | No download bundled; wired in Settings → Voice |
| Persian high accuracy | **Nemotron Farsi** (`mehdi-hf/nemotron-asr-streaming-farsi`) | ~2.5 GB | Training repo Apache-2.0; NVIDIA base terms on model card (`other`) | No; wired, review NVIDIA terms before redistribution |
| Next multilingual upgrade | **Qwen3-ASR 0.6B** (`mlx-community/Qwen3-ASR-0.6B-4bit`) | ~708 MB | **Apache-2.0** | Not wired yet; candidate evaluation, 30 languages + 22 Chinese dialects incl. fa/ar/zh/en |
| Speech output | **آوا / tiny-ava v2** | ~49 MB | Code/assets Apache-2.0; weights **CC BY 4.0** | No; attribution required; wired in SPEECH OUTPUT |

This keeps AlterC's source-available/commercial licensing intact while giving users a strong multilingual speech model. Whisper Large v3 Turbo is larger than TinyASR's ~34 MB INT4 packs and not as tiny/fast, but it is the closest permissively licensed option with the language coverage AlterC needs that is usable today. The app does not redistribute any of these weights; the user downloads them from the upstream host into their own `Application Support` directory.

**If you decide TinyASR is a must-have:** TinyASR (library, INT4 packs, float32 checkpoints) is **GPL-3.0-or-later**. Distributing an app that bundles or links it means the combined work must ship under GPL-3.0-or-later (complete corresponding source to recipients, no extra non-commercial/Anti-compete restrictions on the GPL-covered work). You still own your original code, but you cannot keep ACRCL-1.0, PolyForm Noncommercial, FSL, BUSL, or a proprietary EULA on that distribution. A separate-process/external-runner setup is lower risk with counsel, but not a guaranteed loophole.

## The hard fact about TinyASR

- Repository/model: [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR).
- License: GPL-3.0-or-later for the Rust library, models under `models/`, and float32 checkpoints.
- Commercial use is allowed under GPL, but closed/restricted distribution is not.
- You may sell services/support around a GPL build, but you must provide the corresponding source under GPL-3.0-or-later.

## Decision table for AlterC

| Path | Own code license | TinyASR allowed? | Speech coverage | Recommendation |
|---|---|---|---|---|
| **A. Permissive downloads (current)** | Keep ACRCL-1.0, later FSL-1.1-MIT/MIT | No | Whisper Large v3 Turbo (MIT, 99 langs), Shenava (Apache-2.0), optional Qwen3-ASR (Apache-2.0) | **Recommended.** No GPL obligations; multilingual is covered today. |
| B. Whole app GPL-3.0-or-later | GPL-3.0-or-later for combined distribution; brand/site can stay separate | Yes | TinyASR + others | Only if TinyASR's size/speed is worth open-sourcing the app and losing ACRCL/FSL terms. |
| C. External user-installed TinyASR runner | Keep ACRCL/FSL; app ships no TinyASR | Only as a separate user-run process, counsel review | TinyASR plus permissive downloads | Middle ground; more setup and legal uncertainty. |
| D. Custom source-available license | e.g. PolyForm Noncommercial / BUSL | No | Permissive models only | Fine for preview; does not solve TinyASR. |

## What ships in the box today

- AlterC app code and docs: ACRCL-1.0 interim (`LICENSE`), no TinyASR code or weights.
- Fonts: Vazirmatn and Instrument Sans, SIL OFL 1.1 (`apps/alterc-desktop/assets/fonts/OFL-*.txt`).
- Embedded Freya 0.5.4 patches in `vendor/`: MIT (`THIRD_PARTY_NOTICES.md`).
- No speech model weights are bundled. `scripts/voice_worker.py` downloads Shenava Koochik, Whisper Large v3 Turbo, Whisper Small, Nemotron Farsi, or tiny-ava from their original hosts only after the user presses Install in Settings → Voice. Deleting a model removes its directory.
- Attribution: keep the `SOURCE.txt`/license files written into each model directory. For CC BY 4.0 tiny-ava weights, surface the model author (Mehdi Allahyari) and license link in Settings/docs (already noted in Voice model notes). For any model you later choose to redistribute inside the installer, include its LICENSE/NOTICE and attribution text.

## Ownership tools independent of the code license

Add copyright headers in source files, a `NOTICE` file, a contributor CLA or DCO, signed release artifacts, and a trademark/Brand terms for "AlterC"/"AlterMode". Those remain yours whether the code is ACRCL-1.0, FSL, or GPL.

## If you choose GPL-3.0-or-later for a TinyASR build

Replace ACRCL-1.0 in that distribution with GPL-3.0-or-later plus a short copyright notice for your own code, publish complete corresponding source and build scripts, keep third-party notices, and keep the website/brand assets under separate terms.
