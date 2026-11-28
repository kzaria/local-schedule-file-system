#!/usr/bin/env sh
# Autonomous installer for Agenda (CLI, optional desktop/Android downloads,
# folder initialization, SHA-256 verification, and MCP setup).
#
# Humans:
#   curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | sh
#
# AI agents (non-interactive, machine-readable JSON on stdout):
#   curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
#     sh -s -- --non-interactive --json --dir ~/agenda
set -eu

REPO="${AGENDA_REPO:-kzaria/local-schedule-file-system}"
VERSION="latest"
PREFIX="${AGENDA_PREFIX:-$HOME/.local/bin}"
AGENDA_DIR=""
DOWNLOAD_DIR=""
GET_DESKTOP=0
GET_ANDROID=0
MCP_CLIENT=""
NON_INTERACTIVE=0
JSON_OUT=0
VERIFY=1

log() {
  if [ "$JSON_OUT" -eq 1 ]; then
    printf '%s\n' "$*" >&2
  else
    printf '%s\n' "$*"
  fi
}

die() {
  if [ "$JSON_OUT" -eq 1 ]; then
    esc=$(printf '%s' "$*" | sed 's/\\/\\\\/g; s/"/\\"/g')
    printf '{"ok":false,"error":"%s"}\n' "$esc"
  else
    printf 'error: %s\n' "$*" >&2
  fi
  exit 1
}

json_esc() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/	/\\t/g'
}

usage() {
  cat <<'EOF'
Agenda autonomous installer (no sudo required)

Usage:
  install.sh [OPTIONS]

Options:
  --dir <path>         Agenda folder path. Writes ~/.config/agenda/config and
                       runs `agenda init` if the folder is not yet initialized.
  --prefix <dir>       Install directory for `agenda` CLI (default: ~/.local/bin)
  --version <tag>      Release tag to install, e.g. v0.5.0 (default: latest)
  --repo <owner/repo>  GitHub repo (default: kzaria/local-schedule-file-system)
  --desktop            Also download the native desktop app for this OS
                       (.deb/.AppImage on Linux, .dmg on macOS)
  --android            Also download agenda.apk for Android
  --download-dir <dir> Where to save --desktop / --android files
                       (default: ~/Downloads if present, else current directory)
  --mcp <client>       Configure or print MCP setup:
                       claude-code | claude-desktop | cursor | opencode | hermes | json
  --no-verify          Skip SHA-256 verification (not recommended)
  --non-interactive    Never prompt (safe for AI agents & CI)
  --json               Print a single compact JSON summary to stdout
                       (progress logs go to stderr)
  -h, --help           Show this help

Examples:
  # Install CLI to ~/.local/bin
  curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | sh

  # Autonomous AI agent install + folder init + JSON report
  curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
    sh -s -- --non-interactive --json --dir ~/agenda --mcp claude-code
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dir)
      [ "$#" -ge 2 ] || die "--dir requires a path"
      AGENDA_DIR="$2"; shift 2 ;;
    --dir=*)
      AGENDA_DIR="${1#--dir=}"; shift ;;
    --prefix)
      [ "$#" -ge 2 ] || die "--prefix requires a directory"
      PREFIX="$2"; shift 2 ;;
    --prefix=*)
      PREFIX="${1#--prefix=}"; shift ;;
    --version)
      [ "$#" -ge 2 ] || die "--version requires a tag"
      VERSION="$2"; shift 2 ;;
    --version=*)
      VERSION="${1#--version=}"; shift ;;
    --repo)
      [ "$#" -ge 2 ] || die "--repo requires owner/name"
      REPO="$2"; shift 2 ;;
    --repo=*)
      REPO="${1#--repo=}"; shift ;;
    --download-dir)
      [ "$#" -ge 2 ] || die "--download-dir requires a directory"
      DOWNLOAD_DIR="$2"; shift 2 ;;
    --download-dir=*)
      DOWNLOAD_DIR="${1#--download-dir=}"; shift ;;
    --desktop)
      GET_DESKTOP=1; shift ;;
    --android)
      GET_ANDROID=1; shift ;;
    --mcp)
      [ "$#" -ge 2 ] || die "--mcp requires a client name"
      MCP_CLIENT="$2"; shift 2 ;;
    --mcp=*)
      MCP_CLIENT="${1#--mcp=}"; shift ;;
    --no-verify)
      VERIFY=0; shift ;;
    --non-interactive)
      NON_INTERACTIVE=1; shift ;;
    --json)
      JSON_OUT=1; NON_INTERACTIVE=1; shift ;;
    -h|--help)
      usage; exit 0 ;;
    *)
      die "unknown option: $1 (run with --help)" ;;
  esac
