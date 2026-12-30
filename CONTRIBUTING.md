# Contributing to AlterC

Contributions are welcome. By submitting a pull request or patch you agree that
your contribution is licensed under `AGPL-3.0-or-later` (inbound = outbound),
the same license as the rest of the project. There is no separate CLA.

Sign off every commit with the Developer Certificate of Origin (DCO 1.1):

```bash
git commit -s -m "Short description"
```

The sign-off is a line in the commit message:

```
Signed-off-by: Your Name <you@example.com>
```

Use a name and email you are comfortable publishing. Do not include API keys,
certificates, model weights, or private user data in commits, issues, or test
fixtures.

## Build and test

```bash
./scripts/install.sh
cargo fmt --all -- --check
cargo test --workspace
cargo deny check advisories bans licenses sources
cargo audit
```

CI runs the unit tests, formatting check, dependency checks, license bundle
regeneration, and an ad-hoc bundle smoke test on an Apple silicon runner. GUI
checks that need TCC permissions or downloaded models stay local; see
`docs/RELEASING.md` and `docs/CHECKLIST-v0.2.md`.

## Licensing of new dependencies or assets

New dependencies must be compatible with AGPL-3.0-or-later. If you add a model
catalog entry, record its upstream revision, checksums, and license, and keep
the weights unbundled unless the license and release notes explicitly allow
redistribution. Do not add a model with field-of-use restrictions (for example
OpenRAIL-M) as a default.
