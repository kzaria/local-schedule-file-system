# Forker, personnaliser et contribuer

Agenda est publié sous **licence MIT** : vous êtes libre de le forker, le modifier,
le traduire ou publier votre propre version sans restriction.

---

## 1. Forker et publier vos propres binaires (Linux, macOS, Android, CLI)

Le dépôt inclut une CI GitHub Actions complète ([`.github/workflows/ci.yml`](.github/workflows/ci.yml))
qui fonctionne telle quelle sur n'importe quel fork :

1. Cliquez sur **Fork** sur GitHub.
2. Activez GitHub Actions sur votre fork (onglet **Actions**).
3. *(Recommandé si vous compilez votre propre APK Android)* :
   - Changez `"identifier": "dev.localfirst.agenda"` dans [`app/src-tauri/tauri.conf.json`](app/src-tauri/tauri.conf.json) si vous voulez installer votre fork côte à côte avec l'app d'origine.
   - Générez un keystore stable et ajoutez 3 secrets GitHub dans *Settings → Secrets and variables → Actions* :
     - `ANDROID_KEYSTORE_B64` (keystore `.jks` encodé en base64)
     - `ANDROID_KEYSTORE_PASSWORD`
     - `ANDROID_KEY_ALIAS`
   - Sans ces secrets, la CI signe quand même l'APK avec une clé temporaire (fonctionnel, mais demande de désinstaller l'app avant mise à jour).
4. Pour déclencher une Release complète sur votre fork :
   - alignez la version dans `Cargo.toml`, `Cargo.lock`, `app/src-tauri/Cargo.toml`, `app/src-tauri/Cargo.lock`, `app/src-tauri/tauri.conf.json`, `packaging/arch/PKGBUILD` et `packaging/arch-bin/PKGBUILD` ;
   - poussez un tag `vX.Y.Z` (ou un commit dont le message contient `[release]`), ou lancez le workflow **CI** manuellement sur ce tag.

---

## 2. Où modifier quoi ?

| Vous voulez… | Fichiers concernés |
|---|---|
| Changer les couleurs, polices, thèmes clair/sombre | [`ui/app.css`](ui/app.css), [`ui/js/theme.js`](ui/js/theme.js) |
| Modifier une vue (Jour, Semaine, Mois, Tâches) | [`ui/js/views/`](ui/js/views/) |
| Traduire ou enrichir la saisie en langage naturel | [`crates/agenda-core/src/nlp.rs`](crates/agenda-core/src/nlp.rs) |
| Ajouter un champ ou modifier le format Markdown | [`crates/agenda-core/src/model.rs`](crates/agenda-core/src/model.rs), [`docs/AGENDA.md`](docs/AGENDA.md) |
| Ajouter une méthode d'API ou un outil MCP | [`crates/agenda-core/src/api/`](crates/agenda-core/src/api/), [`crates/agenda-cli/src/mcp.rs`](crates/agenda-cli/src/mcp.rs) |
| Adapter l'intégration Android (permissions, pont JS) | [`app/android-patch.sh`](app/android-patch.sh) |

---

## 3. Développement local et vérifications

### Prérequis
- Rust stable (`rustup`), `clippy`, `rustfmt`
- Node.js 22+ (pour Tauri et Playwright E2E)
- Sous Linux pour l'app de bureau : `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libayatana-appindicator3-dev`

### Commandes de vérification

```sh
# 1. Zéro dépendance dans le cœur et la CLI
cargo tree -p agenda-core --edges normal,build --prefix none
cargo tree -p agenda-cli --edges normal,build --prefix none

# 2. Formatage, lint et tests unitaires
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Benchmarks (6 000 fichiers) et mémoire
GARDER=1 cargo run --release -p agenda-core --example bench
cargo run --release -p agenda-core --example memtest /tmp/agenda-bench-<pid>

# 4. Tests E2E de l'interface
cargo build --release -p agenda-cli
cd e2e && npm ci && npx playwright install chromium && npx playwright test
```

## 4. Règles du projet pour les Pull Requests

- **`agenda-core` et `agenda-cli` restent sans aucune dépendance externe** (vérifié automatiquement en CI). Les dépendances externes sont confinées à `app/src-tauri`.
- **Aucune perte de données** : les champs YAML inconnus restent préservés à l'octet près, les écritures sont atomiques, les suppressions passent par `.trash/`.
- **Rétrocompatibilité du format `AGENDA.md`** : un dossier créé par une ancienne version doit toujours s'ouvrir sans migration destructive.
- **Améliorations de performance** : mesurez avant/après sur `bench` et `memtest` sur la même machine.
