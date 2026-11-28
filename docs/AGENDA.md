# Agenda Folder Format — Version 1

This file specifies the on-disk format of an Agenda folder. It is automatically
copied to the root of every new agenda folder so any human or AI agent can read
and edit files directly without going through the app. The app is simply a view
and engine over these plain-text files.

## Directory Layout

```
agenda/
├── AGENDA.md                        this specification
├── calendars/<name>.md              one calendar: color, default alarm, or ICS subscription
├── events/<folder>/<file>.md        one event (defaults to YYYY-MM, or any nested subfolder)
├── tasks/<folder>/<file>.md         one task (root or any nested subfolder: work/q4/…)
├── .cache/subscriptions/*.ics       cached copies of iCalendar subscriptions (regenerable)
└── .trash/                          deleted items (never permanently erased)
```

- One file = one item. File names are free-form (letters, digits, `-`), and
  **subfolders** under `events/` and `tasks/` can be arbitrarily nested (e.g.
  `tasks/projects/launch/checklist.md` or `events/work/demo.md`).
- An item's **ID** is its relative path from the agenda root.
- The `YYYY-MM` folder is only a default organizer: rescheduling an event **does
  not rename** its file. To move or rename an item into another subfolder while
  automatically updating all `parent` and `links` references, use `refile` /
  `agenda mv`.
- Every file starts with a YAML front matter block between two `---` lines,
  followed by a free-form Markdown body (notes, checklists, links, context…).
- **Composable building blocks**: Agenda imposes no rigid methodology (no
  hardcoded "projects", "sprints", "kanban", or "GTD"). Stack orthogonal
  primitives freely: nested folders, calendars, tags, `url`, `parent`, `links`,
  dates (`due`, `scheduled`, `defer`, `estimate`), and **arbitrary custom YAML
  fields** (preserved byte-for-byte and queryable via `query` + `where`).
- Encoding: UTF-8, `\n` line endings.

## Dates and Times

