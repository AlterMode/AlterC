# AlterC

[English](README.md) | [فارسی](README.fa.md) | [العربية](README.ar.md) | [简体中文](README.zh-CN.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [Türkçe](README.tr.md)

**AlterC** est une couche de commandes locale d'abord et un assistant de bureau interactif pour macOS. Appuyez sur un raccourci, tapez ou parlez : AlterC transforme la demande en action vérifiée sur votre Mac — des workflows locaux déterministes aux sessions multi-étapes avec votre propre fournisseur d'IA.

Créé par [AlterMode](https://altermode.xyz). Logiciel libre sous AGPL-3.0-or-later.

![Le dock AlterC avec la commande « set volume to 60% » et la carte de rapport vérifiée](docs/assets/screenshots/hero-fr.png)

## Ce qu'il fait

L'automatisation du Mac se résume souvent soit à des raccourcis à mémoriser, soit à un assistant qui clique à l'aveugle. AlterC se place entre les deux : un petit dock flottant reçoit une commande au clavier, à la voix ou depuis un texte capturé à l'écran, exécute les règles et workflows locaux avec une vérification réelle quand c'est possible, et transforme le reste en session interactive avec un planificateur que vous contrôlez. Rien n'est annoncé comme terminé sans vérification du résultat.

- **Appelez-le partout.** Un raccourci global ouvre le dock sombre sur l'écran courant ; tapez, collez ou utilisez le micro.
- **Des sessions interactives, pas des prompts isolés.** Les relances gardent les six derniers échanges acceptés comme contexte, et un message envoyé pendant qu'une tâche s'exécute pilote l'étape suivante. Les budgets adaptatifs mettent en pause et attendent un **Continue** explicite sur les limites souples ou les tours sans progrès, sans jamais dépasser les plafonds durs ; les observateurs peuvent attendre localement une fenêtre, un élément, une application, une région, un minuteur ou un raccourci sans appeler le planificateur.
- **Apprenez par démonstration, puis vérifiez.** Settings → Skills enregistre clics, touches et changements d'application dans le processus, les enrichit avec les métadonnées d'accessibilité, et ne stocke jamais les caractères des champs sécurisés ni de capture d'écran. Une démo est compilée en compétence **Draft** ; seule une exécution indépendante **Test & verify** avec toutes les preuves au vert la promeut en **Verified**. L'historique ajoute **Run again** et **Teach from this**.
- **Parlez sur l'appareil, en mains libres si vous voulez.** Les packs TinyASR tournent en local, détectent la langue de chaque enregistrement et exécutent automatiquement une nouvelle commande vocale ; une transcription ajoutée à un brouillon existant attend votre modification et votre envoi. Les **Hands-free sessions** optionnelles n'ouvrent le micro que pendant Listening et le gardent fermé (sans appeler le planificateur) pendant Waiting ; la lecture vocale par آوا/tiny-ava est optionnelle.
- **Workflows locaux vérifiés et Rappels natifs.** Apparence, panneaux Settings, ouverture ou focus d'applications, volume et Docs Pack intégré s'exécutent sur votre Mac avant tout appel à un modèle ou au réseau. Des règles déterministes traitent les intentions de réglages/apparence sans paramètre en anglais, persan, arabe et chinois sans modèle ni téléchargement. Une demande comme « remind me in 20 minutes to call Ali » crée un rappel natif dans le processus via EventKit, sans planificateur.
- **Échecs typés et échecs en mains libres.** Un coup concret comme `e2 to e4` ou `e2 به e4` lance Chess et joue un coup calibré sans micro ni appel au planificateur ; une demande de partie sans coup affiche l'état de calibration plutôt que de deviner. Les sessions mains libres restent optionnelles. Calibrez l'échiquier une fois avec `AlterC --calibrate-chess <x> <y> <w> <h>`.
- **Votre propre modèle ou Ollama.** Ajoutez une clé OpenAI-compatible ou Anthropic (stockée dans le trousseau macOS), ou activez Ollama en local. Le réglage du fournisseur couvre les limites de tokens, l'effort de raisonnement, la température et des champs body supplémentaires ; l'usage des tokens apparaît dans les logs. Les captures d'écran restent désactivées sauf si `privacy.share_screenshots` et le réglage vision du fournisseur sont tous deux activés et qu'un outil en demande explicitement une.
- **Permissions Doctor et automatisation dans le processus.** Accessibilité, actions de menu, saisie, micro, captures et Teach tournent tous dans AlterC.app ; le bundle de version ne contient aucun binaire auxiliaire ni poids de modèle. Settings → Permissions affiche l'identité du bundle et de la signature, les avertissements de copie en double ou ad-hoc, des sondes réelles pour Enregistrement d'écran, Accessibilité, Microphone, Surveillance de l'entrée et Rappels, et des boutons de réinitialisation par service pour le seul identifiant de bundle d'AlterC.
- **Pont agent optionnel.** Un serveur MCP stdio expose les outils locaux de workflow, URL et recettes ; les outils sidecar hérités restent masqués sauf avec `ALTERC_LEGACY_UI=1`. Il reste désactivé jusqu'à activation dans Settings.
- **Local d'abord.** Pas de télémétrie, pas d'envoi, pas de mise à jour automatique intégrée. Interface en anglais, persan, arabe et chinois avec RTL/LTR, thèmes clair/sombre, navigation clavier et Reduce Motion.

## Télécharger et installer

Nécessite un Mac Apple silicon (arm64) sous macOS 14 Sonoma ou version ultérieure.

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
3. Premier lancement : les versions publiques ne sont pas encore notariées, Gatekeeper peut donc bloquer l'app. Ouvrez **System Settings → Privacy & Security → Open Anyway**, ou faites un clic droit sur `AlterC.app` puis **Open**. Les installations Homebrew n'ont normalement pas l'attribut de quarantaine du navigateur ; si une installation Homebrew reste bloquée, utilisez Open Anyway une fois. Depuis la 1.0.3, les versions partagent une identité de signature stable : les mises à jour suivantes conservent leurs autorisations ; passer de 1.0.0 à 1.0.2 peut demander une dernière autorisation ou une invite **Allow** du trousseau.
4. Suivez l'accueil en quatre étapes : choisissez les langues vocales à télécharger (ou passez), enregistrez un raccourci global (⌃⌥C est proposé), puis ouvrez AlterC. Vous pouvez le relancer depuis `Settings → General → Run welcome again`.
5. Dans **Settings → Permissions**, accordez Enregistrement d'écran, Accessibilité, Microphone, Surveillance de l'entrée (mode Teach) et Rappels (rappels natifs) si besoin. L'enregistrement d'écran prend effet après **Relaunch AlterC** ; certains workflows demandent aussi Automation. La page affiche des sondes dans le processus et permet de réinitialiser ou réautoriser un service pour le seul identifiant de bundle d'AlterC.

Aucun compte ni clé API n'est nécessaire pour commencer. Les commandes et workflows locaux fonctionnent hors ligne — essayez `help`, `dark mode` ou `recipe list`. Les packs vocaux et modèles optionnels ne se téléchargent qu'après avoir cliqué sur Install.

## Documentation

Les guides, la référence et le dépannage sont dans le **[wiki AlterC](https://github.com/AlterMode/alterc/wiki)** (en anglais pour l'instant ; les traductions arriveront ensuite) :

- [Getting Started](https://github.com/AlterMode/alterc/wiki/Getting-Started) — installation Homebrew ou DMG, accueil, autorisations
- [Using AlterC](https://github.com/AlterMode/alterc/wiki/Using-AlterC) — dock, saisie vocale, tâches, rapports et pause/continue
- [Settings](https://github.com/AlterMode/alterc/wiki/Settings) — les neuf sections des réglages
- [Voice & Speech](https://github.com/AlterMode/alterc/wiki/Voice-and-Speech) — packs TinyASR, détection de langue, lecture vocale et sessions mains libres
- [Models & Providers](https://github.com/AlterMode/alterc/wiki/Models-and-Providers) — Ollama, clés cloud, outils du planificateur, budgets et filtre de confidentialité
- [Recipes & Workflows](https://github.com/AlterMode/alterc/wiki/Recipes-and-Workflows) — règles locales, Docs Pack, Rappels et recettes
- [Skills & Teach](https://github.com/AlterMode/alterc/wiki/Skills-and-Teach) — démonstration Teach, compétences Draft/Verified, Test & verify
- [Sessions & Chess](https://github.com/AlterMode/alterc/wiki/Sessions-and-Chess) — sessions, observateurs, voix mains libres, calibration des échecs
- [Agents & MCP](https://github.com/AlterMode/alterc/wiki/Agents-and-MCP) — serveur MCP stdio optionnel et ses outils par défaut
- [Privacy & Data](https://github.com/AlterMode/alterc/wiki/Privacy-and-Data) — ce qui est stocké, où, et comment désinstaller
- [Reference](https://github.com/AlterMode/alterc/wiki/Reference) — commandes, raccourcis, autorisations et limites
- [Troubleshooting](https://github.com/AlterMode/alterc/wiki/Troubleshooting) et [FAQ](https://github.com/AlterMode/alterc/wiki/FAQ)

## Pour les développeurs

Compilation, tests, packaging, signature, publication, backend GUI dans le processus et notes sessions/compétences : [DEVELOPMENT.md](DEVELOPMENT.md). Règles de contribution : [CONTRIBUTING.md](CONTRIBUTING.md) ; signalement de sécurité : [SECURITY.md](SECURITY.md). Les outils sidecar hérités (uniquement pour le débogage `ALTERC_LEGACY_UI=1`) sont décrits dans [SKILL.md](SKILL.md).

## Licence

AlterC — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani), AlterMode. Sous **AGPL-3.0-or-later** ; voir [LICENSE](LICENSE) et [NOTICE](NOTICE). Les composants tiers gardent leurs propres licences ([THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)). Chaque binaire publié est accompagné de l'archive source du même tag.
