# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** ist eine lokale Kommandoebene für macOS. Drücke einen Kurzbefehl, tippe oder sprich, und AlterC macht daraus eine geprüfte Aktion auf deinem Mac — vom Öffnen von Einstellungsbereichen und dem Wechseln des Erscheinungsbilds bis zu Alltagsaufgaben, die mit deinem eigenen KI-Anbieter geplant werden.

Entwickelt von [AlterMode](https://altermode.xyz). Freie Software unter AGPL-3.0-or-later.

![AlterC-Dock mit dem Befehl „set volume to 25%“ und der geprüften Berichtskarte](docs/assets/screenshots/hero-de.png)

## Was es macht

Mac-Automatisierung heißt meistens entweder auswendig gelernte Kurzbefehle oder ein Assistent, der blind klickt. AlterC liegt dazwischen: Ein kleines schwebendes Dock nimmt einen Befehl per Tastatur, Sprache oder Text aus einem Screenshot an, führt einen lokalen Workflow mit echter Prüfung aus, wenn einer passt, und gibt die Aufgabe sonst an einen Planer weiter, den du kontrollierst. Nichts gilt als erledigt, bevor das Ergebnis geprüft wurde.

- **Überall aufrufen.** Ein globaler Kurzbefehl öffnet das dunkle Dock auf dem aktuellen Bildschirm; tippe, füge ein oder nutze das Mikrofon.
- **Auf dem Gerät sprechen.** TinyASR-Sprachpakete laufen lokal, erkennen die gesprochene Sprache bei jeder Aufnahme und führen einen neuen Sprachbefehl automatisch aus; Text, der an einen vorhandenen Entwurf angehängt wird, wartet auf deine Bearbeitung und das Senden. Vorlesen mit آوا/tiny-ava ist optional.
- **Geprüfte lokale Workflows.** Hell/Dunkel-Erscheinungsbild, Einstellungsbereiche, Apps öffnen oder fokussieren, Lautstärke und das eingebaute Docs Pack laufen auf deinem Mac, bevor ein Modell oder Netzwerk aufgerufen wird; fehlgeschlagene Prüfungen zeigen den echten Fehler.
- **Eigenes Modell mitbringen.** Füge einen OpenAI-kompatiblen oder Anthropic-Schlüssel hinzu (im macOS-Schlüsselbund gespeichert) oder aktiviere lokales Ollama. Folgeanfragen behalten die letzten sechs angenommenen Austausche als Kontext, und eine Nachricht, die während einer laufenden Aufgabe gesendet wird, wird als Steuerungsanweisung für den nächsten Schritt eingereiht. Erfolgreiche Aufgaben können zu gelernten Rezepten werden, die auf deine Bestätigung warten.
- **Text vom Bildschirm holen.** Wähle einen Bereich; sein OCR-Text wird an die nächste Anfrage angehängt.
- **Optionale Agent-Brücke.** Ein stdio-MCP-Server erlaubt Agent-Harnesses, lokale Workflows und Werkzeuge von AlterC aufzurufen; er bleibt deaktiviert, bis du ihn in Settings einschaltest.
- **Lokal zuerst.** Keine Telemetrie, kein Upload, kein Auto-Update-Endpunkt. Oberfläche auf Englisch, Persisch, Arabisch und Chinesisch mit RTL/LTR, hellem/dunklem Theme, Tastaturnavigation und Reduce Motion.

## Herunterladen und installieren

Erfordert einen Mac mit Apple silicon (arm64) und macOS 13 Ventura oder neuer.

**Homebrew:**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # Vertrauensabfrage für Dritt-Taps in Homebrew 7+
brew install --cask alterc
```

Der Tap liegt unter [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc). Alternativ in einer Zeile: `brew install --cask AlterMode/alterc/alterc`. Aktualisiere mit `brew upgrade --cask alterc`; deinstalliere mit `brew uninstall --cask alterc` (`brew uninstall --zap --cask alterc` entfernt auch Konfiguration, Verlauf und heruntergeladene Sprachmodelle).

**DMG oder ZIP von GitHub Releases:**

1. Öffne [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) und lade das neueste **DMG** (`AlterC-<version>-macos-arm64.dmg`) oder die ZIP herunter. Jede Version enthält außerdem `SHA256SUMS-<version>.txt` und das passende Quellarchiv.
2. Öffne das DMG und ziehe **AlterC** in den Programme-Ordner.
3. Erster Start: Öffentliche Builds sind noch nicht notarisiert, deshalb kann Gatekeeper die App blockieren. Öffne **System Settings → Privacy & Security → Open Anyway** oder klicke mit der rechten Maustaste auf `AlterC.app` → **Open**. Homebrew-Installationen tragen normalerweise kein Browser-Quarantäne-Flag; wenn eine Homebrew-Installation trotzdem blockiert wird, nutze einmal Open Anyway oder installiere neu mit `brew install --cask --no-quarantine alterc`. Ab 1.0.3 teilen sich Releases eine stabile Signaturidentität, sodass spätere Updates ihre Berechtigungen behalten; ein Upgrade von 1.0.0–1.0.2 kann eine letzte Berechtigungserteilung oder eine **Allow**-Abfrage für den Schlüsselbund erfordern.
4. Folge der Einrichtung in vier Schritten: Wähle Sprachen zum Herunterladen (oder überspringe sie), nehme einen globalen Kurzbefehl auf (⌃⌥C wird vorgeschlagen) und öffne AlterC. Später kannst du sie über `Settings → General → Run welcome again` erneut starten.
5. Erteile in **Settings → Permissions** bei Bedarf Bildschirmaufnahme, Bedienungshilfen und Mikrofon. Bildschirmaufnahme wirkt erst nach **Relaunch AlterC**; manche Workflows brauchen zusätzlich Automation.

Für den Start sind weder Konto noch API-Schlüssel nötig. Lokale Befehle und Workflows funktionieren offline — probiere `help`, `dark mode` oder `recipe list`. Sprachpakete und optionale Modelle werden erst nach Klick auf Install heruntergeladen.

## Dokumentation

Anleitungen, Referenz und Fehlerbehebung stehen im **[AlterC-Wiki](https://github.com/AlterMode/alterc/wiki)** (vorerst auf Englisch, Übersetzungen folgen):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — Installation, Einrichtung, Berechtigungen
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — Dock, Spracheingabe, Aufgaben und Berichte
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — die acht Einstellungsbereiche
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR-Pakete, Spracherkennung, Vorlesen
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, Cloud-Schlüssel, Modellanforderungen
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — lokale Befehle, Docs Pack, gelernte Rezepte
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — optionaler stdio-MCP-Server
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — was wo gespeichert wird und wie man deinstalliert
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — Befehle, Kurzbefehle, Grenzen
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) und [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Für Entwickler

Bauen, testen, UI-Audit, Paketierung, Signierung und Releases stehen in [DEVELOPMENT.md](DEVELOPMENT.md). Beitragsregeln in [CONTRIBUTING.md](CONTRIBUTING.md), Sicherheitsmeldungen in [SECURITY.md](SECURITY.md), der Skill für die macOS-Sidecars für Agenten in [SKILL.md](SKILL.md).

## Lizenz

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Lizenziert unter **AGPL-3.0-or-later**; siehe [LICENSE](LICENSE) und [NOTICE](NOTICE). Drittanbieterkomponenten behalten ihre eigenen Lizenzen ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Jeder Binärrelease enthält das Quellarchiv desselben Tags.
