# Homebrew tap (AlterC)

Users install and update AlterC on Apple silicon Macs with Homebrew Cask:

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # Homebrew 7+ trust gate for third-party taps
brew install --cask alterc
brew upgrade --cask alterc
brew uninstall --cask alterc
brew uninstall --zap --cask alterc   # also removes config, history and downloaded models
```

Or without a separate tap step:

```sh
brew install --cask AlterMode/alterc/alterc
```

## Repository decision: public

The tap lives at
[`AlterMode/homebrew-alterc`](https://github.com/AlterMode/homebrew-alterc)
and is **public**, like the AlterC repo. A tap must be readable by every user
who runs `brew tap`; a private tap would require GitHub authentication in
Homebrew for every install/update. The tap contains only public release URLs,
the DMG SHA-256, the cask recipe, a sync script and GitHub Actions workflow — no
tokens, private keys or signing secrets. The cask requires arm64 and macOS 13
Ventura or newer.

## What gets generated

`Casks/alterc.rb` is deterministic from the release version and the published
`SHA256SUMS-<version>.txt`:

```ruby
cask "alterc" do
  version "2.2.0"
  sha256 "000db3a2f4ca7bbb1dce00c0cbcc15c8ce5b35725cfd8559b3205cff03c4b203"
  url "https://github.com/AlterMode/alterc/releases/download/v#{version}/AlterC-#{version}-macos-arm64.dmg"
  ...
end
```

The generator is `apps/alterc-desktop/scripts/update_homebrew_cask.py` in the
main repo. It fails if the DMG checksum is missing or malformed, so a tap entry
can never point at an unverified or inconsistent release.

## Automation

1. **Immediate update from the AlterC release workflow.**
   `.github/workflows/release.yml` runs
   `update_homebrew_cask.py --version "$VERSION" --checksums dist/SHA256SUMS-$VERSION.txt`
   after publishing and attesting the GitHub Release, then commits
   `Casks/alterc.rb` to `AlterMode/homebrew-alterc` through the GitHub Contents
   API using the `HOMEBREW_TAP_TOKEN` repository secret (stored in the vault;
   replace it with a fine-grained PAT limited to `contents: write` on the tap
   repo or a GitHub App when available). If the cask is already current it is a
   no-op; transient failures retry three times.
2. **Hourly reconciliation in the tap repo.**
   `.github/workflows/sync.yml` runs on `ubuntu-latest` every hour and via
   `workflow_dispatch`. It reads the latest non-prerelease release from the
   public GitHub API, downloads its `SHA256SUMS` asset, and rewrites the cask if
   needed using the tap repo's own `GITHUB_TOKEN`. This covers a missed or
   failed immediate update without any secret in the tap repo.
3. **Manual sync.**
   `gh workflow run sync.yml --repo AlterMode/homebrew-alterc` or run
   `python3 scripts/sync_cask.py` inside a tap checkout.

No macOS hosted runner is needed for the tap sync; the Ubuntu workflow is fast
and does not compete with AlterC's macOS CI/release runners.

## Signing / Gatekeeper

AlterC 2.0.0, 2.1.0 and 2.2.0 releases are signed with the stable self-signed
`AlterC Release Signing` identity (see `docs/SIGNING_AND_UPDATES.md`) and are
not yet notarized with an Apple Developer ID. Homebrew downloads the DMG
directly, so browser quarantine is normally absent; if macOS still blocks the
first launch, open System Settings → Privacy & Security → Open Anyway. Once a
Developer ID is available, the release workflow signs/notarizes the same DMG
asset and the cask keeps working unchanged.

## Verification commands

```sh
brew audit --cask altermode/alterc/alterc
brew fetch --cask altermode/alterc/alterc
brew livecheck --cask altermode/alterc/alterc
brew info --cask altermode/alterc/alterc
```

On 2027-01-01 the release workflow updated the tap cask to 2.2.0 with the
published DMG SHA-256 (`000db3a2f4ca7bbb1dce00c0cbcc15c8ce5b35725cfd8559b3205cff03c4b203`).
The 2.0.0 check with Homebrew 7.0.25 was audit clean, verified the DMG
SHA-256 with `brew fetch`, and livecheck reported `alterc: 2.0.0 ==> 2.0.0`;
the same tap workflow and cask template are used for 2.1.0 and 2.2.0.
