# Third-party notices

AlterC first-party code and documentation are licensed under
`AGPL-3.0-or-later` (see `LICENSE` and `NOTICE`). Third-party materials remain
under their own licenses; nothing in `LICENSE` changes those terms.

## TinyASR (speech recognition)

- Source: https://huggingface.co/TelegramMessenger/TinyASR
- Code (vendored crate `vendor/tinyasr`): https://github.com/dkaraush/tinyasr
- Pinned revision: `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239`; vendored code commit
  `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
- License: Apache License 2.0 (upstream and model repository; upstream commit
  `ded454fb883c967cbb970a866170ada4b7f85fc9` changed the earlier license label
  to Apache-2.0)
- Weights: the language packs (`.tzf.gz`), `tinylid.bin.gz`,
  `silero_vad.onnx.gz` and `tinypar.tpar.gz` are **not** bundled in the
  repository or in `AlterC.app`. They are downloaded from Hugging Face into
  `~/Library/Application Support/AlterC/models/tinyasr` only after an explicit
  Install action, with revision, size and SHA-256 checked from
  `crates/core/src/tinyasr_manifest.json`.

Models were trained primarily on YODAS v3
(https://huggingface.co/datasets/espnet/yodas3, ESPnet, CC BY 3.0). Voice
activity detection uses Silero VAD (https://github.com/snakers4/silero-vad,
MIT).

## Silero VAD

- Source: https://github.com/snakers4/silero-vad
- License: MIT
- Files: `silero_vad.onnx` from the TinyASR model repository (packed as
  `silero_vad.onnx.gz` in the TinyASR kit manifest), downloaded only after an
  explicit Install.

## YODAS v3 dataset

- Source: https://huggingface.co/datasets/espnet/yodas3
- License: CC BY 3.0
- Used by the TinyASR authors for training; this repository does not
  redistribute the dataset or the model weights.

## آوا / tiny-ava v2 (optional text-to-speech)

- Code and assets: https://github.com/mallahyari/tiny-ava (Apache-2.0)
- Weights: https://huggingface.co/mehdi-hf/tiny-ava (CC BY 4.0, author Mehdi
  Allahyari)
- Persian G2P (`persian-g2p-tiny`): MIT; English lexicon and ONNX runtime are
  fetched only after an explicit Install in Settings → Voice → Speech output.
- Weights are not bundled. Attribution is written to the installed directory
  (`SOURCE.txt`, `LICENSE-tiny-ava-weights.txt`).

## Rocuronium UI Detector

- Source: https://huggingface.co/kageroumado/rocuronium-ui-detector
- Author: kageroumado
- Pinned commit used by `scripts/install.sh`:
  `ea555c1812c04761211b39c60ba9e24dffb648b3`
- License: Apache License 2.0
- Files downloaded: `model.mlpackage/Manifest.json`,
  `model.mlpackage/Data/com.apple.CoreML/model.mlmodel`,
  `model.mlpackage/Data/com.apple.CoreML/weights/weight.bin`, `LICENSE`
- Changes: compiled to a compiled Core ML model (`model.mlmodelc`) by
  `MLModel.compileModel` on the user's Mac at install time. No weight edits.

The model is a YOLO11n single-class (`UIElement`) box detector trained by its
author on a stratified ~13K-image subset of `ServiceNow/GroundCUA`
(Apache-2.0), exported to Core ML for Apple silicon. The model weights are not
redistributed in this repository; the installer fetches them from Hugging Face
and verifies fixed SHA-256 digests. The Apache-2.0 license text is kept beside
the installed model at `~/.local/share/local-eyes/LICENSE-rocuronium`.

## GroundCUA dataset

- Source: https://huggingface.co/datasets/ServiceNow/GroundCUA
- License: Apache-2.0
- Used by the Rocuronium model author for training; this repository does not
  redistribute the dataset.

## Apple frameworks

`ui-scan` and `ui-act` use system frameworks available with macOS: Vision,
CoreML, AppKit, CoreGraphics and Foundation. The bundled Swift system helper
uses AVFoundation for microphone recording only; speech recognition runs in
the local TinyASR worker. No third-party Python packages, runtime libraries, or network
services are required for the sidecars.

## Fonts

AlterC bundles Vazirmatn (Copyright 2015 The Vazirmatn Project Authors) and
Instrument Sans (Copyright 2022 The Instrument Sans Project Authors) under the
SIL Open Font License 1.1. The license texts are in
`apps/alterc-desktop/assets/fonts/OFL-Vazirmatn.txt` and
`OFL-InstrumentSans.txt`.

## Patched Freya crates

`vendor/freya-core`, `vendor/freya-edit`, and `vendor/freya-components` are
copies of Freya 0.5.4 (MIT, https://github.com/freya-rs/freya), patched for
explicit bidi base direction on text/paragraphs, visual RTL arrow keys, the
macOS empty-selection Backspace fix, and layout-independent Cmd/Ctrl shortcut
mapping. The upstream license text is kept in each directory as `LICENSE`.

## AlterC desktop app dependencies

`apps/alterc-desktop` uses Freya 0.5.4 (MIT), Skia via `skia-safe`
(BSD-3-Clause for Skia), `objc2-event-kit` 0.3.2 (Zlib OR Apache-2.0 OR MIT)
with `objc2`/`objc2-foundation` (MIT) for in-process EventKit Reminders, and
transitive Rust dependencies pinned in `Cargo.lock`. The complete third-party license bundle is generated from
`Cargo.lock`: inventory in `docs/THIRD_PARTY_LICENSES.md`, texts in
`docs/third-party-license-texts.tar.gz`, upstream supplements in
`apps/alterc-desktop/licenses-upstream/README.md`, regenerated by
`apps/alterc-desktop/scripts/collect_third_party_licenses.py`.

## Optional workflow router

`apps/alterc-desktop/assets/models.json` lists
`minishlab/blink-multilingual-64M-int8` (MIT, 64 MB int8 weights + 11.6 MB
tokenizer) pinned at revision `6221f95907a4522e78e9e7663ec65bf86edcffa7` with
SHA-256 digests for `model.safetensors` and `tokenizer.json`. The weights are
not bundled. `model2vec-rs` 0.6.1 (upstream repository MIT,
https://github.com/MinishLab/model2vec-rs) is compiled in and loads the model
lazily only after an explicit Install in Settings → Recipes. T0 is unchanged
when the model is absent.

## Evaluated, not bundled

Piper voices, Kokoro-82M, macOS system speech and Supertonic are evaluated in
`docs/MODELS.md`; none is installed by default. Supertonic weights use
OpenRAIL-M field-of-use terms and are not a default for an AGPL build.

## Patched Freya input

`vendor/freya-components/src/input.rs` adds `line_height`, `show_scrollbar` and
an IME preedit guard around Enter/Backspace/Esc. The Freya MIT license remains
in `vendor/freya-components/LICENSE`.
