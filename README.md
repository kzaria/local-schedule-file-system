<p align="center"><img src="assets/icon.png" width="96" alt="Icône Agenda"></p>

<h1 align="center">Agenda</h1>

<p align="center">Agenda et gestionnaire de tâches <b>local-first</b> en Markdown + Rust :<br>
un dossier de fichiers texte synchronisé comme vous voulez (Syncthing, Git, Nextcloud…),<br>
une application native Linux, macOS et Android, une CLI statique et un serveur MCP pour les agents IA.<br>
<b>Open-source (MIT) — conçu pour être forké, personnalisé et auto-hébergé.</b></p>

<p align="center">
<a href="https://github.com/kzaria/local-schedule-file-system/releases/latest"><img alt="Dernière version" src="https://img.shields.io/github/v/release/kzaria/local-schedule-file-system"></a>
<a href="LICENSE-MIT"><img alt="Licence MIT" src="https://img.shields.io/badge/licence-MIT-blue"></a>
<a href="CONTRIBUTING.md"><img alt="Fork libre" src="https://img.shields.io/badge/fork-bienvenu-14a37f"></a>
</p>

<p align="center">
<a href="INSTALLER.md"><b>Guide d'installation</b></a> ·
<a href="docs/AGENDA.md">Format des fichiers</a> ·
<a href="docs/AGENTS-IA.md">Agents IA (MCP / CLI)</a> ·
<a href="CONTRIBUTING.md">Forker &amp; personnaliser</a> ·
<a href="https://github.com/kzaria/local-schedule-file-system/releases/latest">Téléchargements</a>
</p>

> **English summary** — *Local-first calendar & task manager built in zero-dependency Rust + Tauri 2: every event and task is a plain Markdown+YAML file you sync however you like (Syncthing, Git, rsync…). Designed around orthogonal composable building blocks (URLs, nested folders, `refile` with link updates, `parent`/`links`, `due`/`scheduled`/`defer`/`estimate`, custom YAML queries, atomic `batch`) with prebuilt apps for Linux, macOS & Android, a 1.6 MB static CLI, a self-hosted web UI + `/agenda.ics` feed, and a 21-tool MCP server for AI agents. MIT licensed and **built to be forked** — the included GitHub Actions CI automatically builds all desktop, mobile and CLI artifacts on your own fork.*

---

## Télécharger

