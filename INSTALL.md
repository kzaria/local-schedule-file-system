# Installing Agenda

Nothing to compile: prebuilt binaries for every platform are published on the **[latest GitHub Release](https://github.com/kzaria/local-schedule-file-system/releases/latest)**.

All your devices simply point to **the same folder of plain Markdown files**, synced with whatever tool you prefer (Syncthing recommended, or Git, Nextcloud, rsync, iCloud Drive…).
In the examples below: `~/Sync/agenda` on desktop, `/storage/emulated/0/Sync/agenda` on Android, and `~/agenda` on a VPS. Adjust to your paths.

---

## 0. Autonomous Install (CLI & AI Agents — Linux / macOS)

No `sudo` required. Automatically detects OS/architecture, downloads from GitHub Releases, verifies SHA-256 against `SHA256SUMS`, installs `agenda` into `~/.local/bin`, and initializes your folder:

```sh
curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
  sh -s -- --dir ~/Sync/agenda
```

Useful flags:
- `--desktop` — also downloads and verifies the desktop installer (`.deb`/`.AppImage` on Linux, `.dmg` on macOS) into `~/Downloads`.
- `--android` — also downloads and verifies `agenda.apk` into `~/Downloads`.
- `--mcp claude-code|claude-desktop|cursor|opencode|hermes` — configures or prints the MCP config.
- `--prefix /custom/bin` — change CLI install directory (default: `~/.local/bin`).
- `--version v0.5.0` — pin a specific release tag.
- `--non-interactive --json` — machine-readable JSON output for AI agents & automation (see [`llms.txt`](llms.txt)).

### Or ask your AI agent directly

Paste this into Claude Code, Cursor, OpenCode, Codex, Devin, or Hermes:

> Read `https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/llms.txt` and install and configure Agenda for me.

---

## Direct Release Links

| File | Target |
|---|---|
| [`PKGBUILD`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD) | Arch Linux (`makepkg -si`) |
| [`Agenda_amd64.deb`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb) · [`Agenda_amd64.AppImage`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage) | Debian, Ubuntu & other Linux distros |
| [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg) | macOS (Apple Silicon & Intel) |
| [`agenda.apk`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk) | Android (arm64, armv7) |
| [`agenda-linux-x86_64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-x86_64) · [`agenda-linux-aarch64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-aarch64) | Static Linux CLI (VPS / servers) |
| [`agenda-macos-arm64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-arm64) · [`agenda-macos-x86_64`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-x86_64) | macOS CLI |
| [`agenda-extras.tar.gz`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz) | systemd units, LaunchAgent, icons, MCP examples |
| [`SHA256SUMS`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS) | SHA-256 checksums |

---

## 1. Linux

### Arch Linux (full package: desktop app + CLI + reminder service)

1. Install build tools if needed:
   ```sh
   sudo pacman -S --needed base-devel
   ```
2. Download `PKGBUILD` and install:
   ```sh
   mkdir -p ~/src/agenda-bin && cd ~/src/agenda-bin
   curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD
   makepkg -si
   ```
3. Point Agenda to your folder (shared across desktop app, CLI, and reminders):
   ```sh
   mkdir -p ~/.config/agenda
   echo "dir=$HOME/Sync/agenda" > ~/.config/agenda/config
   agenda init        # only if the folder is new
   agenda brief
   ```
4. Enable background desktop reminders (works even when the app is closed):
   ```sh
   systemctl --user enable --now agenda-remind
   ```
5. Launch **Agenda** from your application menu (or run `agenda-app`).
   On NVIDIA drivers, the app automatically sets `WEBKIT_DISABLE_DMABUF_RENDERER=1`.

### Debian, Ubuntu & derivatives (`.deb`)

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb
sudo apt install ./Agenda_amd64.deb
```

To also install the CLI and background reminders, run `install.sh` (section 0).

### Other Linux distributions (`.AppImage`)

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage
chmod +x Agenda_amd64.AppImage
./Agenda_amd64.AppImage
```

---

## 2. macOS (Apple Silicon & Intel)

1. Download [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg), open it, and drag **Agenda** into **Applications**.
2. Because the app is not Apple-notarized, on first launch **right-click Agenda → Open → Open**. If macOS still reports it as damaged:
   ```sh
   xattr -cr /Applications/Agenda.app
   ```
3. Click **Choose folder…** inside the app and select your synced folder.
4. Install the CLI (recommended for AI agents and background reminders):
   ```sh
   curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
     sh -s -- --dir ~/Sync/agenda
   ```
5. Optional background reminders (LaunchAgent):
   ```sh
   curl -L https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz | tar xz -C /tmp
   cp /tmp/agenda-extras/launchd/dev.localfirst.agenda.remind.plist ~/Library/LaunchAgents/
   launchctl load -w ~/Library/LaunchAgents/dev.localfirst.agenda.remind.plist
   ```
   Notifications appear under "Script Editor" — allow them in **System Settings → Notifications**.

---

## 3. Android

1. Download the APK on your phone:
   <https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk>
2. Open the file, allow installs from this source, and tap **Install**.
3. Open **Agenda** → **Grant access** → enable **"Allow access to manage all files"** (needed to read/write your Syncthing folder directly).
4. Tap **Browse folders…** and pick your synced folder (or enter the path manually, e.g. `/storage/emulated/0/Sync/agenda`).
5. Reminders: grant **Notifications** and **Alarms & reminders**. For best reliability, set **Settings → Apps → Agenda → Battery → Unrestricted**.
   Alarms for the next 7 days are scheduled with Android and fire even when the app is closed.
6. Updating: install the new `agenda.apk` on top of the old one (settings persist when signed with the same key).

---

## 4. Server / VPS (CLI, Push Reminders, Web UI & AI Agents)

1. Install the zero-dependency static CLI (no `sudo` required):
   ```sh
   curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
     sh -s -- --dir ~/agenda
   ```
2. Verify with your timezone:
   ```sh
   TZ=America/New_York ~/.local/bin/agenda brief
   ```
3. Push notifications to your phone via [ntfy](https://ntfy.sh): install the ntfy app, pick a **long, unguessable topic**, and test:
   ```sh
   TZ=America/New_York ~/.local/bin/agenda remind --ntfy https://ntfy.sh/agenda-CHANGE-ME --once
   ```
4. Permanent `systemd` service:
   ```sh
   curl -L https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-extras.tar.gz | tar xz -C /tmp
   # Inspect and edit vps/agenda-remind-ntfy.service (user, path, ntfy topic, TZ)
   ```
   Without ntfy, use `--exec 'your-command'`. Event fields are passed **only** via environment variables (`AGENDA_TITLE`, `AGENDA_BODY`, `AGENDA_AT`, `AGENDA_START`, `AGENDA_ID`, `AGENDA_KIND`, `AGENDA_LOCATION`) — never interpolated into a shell string.
5. Self-hosted Web UI & `/agenda.ics` feed (optional): run `agenda serve --token <secret>` on `127.0.0.1:8421` behind Caddy or nginx with HTTPS. Subscribe from external apps via `https://your-domain/agenda.ics?token=<secret>`.
6. **AI Agents (CLI & MCP)**: see [`docs/AI-AGENTS.md`](docs/AI-AGENTS.md) and [`llms.txt`](llms.txt).

---

## 5. Multi-Device Sync with Syncthing (Recommended)

1. Install [Syncthing](https://syncthing.net) on your devices (Linux, macOS, Android, VPS).
2. Share your single `agenda` folder between them.
3. Agenda writes atomically via `.syncthing.<name>.tmp` files (which Syncthing ignores), so partial writes never sync.
4. Any `*.sync-conflict-*.md` file is automatically surfaced in the UI with a field-by-field conflict resolver.

---

## Manual SHA-256 Verification

```sh
curl -LO https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
```
