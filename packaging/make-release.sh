#!/usr/bin/env bash
# Rassemble les artifacts de la CI dans dist/ sous des noms stables, génère le
# PKGBUILD -bin avec les sommes SHA-256 réelles, SHA256SUMS et les notes de version.
set -euo pipefail
tag=$1; art=$2; dist=$3
ver=${tag#v}
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$dist"
find "$art" -type f \( -name 'agenda-linux-*' -o -name 'agenda-macos-*' -o -name 'agenda-app-linux-x86_64' \
  -o -name 'agenda-extras.tar.gz' -o -name 'Agenda_*' -o -name 'agenda.apk' -o -name 'capture-*.png' \) \
  -exec cp {} "$dist/" \;
signing=$(head -n1 "$art"/android/android-signing.txt 2>/dev/null || echo inconnue)
cert=$(sed -n 2p "$art"/android/android-signing.txt 2>/dev/null)

s() { sha256sum "$dist/$1" | cut -d' ' -f1; }
sed -e "s/^pkgver=.*/pkgver=$ver/" \
    -e "s/^sha256sums=.*/sha256sums=('$(s agenda-app-linux-x86_64)' '$(s agenda-linux-x86_64)' '$(s agenda-extras.tar.gz)')/" \
    -e '/^# Le PKGBUILD joint/d' \
    "$root/packaging/arch-bin/PKGBUILD" > "$dist/PKGBUILD"

(cd "$dist" && sha256sum -- * > SHA256SUMS)
ls -l "$dist"

repo=${GITHUB_REPOSITORY:-kzaria/local-schedule-file-system}
{
  echo "## Agenda $tag"
  echo
  echo "**Local-first, AI-native calendar & task manager** built in zero-dependency Rust + Tauri 2."
  echo "Simple app for humans on Linux, macOS, Android & web — maximally composable CLI + 21-tool MCP engine underneath."
  echo "Sync plain Markdown+YAML files with Syncthing, Git, Nextcloud, or rsync — no cloud account required."
  echo
  echo "### Quick Install (CLI, no sudo, SHA-256 verified)"
  echo '```sh'
  echo "curl -fsSL https://raw.githubusercontent.com/$repo/$tag/install.sh | sh -s -- --dir ~/agenda"
  echo '```'
  echo
  echo "- Autonomous AI agent setup: [llms.txt](https://github.com/$repo/blob/$tag/llms.txt)"
  echo "- Install guide (all platforms): [INSTALL.md](https://github.com/$repo/blob/$tag/INSTALL.md)"
  echo "- AI Agents (composable CLI + 21 MCP tools): [docs/AI-AGENTS.md](https://github.com/$repo/blob/$tag/docs/AI-AGENTS.md)"
  echo "- File format specification: [docs/AGENDA.md](https://github.com/$repo/blob/$tag/docs/AGENDA.md)"
  echo "- **MIT open-source & fork-friendly**: [CONTRIBUTING.md](https://github.com/$repo/blob/$tag/CONTRIBUTING.md)"
  echo
  echo "| Platform | File |"
  echo "|---|---|"
  echo "| Arch Linux | \`PKGBUILD\` then \`makepkg -si\` |"
  echo "| Linux (Debian / Ubuntu / others) | \`Agenda_amd64.deb\`, \`Agenda_amd64.AppImage\` |"
  echo "| macOS (Apple Silicon & Intel) | \`Agenda_universal.dmg\` (unsigned app: right-click → Open) |"
  echo "| Android (arm64, armv7) | \`agenda.apk\` |"
  echo "| CLI / VPS / MCP | \`agenda-linux-x86_64\`, \`agenda-linux-aarch64\`, \`agenda-macos-arm64\`, \`agenda-macos-x86_64\` |"
  echo
  [ -n "$cert" ] && echo "APK signing certificate (SHA-256): \`$cert\`" && echo
  if [ "$signing" != stable ]; then
    echo "> ⚠️ **APK signed with an ephemeral key**: persistent signing secrets are not configured yet."
    echo "> A future release signed with a permanent key will require uninstalling this APK once before upgrading."
    echo
  fi
  echo "Verify downloads: \`sha256sum -c SHA256SUMS --ignore-missing\`"
} > "$root/dist-notes.md"