Rien à compiler : tous les binaires sont prêts dans la [dernière Release](https://github.com/kzaria/local-schedule-file-system/releases/latest).
Guide pas à pas par plateforme : [INSTALLER.md](INSTALLER.md).

| Appareil | Fichier | Installation |
|---|---|---|
| **Android** (arm64, armv7) | [`agenda.apk`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk) | Ouvrir le fichier → autoriser la source → **Installer** |
| **Arch Linux** | [`PKGBUILD`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD) | `makepkg -si` (installe app + CLI + rappels) |
| **Linux (Debian, Ubuntu, autres)** | [`.deb`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb) · [`.AppImage`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage) | `sudo apt install ./Agenda_amd64.deb` ou `chmod +x` sur l'AppImage |
| **macOS** (Apple Silicon & Intel) | [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg) | Glisser dans Applications, puis clic droit → **Ouvrir** (app non signée Apple) |
| **CLI / Serveur / VPS** | [Linux x86_64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-x86_64) · [aarch64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-aarch64) · [macOS arm64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-arm64) | Binaire statique autonome, aucune dépendance |
| Vérification | [`SHA256SUMS`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS) | `sha256sum -c SHA256SUMS --ignore-missing` |

## Captures

![Vue semaine](docs/captures/capture-semaine.png)

| Mois | Aujourd'hui | Tâches |
|---|---|---|
| ![Mois](docs/captures/capture-mois.png) | ![Jour](docs/captures/capture-jour.png) | ![Tâches](docs/captures/capture-taches.png) |

| Téléphone | | | Thème sombre |
|---|---|---|---|
| ![](docs/captures/capture-mobile-jour.png) | ![](docs/captures/capture-mobile-semaine.png) | ![](docs/captures/capture-mobile-mois.png) | ![](docs/captures/capture-sombre.png) |

---

## Comment fonctionnent tous les systèmes

Agenda repose sur **cinq briques indépendantes** autour d'une seule source de vérité : un dossier de fichiers Markdown.

```
                ┌──────────────────────────────────────────────┐
                │   Dossier de fichiers Markdown + YAML        │
                │   events/  tasks/  calendars/  .trash/       │
                │   (synchronisé par Syncthing, Git, rsync…)   │
                └──────┬───────────────────────┬───────────────┘
                       │                       │
        ┌──────────────▼──────────────┐  ┌─────▼──────────────────────┐
        │   agenda-core (Rust pur,    │  │  Éditeur de texte,         │
        │   0 dépendance externe)     │  │  Obsidian, scripts, IA…    │
        └──────┬───────────────┬──────┘  └────────────────────────────┘
               │               │
   ┌───────────▼─────────┐  ┌──▼──────────────────────────────────────┐
   │  App Tauri 2        │  │  Binaire CLI statique « agenda »        │
   │  • Linux / macOS    │  │  • CLI humaine et --json                │
   │  • Android (APK)    │  │  • agenda serve (web UI + /agenda.ics)  │
   │  • UI vanilla HTML/ │  │  • agenda mcp (21 outils pour agents)   │
   │    CSS/JS partagée  │  │  • agenda remind (desktop, ntfy, exec)  │
   └─────────────────────┘  └─────────────────────────────────────────┘
```

### 1. Stockage Markdown + YAML (sûr et durable)
Un fichier = un événement ou une tâche. Vous pouvez les lire, les sauvegarder ou les modifier avec n'importe quel éditeur (Obsidian, Vim, VS Code) ou script :

```markdown
---
title: Sport
start: 2026-09-29 18:30
end: 2026-09-29 20:00
repeat: FREQ=WEEKLY;BYDAY=TU
location: Gymnase
tags: [sport]
alarm: [1h]
---
Penser à la gourde.
```

- **Préservation exacte** : les champs YAML inconnus et commentaires sont conservés à l'octet près.
- **Écriture atomique** : passage par `.syncthing.<nom>.tmp` (ignoré par Syncthing) + `fsync` + renommage.
- **Rien n'est effacé** : supprimer déplace dans `.trash/`, et chaque action s'annule (`Ctrl Z` / `agenda undo`) même après redémarrage.
- **Fusion à trois voies** : si un autre appareil ou un agent IA modifie un fichier pendant que vous l'éditez, les modifications sur des champs différents sont fusionnées automatiquement ; en cas de désaccord sur le même champ, la version externe est préservée et un fichier de conflit est affiché dans l'application pour arbitrage champ par champ (idem pour les `*.sync-conflict-*` de Syncthing).
- Spécification complète : [`docs/AGENDA.md`](docs/AGENDA.md).

### 2. Synchronisation libre (aucun cloud imposé)
Agenda ne contient aucun serveur propriétaire ni compte utilisateur. Vous synchronisez le dossier comme vous le souhaitez :
- **Syncthing** (recommandé : pair-à-pair chiffré entre PC, Mac, Android et VPS, sans tiers).
- **Git**, **Nextcloud**, **rsync**, **iCloud Drive** ou un simple dossier local.

### 3. Moteur Rust zéro dépendance (`crates/agenda-core`)
- **Dates, fuseaux & RRULE** : lecture directe de `/usr/share/zoneinfo` (TZif v1/v2), `tzdata` Android, règles POSIX et table de secours ; répétitions RFC 5545 complètes avec exceptions.
- **Langage naturel français** : « Visio vendredi 14h-15h https://meet.example.org/abc #projet », « Sport tous les mardis 18h30 pendant 1h30 », « Rapport demain !haute », « Club le premier mardi du mois 20h »…
- **Briques élémentaires composables** : aucun système rigide imposé — combinez librement sous-dossiers récursifs (`folder`, `folders`, `refile` avec mise à jour automatique des liens), URLs natives (NLP, recherche, iCalendar RFC 5545), hiérarchies (`parent`, `links`), tous types d'échéances (`due`, `scheduled`, `defer`, `estimate`), requêtes composables (`query` y compris `where` sur n'importe quel champ YAML libre) et lots atomiques (`batch` avec chaînage `$0`/`$1` et `undo` unique).
- **Index temporel & mémoire compacte** : buckets par mois, interning `Arc<str>`, parseur YAML rapide lecture-seule (`FastDoc`), verrou `RwLock` pour lectures concurrentes, surveillance temps réel (`inotify` + filet de scrutation).
- **API unique** : `Api::call(méthode, JSON) -> JSON` (36 méthodes), partagée entre Tauri, CLI, HTTP et MCP.

