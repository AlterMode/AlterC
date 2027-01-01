# Upstream license text supplements

Cargo registry tarballs for 81 of the 566 locked crates did not include a license file. `collect_third_party_licenses.py` falls back to the license files kept here, keyed by `owner__repo` from each crate's `repository` URL.

Provenance (fetched 2026-12-30):
- GitHub repository root license files for 16 repositories via `gh api repos/<owner>/<repo>/contents` (canonical raw URLs after GitHub redirects, e.g. `marc2332/freya` resolves to `freya-rs/freya`).
- `RustAudio/sample` (`dasp_sample` pulled by `cpal`): `LICENSE-MIT` and `LICENSE-APACHE` fetched from `https://raw.githubusercontent.com/RustAudio/sample/master/` on 2027-01-01.
- `SSheldon/rust-block`, `SSheldon/rust-dispatch`: upstream repo has no license file. Declared license is MIT; the standard MIT text is copied from the `AccessKit/accesskit` `LICENSE-MIT` (template with no project-specific copyright line).
- `r-efi/r-efi`: upstream repo has no license file. Declared license is `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; the standard MIT and Apache-2.0 texts are the templates above, and `COPYING.LGPL-2.1` was fetched from `https://www.gnu.org/licenses/old-licenses/lgpl-2.1.txt`.

These files are inputs to the generated bundle `docs/third-party-license-texts.tar.gz`; the crate-to-file mapping is recorded in `docs/THIRD_PARTY_LICENSES.md`.
