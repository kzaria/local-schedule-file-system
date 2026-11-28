<p align="center"><img src="assets/icon.png" width="96" alt="Agenda icon"></p>

<h1 align="center">Agenda</h1>

<p align="center"><b>Local-first, AI-native calendar &amp; task manager</b> built in zero-dependency Rust + Tauri 2.<br>
A calm, simple app for humans on Linux, macOS, Android &amp; web.<br>
A maximally composable, token-efficient engine underneath for AI agents (CLI + 21-tool MCP + plain Markdown+YAML).<br>
<b>Open-source (MIT) — built to be forked, self-hosted, and owned for life.</b></p>

<p align="center">
<a href="https://github.com/kzaria/local-schedule-file-system/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/kzaria/local-schedule-file-system"></a>
<a href="LICENSE-MIT"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-blue"></a>
<a href="llms.txt"><img alt="AI Agent Ready" src="https://img.shields.io/badge/AI_agents-llms.txt-7c3aed"></a>
<a href="CONTRIBUTING.md"><img alt="Fork friendly" src="https://img.shields.io/badge/fork-welcome-14a37f"></a>
</p>

<p align="center">
<a href="INSTALL.md"><b>Install Guide</b></a> ·
<a href="llms.txt"><b>Autonomous Agent Setup (llms.txt)</b></a> ·
<a href="docs/AI-AGENTS.md">AI Agents (CLI &amp; MCP)</a> ·
<a href="docs/AGENDA.md">File Format</a> ·
<a href="CONTRIBUTING.md">Fork &amp; Customize</a> ·
<a href="https://github.com/kzaria/local-schedule-file-system/releases/latest">Releases</a>
</p>

---

## Why Agenda?

Most calendar apps force a trade-off: either a pleasant GUI trapped behind a cloud API, or raw text files with no real calendar UI. **Agenda separates the two cleanly without compromise:**

- **For humans** — a fast, uncluttered calendar & task app (Week, Month, Agenda, Tasks, command palette `Ctrl+K`, natural language entry in English & French, light/dark themes, native reminders).
- **For AI agents** — a composable, zero-dependency backend where an agent can request *only* 2 fields of 1 task in 10 tokens, pull an entire week of recurring events + ICS subscriptions + tasks + full notes in 1 call, query arbitrary custom YAML metadata, or create an entire project tree atomically with 1 undo step.
- **For longevity** — every event and task is a plain UTF-8 Markdown file with YAML front matter in a folder you own. Sync it with Syncthing, Git, Nextcloud, or rsync. Zero cloud account, zero vendor lock-in.

---

## Quick Start

### Option A — Let your AI agent install & set it up autonomously

Paste this prompt into **Claude Code, Cursor, OpenCode, Codex, Devin, Hermes**, or any agent with terminal access:

> Read `https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/llms.txt` and install and configure Agenda for me.

The agent uses [`llms.txt`](llms.txt) and [`install.sh`](install.sh) to detect your OS/arch, download and SHA-256 verify the static binary (no `sudo`), initialize your folder, and wire up CLI/MCP automatically.

### Option B — One-line CLI install (Linux & macOS, no `sudo`)

```sh
curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | sh -s -- --dir ~/agenda
```

Pass `--desktop` or `--android` to also download and verify the native app, or `--mcp claude-code|claude-desktop|cursor|opencode|hermes` to configure MCP.

### Option C — Direct binary downloads