### 4. Applications Bureau, Android & Serveur/VPS
- **Bureau (Linux / macOS)** : enveloppe Tauri 2 utilisant la WebView du système (~5 Mo, pas de Chromium embarqué). Détection automatique des pilotes NVIDIA sous Linux (`WEBKIT_DISABLE_DMABUF_RENDERER=1`).
- **Android (`agenda.apk`)** : sélection de dossier système (SAF) + accès stockage partagé pour lire Syncthing, barres système assorties au thème clair/sombre, bouton Retour natif, notifications programmées dans le système (fonctionnent application fermée).
- **Interface web & flux iCalendar (`agenda serve`)** : sert exactement la même interface HTML/CSS/JS embarquée dans le binaire statique (HTTP/1.1 Keep-Alive, ETag/304, protection CSRF/DNS rebinding, jeton `--token`), plus un flux `/agenda.ics` pour s'abonner depuis un autre agenda.
- **Rappels (`agenda remind`)** : notifications natives bureau (`notify-send`, `osascript`), push téléphone via [ntfy](https://ntfy.sh), ou commande personnalisée `--exec` avec passage strict par variables d'environnement (sans injection shell).

### 5. Agents IA (MCP, CLI `--json` ou fichiers directs)
Agenda expose **21 outils MCP** (`agenda mcp` sur stdio) prêts pour Claude Code, Claude Desktop, OpenCode, Cursor, Hermes ou tout client MCP :
- `agenda_brief` renvoie toute la situation en ~500 tokens (aujourd'hui, 7 jours, tâches en retard/à venir/planifiées, conflits).
- `agenda_query`, `agenda_folders`, `agenda_refile`, `agenda_batch` pour composer n'importe quel workflow (GTD, projets/sous-tâches, cours par dossier, champs YAML personnalisés) en un minimum d'appels atomiques.
- `agenda_list`, `agenda_free`, `agenda_search`, `agenda_calendars`, `agenda_tasks`, `agenda_get`, `agenda_add`, `agenda_add_event`, `agenda_add_task`, `agenda_update`, `agenda_move`, `agenda_complete_task`, `agenda_delete`, `agenda_conflicts`, `agenda_undo`, `agenda_redo`.
- Configuration prête à copier-coller pour chaque agent : [`docs/AGENTS-IA.md`](docs/AGENTS-IA.md) (et skill dédié [`docs/hermes-skill.md`](docs/hermes-skill.md)).

---

## En ligne de commande

```sh
agenda add "Visio vendredi 14h-15h https://meet.example.org/abc #projet" --folder projets/app
agenda today                  # ou week, list --from 2026-10-01 --to 2026-10-31
agenda folders                # arborescence des dossiers events/ et tasks/
agenda query --folder projets --actionable --where coef=3
agenda mv rapport --folder archives/2026
agenda tasks --no-deferred
agenda done rapport           # un mot du titre suffit s'il est unique
agenda free --min 60 --day-start 17:00
agenda brief                  # résumé court pour un humain ou un agent
agenda --json search "réunion"
agenda sub add feries webcal://exemple.org/feries.ics
agenda serve                  # interface web sur http://127.0.0.1:8421
agenda remind --ntfy https://ntfy.sh/agenda-CHANGEZ-MOI
agenda undo
```

---

## Forker et adapter à vos besoins

Ce projet est sous **licence MIT** : vous pouvez librement **le forker**, le modifier, le traduire dans une autre langue, changer son thème ou distribuer votre propre version.

- **Zéro lock-in, zéro étape de build complexe** : `ui/` est en HTML/CSS/JS pur sans bundler, et `agenda-core` n'a aucune dépendance Cargo.
- **CI prête à l'emploi sur votre fork** : le workflow [`.github/workflows/ci.yml`](.github/workflows/ci.yml) compile et teste automatiquement sur votre fork GitHub les binaires **Linux (`.deb`, `.AppImage`, Arch `PKGBUILD`), macOS (`.dmg` universel), Android (`agenda.apk`) et CLI statiques**. Il suffit de pousser un tag `v*` (ou un commit contenant `[release]`) pour publier votre propre Release.
- Guide complet (identifiant Android, signature APK, traduction NLP, architecture) : **[`CONTRIBUTING.md`](CONTRIBUTING.md)**.

---

## Performances

Mesurées par `cargo run --release -p agenda-core --example bench` et `memtest` sur **6 000 fichiers** (5 000 événements dont 100 répétés, 1 000 tâches) :

| Mesure | Résultat |
|---|---|
| Ouverture du dossier (6 000 fichiers) | ~28–37 ms |
| Calcul d'un mois (1 088 occurrences, appel API complet avec JSON) | ~0,74 ms |
| Recherche insensible aux accents | ~1,9 ms |
| `brief` | ~0,47 ms |
| Langage naturel | ~17 µs |
| Rappels sur 7 jours | ~0,51 ms |
| Mémoire vive sur 6 000 fichiers (`memtest`) | ~2,3 Mo de tas vivant (~6,1 Mo RSS) |
| CLI statique (musl, interface web et polices incluses) | ~1,6 Mo |
| Application de bureau (Linux) | ~5,2 Mo (WebView système) |

---

## Architecture du dépôt

```
crates/agenda-core   Cœur Rust standard, zéro dépendance : store/ (io, index temporel,
                     journal undo, fusion 3 voies), api/ (queries, mutations, RwLock),
                     dates, fuseaux (TZif, tzdata Android, POSIX), RRULE, iCalendar,
                     NLP français, recherche, surveillance inotify.
crates/agenda-cli    Binaire « agenda » : CLI, serve (HTTP Keep-Alive/ETag), mcp (stdio), remind.
ui/                  HTML/CSS/JS sans framework ; même interface pour l'app et « agenda serve ».
app/src-tauri        Enveloppe Tauri 2 (Linux, macOS, Android) + script android-patch.sh.
e2e/                 11 parcours Playwright (bureau + téléphone) contre « agenda serve ».
packaging/           PKGBUILD (sources et -bin), systemd, LaunchAgent, VPS, Release.
```

## Construire depuis les sources

```sh
cargo test --workspace && cargo build --release -p agenda-cli   # Cœur + CLI
cd app && npm ci && npx tauri build                             # App de bureau
cd e2e && npm ci && npx playwright install chromium && npx playwright test
```

## Licence

[MIT](LICENSE-MIT). Polices embarquées : Inter et Instrument Serif, SIL Open Font License 1.1 ([`ui/fonts/LICENCES.txt`](ui/fonts/LICENCES.txt)).
