# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** ist eine lokale Kommandoebene und ein interaktiver Desktop-Assistent für macOS. Drücke einen Kurzbefehl, tippe oder sprich, und AlterC macht daraus eine geprüfte Aktion auf deinem Mac — von deterministischen lokalen Workflows bis zu mehrstufigen Sitzungen mit deinem eigenen KI-Anbieter.

Entwickelt von [AlterMode](https://altermode.xyz). Freie Software unter AGPL-3.0-or-later.

![AlterC-Dock mit dem Befehl „set volume to 60%“ und der geprüften Berichtskarte](docs/assets/screenshots/hero-de.png)

## Was es macht

Mac-Automatisierung heißt meistens entweder auswendig gelernte Kurzbefehle oder ein Assistent, der blind klickt. AlterC liegt dazwischen: Ein kleines schwebendes Dock nimmt einen Befehl per Tastatur, Sprache oder Text aus einem Screenshot an, führt lokale Regeln und Workflows mit echter Prüfung aus, wenn es geht, und macht daraus sonst eine interaktive Sitzung mit einem Planer, den du kontrollierst. Nichts gilt als erledigt, bevor das Ergebnis geprüft wurde.

- **Überall aufrufen.** Ein globaler Kurzbefehl öffnet das dunkle Dock auf dem aktuellen Bildschirm; tippe, füge ein oder nutze das Mikrofon.
- **Interaktive Sitzungen statt einmaliger Prompts.** Folgeanfragen behalten die letzten sechs angenommenen Austausche als Kontext, und eine Nachricht während einer laufenden Aufgabe steuert den nächsten Schritt. Adaptive Budgets pausieren bei weichen Grenzen oder Runden ohne Fortschritt und warten auf ein ausdrückliches **Continue**, ohne harte Obergrenzen je zu überschreiten; Watcher können lokal auf Fenster-, Element-, App-, Bereichs-, Timer- oder Hotkey-Bedingungen warten, ohne den Planer aufzurufen.
- **Per Demo lehren, dann verifizieren.** Settings → Skills zeichnet Klicks, Tasten und App-Wechsel im Prozess auf, reichert sie mit Accessibility-Metadaten an und speichert niemals Zeichen aus sicheren Feldern oder Screenshots. Eine Demo wird zu einem **Draft**-Skill kompiliert; erst ein unabhängiger **Test & verify**-Lauf mit durchweg bestandenen Belegen macht ihn **Verified**. Die Historie ergänzt **Run again** und **Teach from this**.
- **Auf dem Gerät sprechen, optional freihändig.** TinyASR-Sprachpakete laufen lokal, erkennen die Sprache jeder Aufnahme und führen einen neuen Sprachbefehl automatisch aus; an einen vorhandenen Entwurf angehängter Text wartet auf Bearbeitung und Senden. Optionale **Hands-free sessions** öffnen das Mikrofon nur während Listening und halten es während Waiting geschlossen (und rufen keinen Planer auf); optionales Vorlesen nutzt آوا/tiny-ava.
- **Geprüfte lokale Workflows und native Erinnerungen.** Erscheinungsbild, Settings-Bereiche, Apps öffnen oder fokussieren, Lautstärke und das eingebaute Docs Pack laufen auf deinem Mac, bevor ein Modell oder Netzwerk aufgerufen wird. Deterministische Regeln erledigen parameterlose Einstellungs-/Erscheinungsabsichten auf Englisch, Persisch, Arabisch und Chinesisch ohne Modell oder Download. Anfragen wie „remind me in 20 minutes to call Ali“ erstellen im Prozess über EventKit eine native Erinnerung, ohne Planer.
- **Getipptes Schach und freihändiges Schach.** Ein konkreter Zug wie `e2 to e4` oder `e2 به e4` startet Chess und führt einen kalibrierten Zug ohne Mikrofon und ohne Planeraufruf aus; eine Spielanfrage ohne Zug meldet den Kalibrierungszustand statt zu raten. Freihändige Sitzungen bleiben optional. Kalibriere das Brett einmal mit `AlterC --calibrate-chess <x> <y> <w> <h>`.
- **Eigenes Modell mitbringen oder Ollama nutzen.** Füge einen OpenAI-kompatiblen oder Anthropic-Schlüssel hinzu (im macOS-Schlüsselbund gespeichert) oder aktiviere lokales Ollama. Provider-Tuning deckt Token-Grenzen, Reasoning-Aufwand, Temperatur und zusätzliche Body-Felder ab; Token-Nutzung erscheint in den Logs. Screenshots bleiben aus, solange nicht `privacy.share_screenshots` und die Vision-Einstellung des Providers aktiv sind und ein Tool sie ausdrücklich anfordert.
- **Permissions Doctor und Automatisierung im Prozess.** Accessibility, Menüaktionen, Eingabe, Mikrofon, Screenshots und Teach laufen alle in AlterC.app; das Release-Bundle enthält keine Hilfsbinaries und keine Modellgewichte. Settings → Permissions zeigt Bundle-/Signaturidentität, Warnungen zu doppelten Kopien und ad-hoc-Builds, Live-Probes für Bildschirmaufnahme, Bedienungshilfen, Mikrofon, Eingabeüberwachung und Erinnerungen sowie Reset-Buttons je Dienst nur für AlterCs eigene Bundle-ID.
- **Optionale Agent-Brücke.** Ein stdio-MCP-Server stellt lokale Workflow-, URL- und Rezeptwerkzeuge bereit; alte Sidecar-Werkzeuge bleiben verborgen, außer mit `ALTERC_LEGACY_UI=1`. Er bleibt deaktiviert, bis du ihn in Settings einschaltest.
- **Lokal zuerst.** Keine Telemetrie, kein Upload, kein eingebauter Auto-Update-Endpunkt. Oberfläche auf Englisch, Persisch, Arabisch und Chinesisch mit RTL/LTR, hellem/dunklem Theme, Tastaturnavigation und Reduce Motion.

## Herunterladen und installieren

Erfordert einen Mac mit Apple silicon (arm64) und macOS 14 Sonoma oder neuer.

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
3. Erster Start: Öffentliche Builds sind noch nicht notarisiert, deshalb kann Gatekeeper die App blockieren. Öffne **System Settings → Privacy & Security → Open Anyway** oder klicke mit der rechten Maustaste auf `AlterC.app` → **Open**. Homebrew-Installationen tragen normalerweise kein Browser-Quarantäne-Flag; wenn eine Homebrew-Installation trotzdem blockiert wird, nutze einmal Open Anyway. Ab 1.0.3 teilen sich Releases eine stabile Signaturidentität, sodass spätere Updates ihre Berechtigungen behalten; ein Upgrade von 1.0.0–1.0.2 kann eine letzte Berechtigungserteilung oder eine **Allow**-Abfrage für den Schlüsselbund erfordern.
4. Folge der Einrichtung in vier Schritten: Wähle Sprachen zum Herunterladen (oder überspringe sie), nehme einen globalen Kurzbefehl auf (⌃⌥C wird vorgeschlagen) und öffne AlterC. Später kannst du sie über `Settings → General → Run welcome again` erneut starten.
5. Erteile in **Settings → Permissions** bei Bedarf Bildschirmaufnahme, Bedienungshilfen, Mikrofon, Eingabeüberwachung (Teach-Modus) und Erinnerungen (native Erinnerungen). Bildschirmaufnahme wirkt erst nach **Relaunch AlterC**; manche Workflows brauchen zusätzlich Automation. Die Seite zeigt In-Process-Probes und erlaubt Reset bzw. erneutes Erteilen für einzelne Dienste nur für AlterCs eigene Bundle-ID.

Für den Start sind weder Konto noch API-Schlüssel nötig. Lokale Befehle und Workflows funktionieren offline — probiere `help`, `dark mode` oder `recipe list`. Sprachpakete und optionale Modelle werden erst nach Klick auf Install heruntergeladen.

## Dokumentation

Anleitungen, Referenz und Fehlerbehebung stehen im **[AlterC-Wiki](https://github.com/AlterMode/alterc/wiki)** (vorerst auf Englisch, Übersetzungen folgen):

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — Homebrew- oder DMG-Installation, Einrichtung, Berechtigungen
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — Dock, Spracheingabe, Aufgaben, Berichte und Pause/Continue
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — die neun Einstellungsbereiche
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — TinyASR-Pakete, Spracherkennung, Vorlesen und Hands-free-Sitzungen
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, Cloud-Schlüssel, Planer-Werkzeuge, Budgets und Datenschutz-Gate
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — lokale Regeln, Docs Pack, Erinnerungen und Rezepte
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — Demo-Aufzeichnung, Draft/Verified-Skills, Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — Sitzungen, Watcher, freihändige Sprache, Schach-Kalibrierung
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — optionaler stdio-MCP-Server und seine Standardwerkzeuge
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — was wo gespeichert wird und wie man deinstalliert
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — Befehle, Kurzbefehle, Berechtigungen und Grenzen
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) und [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Für Entwickler

Bauen, testen, Paketierung, Signierung, Release-Workflows, der In-Process-GUI-Backend und Notizen zu Sitzungen/Skills stehen in [DEVELOPMENT.md](DEVELOPMENT.md). Beitragsregeln in [CONTRIBUTING.md](CONTRIBUTING.md), Sicherheitsmeldungen in [SECURITY.md](SECURITY.md). Die alten Sidecar-Helfer (nur zum Debuggen mit `ALTERC_LEGACY_UI=1`) sind in [SKILL.md](SKILL.md) beschrieben.

## Lizenz

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Lizenziert unter **AGPL-3.0-or-later**; siehe [LICENSE](LICENSE) und [NOTICE](NOTICE). Drittanbieterkomponenten behalten ihre eigenen Lizenzen ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Jeder Binärrelease enthält das Quellarchiv desselben Tags.
