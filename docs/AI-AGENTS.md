# Exploiting Agenda with AI Agents (CLI, MCP & Markdown)

Agenda was engineered from day one so any AI agent (Claude Code, Claude Desktop, Cursor, OpenCode, Codex, Devin, Hermes, or custom scripts) can read, query, and mutate your schedule **with maximum precision, minimal token cost, zero cloud API keys, and full data safety**.

---

## 1. Autonomous Installation by an Agent

Point any terminal-capable agent to [`llms.txt`](../llms.txt), or run the autonomous installer directly:

```sh
curl -fsSL https://raw.githubusercontent.com/kzaria/local-schedule-file-system/main/install.sh | \
  sh -s -- --non-interactive --json --dir ~/agenda
```

Stdout returns a single JSON object containing the installed version, binary path, resolved agenda directory, detected timezone, and ready-to-use `mcp_config`.

---

## 2. Choosing the Right Interface (Token Cost Comparison)

| Interface | Best for | Startup / Schema Overhead | Output Control |
|---|---|---|---|
| **AI-Native CLI** (`agenda`) | Agents with shell access (Claude Code, OpenCode, Codex, Devin, custom bots) | **~300 tokens** on demand (`agenda schema`), <5 ms startup | Exact `--fields`, `tsv`/`jsonl`/`json`/`count`, `--omit-empty`, `--dry-run` |
| **Native MCP Server** (`agenda mcp`) | MCP-native clients (Claude Desktop, Cursor, Hermes, Claude Code) | 21 typed JSON-RPC 2.0 tools on stdio, zero network | Supports `fields`, `omit_empty`, `expand`, `count_only`, `group_by`, `dry_run` |
| **Direct Markdown Files** | Bulk scripting, Obsidian, Git workflows | 0 overhead (`AGENDA.md` in folder root) | Full YAML + Markdown; unknown keys preserved byte-for-byte |

---

## 3. AI-Native CLI: Every Building Block

### Self-Discovery (Don't Guess Flags)

```sh
agenda schema          # Compact JSON listing every field, relative date, filter, and format (~300 tokens)
agenda help query      # Focused help for one command (~300 tokens)
agenda call help       # All 36 low-level core API methods
```

Invalid flags always fail cleanly with exit code `2` (never silently ignored).

### Exact Field Projection & Formats (Works on Every Read Command)

Works on `query`, `list`, `today`, `week`, `tasks`, `show`, `search`, `free`, `folders`, `calendars`:

- `--fields f1,f2,...` — emit **only** the requested fields (standard fields **or** arbitrary custom YAML front-matter keys like `client`, `coef`, `course`, `sprint`).
  - `--fields all` — returns the entire item including Markdown `body` and `extra` custom YAML (without duplicating the raw file string).
  - `--fields raw` — includes the verbatim Markdown file text.
- `--format text|tsv|jsonl|json|count`
  - `tsv` — tab-separated table; **~40% fewer tokens than JSON** for lists.
  - `jsonl` — one compact JSON object per line (easy to pipe into `jq` or stream).
  - `json` — compact JSON (also selectable via `--json`).
  - `count` — prints only the integer count (1 token!).
- `--omit-empty` — strips `null`, `""`, `false`, and empty arrays `[]`.

### Unified `agenda query` (Tasks + Events + Recurring Occurrences + ICS Subscriptions)

Every date flag (`--from`, `--to`, `--due-before`, `--due-after`, `--scheduled-before`, `--scheduled-after`) accepts **both ISO dates and relative periods**:

`today`, `tomorrow`, `yesterday`, `this-week`, `next-week`, `last-week`, `this-month`, `next-month`, `YYYY-MM`, `+Nd`, `-Nd`.

