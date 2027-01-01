# Signing, permissions and updates on macOS (2026)

This note records how AlterC keeps user data, downloaded TinyASR models,
Keychain credentials and TCC permissions across releases outside the Mac App
Store, and what changed in 1.0.3.

## What macOS binds to the app

- **TCC** (Screen Recording, Accessibility, Microphone) stores a code
  requirement for the app that was granted, not the bundle path alone.
- **Keychain ACLs** likewise trust the app's designated requirement. A
  generic-password item stays in the login Keychain across updates, but a new
  code identity can trigger an "Allow" prompt once.
- **Application Support** (`~/Library/Application Support/AlterC`) is keyed by
  bundle id/path and survives replacing the `.app` in `/Applications`. AlterC
  keeps `config.json`, `history.json`, learned recipes and downloaded models
  there; no model weights ship inside the bundle.
- **Ad-hoc signatures** (`codesign -s -`) have a cdhash-only designated
  requirement (`cdhash H"..."`). Every rebuild or release gets a new cdhash, so
  macOS treats it as a different app for TCC and Keychain ACLs. That is the
  root cause of repeat permission grants and Keychain prompts after updating an
  ad-hoc build.

## What other non-App-Store apps do

1. **Developer ID Application signing + notarization** is the standard outside
   the App Store. A paid Apple Developer Program identity has a stable Team ID
   and certificate; every update is signed and notarized with the same
   identity. Gatekeeper trusts it and TCC/Keychain see the same designated
   requirement across releases. Open-source macOS apps distributed from GitHub
   usually either pay for this or accept that users must re-grant permissions.
2. **Stable self-signed release identity (fallback)**. If a project has no
   Developer ID yet, it can sign every release with one long-lived self-signed
   code-signing certificate kept in CI secrets. The designated requirement is
   `identifier "..." and certificate leaf = H"..."`, which stays identical
   across builds. TCC and Keychain ACL checks can then recognize updates as the
   same app, but Gatekeeper still requires Open Anyway and the build cannot be
   notarized. This is weaker than Developer ID because users cannot verify an
   Apple-issued chain; it is only a bridge.
3. **No stable signing (ad-hoc)**. Permissions reset on every update. Some
   projects tell users to remove quarantine or re-grant permissions each time;
   that is the problem this document avoids.
4. **Homebrew/cask or other package managers** can automate installation, but
   they do not change TCC/keychain identity unless they also preserve a stable
   signature. App Store apps are signed by Apple's distribution identity.

## AlterC decision for 1.0.3

- All user-owned state lives outside the bundle: `config.json`, history,
  recipes, `models/tinyasr` and Keychain items are never deleted or reset by an
  update. `.installed` markers are keyed by the pinned TinyASR manifest
  revision; 1.0.0 → 1.0.3 keeps the same manifest, so existing model files and
  languages are reused.
- Onboarding now treats `onboarding.version` as "completed at some release":
  any non-empty value skips the wizard on later versions. A fresh install
  starts at Welcome; the broken 1.0.2 state (`version=""`, `step=3`) resets to
  Welcome once, and closing on Done records completion. Config migrations in
  `crates/core/src/config.rs` only add defaulted fields, never rewrite or
  clear existing values; a 1.0.0 config test covers this.
- Voice readiness is checked against the real filesystem
  (`voice_models::tinyasr_ready()` + installed packs), not a stale
  `onboarding.voice_state` flag. The Voice screen and Done summary show actual
  installed languages. A failed voice action opens Voice settings instead of
  claiming models are installed.
- For release builds, 1.0.3 starts signing with a stable self-signed
  `AlterC Release Signing` certificate stored in GitHub Actions repository
  secrets (`ALTERC_SIGN_IDENTITY`, `ALTERC_SIGN_P12_BASE64`,
  `ALTERC_SIGN_P12_PASSWORD`, `ALTERC_KEYCHAIN_PASSWORD`) with a backup in the
  local credentials vault. This keeps one designated requirement for 1.0.3 and
  later releases until an Apple Developer ID certificate is configured in the
  same secrets; then the workflow's existing Developer ID import/notarize path
  takes over by changing `ALTERC_SIGN_IDENTITY`/`ALTERC_NOTARY_PROFILE`.
