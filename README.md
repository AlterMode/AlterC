# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** is a local-first command layer and interactive desktop assistant for macOS. Press a shortcut, type, or speak, and AlterC turns the request into a verified action on your Mac — from deterministic local workflows to multi-step sessions with your own AI provider.

Built by [AlterMode](https://altermode.xyz). Free software under AGPL-3.0-or-later.

![AlterC dock with the command “set volume to 60%” and the verified report card](docs/assets/screenshots/hero-en.png)

## What it does

Mac automation usually means either memorized shortcuts or an assistant that clicks blindly. AlterC sits in between: a small floating dock catches a command from your keyboard, voice, or copied screen text; local rules and workflows run with a real check when they can; everything else becomes an interactive session with a planner you control. Nothing is reported as done unless the result was verified.

- **Summon it anywhere.** A global shortcut opens the ink dock on the current screen; type, paste, or use the mic.
- **Interactive sessions, not one-shot prompts.** Follow-ups keep the last six accepted exchanges as context, and a message sent while a task runs steers its next step. Adaptive budgets pause for an explicit **Continue** on soft limits or no-progress rounds and never exceed hard caps; watchers can wait locally on window, element, app, region, timer or hotkey conditions without calling the planner.
- **Teach by demo, then verify.** Settings → Skills records clicks, keys and app switches in-process, enriches them with Accessibility metadata, and never stores secure-field characters or screenshots. A demo compiles to a **Draft** skill; only an independent **Test & verify** run with all-passing evidence promotes it to **Verified**. History adds **Run again** and **Teach from this**.
- **Speak on-device, optionally hands-free.** TinyASR language packs run locally, detect the spoken language on every recording, and run a fresh voice command automatically; a transcript appended to an existing draft waits for you to edit and send. Opt-in **Hands-free sessions** open the microphone only while Listening and keep it closed (and call no planner) while Waiting; optional read-aloud uses the آوا/tiny-ava voice.
- **Event-driven live sessions.** Multi-turn waits use a general interaction runtime: a WaitSet combines window/AX/focus/region/timer/hotkey/user-input/external-change conditions with stability and debounce, targets a stable window across focus changes and popups, and wakes with a real reason. Waiting consumes no planner calls, tokens, microphone or active budget; external changes invalidate old snapshots, side effects are ledgered against replay, and the live panel shows waiting/paused state with Pause, Continue, Take over and Stop. Settings → History shows a compact wait/wake timeline and Resume for paused sessions.
- **Verified local workflows and native Reminders.** Appearance, Settings panes, opening or focusing apps, volume changes and the built-in Docs Pack run on your Mac before any model or network call. Deterministic rules handle parameterless settings/appearance intents in English, Persian, Arabic and Chinese with no model or download. Requests such as “remind me in 20 minutes to call Ali” create a native Reminders item in-process through EventKit without a planner.
- **Typed Chess, hands-free Chess.** A concrete move such as `e2 to e4` or `e2 به e4` launches Chess and plays one calibrated move with no microphone and no planner call; a play request without a move reports the calibration state instead of guessing. Hands-free sessions stay opt-in. Calibrate the board once with `AlterC --calibrate-chess <x> <y> <w> <h>`.
- **Bring your own model or use Ollama.** Add an OpenAI-compatible or Anthropic key (stored in macOS Keychain), or enable local Ollama. Provider tuning covers token limits, reasoning effort, temperature and extra body fields; token usage appears in logs. Screenshots stay off unless both `privacy.share_screenshots` and the provider's vision setting are enabled and a tool explicitly requests one.
- **Permissions Doctor and in-process automation.** Accessibility, menu actions, input, microphone, screenshots and Teach all run inside AlterC.app; the release bundle carries no helper binaries or model weights. Settings → Permissions shows bundle/signature identity, duplicate-copy and ad-hoc warnings, live probes for Screen Recording, Accessibility, Microphone, Input Monitoring and Reminders, and per-service reset buttons for AlterC's own bundle id.
- **Optional agent bridge.** A stdio MCP server exposes local workflow, URL and recipe tools; legacy sidecar tools stay hidden unless `ALTERC_LEGACY_UI=1`. It is off until you enable it in Settings.
- **Local first.** No telemetry, no upload, no in-app auto-update endpoint. Interface in English, Persian, Arabic and Chinese with RTL/LTR, light/dark themes, keyboard navigation and Reduce Motion.

## Download and install

Requires a Mac with Apple silicon (arm64) running macOS 14 Sonoma or newer.

**Homebrew:**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # Homebrew 7+ trust gate for third-party taps
brew install --cask alterc
```

The tap lives at [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc). Or install in one line with `brew install --cask AlterMode/alterc/alterc`. Update with `brew upgrade --cask alterc`; remove with `brew uninstall --cask alterc` (`brew uninstall --zap --cask alterc` also removes config, history and downloaded voice models).

**DMG or ZIP from GitHub Releases:**

1. Open [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) and download the latest **DMG** (`AlterC-<version>-macos-arm64.dmg`) — or the ZIP. Every release also includes `SHA256SUMS-<version>.txt` and the corresponding source archive.
2. Open the DMG and drag **AlterC** into Applications.
3. First launch: public builds are not notarized yet, so macOS Gatekeeper may block the app. Open **System Settings → Privacy & Security → Open Anyway**, or right-click `AlterC.app` → **Open**. Homebrew installs normally avoid the browser quarantine flag; if a Homebrew install is still blocked, use Open Anyway once. Since 1.0.3, releases share one stable signing identity so later updates keep their permissions; upgrading from 1.0.0–1.0.2 may require one final permission grant or Keychain **Allow** prompt.
4. Follow the four-step welcome: choose the voice languages to download (or skip), record a global shortcut (⌃⌥C is suggested), and open AlterC. You can rerun it later from Settings → General → **Run welcome again**.
5. In **Settings → Permissions**, grant Screen Recording, Accessibility, Microphone, Input Monitoring (Teach mode) and Reminders (native reminders) when needed. Screen Recording takes effect after **Relaunch AlterC**; some workflows also ask for Automation. The page shows in-process probes and lets you reset or re-grant one service for AlterC's own bundle id.

No account or API key is needed to start. Local commands and workflows work offline — try `help`, `dark mode`, or `recipe list`. Voice packs and optional models download only after you press Install.

## Documentation

Guides, reference and troubleshooting live in the **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)**:

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — Homebrew or DMG install, onboarding, permissions
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, voice input, tasks, reports and pause/continue
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — the nine Settings sections
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR packs, language detection, read-aloud and hands-free sessions
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, cloud keys, planner tools, budgets and privacy gate
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — local rules, Docs Pack, Reminders and learned recipes
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — Teach-by-demo recording, Draft/Verified skills, Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — sessions, watchers, hands-free voice, Chess calibration
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — optional stdio MCP server and its default tools
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — what is stored, where, and uninstall steps
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — commands, shortcuts, permissions and limits
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) and [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## For developers

Build, test, packaging, signing, release workflows, the in-process GUI backend and sessions/skills notes are in [DEVELOPMENT.md](DEVELOPMENT.md). Contribution rules are in [CONTRIBUTING.md](CONTRIBUTING.md) and security reports in [SECURITY.md](SECURITY.md). The legacy sidecar helpers (only for `ALTERC_LEGACY_UI=1` debugging) are described in [SKILL.md](SKILL.md).

## License

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Licensed under **AGPL-3.0-or-later**; see [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party components keep their own licenses ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Release binaries ship with the corresponding source archive from the same tag.
