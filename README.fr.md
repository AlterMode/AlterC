# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** est une couche de commandes locale d'abord pour macOS. Appuyez sur un raccourci, tapez ou parlez : AlterC transforme la demande en action vérifiée sur votre Mac — de l'ouverture des panneaux Réglages ou du changement d'apparence aux tâches du quotidien planifiées avec votre propre fournisseur d'IA.

Créé par [AlterMode](https://altermode.xyz). Logiciel libre sous AGPL-3.0-or-later.

![Le dock AlterC avec la commande « set volume to 25% » et la carte de rapport vérifiée](docs/assets/screenshots/hero-fr.png)

## Ce qu'il fait

L'automatisation du Mac se résume souvent soit à des raccourcis à mémoriser, soit à un assistant qui clique à l'aveugle. AlterC se place entre les deux : un petit dock flottant reçoit une commande au clavier, à la voix ou depuis un texte capturé à l'écran, exécute un workflow local avec une vérification réelle quand c'est possible, sinon confie la tâche à un planificateur que vous contrôlez. Rien n'est annoncé comme terminé sans vérification du résultat.

- **Appelez-le partout.** Un raccourci global ouvre le dock sombre sur l'écran courant ; tapez, collez ou utilisez le micro.
- **Parlez sur l'appareil.** Les packs de langue TinyASR tournent en local, détectent la langue de chaque enregistrement et exécutent automatiquement une nouvelle commande vocale ; le texte ajouté à un brouillon existant attend votre modification et votre envoi. La lecture vocale avec آوا/tiny-ava est optionnelle.
- **Workflows locaux vérifiés.** Apparence clair/sombre, panneaux Réglages, ouverture ou focus d'applications, volume et Docs Pack intégré s'exécutent sur votre Mac avant tout appel à un modèle ou au réseau ; un échec de vérification affiche la vraie erreur.
- **Votre propre modèle.** Ajoutez une clé OpenAI-compatible ou Anthropic (stockée dans le trousseau macOS), ou activez Ollama en local. Les relances gardent les six derniers échanges acceptés comme contexte, et un message envoyé pendant qu'une tâche s'exécute devient une instruction de pilotage pour l'étape suivante. Une tâche réussie peut devenir une recette apprise qui attend votre confirmation avant de s'exécuter.
- **Texte depuis l'écran.** Sélectionnez une zone ; son texte OCR est joint à votre prochaine demande.
- **Pont agent optionnel.** Un serveur MCP stdio permet aux harnais d'agents d'appeler les workflows et outils locaux d'AlterC ; il reste désactivé jusqu'à activation dans Settings.
- **Local d'abord.** Pas de télémétrie, pas d'envoi, pas de point de mise à jour automatique. Interface en anglais, persan, arabe et chinois avec RTL/LTR, thèmes clair/sombre, navigation clavier et Reduce Motion.

## Télécharger et installer

Nécessite un Mac Apple silicon (arm64) sous macOS 13 Ventura ou version ultérieure.

**Homebrew :**

```sh
brew tap AlterMode/alterc
brew trust altermode/alterc   # validation du tap tiers dans Homebrew 7+
brew install --cask alterc
```

Le tap est sur [AlterMode/homebrew-alterc](https://github.com/AlterMode/homebrew-alterc). Vous pouvez aussi installer en une ligne avec `brew install --cask AlterMode/alterc/alterc`. Mettez à jour avec `brew upgrade --cask alterc` ; désinstallez avec `brew uninstall --cask alterc` (`brew uninstall --zap --cask alterc` supprime aussi la config, l'historique et les modèles vocaux téléchargés).

**DMG ou ZIP depuis GitHub Releases :**

1. Ouvrez [GitHub Releases](https://github.com/AlterMode/alterc/releases/latest) et téléchargez le dernier **DMG** (`AlterC-<version>-macos-arm64.dmg`) ou le ZIP. Chaque version inclut aussi `SHA256SUMS-<version>.txt` et l'archive source correspondante.
2. Ouvrez le DMG et glissez **AlterC** dans Applications.
3. Premier lancement : les versions publiques ne sont pas encore notariées, Gatekeeper peut donc bloquer l'app. Ouvrez **System Settings → Privacy & Security → Open Anyway**, ou faites un clic droit sur `AlterC.app` puis **Open**. Les installations Homebrew n'ont normalement pas l'attribut de quarantaine du navigateur ; si une installation Homebrew reste bloquée, utilisez Open Anyway une fois ou réinstallez avec `brew install --cask --no-quarantine alterc`. Depuis la 1.0.3, les versions partagent une identité de signature stable : les mises à jour suivantes conservent leurs autorisations ; passer de 1.0.0 à 1.0.2 peut demander une dernière autorisation ou une invite **Allow** du trousseau.
4. Suivez l'accueil en quatre étapes : choisissez les langues vocales à télécharger (ou passez), enregistrez un raccourci global (⌃⌥C est proposé), puis ouvrez AlterC. Vous pouvez le relancer depuis `Settings → General → Run welcome again`.
5. Dans **Settings → Permissions**, accordez l'enregistrement d'écran, l'accessibilité et le micro si besoin. L'enregistrement d'écran prend effet après **Relaunch AlterC** ; certains workflows demandent aussi Automation.

Aucun compte ni clé API n'est nécessaire pour commencer. Les commandes et workflows locaux fonctionnent hors ligne — essayez `help`, `dark mode` ou `recipe list`. Les packs vocaux et modèles optionnels ne se téléchargent qu'après avoir cliqué sur Install.

## Documentation

Les guides, la référence et le dépannage sont dans le **[wiki AlterC](https://github.com/AlterMode/alterc/wiki)** (en anglais pour l'instant ; les traductions arriveront ensuite) :

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — installation, accueil, autorisations
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, saisie vocale, tâches et rapports
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — les huit sections des réglages
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — packs TinyASR, détection de langue, lecture vocale
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, clés cloud, prérequis des modèles
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — commandes locales, Docs Pack, recettes apprises
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — serveur MCP stdio optionnel
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — ce qui est stocké, où, et comment désinstaller
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — commandes, raccourcis, limites
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) et [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Pour les développeurs

Compilation, tests, audit d'interface, packaging, signature et publication : [DEVELOPMENT.md](DEVELOPMENT.md). Règles de contribution : [CONTRIBUTING.md](CONTRIBUTING.md) ; signalement de sécurité : [SECURITY.md](SECURITY.md) ; compétence des outils macOS pour agents : [SKILL.md](SKILL.md).

## Licence

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Sous **AGPL-3.0-or-later** ; voir [LICENSE](LICENSE) et [NOTICE](NOTICE). Les composants tiers gardent leurs propres licences ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Chaque binaire publié est accompagné de l'archive source du même tag.