- Upgrading from an ad-hoc 1.0.0/1.0.1/1.0.2 build to 1.0.3 still changes the
  designated requirement **once** because the old builds had no stable
  identity. Data, API-key metadata, downloaded models and config are kept, so
  no re-install or re-download is needed; the user may need one final TCC
  grant/relaunch and at most one Keychain Always Allow on that transition.
  From 1.0.3 onward the requirement stays stable across updates.
- Public builds remain ad-hoc-equivalent for Gatekeeper trust: the self-signed
  certificate is not Apple-trusted and the bundle is not notarized. First
  launch still needs Open Anyway; Developer ID + notarization is the next step
  when an Apple Developer account is available. No private key is committed to
  the repository.

## What still requires user action after an ad-hoc → signed transition

- Screen Recording / Accessibility / Microphone: grant once and Relaunch
  AlterC if macOS cached the old ad-hoc decision; check Settings → Permissions.
- Keychain: existing items keep the provider keys; macOS may show one "Always
  Allow" prompt for the updated signature. Entering the API key again is not
  needed. If an item is missing or the Keychain is locked, Settings → Models
  shows the exact error.
- Models: Settings → Voice shows installed languages from disk; if a pack file
  is missing, use Install missing language (no need to reinstall the kit).

## v2 permission identity changes

The v2 interactive layer moved every TCC-sensitive operation into the app
process: microphone capture (`cpal` + `AVCaptureDevice` authorization with
`NSMicrophoneUsageDescription` in Info.plist), AX observation/actions, menu
mining (`AXMenuBar`), app launch waiting, and the Teach-mode event tap. The
old Swift `alterc-system` helper and the four `ui-*` sidecars are no longer
used by the default planner, are not copied into the release bundle, and are
kept only under `ALTERC_LEGACY_UI=1` for local debugging. This removes the
"terminal works, app fails" mismatch where a helper inherited a different
responsible-process identity.

Settings → Permissions now shows the bundle path/bundle id/version, codesign
identifier/authorities/team/designated requirement, duplicate app copies with
the same bundle id, and warnings for a bare binary or ad-hoc signature. Each
service shows raw status plus an in-process probe; **Reset & Re-grant** runs
`tccutil reset <Service> <bundle-id>` only for `xyz.altermode.alterc` or
`xyz.altermode.alterc.dev` and relaunches. The 300 ms microphone probe runs on
explicit Refresh/Grant, not in background polling. The dev bundle
(`dist/AlterC Dev.app`, id `xyz.altermode.alterc.dev`, local signing) is
separate from release so testing does not duplicate or reset release TCC rows.

## 2.0.0 release

AlterC 2.0.0 continues signing with the same stable self-signed
`AlterC Release Signing` identity and keeps the same data locations and
bundle id (`xyz.altermode.alterc`). Existing 1.0.3 TCC grants and Keychain
items remain valid because the designated requirement is unchanged; the
microphone and AX/menu actions now run in the app process rather than through
helper binaries. The release bundle requires macOS 14 Sonoma or newer and
contains no sidecars or model weights.


## 2.1.0 release

AlterC 2.1.0 keeps the same stable self-signed `AlterC Release Signing`
identity, bundle id (`xyz.altermode.alterc`), designated requirement, macOS 14
minimum and data locations as 2.0.0. Existing grants and Keychain items remain
valid. The app bundle adds Reminders usage strings
(`NSRemindersFullAccessUsageDescription`, `NSRemindersUsageDescription`) and
`NSAppleEventsUsageDescription` to Info.plist; macOS shows a new Reminders TCC
row the first time a reminder is requested. If it was denied, use Settings →
Permissions → Reminders → Open Settings or Reset Reminders, which resets only
AlterC's own bundle id. No model weights, judge runtime or helper binaries are
added to the bundle.


## 2.2.0 release

AlterC 2.2.0 keeps the same stable self-signed `AlterC Release Signing`
identity, bundle id (`xyz.altermode.alterc`), designated requirement, macOS 14
minimum and data locations as 2.1.0. Existing grants, Keychain items, config,
history and optional models remain valid. Info.plist usage descriptions are
unchanged from 2.1.0; the app bundle still contains no model weights, judge
runtime or helper binaries. New History/config fields (`TaskSession.interaction`
and `HistorySession.interaction`) are `serde(default)` so 2.1.0 files load
without reset.
