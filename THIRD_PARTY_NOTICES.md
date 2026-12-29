# Third-party notices

## Rocuronium UI Detector

- Source: https://huggingface.co/kageroumado/rocuronium-ui-detector
- Author: kageroumado
- Pinned commit used by `scripts/install.sh`: `ea555c1812c04761211b39c60ba9e24dffb648b3`
- License: Apache License 2.0
- Files downloaded: `model.mlpackage/Manifest.json`, `model.mlpackage/Data/com.apple.CoreML/model.mlmodel`, `model.mlpackage/Data/com.apple.CoreML/weights/weight.bin`, `LICENSE`
- Changes: converted to a compiled Core ML model (`model.mlmodelc`) by `MLModel.compileModel` on the user's Mac at install time. No weight edits.

The model is a YOLO11n single-class (`UIElement`) box detector trained by its author on a stratified ~13K-image subset of `ServiceNow/GroundCUA` (Apache-2.0), exported to Core ML for Apple silicon. The model weights are not redistributed in this repository; the installer fetches them from Hugging Face and verifies fixed SHA-256 digests.

The Apache-2.0 license text is kept beside the installed model at `~/.local/share/local-eyes/LICENSE-rocuronium`.

Third-party materials are not covered by the AlterC Restricted Commercial License (ACRCL-1.0) in `LICENSE`. They remain governed by their own licenses.

## Apple frameworks

`ui-scan` and `ui-act` use system frameworks available with macOS: Vision, CoreML, AppKit, CoreGraphics and Foundation. No third-party Python packages, runtime libraries, or network services are required after install.

## GroundCUA dataset

- Source: https://huggingface.co/datasets/ServiceNow/GroundCUA
- License: Apache-2.0
- Used by the Rocuronium model author for training; this repository does not redistribute the dataset.

## First-party code

The Swift scripts, installer, site files, skill files and documentation written for this project are Copyright (c) 2026 Morteza Bahmani (@mortezabahmani) and are licensed under the AlterC Restricted Commercial License 1.0 (`LICENSE`), the renamed continuation of LERCL-1.0.

## Evaluated models (not bundled)

No speech or language model weights are shipped in this repository. The TinyASR review in `docs/MODELS.md` covers a GPL-3.0-or-later model that is intentionally not bundled or linked. The opt-in speech-model catalog (Shenava Koochik v1.0, Whisper Large v3 Turbo, Whisper Small, Nemotron Farsi, and آوا/tiny-ava v2) is documented in `docs/MODELS.md` and `docs/LICENSING.md`. `scripts/voice_worker.py` downloads those weights from Hugging Face only after the user presses Install in Settings → Voice; they are not redistributed in this repository or in `AlterC.app`, and remain under their own upstream licenses (Apache-2.0, MIT for Whisper, Apache-2.0 training repo / NVIDIA base terms for Nemotron Farsi, Apache-2.0 code + CC BY 4.0 weights for tiny-ava). Qwen3-ASR 0.6B (Apache-2.0) is noted in `docs/MODELS.md` as a candidate and is not wired in yet. The site uses system fonts only and includes no third-party fonts, images, scripts, or analytics.

## Fonts

AlterC bundles Vazirmatn (Copyright 2015 The Vazirmatn Project Authors) and Instrument Sans (Copyright 2022 The Instrument Sans Project Authors) under the SIL Open Font License 1.1. The license texts are in `apps/alterc-desktop/assets/fonts/OFL-Vazirmatn.txt` and `OFL-InstrumentSans.txt`.

## Patched Freya crates

`vendor/freya-core`, `vendor/freya-edit`, and `vendor/freya-components` are copies of Freya 0.5.4 (MIT, https://github.com/freya-rs/freya), patched for explicit bidi base direction on text/paragraphs, visual RTL arrow keys, the macOS empty-selection Backspace fix, and layout-independent Cmd/Ctrl shortcut mapping (so Cmd+A/C/V/X/Z work under Persian and Arabic keyboards). The upstream license text is kept in each directory as `LICENSE`.

## AlterC desktop app

`apps/alterc-desktop` uses Freya 0.5.4 (MIT) and its transitive Rust dependencies pinned in `Cargo.lock`; rendering goes through Skia via `skia-safe` (BSD-3-Clause for Skia). A complete third-party license bundle should be generated from `Cargo.lock` before a public binary release. The macOS sidecars and the bundled Rocuronium detector keep the notices above.

## Optional workflow router (opt-in in 0.2.8)

`apps/alterc-desktop/assets/models.json` lists `minishlab/blink-multilingual-64M-int8` (MIT, 64 MB int8 weights + 11.6 MB tokenizer) pinned at revision `6221f95907a4522e78e9e7663ec65bf86edcffa7` with SHA-256 digests for `model.safetensors` and `tokenizer.json`. The weights are not bundled. `model2vec-rs` 0.6.1 (crates.io metadata says license unknown; upstream repository is MIT, https://github.com/MinishLab/model2vec-rs) is compiled in and loads the model lazily only after an explicit Install in Settings → Recipes. T0 is unchanged when the model is absent. `scripts/voice_worker.py` now pins every Hugging Face download to a fixed revision and every `uv` dependency to an exact version; the pinned revisions and versions are recorded in the same manifest.

## Patched Freya input

`vendor/freya-components/src/input.rs` adds `line_height`, `show_scrollbar` and an IME preedit guard around Enter/Backspace/Esc. The Freya MIT license remains in `vendor/freya-components/LICENSE`.
