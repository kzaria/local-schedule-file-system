---
name: agenda
description: Read, query, and manage the user's local-first Markdown/YAML calendar and tasks via the AI-native `agenda` CLI or MCP server. Use for "what do I have tomorrow?", scheduling events, finding free slots, managing tasks/projects, and daily briefings.
---

# Agenda Skill

The user's calendar and tasks live in a **local-first folder of plain Markdown+YAML files** (often synced across devices via Syncthing or Git). Access it through the **`agenda` CLI** (most token-efficient when shell is available) or the **`agenda` MCP server** (`agenda mcp`).

## First-Time Autonomous Setup (If `agenda` Is Not Installed Yet)

```sh
curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
  sh -s -- --non-interactive --json --dir ~/agenda
```

This downloads the static binary (~1.6 MB, no `sudo`), verifies SHA-256, installs to `~/.local/bin/agenda`, writes `~/.config/agenda/config`, and initializes the folder if new.

## Token-Optimal CLI Usage (Preferred When Shell Is Available)

1. **Discover schema once if unsure**: `agenda schema` (~300 tokens) or `agenda help <cmd>`.
2. **Start broad with `agenda brief --ids`** (~500 tokens: today, next 7 days, overdue/upcoming/scheduled tasks, conflicts, with file IDs).
3. **Request only the fields you need**:
   - Exact fields: `agenda show "<query>" --fields status,due --format json`
   - Compact tables (~40% fewer tokens than JSON): `agenda query --kind task --actionable --fields id,title,due,priority --format tsv`
   - Full week (tasks + expanded recurring events + ICS subscriptions): `agenda query --from next-week --expand --fields kind,start,due,title,location --format tsv`
   - Full item details without null clutter: `agenda query --kind task --from next-week --fields all --omit-empty --format json`
   - Counts only (1 token): `agenda query --kind task --actionable --due-before yesterday --count`
   - Custom YAML metadata: `agenda query --where client=acme --fields id,title,due --format tsv`
4. **Relative dates** work everywhere (`--from`, `--to`, `--due-before`, `--due-after`):
   `today`, `tomorrow`, `yesterday`, `this-week`, `next-week`, `last-week`, `this-month`, `next-month`, `YYYY-MM`, `+Nd`, `-Nd`.

## Writing & Mutating Safely

- **Natural language (English & French)**: `agenda add "Dentist Friday 2pm-3pm @Clinic #health remind 15m"` or `agenda add "Submit report tomorrow !high ~45m" --folder work/q4`. Always verify the parsed summary and fix with `agenda set` if needed.
- **Check conflicts before scheduling**: run `agenda free --from <date> --to <date> --min <minutes>` or `agenda list` first, and flag overlaps to the user.
- **Partial updates**: pass only changed fields (`agenda set <id> status=doing priority=high`). Empty value (`field=`) removes a field.
- **Multi-item writes**: use `agenda batch` (atomic transaction, 1 undo step, `"$0"`/`"$1"` ID chaining) and validate complex batches with `--dry-run` first.
- **Reorganize safely**: use `agenda mv <id> --folder <new/path>` (`refile`) so all `parent` and `links` references update automatically.
- **Never delete without explicit user confirmation**: deletions go to `.trash/` and can be undone with `agenda undo`.
- **Single recurring occurrence**: use `agenda_delete` / `agenda_move` with `occurrence` + `scope: "one"` instead of deleting the whole series.
- **Timezones**: store local times as `YYYY-MM-DD HH:MM` (floating local time) — do not convert to UTC unless the user explicitly asks for a UTC instant.
- **Conflicts**: if an update reports `conflicts`, an external device modified the same field; its version was preserved and yours is saved in a conflict file for the user to resolve in the app — inform the user.

## MCP Equivalent Tools

When running over MCP (`agenda mcp`), the same capabilities are exposed via 21 tools:
`agenda_brief`, `agenda_query`, `agenda_list`, `agenda_folders`, `agenda_free`, `agenda_search`, `agenda_calendars`, `agenda_tasks`, `agenda_get`, `agenda_add`, `agenda_add_event`, `agenda_add_task`, `agenda_update`, `agenda_move`, `agenda_refile`, `agenda_batch`, `agenda_complete_task`, `agenda_delete`, `agenda_conflicts`, `agenda_undo`, `agenda_redo`.
