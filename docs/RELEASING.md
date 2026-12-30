# Releasing AlterC

This checklist is for the person building the macOS bundle. It records the steps we actually run, plus the checks that still need a machine with the right permissions.

## 1. Before building

```bash
cargo fmt --all -- --check
cargo test --workspace
```

The optional local identity is created once per Mac:

```bash
apps/alterc-desktop/scripts/local_signing.sh
```

The script puts a self-signed certificate `AlterC Local Signing` and its private key in the login keychain. The key never enters the repo or the bundle. `codesign` can sign with the identity immediately; for Gatekeeper trust, open Keychain Access → login → Certificates → `AlterC Local Signing` → Trust → Always Trust (Code Signing), or run `ALTERC_LOCAL_TRUST=1 apps/alterc-desktop/scripts/local_signing.sh` and approve the one-time macOS prompt.

`bundle_macos.sh` picks identities in this order: `ALTERC_SIGN_IDENTITY`, `Developer ID Application`, `Apple Development`, the local `AlterC Local Signing` identity, otherwise ad-hoc. Local signing uses `--timestamp=none`, skips hardened runtime and never notarizes; only public distribution needs a paid Developer ID and notarization. Two builds in a row keep the same designated requirement:

```
designated => identifier "xyz.altermode.alterc" and certificate leaf = H"<certificate hash>"
```

Keep the app at one fixed path (for example `/Applications/AlterC.app`); moving it to a second copy makes macOS treat it as another app. After switching from ad-hoc, Keychain may ask once for old API keys: choose Always Allow, or re-enter the key from Settings → Models.

## 2. Audit, licenses and bundle size

`cargo-audit 0.23.0` was installed with `cargo install cargo-audit --locked` and run; `cargo-deny 0.22.3` was run from its official aarch64-apple-darwin GitHub release. Results on 2026-12-30 with the committed `deny.toml`:

- `cargo-deny check licenses`: **ok** (workspace crates are `publish = false` + private ignore; `model2vec-rs` exception MIT per upstream repo; NCSA added for libfuzzer-sys; ACRCL workspace license recorded via `LicenseRef-ACRCL-1.0`).
- `cargo-deny check bans sources`: **ok** (duplicate version warnings only from Freya dependency graph).
- `cargo-deny check advisories`: initially failed on `zbus 5.19.1` (RUSTSEC-2026-0740) and `zvariant 5.15.1` (RUSTSEC-2026-0741), both Linux-target-only in the macOS tree. Fixed by `cargo update -p zbus -p zvariant` (zbus 5.19.2, zbus_macros 5.19.2, zvariant 5.15.2, zvariant_utils 4.2.1); all four checks now pass (`advisories ok, bans ok, licenses ok, sources ok`). Do not add ignores.

`cargo audit` (0.23.0) exits 0 with no vulnerabilities and 6 unmaintained-crate warnings (log in `bench/cargo-audit.txt`). Keep reports local.

`apps/alterc-desktop/scripts/collect_third_party_licenses.py` regenerates `docs/THIRD_PARTY_LICENSES.md`, `docs/THIRD_PARTY_LICENSE_GAPS.md` and `docs/third-party-license-texts.tar.gz` (566/566 crates, 1046 license files, 0 gaps; supplements and provenance in `apps/alterc-desktop/licenses-upstream/README.md`). `cargo-deny 0.22.3 check advisories licenses bans sources` passes; `cargo-audit 0.23.0 audit` exits 0 (no vulnerabilities, 6 unmaintained warnings).

Check that no new model weight entered the app:

```bash
du -sh dist/AlterC.app dist/AlterC-0.2.8-macos-arm64.zip dist/AlterC-0.2.8-macos-arm64.dmg
find dist/AlterC.app -type f -size +6M -print
```

The only files expected above 6 MB are `Contents/MacOS/AlterC` and `Contents/MacOS/alterc-mcp` (plus nothing under `Resources/models` except the 5.2 MB Rocuronium detector already handled by `install.sh`). Optional models stay under `~/Library/Application Support/AlterC/models/<id>`.

`apps/alterc-desktop/assets/models.json` is the manifest for optional models: pinned Hugging Face revisions, allowed files, SHA-256 for the router model files that have published LFS digests, licenses and exact `uv` dependency versions. The Blink multilingual router has a `model2vec-rs==0.6.1` local-only runtime in 0.2.8 and explicit Install/Remove in Settings → Recipes. Install checks revision, size and SHA-256 before an atomic swap; nothing downloads on first launch. The measured 17-case paraphrase benchmark scored 8/17 with 0/5 false locals, so T1 is opt-in and conservative; the larger e5/Granite comparison is still open.

## 3. Build and sign

```bash
apps/alterc-desktop/scripts/bundle_macos.sh
open dist/AlterC.app
codesign --verify --deep --strict dist/AlterC.app
codesign -d -r- dist/AlterC.app
```

Run two builds in a row and compare the designated requirement. The local certificate must not be exported to another Mac; public distribution still needs `ALTERC_SIGN_IDENTITY` and `ALTERC_NOTARY_PROFILE`.

## 4. Docs Pack bench

```bash
cargo run -p alterc-desktop --bin alterc-desktop -- --bench-docs          # dry-run validation
cargo run -p alterc-desktop --bin alterc-desktop -- --bench-docs --run    # safe Settings-pane allow-list
```

The bench is isolated: `ALTERC_DATA_DIR` points at a temp directory (no user config/history/recipe/selector reads or writes), reports go to a temp file, appearance rows snapshot/restore the pre-bench appearance, and System Settings and any launched app are closed only when the bench opened them. On 2026-12-30 the release bundle reported 253 verified workflows (243 Docs Pack: 120 read-only inventory checks + 123 UI-action tasks, plus 8 Settings panes and 2 appearance toggles), 0 failed, 0 skipped; report at `bench/docs-pack-bench.md`. Docs Pack coverage is 123 UI tasks / 133 UI actions (within the 100–200 range's lower part; some non-deterministic Privacy/ExtensionKit anchors remain without tasks).

## 5. Functional checks before publishing

- T0 without a provider: `open appearance settings`, `dark mode`, `light mode`, `open privacy settings`, and app open/focus commands should finish from the dock with the report above it and no network or Keychain call.
- T0 with a real provider configured still runs those commands locally; unmatched text still goes through the existing BYOK planner.
- Failure paths: deny Automation to System Events and run `dark mode`; appearance must remain unchanged and the report must show the real error. Confirm no success text appears when verification fails.
- Voice with `--levels`, optional model install/remove, TCC regrant after installing, and the real provider task from `docs/CHECKLIST-v0.2.md`.
- `Settings → Recipes` shows 08 in the sidebar, loads built-ins, validates a workflow with Test, and writes user recipes under `Application Support/AlterC/recipes` only when changed.

## 6. Publish

```bash
RELEASE_NOTES="$(cat docs/RELEASE-v0.2.8.md)" apps/alterc-desktop/scripts/release_github.sh
```

Release assets are the DMG and ZIP created by `bundle_macos.sh`. v0.2.8 is published with the free local `AlterC Local Signing` certificate (trusted on this Mac; Keychain persistence verified across two rebuilds); Developer ID signing and Apple notarization were explicitly deferred by the user on 2026-12-30, so the public assets are not notarized for other Macs. Release URL: https://github.com/AlterMode/alterc/releases/tag/v0.2.8.