| Flag | Purpose |
|---|---|
| `--kind task\|event` | Restrict to tasks or events (omit to query both together) |
| `--from <period>` / `--to <period>` | Period window; a single period like `--from next-week` sets both start & end automatically |
| `--expand` | Expand recurring events (`RRULE`) into concrete occurrences in the window |
| `--no-subs` | Exclude read-only iCalendar subscriptions (included by default) |
| `--folder <prefix>` | Filter by recursive subfolder prefix (e.g. `work/q4`) |
| `--cal <name>` | Filter by calendar (comma-separated or repeated) |
| `--tag <name>` | Filter by tag (comma-separated or repeated) |
| `--status <s>` | `todo`, `doing`, `waiting`, `done`, `cancelled`, `confirmed`, `tentative` |
| `--priority <p>` | `high`, `medium`, `low` |
| `--parent <id>` | Direct children of a parent item |
| `--actionable` | Only open, non-deferred tasks |
| `--all` | Include deferred and completed tasks |
| `--has-url` / `--has-due` | Filter items with a URL or due date |
| `--q <text>` | Accent- and typo-tolerant full-text search |
| `--where key=val` | Match any custom YAML field (repeatable; `--where key` checks existence) |
| `--sort <field>` | `due`, `scheduled`, `start`, `title`, `priority`, `id` |
| `--limit <n>` | Cap number of results |
| `--count` | Return only `{"count": N}` (or `N` in text/count mode) |
| `--group-by <field>` | Group counts by `kind`, `folder`, `calendar`, `status`, `priority`, or any custom YAML key |

### Practical CLI Examples

```sh
# Only 2 fields of a single task (~12 tokens)
agenda show "Q4 report" --fields status,due --format json

# All actionable tasks next week with full notes & custom fields, no null bloat
agenda query --kind task --from next-week --actionable --fields all --omit-empty --format json

# Everything happening next week (tasks + recurring events + ICS subscriptions) in compact TSV
agenda query --from next-week --expand --fields kind,start,due,title,location --format tsv

# Count overdue actionable tasks (1 token)
agenda query --kind task --actionable --due-before yesterday --count

# Overview with IDs ready for follow-up mutations
agenda brief --days 7 --ids

# Preview a change without touching disk
agenda set "Q4 report" status=done --dry-run
agenda rm "old meeting" --dry-run

# Atomic multi-step write with $0 ID chaining & 1 undo step
agenda batch --label "Q4 Sprint" '[
  {"op":"create","kind":"task","folder":"work/q4","fields":{"title":"Q4 Launch","due":"2026-12-15","priority":"high","owner":"alice"}},
  {"op":"create","kind":"task","folder":"work/q4","fields":{"title":"Write changelog","parent":"$0","estimate":"45m"}},
  {"op":"add","text":"Launch review next Friday 2pm-3pm #work","folder":"work/q4"}
]'

# Move an item to another subfolder and auto-update every parent/links pointer
agenda mv "Q4 Launch" --folder archive/2026

# Undo / redo (persists across separate CLI calls)
agenda undo
```

### Direct Core API Escape Hatch (`agenda call`)

Need any of the 36 core methods directly?

```sh
agenda --json call free '{"from":"tomorrow","to":"+7d","min":60,"day_start":"09:00","day_end":"18:00"}'
agenda --json call conflicts '{}'
agenda --json call trash '{}'
```

---

## 4. MCP Server Setup (`agenda mcp`)

Replace `/home/you/.local/bin/agenda`, `/path/to/agenda`, and `America/New_York` with your actual values.

### Claude Code

```sh
claude mcp add agenda -e TZ=America/New_York -- ~/.local/bin/agenda --dir ~/agenda mcp
```

### Claude Desktop / Cursor / Windsurf (`mcpServers`)

```json
{
  "mcpServers": {
    "agenda": {
      "command": "/home/you/.local/bin/agenda",
      "args": ["--dir", "/path/to/agenda", "mcp"],
      "env": {
        "TZ": "America/New_York"
      }
    }
  }
}
```

### OpenCode (`opencode.json`)

```json
{
  "mcp": {
    "agenda": {
      "type": "local",
      "command": ["/home/you/.local/bin/agenda", "--dir", "/path/to/agenda", "mcp"],
      "environment": {
        "TZ": "America/New_York"
      }
    }
  }
}
```

### Hermes (`~/.hermes/config.yaml`)

```yaml
mcp_servers:
  agenda:
    command: /home/you/.local/bin/agenda
    args: ["--dir", "/path/to/agenda", "mcp"]
    env:
      TZ: America/New_York
```

---

## 5. All 21 MCP Tools