| Form                       | Meaning                                                |
|----------------------------|--------------------------------------------------------|
| `2026-10-02`               | all-day date                                           |
| `2026-10-02 14:30`         | floating local time (interpreted in the device's TZ)   |
| `2026-10-02T14:30:00Z`     | absolute UTC timestamp                                 |
| `2026-10-02 14:30+02:00`   | absolute timestamp with UTC offset                     |

A timestamp without an explicit timezone is interpreted in the viewing device's
local timezone (or in the item's `tz:` field if set). On a server running in
UTC, set `TZ=America/New_York` (or your IANA timezone) in the environment.

## Event — `events/YYYY-MM/*.md`

```yaml
---
title: Dentist
start: 2026-10-02 14:00
end: 2026-10-02 15:00
calendar: health
location: Downtown Clinic
tags: [health]
alarm: [15m, 1d]
---
Bring insurance card.
```

| Field      | Required | Description |
|------------|----------|-------------|
| `title`    | yes | event title |
| `start`    | yes | start date (all-day) or date + time |
| `end`      | no | end date/time. All-day: **inclusive last day** (default: `start`). Timed: exclusive end (default: `start` + 1h). `duration: 1h30` is accepted instead |
| `calendar` | no | file stem in `calendars/` (without `.md`) |
| `location` | no | location |
| `url`      | no | primary URL (video call, web page, `mailto:`, `file://`…); exported as iCalendar `URL:` |
| `parent`   | no | ID of a parent item (project, milestone…); exported as `RELATED-TO:` |
| `links`    | no | list of related references (item IDs, local files, or URLs) |
| `tags`     | no | list of keywords: `[a, b]` |
| `repeat`   | no | iCalendar recurrence rule (RRULE), e.g. `FREQ=WEEKLY;BYDAY=TU` |
| `except`   | no | skipped occurrences of a recurrence: `[2026-10-06, 2026-10-13 18:30]` |
| `tz`       | no | IANA timezone (`Europe/Paris`, `America/New_York`) for `start`/`end` |
| `alarm`    | no | reminders before start: `[15m, 1h, 2d, 1w]`. `alarm: none` disables the calendar's default alarm |
| `status`   | no | `confirmed` (default), `tentative`, `cancelled` |
| `uid`      | no | iCalendar UID (for lossless import/export) |

For all-day events, alarms are computed relative to `09:00` on that day.

### Recurrence Rules (RRULE, RFC 5545)

Supports `FREQ` (`DAILY`, `WEEKLY`, `MONTHLY`, `YEARLY`), `INTERVAL`, `COUNT`,
`UNTIL`, `BYDAY` (with ordinals: `1MO`, `-1FR`), `BYMONTHDAY` (negative values
supported), `BYMONTH`, `BYSETPOS`, and `WKST`. Examples:

- Every Tuesday: `FREQ=WEEKLY;BYDAY=TU`
- Every other weekday: `FREQ=DAILY;INTERVAL=2;BYDAY=MO,TU,WE,TH,FR`
- Last Friday of the month: `FREQ=MONTHLY;BYDAY=-1FR`
- Yearly anniversary: `FREQ=YEARLY`
- 10 times: `FREQ=DAILY;COUNT=10`; until June 1: `UNTIL=20260601`

To edit **a single occurrence**: add its timestamp to `except` and create a
separate event (the app and `agenda_move` with `scope: "one"` do this
automatically).

## Task — `tasks/*.md`

```yaml
---
title: Submit Q4 report
status: todo
due: 2026-10-03
priority: high
estimate: 1h30
tags: [work]
---
- [ ] Draft outline
- [ ] Proofread figures
```

| Field       | Description |
|-------------|-------------|
| `title`     | task title (required) |
| `status`    | `todo` (default), `doing`, `waiting`, `done`, `cancelled` |
| `due`       | hard deadline: date or date + time |
| `scheduled` | planned work date/time (distinct from `due`); exported as iCalendar `DTSTART` |
| `defer`     | hide from actionable views and `brief` until this date/time |
| `estimate`  | estimated effort (`30m`, `1h30`); exported as iCalendar `DURATION` |
| `priority`  | `high`, `medium`, `low` (default: none) |
| `url`       | primary URL (ticket, doc, email…) |
| `parent`    | parent item ID (projects, milestones, subtasks) |
| `links`     | list of links to other items, local files, or URLs |
| `done_at`   | completion timestamp (set automatically) |
| `repeat`    | RRULE: completing the task advances it to the next occurrence |
| `calendar`, `tags`, `alarm` | same as events (`alarm` triggers relative to `due`) |

## Calendar — `calendars/<name>.md`

```yaml
---
title: Health
color: "#e0527a"
alarm: [1h]
---
```

| Field    | Description |
|----------|-------------|
| `title`  | display name (default: file stem) |
| `color`  | hex color `#rrggbb` |
| `alarm`  | default alarm(s) for events in this calendar |
| `url`    | read-only iCalendar subscription URL (`https://…` or `webcal://…`) |
| `hidden` | `true` to hide this calendar by default |

A calendar with `url:` is a read-only subscription: its events come from
`.cache/subscriptions/<name>.ics`, refreshed by the app or `agenda sub update`.

## Data Safety Rules

1. **Atomic writes**: writes go to `.syncthing.<name>.tmp` (ignored by
   Syncthing), `fsync`, then atomic rename.
2. **Soft delete**: deleting moves files into `.trash/YYYYMMDD-HHMMSS__<path>`.
3. **Sync conflicts**: Syncthing conflicts (`*.sync-conflict-*.md`) are detected
   and surfaced in the app for field-by-field resolution; never silently deleted.
4. **Three-way merge**: if another device or agent edits a file while you edit
   it, edits to different fields merge cleanly; on a same-field collision, **the
   external version is kept** and your proposal is saved as
   `*.agenda-conflict-*.md` for manual resolution.
