# Installer Agenda

Rien à compiler : tous les binaires se téléchargent depuis la **[dernière Release](https://github.com/kzaria/local-schedule-file-system/releases/latest)**.
Vous pouvez aussi **[forker le dépôt](CONTRIBUTING.md)** pour adapter l'application et publier vos propres binaires via GitHub Actions.

Liens directs (toujours la dernière version) :

| Fichier | Pour |
|---|---|
| [`PKGBUILD`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD) | Arch Linux (`makepkg -si`) |
| [`Agenda_amd64.deb`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb) · [`Agenda_amd64.AppImage`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage) | Debian, Ubuntu et autres Linux |
| [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg) | macOS (Apple Silicon et Intel) |
| [`agenda.apk`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk) | Android (arm64, armv7) |
| [`agenda-linux-x86_64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-x86_64) · [`agenda-linux-aarch64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-aarch64) | CLI Linux statique (VPS / serveurs) |
| [`agenda-macos-arm64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-arm64) · [`agenda-macos-x86_64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-x86_64) | CLI macOS |
| [`agenda-extras.tar.gz`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz) | unités systemd, LaunchAgent, icônes, déclaration MCP |
| [`SHA256SUMS`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS) | sommes de contrôle SHA-256 |

Tous les appareils pointent vers **le même dossier de fichiers Markdown**, synchronisé par votre outil préféré (Syncthing recommandé, ou Git, Nextcloud, rsync…).
Dans les exemples ci-dessous : `~/Sync/agenda` sur les ordinateurs, `/storage/emulated/0/Sync/agenda` sur Android, `/home/<user>/agenda` sur un VPS. Adaptez à vos chemins.

---

## 1. Linux

### Arch Linux (paquet complet : app + CLI + service de rappels)

1. Outils de construction (si nécessaire) :
   ```sh
   sudo pacman -S --needed base-devel
   ```
2. Télécharger le `PKGBUILD` et installer :
   ```sh
   mkdir -p ~/src/agenda-bin && cd ~/src/agenda-bin
   curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD
   makepkg -si
   ```
3. Indiquer votre dossier agenda (partagé entre l'application, la CLI et les rappels) :
   ```sh
   mkdir -p ~/.config/agenda
   echo "dir=$HOME/Sync/agenda" > ~/.config/agenda/config
   agenda init        # seulement si le dossier n'existe pas encore
   agenda today
   ```
4. Activer les rappels de bureau (fonctionnent même application fermée) :
   ```sh
   systemctl --user enable --now agenda-remind
   ```
5. Lancer **Agenda** depuis le menu des applications (ou `agenda-app`).
   Avec un pilote NVIDIA, l'application règle automatiquement `WEBKIT_DISABLE_DMABUF_RENDERER=1`.
6. Mise à jour : relancer l'étape 2.

### Debian, Ubuntu et dérivés (`.deb`)

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb
sudo apt install ./Agenda_amd64.deb
```

Pour ajouter aussi la CLI et les rappels application fermée, installez `agenda-linux-x86_64` (voir section VPS ci-dessous).

### Autres distributions Linux (`.AppImage`)

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage
chmod +x Agenda_amd64.AppImage
./Agenda_amd64.AppImage
```

---

## 2. macOS (Apple Silicon et Intel)

1. Télécharger [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg), l'ouvrir et glisser **Agenda** dans **Applications**.
2. L'application n'est pas signée par un compte développeur Apple. Au premier lancement : **clic droit sur Agenda → Ouvrir → Ouvrir**. Si macOS bloque encore (« endommagée ») :
   ```sh
   xattr -cr /Applications/Agenda.app
   ```
3. Dans l'application, cliquer **Choisir le dossier…** → sélectionner votre dossier synchronisé.
4. CLI (facultative, utile pour les agents IA et les rappels application fermée) :
   ```sh
   sudo mkdir -p /usr/local/bin
   ARCH=$( [ "$(uname -m)" = arm64 ] && echo arm64 || echo x86_64 )
   sudo curl -Lo /usr/local/bin/agenda https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-$ARCH
   sudo chmod +x /usr/local/bin/agenda
   sudo xattr -d com.apple.quarantine /usr/local/bin/agenda 2>/dev/null; agenda --version
   ```
5. Rappels application fermée (LaunchAgent) :
   ```sh
   mkdir -p ~/.config/agenda && echo "dir=$HOME/Sync/agenda" > ~/.config/agenda/config
   curl -L https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz | tar xz -C /tmp
   cp /tmp/agenda-extras/launchd/dev.localfirst.agenda.remind.plist ~/Library/LaunchAgents/
   launchctl load -w ~/Library/LaunchAgents/dev.localfirst.agenda.remind.plist
   ```
   Les notifications apparaissent au nom de « Éditeur de script » : autorisez-les dans **Réglages système → Notifications**.

---

## 3. Téléphone Android

1. Télécharger l'APK sur le téléphone :
   <https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk>
2. Ouvrir le fichier. Android demande d'**autoriser l'installation depuis cette source** : accepter, puis **Installer**.
3. Ouvrir **Agenda** → **Autoriser l'accès** → activer **« Autoriser l'accès pour gérer tous les fichiers »**, puis revenir dans l'application (nécessaire pour lire directement le dossier Syncthing).
4. Toucher **Parcourir les dossiers…** pour choisir votre dossier synchronisé via le sélecteur système Android (ou saisir le chemin directement, ex. `/storage/emulated/0/Sync/agenda`).
5. Rappels : accepter les **notifications** et **« Alarmes et rappels »**. Pour une ponctualité maximale : **Paramètres → Applications → Agenda → Batterie → Sans restriction**.
   Les rappels des 7 prochains jours sont programmés dans Android et arrivent même application fermée.
6. Mise à jour : télécharger le nouvel `agenda.apk` et l'installer par-dessus l'ancien (les réglages sont conservés tant que la clé de signature est identique — voir les notes de la Release).

---

## 4. Serveur / VPS Linux (CLI, rappels ntfy, interface web, agents IA)

1. CLI statique (zéro dépendance) :
   ```sh
   ARCH=$(uname -m)   # x86_64 ou aarch64
   sudo curl -Lo /usr/local/bin/agenda https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-$ARCH
   sudo chmod +x /usr/local/bin/agenda && agenda --version
   ```
2. Vérifier sur votre dossier synchronisé (remplacer `<user>`) :
   ```sh
   TZ=Europe/Paris agenda --dir /home/<user>/agenda brief
   ```
3. Rappels push vers le téléphone avec [ntfy](https://ntfy.sh) : installer ntfy sur votre téléphone, choisir un sujet **long et imprévisible**, puis tester :
   ```sh
   TZ=Europe/Paris agenda --dir /home/<user>/agenda remind --ntfy https://ntfy.sh/agenda-CHANGEZ-MOI --once
   ```
4. Service permanent `systemd` :
   ```sh
   curl -L https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz | tar xz -C /tmp
   sudo cp /tmp/agenda-extras/vps/agenda-remind-ntfy.service /etc/systemd/system/
   sudo nano /etc/systemd/system/agenda-remind-ntfy.service   # <user>, sujet ntfy, TZ
   sudo systemctl daemon-reload && sudo systemctl enable --now agenda-remind-ntfy
   journalctl -u agenda-remind-ntfy -f
   ```
   Alternative sans ntfy : `--exec 'ma-commande'`. Les données arrivent **uniquement** via variables d'environnement (`AGENDA_TITLE`, `AGENDA_BODY`, `AGENDA_AT`, `AGENDA_START`, `AGENDA_ID`, `AGENDA_KIND`, `AGENDA_LOCATION`).
5. Interface web & flux `/agenda.ics` (facultatif) : `vps/agenda-serve.service` écoute sur `127.0.0.1:8421` avec un jeton `AGENDA_TOKEN` (à placer derrière Caddy ou nginx en HTTPS). Flux iCalendar : `https://votre-domaine/agenda.ics?token=…`.
6. **Agents IA (MCP)** : Claude Code, Claude Desktop, OpenCode, Cursor, Hermes → suivre [`docs/AGENTS-IA.md`](docs/AGENTS-IA.md).

---

## 5. Forker et compiler vos propres Releases

Le projet est sous licence **MIT**. Vous pouvez forker le dépôt sur votre compte GitHub et obtenir automatiquement vos propres binaires Linux, macOS, Android et CLI grâce à `.github/workflows/ci.yml` — voir [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Vérifier un téléchargement

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
```