| Tool | Purpose |
|---|---|
| `agenda_brief` | Compact overview (~500 tokens): today, next N days, overdue/upcoming/scheduled tasks (deferred hidden), conflicts. Pass `ids: true` to include file IDs. |
| `agenda_query` | **Unified composable query**: combines `kind`, relative `from`/`to`, `expand`, `include_subscriptions`, `folder`, `calendars`, `tags`, `status`, `priority`, `parent`, `has_url`, `due_*`, `scheduled_*`, `actionable`, fuzzy `q`, custom YAML `where`, `fields`, `omit_empty`, `count_only`, `group_by`. |
| `agenda_list` | Expanded event occurrences + tasks on a date range (supports `fields` & `omit_empty`). |
| `agenda_folders` | Recursive folder tree under `events/` and `tasks/` with item counts. |
| `agenda_free` | Free time slots between two dates (`min_minutes`, `day_start`, `day_end`). |
| `agenda_search` | Accent- and typo-tolerant full-text search across title, location, URL, folder, tags, links, and notes. |
| `agenda_calendars` | List calendars (names, colors, default alarms, ICS subscriptions). |
| `agenda_tasks` | List tasks filtered by `status`, `folder`, `calendar`, `tag`, `parent`, `include_deferred`. |
| `agenda_get` | Fetch a single item (supports `fields` projection and `omit_empty`; full item includes `body`, `extra`, `rev`). |
| `agenda_add` | Create an event or task from **English or French natural language** (auto-extracts dates, times, recurrences, locations, tags, URLs, priority, alarms, `~45m` estimates) + optional `folder`. |
| `agenda_add_event` | Create an event with explicit structured fields (`folder`, `url`, `parent`, `links`, `extra`…). |
| `agenda_add_task` | Create a task with explicit structured fields (`due`, `scheduled`, `defer`, `estimate`, `folder`, `url`, `parent`, `links`, `extra`…). |
| `agenda_update` | Partial update with three-way merge (`null` removes a field; supports `dry_run`). |
| `agenda_move` | Move/resize an event or a single recurring occurrence (`scope: "one" \| "all"`). |
| `agenda_refile` | Move/rename a file across subfolders and automatically rewrite all `parent`/`links` references (1 undo step; supports `dry_run`). |
| `agenda_batch` | Atomic multi-operation transaction: 1 `agenda_undo`, full rollback on error, `$0`/`$1` ID chaining, `dry_run` validation. |
| `agenda_complete_task` | Complete or reopen a task (recurring tasks advance automatically; supports `dry_run`). |
| `agenda_delete` | Soft-delete to `.trash/`, or delete a single occurrence (`occurrence`; supports `dry_run`). |
| `agenda_conflicts` | List Syncthing or field-level merge conflicts. |
| `agenda_undo` / `agenda_redo` | Undo or redo the last write operation. |

---

## 6. Composable Workflow Recipes

Agenda imposes no rigid system. Stack the same primitives to build any workflow:

- **Projects & Subtasks**: place items under `folder: "projects/mobile-app"`, link child tasks via `parent: "tasks/projects/mobile-app/milestone-1.md"`, and create entire project trees in one atomic `batch` using `"parent": "$0"`.
- **GTD / Tickler / Time-Blocking**: use `defer` to hide future tasks until they become actionable, `scheduled` for the day you plan to work on them, `due` for hard deadlines, and `estimate` for effort (`~45m`), then query with `--actionable`.
- **Courses / Kanban / CRM**: add arbitrary custom YAML fields (`course: physics`, `stage: review`, `client: acme`, `weight: 3`) via `agenda set` or `extra` and query with `--where course=physics --fields title,due,weight`.
- **Safe Reorganization**: use `agenda mv` / `agenda_refile` to archive or restructure folders without breaking any `parent` or `links` pointers.
- **Reusable Agent Skill**: drop [`docs/agent-skill.md`](agent-skill.md) into your agent's skills directory (`~/.hermes/skills/agenda/SKILL.md`, Claude Code skills, etc.).

---

## 7. Safety Guardrails

- **No permanent deletion**: every delete moves the file to `.trash/` and is reversible with `undo`.
- **Strict path containment**: IDs are validated (`events/`, `tasks/`, `calendars/`; no `..`, no traversal).
- **Concurrent edits**: three-way field-level merge preserves edits from other devices; same-field conflicts keep the external value and create a `*.agenda-conflict-*.md` file surfaced in the UI.
- **Zero network**: `agenda mcp` only touches `--dir` and `~/.local/state/agenda/` (persistent undo journal).