done

# Expand leading ~/
expand_home() {
  case "$1" in
    "~") printf '%s' "$HOME" ;;
    "~/"*) printf '%s/%s' "$HOME" "${1#~/}" ;;
    *) printf '%s' "$1" ;;
  esac
}

PREFIX=$(expand_home "$PREFIX")
if [ -n "$AGENDA_DIR" ]; then
  AGENDA_DIR=$(expand_home "$AGENDA_DIR")
fi
if [ -n "$DOWNLOAD_DIR" ]; then
  DOWNLOAD_DIR=$(expand_home "$DOWNLOAD_DIR")
elif [ -d "$HOME/Downloads" ]; then
  DOWNLOAD_DIR="$HOME/Downloads"
else
  DOWNLOAD_DIR="$(pwd)"
fi

# Detect OS & architecture
UNAME_S=$(uname -s)
UNAME_M=$(uname -m)
case "$UNAME_S" in
  Linux)  OS="linux" ;;
  Darwin) OS="macos" ;;
  *)      die "unsupported OS: $UNAME_S (Linux and macOS are supported)" ;;
esac

case "$UNAME_M" in
  x86_64|amd64)   ARCH="x86_64" ;;
  aarch64|arm64)
    if [ "$OS" = "macos" ]; then ARCH="arm64"; else ARCH="aarch64"; fi
    ;;
  *) die "unsupported architecture: $UNAME_M" ;;
esac

ASSET="agenda-${OS}-${ARCH}"

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
else
  case "$VERSION" in
    v*) TAG="$VERSION" ;;
    *)  TAG="v${VERSION}" ;;
  esac
  BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
fi

# Pick HTTP downloader
fetch() {
  url="$1"
  out="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 -o "$out" "$url" || die "download failed: $url"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$out" "$url" || die "download failed: $url"
  else
    die "neither curl nor wget is installed"
  fi
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    printf ''
  fi
}

TMPDIR=$(mktemp -d 2>/dev/null || mktemp -d -t agenda-install)
trap 'rm -rf "$TMPDIR"' EXIT

SUMS_FILE="$TMPDIR/SHA256SUMS"
if [ "$VERIFY" -eq 1 ]; then
  log "Fetching SHA256SUMS from ${REPO} (${VERSION})..."
  fetch "${BASE_URL}/SHA256SUMS" "$SUMS_FILE"
fi

verify_asset() {
  asset_name="$1"
  file_path="$2"
  [ "$VERIFY" -eq 1 ] || return 0
  expected=$(awk -v f="$asset_name" '$2 == f || $2 == ("*" f) {print $1; exit}' "$SUMS_FILE")
  [ -n "$expected" ] || die "checksum not found in SHA256SUMS for ${asset_name}"
  actual=$(sha256_file "$file_path")
  [ -n "$actual" ] || die "neither sha256sum nor shasum is installed (pass --no-verify to skip)"
  [ "$actual" = "$expected" ] || die "SHA-256 mismatch for ${asset_name} (expected ${expected}, got ${actual})"
}

log "Downloading ${ASSET}..."
BIN_TMP="$TMPDIR/$ASSET"
fetch "${BASE_URL}/${ASSET}" "$BIN_TMP"
verify_asset "$ASSET" "$BIN_TMP"

mkdir -p "$PREFIX"
chmod 755 "$BIN_TMP"
if [ "$OS" = "macos" ] && command -v xattr >/dev/null 2>&1; then
  xattr -d com.apple.quarantine "$BIN_TMP" 2>/dev/null || true
fi
BIN_PATH="${PREFIX}/agenda"
mv -f "$BIN_TMP" "$BIN_PATH"

INSTALLED_VERSION=$("$BIN_PATH" --version 2>/dev/null | awk '{print $2}')
[ -n "$INSTALLED_VERSION" ] || die "installed binary failed to run: $BIN_PATH --version"
log "Installed agenda ${INSTALLED_VERSION} -> ${BIN_PATH}"

# Check if PREFIX is in PATH
IN_PATH=0
case ":${PATH}:" in
  *":${PREFIX}:"*) IN_PATH=1 ;;
esac

