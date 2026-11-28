---
name: agenda
description: Read, query, and manage the user's local-first Markdown/YAML calendar and tasks via the `agenda` MCP server or AI-native CLI.
---

# Agenda Skill for Hermes

> This file mirrors [`docs/agent-skill.md`](agent-skill.md) with Hermes-specific MCP configuration.

## Installation (Once on the VPS / Host)

1. Install the static CLI (no `sudo`, SHA-256 verified):
   ```sh
   curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
     sh -s -- --dir ~/agenda --mcp hermes
   ```
2. Add the printed MCP block to `~/.hermes/config.yaml`:
   ```yaml
   mcp_servers:
     agenda:
       command: /home/<user>/.local/bin/agenda
       args: ["--dir", "/home/<user>/agenda", "mcp"]
       env:
         TZ: Europe/Paris
   ```
3. Copy [`docs/agent-skill.md`](agent-skill.md) to `~/.hermes/skills/agenda/SKILL.md`.
4. Least privilege: if running in a container, mount only the agenda folder (read-write). `agenda mcp` never accesses the network or files outside `--dir` (plus `~/.local/state/agenda/` for the undo journal).

## Usage Rules

See [`docs/agent-skill.md`](agent-skill.md) for the complete token-optimal CLI & MCP operating rules, and [`docs/AI-AGENTS.md`](AI-AGENTS.md) for all 21 MCP tools and composable workflow recipes.
