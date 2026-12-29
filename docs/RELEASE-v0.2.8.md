# AlterC 0.2.8 (draft, not published)

This build starts the local-first workflow runtime refactor on top of 0.2.7. It is not published; the release checklist in `docs/RELEASING.md` still has open items.

## What is in this draft

- Read-only parallel DAG (`Step.parallel` + `execute_parallel`; consecutive steps run as one batch, verified by mock batch count) and AX-first/OCR-fallback relocalization helper in `native.rs` (`selector_strategy` unit-tested; real relocalization uses `ax_windows` then `scan_app` + `ui-act`).
- Appearance snapshot/restore: workflows with `policy.snapshot` capture appearance before steps and restore it when a step or verify fails; a restore failure is a hard failure with an explicit report line and evidence.
- Workflow IR and validation in `crates/core` (`workflow.rs`, `policy.rs`, `intent.rs`, `slot.rs`), deterministic runner (`runner.rs`) with bounded retries, fallback, structured `TaskOutcome` and explicit verifier predicates. `TaskOutcome` can be `verified_success`, `partial`, `failed`, `cancelled` or `needs_confirmation`; no success is shown when verification fails.
- File-backed recipe registry with ten built-in workflows (appearance, privacy, microphone, accessibility, network, sound, keyboard, display settings panes; light and dark appearance). T0 routing is normalized for Persian/Arabic/Persian digits and runs before any provider/Keychain/network call even when a cloud planner is configured. Local reports stay on the dock path and show only the verified template or real error.
- Settings section `08 Recipes`: lists built-in/user/learned/docs pack workflows, Test validates the IR, non-built-ins can be toggled, learned entries confirmed and user files removed. Trigger/param editing and bench mode are not done yet.
- Free local signing for this Mac: `scripts/local_signing.sh` and `bundle_macos.sh` identity order; local signing uses `--timestamp=none`, skips notarization/hardened runtime and prints the designated requirement. Two debug builds gave the same requirement. Trust in Keychain Access was not approved here, so TCC/Keychain persistence across rebuilds still needs a manual check.
- T2 slimming: fixed intent tool subset (11 tools/3588 schema bytes down to 3 tools/934 bytes for settings intents; recipe intent gets 1 tool), one-repair cap with real error on second failure, and lazy Keychain reads cached per process only on the provider path.
- Docs Pack seed: 120 original read-only environment checks (`docs_pack`) verified by the isolated bench (128 verified total incl. 8 Settings panes, 0 failed, 2 skipped, 9772 ms); report in `bench/docs-pack-bench.md`. UI-action Docs Pack tasks remain open.
- Dedicated bench mode (`alterc-desktop --bench-docs [--run]`) and headless orchestrator entry (`--t0`); MCP adds `run_local_workflow` and tries the orchestrator before `app_launch` sidecars. Safe bench run on this Mac: 8/8 settings-pane workflows verified (209–872 ms, total 3071 ms), 2 appearance workflows skipped, report written only to a temp file and System Settings closed when opened by the bench.
- Optional model catalog data in `assets/models.json` with pinned Hugging Face revisions, router SHA-256 and exact `uv` dependency versions; `voice_worker.py` now pins every download revision and tiny-ava uses a commit, not `main`. `model2vec-rs==0.6.1` (local-only) powers an opt-in T1 router; Install/Remove lives in Settings → Recipes and verifies size/SHA-256 before atomic swap. Measured 17-case hard-paraphrase benchmark: 8/17 correct, 0/5 false local, 1731 ms load, p50 1.31 ms, p95 4.49 ms. The 100–200 task Docs Pack, T2 planner slimming and MCP routing are still open.

## Not included yet

T1 optional router, Docs Pack, provider slimming, learned-recipe compiler, snapshot/restore, AX relocalization, Settings recipe editing, cargo-audit/deny run and complete license bundle. Do not publish this draft as a verified workflow-runtime release until the items in `docs/ROADMAP.md` are closed.
