# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** is a local-first command layer for macOS. Press a shortcut, type, or speak, and AlterC turns the request into a verified action on your Mac — from opening Settings panes and switching appearance to everyday tasks planned with your own AI provider.

Built by [AlterMode](https://altermode.xyz). Free software under AGPL-3.0-or-later.

![AlterC dock with the command “set volume to 25%” and the verified report card](docs/assets/screenshots/hero-en.png)

## What it does

Mac automation usually means either memorized shortcuts or an assistant that clicks blindly. AlterC sits in between: a small floating dock that catches a command from your keyboard, voice, or copied screen text, then runs a local workflow with a real check when it can, or hands the task to a planner you control when it can't. Nothing is reported as done unless the result was verified.

- **Summon it anywhere.** A global shortcut opens the ink dock on the current screen; type, paste, or use the mic.
- **Speak on-device.** TinyASR language packs run locally, detect the spoken language on every recording, and run a fresh voice command automatically; transcript text appended to an existing draft waits for you to edit and send. Optional read-aloud uses the آوا/tiny-ava voice.
- **Verified local workflows.** Dark/light appearance, Settings panes, opening or focusing apps, volume changes and the built-in Docs Pack run on your Mac before any model or network call. Failed checks show the real error.
- **Bring your own model.** Add an OpenAI-compatible or Anthropic key (stored in macOS Keychain), or enable local Ollama. Follow-ups keep the last six accepted exchanges as context, and a message sent while a task is running becomes a steering instruction for the next step. Successful tasks can be turned into learned recipes that wait for your confirmation.
- **Capture text from the screen.** Select a region; its OCR text is attached to your next prompt.
- **Optional agent bridge.** A stdio MCP server lets agent harnesses call AlterC's local workflows and tools; it stays off until you enable it in Settings.
- **Local first.** No telemetry, no upload, no auto-update endpoint. Interface in English, Persian, Arabic and Chinese with RTL/LTR, light/dark themes, keyboard navigation and Reduce Motion.

## Download and install

Requires a Mac with Apple silicon (arm64) running macOS 13 Ventura or newer.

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
3. First launch: public builds are not notarized yet, so macOS Gatekeeper may block the app. Open **System Settings → Privacy & Security → Open Anyway**, or right-click `AlterC.app` → **Open**. Homebrew installs normally avoid the browser quarantine flag; if a Homebrew install is still blocked, use Open Anyway once or reinstall with `brew install --cask --no-quarantine alterc`. From 1.0.3, releases share one stable signing identity so later updates keep their permissions; upgrading from 1.0.0–1.0.2 may require one final permission grant or Keychain **Allow** prompt.
4. Follow the four-step welcome: choose the voice languages to download (or skip), record a global shortcut (⌃⌥C is suggested), and open AlterC. You can rerun it later from Settings → General → **Run welcome again**.
5. In **Settings → Permissions**, grant Screen Recording, Accessibility and Microphone when needed. Screen Recording takes effect after **Relaunch AlterC**; some workflows also ask for Automation.

No account or API key is needed to start. Local commands and workflows work offline — try `help`, `dark mode`, or `recipe list`. Voice packs and optional models download only after you press Install.

## Documentation

Guides, reference and troubleshooting live in the **[AlterC Wiki](https://github.com/AlterMode/alterc/wiki)**:

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — install, onboarding, permissions
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, voice input, tasks and reports
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — the eight Settings sections
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR packs, language detection, read-aloud
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, cloud keys, model requirements
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — local commands, Docs Pack, learned recipes
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — optional stdio MCP server
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — what is stored, where, and uninstall steps
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — commands, shortcuts, limits
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) and [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## For developers

Build, test, UI audit, packaging, signing and release workflows are in [DEVELOPMENT.md](DEVELOPMENT.md). Contribution rules are in [CONTRIBUTING.md](CONTRIBUTING.md), security reports in [SECURITY.md](SECURITY.md), and the macOS sidecar skill for agents in [SKILL.md](SKILL.md).

## License

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Licensed under **AGPL-3.0-or-later**; see [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party components keep their own licenses ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Release binaries ship with the corresponding source archive from the same tag.