# Optional folder setup & initialization
INITIALIZED=0
CONFIG_FILE="${XDG_CONFIG_HOME:-$HOME/.config}/agenda/config"
if [ -n "$AGENDA_DIR" ]; then
  mkdir -p "$(dirname "$CONFIG_FILE")"
  printf 'dir=%s\n' "$AGENDA_DIR" > "$CONFIG_FILE"
  if [ ! -d "$AGENDA_DIR/events" ] && [ ! -d "$AGENDA_DIR/tasks" ] && [ ! -f "$AGENDA_DIR/AGENDA.md" ]; then
    "$BIN_PATH" --dir "$AGENDA_DIR" init >/dev/null 2>&1 || die "failed to initialize $AGENDA_DIR"
    INITIALIZED=1
    log "Initialized new agenda folder at ${AGENDA_DIR}"
  else
    log "Configured existing agenda folder at ${AGENDA_DIR}"
  fi
elif [ -f "$CONFIG_FILE" ]; then
  AGENDA_DIR=$(sed -n 's/^dir=//p' "$CONFIG_FILE" | head -n1)
fi

# Optional desktop / Android downloads
DESKTOP_FILE=""
if [ "$GET_DESKTOP" -eq 1 ]; then
  mkdir -p "$DOWNLOAD_DIR"
  if [ "$OS" = "macos" ]; then
    DESKTOP_ASSET="Agenda_universal.dmg"
  elif command -v dpkg >/dev/null 2>&1 && [ "$ARCH" = "x86_64" ]; then
    DESKTOP_ASSET="Agenda_amd64.deb"
  elif [ "$ARCH" = "x86_64" ]; then
    DESKTOP_ASSET="Agenda_amd64.AppImage"
  else
    die "no prebuilt desktop bundle for ${OS}/${ARCH} (use CLI or build from source)"
  fi
  log "Downloading desktop app (${DESKTOP_ASSET})..."
  fetch "${BASE_URL}/${DESKTOP_ASSET}" "$TMPDIR/$DESKTOP_ASSET"
  verify_asset "$DESKTOP_ASSET" "$TMPDIR/$DESKTOP_ASSET"
  mv -f "$TMPDIR/$DESKTOP_ASSET" "$DOWNLOAD_DIR/$DESKTOP_ASSET"
  DESKTOP_FILE="$DOWNLOAD_DIR/$DESKTOP_ASSET"
  if [ "$DESKTOP_ASSET" = "Agenda_amd64.AppImage" ]; then
    chmod +x "$DESKTOP_FILE"
  fi
  log "Saved desktop app -> ${DESKTOP_FILE}"
fi

ANDROID_FILE=""
if [ "$GET_ANDROID" -eq 1 ]; then
  mkdir -p "$DOWNLOAD_DIR"
  log "Downloading Android APK (agenda.apk)..."
  fetch "${BASE_URL}/agenda.apk" "$TMPDIR/agenda.apk"
  verify_asset "agenda.apk" "$TMPDIR/agenda.apk"
  mv -f "$TMPDIR/agenda.apk" "$DOWNLOAD_DIR/agenda.apk"
  ANDROID_FILE="$DOWNLOAD_DIR/agenda.apk"
  log "Saved Android APK -> ${ANDROID_FILE}"
fi

# Detect timezone hint
DETECTED_TZ="${TZ:-}"
if [ -z "$DETECTED_TZ" ] && [ -f /etc/timezone ]; then
  DETECTED_TZ=$(tr -d '[:space:]' < /etc/timezone)
elif [ -z "$DETECTED_TZ" ] && [ -L /etc/localtime ]; then
  DETECTED_TZ=$(readlink /etc/localtime | sed -n 's|.*/zoneinfo/||p')
fi
[ -n "$DETECTED_TZ" ] || DETECTED_TZ="UTC"

# Optional MCP setup / snippet
MCP_STATUS="none"
MCP_DIR_ARG="${AGENDA_DIR:-$HOME/agenda}"
if [ -n "$MCP_CLIENT" ]; then
  case "$MCP_CLIENT" in
    claude-code)
      if command -v claude >/dev/null 2>&1; then
        if claude mcp add agenda -e "TZ=${DETECTED_TZ}" -- "$BIN_PATH" --dir "$MCP_DIR_ARG" mcp >/dev/null 2>&1; then
          MCP_STATUS="configured:claude-code"
          log "Registered MCP server 'agenda' in Claude Code."
        else
          MCP_STATUS="command:claude mcp add agenda -e TZ=${DETECTED_TZ} -- ${BIN_PATH} --dir ${MCP_DIR_ARG} mcp"
          log "Run manually: claude mcp add agenda -e TZ=${DETECTED_TZ} -- ${BIN_PATH} --dir ${MCP_DIR_ARG} mcp"
        fi
      else
        MCP_STATUS="command:claude mcp add agenda -e TZ=${DETECTED_TZ} -- ${BIN_PATH} --dir ${MCP_DIR_ARG} mcp"
        log "Claude Code CLI not found. Run: claude mcp add agenda -e TZ=${DETECTED_TZ} -- ${BIN_PATH} --dir ${MCP_DIR_ARG} mcp"
      fi
      ;;
    claude-desktop|cursor|json)
      MCP_STATUS="snippet:${MCP_CLIENT}"
      if [ "$JSON_OUT" -eq 0 ]; then
        cat <<EOF

