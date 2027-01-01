# Licensing

AlterC is free software under `AGPL-3.0-or-later`. This page records how the
project's license interacts with the third-party components we use, what a
binary distribution has to provide, and which optional models are compatible.
It is a working engineering note, not legal advice; re-check upstream `LICENSE`
files before a release.

## AlterC's license

- Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode.
- First-party code, scripts, build files, documentation and UI copy in this
  repository are licensed under the GNU Affero General Public License v3.0 or
  later (`AGPL-3.0-or-later`). The full text is in `LICENSE`; the notice is in
  `NOTICE`.
- SPDX headers in first-party Rust, Swift, Python and shell files say
  `AGPL-3.0-or-later`. Vendor patches under `vendor/freya-*` and the vendored
  TinyASR crate under `vendor/tinyasr` keep their own upstream licenses (MIT
  and Apache-2.0 respectively).
- There is no separate CLA. `CONTRIBUTING.md` uses inbound = outbound:
  contributions arrive and leave under `AGPL-3.0-or-later`, with DCO sign-off.
- AlterC 1.0.0 is the first public release. Earlier 0.2.x preview builds used an
  interim restricted license; that license does not apply to 1.0.0 or to the
  current repository.

## Third-party compatibility

| Component | License | Compatible with AGPL-3.0-or-later? | How it ships |
|---|---|---|---|
| TinyASR crate (`vendor/tinyasr`) | Apache-2.0 | Yes (permissive, with attribution and license text) | Compiled into the app; notice in `THIRD_PARTY_NOTICES.md` |
| TinyASR language packs, kit | Apache-2.0 | Yes | Downloaded after explicit Install into `Application Support/AlterC/models/tinyasr`; never in the app bundle |
| Silero VAD | MIT | Yes | Same TinyASR kit install; notice kept |
| YODAS v3 training data | CC BY 3.0 | Data, not shipped | Attribution in `THIRD_PARTY_NOTICES.md` |
| آوا / tiny-ava v2 | Code Apache-2.0, weights CC BY 4.0 | Yes (attribution required) | Optional TTS download after explicit Install; attribution written beside the files |
| Freya / patched Freya | MIT | Yes | Compiled in; upstream license retained in `vendor/freya-*` |
| Skia via `skia-safe` | BSD-3-Clause | Yes | Compiled in; license in the third-party bundle |
| Rocuronium detector | Apache-2.0 | No | No longer bundled in release builds; legacy `scripts/install.sh` (`ALTERC_LEGACY_UI=1`) downloads it with pinned digests; notice kept |
| Vazirmatn, Instrument Sans | SIL OFL 1.1 | Yes (fonts) | Bundled in the app with OFL texts |
| Rust dependencies | permissive licenses in `deny.toml` | Checked by `cargo-deny` | Compiled in; license bundle generated from `Cargo.lock` |
| `computer-use-rs` 0.3.3 (`alterc-gui` macOS adapter) | MIT OR Apache-2.0 | Yes | Optional behind `macos-native`; pinned exactly; not in default builds; license text in the third-party bundle |
| `objc2-event-kit` 0.3.2 + `objc2`/`objc2-foundation` | Zlib OR Apache-2.0 OR MIT (EventKit); MIT (objc2) | Yes | Compiled into the desktop app for in-process Reminders; license texts in the third-party bundle |
| Piper voices | MIT runtime, per-voice model cards | Evaluate each voice | Candidate only; not installed by 1.0.0 |
| Supertonic weights | OpenRAIL-M | **Not a default** (field-of-use restrictions) | Evaluation only, not installed |
| Kokoro-82M | Apache-2.0 | Yes | Candidate; no Persian support, not installed |

`cargo-deny` checks advisories, bans, licenses and sources for the Rust graph.
`apps/alterc-desktop/scripts/collect_third_party_licenses.py` writes the license
inventory and text archive from `Cargo.lock`.

## What distributing an AGPL build requires

When you distribute an `AlterC.app`, DMG, ZIP or any modified binary, the
AGPL-3.0-or-later requires you to:

1. **Provide the corresponding source.** Ship or offer the complete preferred
   form for making modifications, including the build scripts, packaging
   scripts, vendored patches, and the license texts. AlterC's release includes
   `AlterC-<version>-source.tar.gz` from the same `v<version>` tag plus a public
   `https://github.com/AlterMode/alterc/tree/v<version>` link. The source
   archive includes `Cargo.toml`, `Cargo.lock`, `apps/`, `crates/`, `scripts/`,
   `vendor/`, `docs/`, `LICENSE`, `NOTICE` and `THIRD_PARTY_NOTICES.md`.
2. **Keep the license and notices.** Include `LICENSE`, `NOTICE` and the
   third-party notices/license bundle with the binary distribution and keep
   copyright notices intact.
3. **Use the same license for the combined work.** Derivative works of the
   first-party code must stay under `AGPL-3.0-or-later`; you cannot add
   non-commercial, anti-compete, or commercial-only restrictions on the
   AGPL-covered code.
4. **State changes.** Modified versions must carry prominent notices of what
   changed and when.
5. **Network interaction (AGPL §13).** If you modify AlterC and let users
   interact with it over a network (for example a hosted planning service that
   includes the covered code), those remote users must be offered the
   corresponding source of your modified version. AlterC 1.0.0 itself is a
   local desktop app with no hosted service; this obligation applies to future
   services or forks that add one.
6. **Installation information (§6).** If a user product requires authorization
   keys or locked bootloaders, the distributor must provide the information
   needed to install a modified version. AlterC ships unsigned/ad-hoc or
   developer-signed macOS builds and does not add such technical restrictions.

The release workflow builds the source archive from the tagged commit and
publishes it next to the DMG, ZIP, `SHA256SUMS`, SBOM and third-party license
bundle. Builds are reproducible from that tag with the pinned toolchain and
the scripts in `apps/alterc-desktop/scripts/`.

## Model downloads and licensing

AlterC ships no speech or TTS model weights. The app bundle contains no
`.tzf.gz`, `.bin.gz` or `.onnx.gz` files or unpacked model weights. Downloads
happen only after an explicit Install button press, verify the pinned revision,
size and SHA-256, and land in
`~/Library/Application Support/AlterC/models/`. Removing the entry deletes
that directory.

- **TinyASR** is Apache-2.0 on both code and model repository since upstream
  commit `ded454fb883c967cbb970a866170ada4b7f85fc9` (2026-12-29). Earlier
  license labels on older metadata and docs are superseded;
  `vendor/tinyasr/SOURCE.txt` records the exact Apache-2.0 commit
  and `crates/core/src/tinyasr_manifest.json` pins the Hugging Face revision
  `0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239` with per-file SHA-256. Apache-2.0
  is compatible with an AGPL-3.0-or-later application.
- **آوا / tiny-ava v2** has Apache-2.0 code/assets and CC BY 4.0 weights; keep
  the author attribution (Mehdi Allahyari) and license link in the installed
  directory and Settings notes.
- **Piper** has an MIT runtime, but every voice has its own model card and
  license. Check each voice (for example `piper-fa_IR-amir-medium` or
  `piper-fa_IR-gyro-medium`) before enabling it in a catalog entry.
- **Supertonic** (2/3) uses OpenRAIL-M use restrictions on its weights. It is
  not compatible enough for a default in an AGPL build and is not installed by
  1.0.0; it is documented as an evaluation candidate only.
- **Kokoro-82M** is Apache-2.0 but has no Persian voice; it stays a future
  candidate.
- macOS `say` / `AVSpeechSynthesizer` uses system voices and downloads nothing;
  Persian is not available as a system voice on the reference Mac.

## Trademark and brand

The AGPL covers the code and documentation, not the project's names or visual
identity. "AlterC", "AlterMode", the dial mark, app icon and `altermode.xyz`
content are brand assets of Morteza Bahmani / AlterMode and are not licensed
for reuse in ways that suggest endorsement or confuse users about the origin
of a fork. You may truthfully state that your work is based on AlterC and link
to the upstream repository. Website source and brand-only assets live outside
this repository and keep their own terms.

## Contact

For licensing questions open a discussion in the public repository or email the
maintainer listed in `NOTICE`.
