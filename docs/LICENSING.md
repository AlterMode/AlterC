# Licenses: TinyASR (Telegram), Mehdi Allahyari's models, and AlterC

Last checked: 2026-12-28. This is product guidance, not legal advice; have a lawyer review before shipping a commercial binary that contains any GPL or third-party weights.

## The hard fact about TinyASR

[TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) — the Rust library, the INT4 language packs under `models/`, and the float32 checkpoints — is **GPL-3.0-or-later**. The author has publicly declined closed-source exceptions.

That means:

- You may sell an app that uses TinyASR, but if you **distribute TinyASR inside that app or link it as one program**, the combined work must be distributed under GPL-3.0-or-later (source available to recipients, no extra restrictions such as non-commercial-only terms).
- You cannot put ACRCL-1.0, PolyForm Noncommercial, FSL, BUSL, or a proprietary EULA on a build that includes TinyASR.
- A separate process or an optional user-run download makes the boundary more defensible, but whether two programs form one combined work is fact-specific. Treat that as "lower risk with counsel sign-off", not as a loophole.
- GPL does not stop you from owning your own code. It only stops you from adding restrictions on the GPL-covered parts and on the combined distribution.

## Recommended path: do not bundle TinyASR

AlterC already works with zero bundled speech models. For Persian speech, two of Mehdi Allahyari's models are a cleaner fit:

| Piece | What it is | License (checked 2026-12-28) | How AlterC exposes it |
|---|---|---|---|
| `mehdi-hf/nemotron-asr-streaming-farsi` | Persian streaming ASR, fine-tuned from NVIDIA Nemotron 0.6B; ~2.5 GB | Training repo `mallahyari/nemotron-asr-streaming-farsi`: Apache-2.0. HF model card lists `other` because the NVIDIA base has its own terms — re-check before redistributing weights | Downloadable row in Settings → Voice (Install / Remove), run locally by `voice_worker.py`; no bundled weights, no ports |
| Shenava Koochik v1.0 (`Reza2kn/Shenava-Koochik-v1.0-sherpa-onnx`) | ~460 MB Persian ASR, Apache-2.0 | Apache-2.0 (ONNX export of Reza2kn/Shenava-Koochik-v1.0) | Default downloadable Persian model in Settings → Voice |
| Whisper Small MLX (`mlx-community/whisper-small-mlx`) | ~481 MB multilingual ASR | MIT | Downloadable row in Settings → Voice |
| **آوا · tiny-ava v2** (`mehdi-hf/tiny-ava`) | ~49 MB TTS assets (ONNX 36 MB + G2P 8.4 MB + lexicon 3.3 MB), Persian + English voices | Repo code/assets Apache-2.0; model weights CC BY 4.0 (attribution required) | Downloadable in Settings → Voice → SPEECH OUTPUT; run locally by `voice_worker.py speak` (ONNX Runtime + numpy via uv), played with afplay; no server/port |
| `persian-g2p-tiny` | Persian grapheme-to-phoneme helper | MIT (per repo/README) | Used alongside tiny-ava; not integrated directly by AlterC yet |
| `zir-o-zebar` | Persian vowel/diacritic helpers and fonts | Code MIT; fonts SIL OFL 1.1 | Roadmap: optional Persian reading aid; not bundled |
| `ghalatyab` | Persian spelling/half-space error highlighting fonts | Code MIT; fonts SIL OFL 1.1 | Roadmap: optional Persian writing aid; not bundled |

This keeps AlterC's own code under its chosen license while respecting every upstream license: Apache-2.0 requires keeping notices; CC BY 4.0 requires attribution to the model author and a link to the license.

## Options for your own code (defend ownership without breaking GPL)

Pick one per artifact; copyright, trademark, and trademark registration are separate from the code license and remain yours.

| Option | What it does | Fits |
|---|---|---|
| **Keep source-available noncommercial** (current ACRCL-1.0 or standard **PolyForm Noncommercial 1.0.0**) | Nobody may use it commercially; you keep all commercial rights. PolyForm is a well-known standard text. | Private preview, community editions; **only when no GPL code/weights are bundled** |
| **FSL-1.1-MIT** (Functional Source License) or **FSL-1.1-Apache-2.0** | Source-available with a narrow competing-use restriction; converts to MIT/Apache-2.0 after two years. | A source-available product with a clear open-source end state; still **not compatible with bundling TinyASR** |
| **BUSL-1.1** | Restricts production use until a change date, then converts to GPL-3.0-or-later / Apache-2.0. | Products with a longer commercial exclusivity window |
| **GPL-3.0-or-later for the combined app** | The only option if you insist on **bundling or linking TinyASR**. You still own your original code; you can sell services/support and keep brand assets proprietary. | Only if you accept distributing the app's complete corresponding source |
| **TinyASR as an external, user-installed runner** | App ships without TinyASR; the user installs/runs a separate TinyASR server and points AlterC at it. Include TinyASR's GPL notice and source link in the docs. | Lower-risk middle ground; confirm aggregation vs derivative with counsel |

Whichever license you pick, add these ownership tools: copyright headers in every file, a `NOTICE` file, a contributor CLA or DCO, a trademark for "AlterC" / "AlterMode", signed release artifacts, and explicit third-party notices.

## What is in the box today

- AlterC app code: ACRCL-1.0 (interim; `LICENSE`).
- Fonts: Vazirmatn and Instrument Sans under SIL OFL 1.1 (`apps/alterc-desktop/assets/fonts/OFL-*.txt`).
- Embedded Freya 0.5.4 patches in `vendor/`: MIT (see `THIRD_PARTY_NOTICES.md`).
- No speech model weights, no TinyASR code, and no third-party model weights are redistributed here (including tiny-ava). `scripts/voice_worker.py` downloads Shenava Koochik, Whisper Small, or Nemotron Farsi from Hugging Face only after the user presses Install in Settings → Voice; deleting the model removes its directory.

If you later choose to bundle TinyASR anyway, choose **GPL-3.0-or-later for that distribution**, replace ACRCL-1.0 in that build with GPL-3.0-or-later plus a short copyright notice for your own code, publish the source and build scripts, and keep the brand/website under separate proprietary terms.