Add to your ${MCP_CLIENT} MCP config:
{
  "mcpServers": {
    "agenda": {
      "command": "${BIN_PATH}",
      "args": ["--dir", "${MCP_DIR_ARG}", "mcp"],
      "env": { "TZ": "${DETECTED_TZ}" }
    }
  }
}
EOF
      fi
      ;;
    opencode)
      MCP_STATUS="snippet:opencode"
      if [ "$JSON_OUT" -eq 0 ]; then
        cat <<EOF

Add to opencode.json:
{
  "mcp": {
    "agenda": {
      "type": "local",
      "command": ["${BIN_PATH}", "--dir", "${MCP_DIR_ARG}", "mcp"],
      "environment": { "TZ": "${DETECTED_TZ}" }
    }
  }
}
EOF
      fi
      ;;
    hermes)
      MCP_STATUS="snippet:hermes"
      if [ "$JSON_OUT" -eq 0 ]; then
        cat <<EOF

Add to ~/.hermes/config.yaml:
mcp_servers:
  agenda:
    command: ${BIN_PATH}
    args: ["--dir", "${MCP_DIR_ARG}", "mcp"]
    env:
      TZ: ${DETECTED_TZ}
EOF
      fi
      ;;
    *)
      die "unknown --mcp client: $MCP_CLIENT (use claude-code, claude-desktop, cursor, opencode, hermes, or json)"
      ;;
  esac
fi

if [ "$JSON_OUT" -eq 1 ]; then
  in_path_bool="false"; [ "$IN_PATH" -eq 1 ] && in_path_bool="true"
  init_bool="false"; [ "$INITIALIZED" -eq 1 ] && init_bool="true"
  dir_json="null"; [ -n "$AGENDA_DIR" ] && dir_json="\"$(json_esc "$AGENDA_DIR")\""
  desk_json="null"; [ -n "$DESKTOP_FILE" ] && desk_json="\"$(json_esc "$DESKTOP_FILE")\""
  and_json="null"; [ -n "$ANDROID_FILE" ] && and_json="\"$(json_esc "$ANDROID_FILE")\""
  printf '{"ok":true,"version":"%s","bin":"%s","in_path":%s,"dir":%s,"initialized":%s,"tz":"%s","desktop_file":%s,"android_file":%s,"mcp":"%s","mcp_config":{"command":"%s","args":["--dir","%s","mcp"],"env":{"TZ":"%s"}}}\n' \
    "$(json_esc "$INSTALLED_VERSION")" \
    "$(json_esc "$BIN_PATH")" \
    "$in_path_bool" \
    "$dir_json" \
    "$init_bool" \
    "$(json_esc "$DETECTED_TZ")" \
    "$desk_json" \
    "$and_json" \
    "$(json_esc "$MCP_STATUS")" \
    "$(json_esc "$BIN_PATH")" \
    "$(json_esc "$MCP_DIR_ARG")" \
    "$(json_esc "$DETECTED_TZ")"
else
  log ""
  if [ "$IN_PATH" -eq 0 ]; then
    log "Note: ${PREFIX} is not in your PATH. Add this to your shell profile:"
    log "  export PATH=\"${PREFIX}:\$PATH\""
  fi
  if [ -z "$AGENDA_DIR" ]; then
    log "Next steps:"
    log "  ${BIN_PATH} --dir ~/agenda init"
    log "  ${BIN_PATH} --dir ~/agenda add \"Dentist Friday 2pm-3pm #health\""
    log "  ${BIN_PATH} --dir ~/agenda brief"
  else
    log "Ready! Try:"
    log "  ${BIN_PATH} add \"Dentist Friday 2pm-3pm #health\""
    log "  ${BIN_PATH} brief"
    log "  ${BIN_PATH} serve    # local web UI on http://127.0.0.1:8421"
  fi
fi