Nothing to compile: prebuilt binaries are published on every [GitHub Release](https://github.com/kzaria/local-schedule-file-system/releases/latest). Full platform guide in [`INSTALL.md`](INSTALL.md).

| Platform | File | Install |
|---|---|---|
| **Android** (arm64, armv7) | [`agenda.apk`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda.apk) | Open APK → allow source → **Install** |
| **Arch Linux** | [`PKGBUILD`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/PKGBUILD) | `makepkg -si` (desktop app + CLI + reminder service) |
| **Debian / Ubuntu / Linux** | [`.deb`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.deb) · [`.AppImage`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_amd64.AppImage) | `sudo apt install ./Agenda_amd64.deb` or `chmod +x` on the AppImage |
| **macOS** (Apple Silicon & Intel) | [`Agenda_universal.dmg`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/Agenda_universal.dmg) | Drag to Applications, right-click → **Open** (unsigned) |
| **CLI / Server / VPS** | [Linux x86_64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-x86_64) · [aarch64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-linux-aarch64) · [macOS arm64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-arm64) · [x86_64](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/agenda-macos-x86_64) | Single ~1.6 MB static binary, zero dependencies |
| Checksums | [`SHA256SUMS`](https://github.com/kzaria/local-schedule-file-system/releases/latest/download/SHA256SUMS) | `sha256sum -c SHA256SUMS --ignore-missing` |

---

## Screenshots

![Week view](docs/captures/capture-semaine.png)

| Month | Agenda | Tasks |
|---|---|---|
| ![Month](docs/captures/capture-mois.png) | ![Agenda](docs/captures/capture-jour.png) | ![Tasks](docs/captures/capture-taches.png) |

| Mobile | | | Dark Theme |
|---|---|---|---|
| ![](docs/captures/capture-mobile-jour.png) | ![](docs/captures/capture-mobile-semaine.png) | ![](docs/captures/capture-mobile-mois.png) | ![](docs/captures/capture-sombre.png) |

---

## AI-Native CLI: Composable Like LEGO Bricks

Every query lets an AI agent (or script) pick **exact fields**, **exact format**, **exact scope**, and **exact time window** so you never waste context tokens:

```sh
# 1. Discover every field, filter, relative date, and format in ~300 tokens
agenda schema

# 2. Fetch ONLY two fields of one item (JSON)
agenda show "report" --fields status,due --format json

# 3. Pull EVERYTHING for next week (tasks + expanded recurring events + ICS subscriptions) as compact TSV
agenda query --from next-week --expand --fields kind,start,due,title,location --format tsv

# 4. Full details (including Markdown body & custom YAML) for next week's tasks, skipping empty fields
agenda query --kind task --from next-week --fields all --omit-empty --format json

# 5. Count overdue actionable tasks in 1 token
agenda query --kind task --actionable --due-before yesterday --count

# 6. Query arbitrary custom YAML metadata (CRM, courses, sprints, clients…)
agenda query --where client=acme --where billable=true --fields id,title,estimate --format tsv

# 7. Group tasks by folder or status
agenda query --kind task --group-by folder --format json

# 8. Compact situational brief with IDs ready for mutations
agenda brief --days 7 --ids

# 9. Natural language entry (works in English and French!)
agenda add 'Design review Friday 2pm-3pm @"Room B" https://meet.example.com/abc #work remind 15m'
agenda add "Submit Q4 report tomorrow !high ~45m" --folder work/q4

# 10. Atomic batch with $0 ID chaining + dry-run validation + single undo step
agenda batch --dry-run '[
  {"op":"create","kind":"task","folder":"work/q4","fields":{"title":"Q4 Launch","due":"2026-12-15"}},
  {"op":"create","kind":"task","folder":"work/q4","fields":{"title":"Publish blog post","parent":"$0","estimate":"1h"}}
]'
```

- **Strict flag validation**: typos fail immediately with exit code 2 instead of silently ignoring flags.
- **Typo- and accent-tolerant search**: `agenda search "reprot"` still finds `Submit Q4 report`.
- **21-tool MCP server** (`agenda mcp` on stdio) for Claude Desktop, Claude Code, Cursor, OpenCode, Hermes, and any MCP client.
- Full reference & workflow recipes: **[`docs/AI-AGENTS.md`](docs/AI-AGENTS.md)** and reusable skill **[`docs/agent-skill.md`](docs/agent-skill.md)**.

---

## Architecture

Agenda is built around **five decoupled layers** sharing a single source of truth: a folder of Markdown files.

```
                ┌──────────────────────────────────────────────┐
                │   Markdown + YAML folder                     │
                │   events/  tasks/  calendars/  .trash/       │
                │   (synced via Syncthing, Git, rsync…)        │
                └──────┬───────────────────────┬───────────────┘
                       │                       │
        ┌──────────────▼──────────────┐  ┌─────▼──────────────────────┐
        │   agenda-core (pure Rust,   │  │  Any text editor,          │
        │   0 external dependencies)  │  │  Obsidian, scripts, AI…    │
        └──────┬───────────────┬──────┘  └────────────────────────────┘
               │               │
   ┌───────────▼─────────┐  ┌──▼──────────────────────────────────────┐
   │  Tauri 2 Native App │  │  Static CLI Binary `agenda` (~1.6 MB)   │
   │  • Linux / macOS    │  │  • Composable AI-native CLI             │
   │  • Android (APK)    │  │  • `agenda serve` (web UI + /agenda.ics)│
   │  • Shared vanilla   │  │  • `agenda mcp` (21 stdio MCP tools)    │
   │    HTML/CSS/JS UI   │  │  • `agenda remind` (desktop/ntfy/exec)  │
   └─────────────────────┘  └─────────────────────────────────────────┘
```

### 1. Plain Markdown + YAML Storage (Safe & Future-Proof)

One file = one event or task. Open, back up, or edit them with Obsidian, Vim, VS Code, or scripts:

```markdown
---
title: Gym
start: 2026-09-29 18:30
end: 2026-09-29 20:00
repeat: FREQ=WEEKLY;BYDAY=TU
location: City Gym
tags: [fitness]
alarm: [1h]
---
Bring water bottle.
```

- **Byte-exact preservation**: unknown YAML keys and comments are preserved untouched.
- **Atomic writes**: writes to `.syncthing.<name>.tmp` (ignored by Syncthing) + `fsync` + atomic rename.
- **Soft delete + persistent undo**: deleting moves files into `.trash/`, and every write can be undone (`Ctrl+Z` / `agenda undo`) even across restarts.
- **Three-way field-level merge**: concurrent edits to different fields merge cleanly; same-field collisions keep the external version and surface a conflict file in the UI for field-by-field resolution (alongside Syncthing `*.sync-conflict-*` files).
- Full spec: [`docs/AGENDA.md`](docs/AGENDA.md) (automatically copied into every initialized folder).

### 2. Bring Your Own Sync

No proprietary cloud, no user accounts. Sync the folder however you want:
- **Syncthing** (recommended: encrypted P2P between Linux, macOS, Android, and VPS).
- **Git**, **Nextcloud**, **rsync**, **iCloud Drive**, or local-only.

### 3. Zero-Dependency Rust Core (`crates/agenda-core`)

- **Dates, timezones & RRULE**: reads `/usr/share/zoneinfo` (TZif v1/v2), Android `tzdata`, POSIX TZ strings, and built-in fallback; full RFC 5545 recurrences with `except` overrides.
- **Bilingual Natural Language Parser (EN + FR)**: `"Team sync every Tuesday 6:30pm for 1h30 #work"`, `"Dentist next Friday 2pm-3pm @Clinic remind 15m"`, `"Submit report tomorrow !high ~45m"`, plus full French support.
- **Composable Primitives**: nested subfolders (`folder`, `folders`, `refile` with automatic reference updates), native URLs (NLP, search, iCalendar `URL:`), hierarchies (`parent`, `links`), full scheduling semantics (`due`, `scheduled`, `defer`, `estimate`), custom YAML queries (`where`), and atomic `batch` with `$0`/`$1` ID chaining.
- **Compact In-Memory Index**: monthly time buckets, `Arc<str>` interning, zero-alloc read-only YAML parser (`FastDoc`), concurrent `RwLock` reads, real-time `inotify` watcher with polling fallback.
- **Unified API**: `Api::call(method, JSON) -> JSON` (36 methods) shared across Tauri, CLI, HTTP, and MCP.

### 4. Desktop, Android, Web & Reminders

- **Desktop (Linux / macOS)**: Tauri 2 shell using the system WebView (~5 MB, no bundled Chromium). Automatically handles NVIDIA Linux rendering (`WEBKIT_DISABLE_DMABUF_RENDERER=1`).
- **Android (`agenda.apk`)**: SAF folder picker + shared storage access for Syncthing folders, theme-matched system bars, native Back navigation, and OS-scheduled alarms that fire even when the app is closed.
- **Self-hosted Web UI & iCalendar Feed (`agenda serve`)**: serves the exact same UI embedded inside the static binary (HTTP/1.1 Keep-Alive, ETag/304, CSRF/DNS-rebinding protection, `--token` auth) plus a live `/agenda.ics` feed.
- **Reminders (`agenda remind`)**: desktop notifications (`notify-send`, `osascript`), mobile push via [ntfy](https://ntfy.sh), or custom `--exec` hook receiving data strictly via environment variables (no shell injection).

---

## Performance

Measured via `cargo run --release -p agenda-core --example bench` and `memtest` on **6,000 files** (5,000 events including 100 recurring, 1,000 tasks):

| Benchmark | Result |
|---|---|
| Open folder (6,000 files) | ~28–37 ms |
| Full month view (1,088 occurrences, end-to-end API + JSON) | ~0.74 ms |
| Accent- & typo-tolerant search | ~1.9 ms |
| `brief` | ~0.47 ms |
| Natural language parsing | ~17 µs |
| 7-day alarm scan | ~0.51 ms |
| Memory footprint on 6,000 files (`memtest`) | ~2.3 MB live heap (~6.1 MB RSS) |
| Static CLI binary (musl, including web UI & fonts) | ~1.6 MB |
| Desktop app (Linux, system WebView) | ~5.2 MB |

---

## Repository Structure

```
crates/agenda-core   Zero-dependency Rust core: store/ (atomic IO, time index,
                     persistent undo journal, 3-way merge), api/ (queries, mutations,
                     RwLock), dates, timezones, RRULE, iCalendar, EN+FR NLP, search, watcher.
crates/agenda-cli    `agenda` binary: AI-native CLI, serve (HTTP/ICS), mcp (stdio), remind.
ui/                  Framework-free HTML/CSS/JS; shared by Tauri apps and `agenda serve`.
app/src-tauri        Tauri 2 wrapper (Linux, macOS, Android) + android-patch.sh.
e2e/                 Playwright E2E tests (desktop + mobile) against `agenda serve`.
packaging/           Arch PKGBUILD, systemd, LaunchAgent, VPS services, release scripts.
install.sh           Autonomous POSIX installer (SHA-256 verified, --json mode for agents).
llms.txt             Machine- & agent-readable autonomous install & usage playbook.
```

## Build from Source

```sh
cargo test --workspace && cargo build --release -p agenda-cli   # Core + CLI
cd app && npm ci && npx tauri build                             # Desktop app
cd e2e && npm ci && npx playwright install chromium && npx playwright test
```

## Forking & License

Published under the **[MIT License](LICENSE-MIT)**. You are encouraged to fork, customize, rebrand, or self-host your own builds — the included [GitHub Actions CI](.github/workflows/ci.yml) automatically builds Linux (`.deb`, `.AppImage`, Arch `PKGBUILD`), macOS (`.dmg`), Android (`agenda.apk`), and static CLI releases on any fork. See [`CONTRIBUTING.md`](CONTRIBUTING.md).

Bundled font: Roboto, SIL Open Font License 1.1 ([`ui/fonts/LICENCES.txt`](ui/fonts/LICENCES.txt)).
