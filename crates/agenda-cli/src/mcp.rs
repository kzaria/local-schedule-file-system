//! `agenda mcp` : serveur MCP (Model Context Protocol) sur stdio.
//! Messages JSON-RPC 2.0, un par ligne.

use crate::Ctx;
use agenda_core::json::Json;
use std::io::{BufRead, Write};

const INSTRUCTIONS: &str = "Local-first Markdown+YAML calendar & task manager (composable building blocks). \
Start with agenda_brief (situation), agenda_calendars, and agenda_folders. \
Dates: YYYY-MM-DD, YYYY-MM-DD HH:MM, or relative (today, tomorrow, yesterday, this-week, next-week, this-month, +7d, 2026-12). \
Use `fields` (e.g. [\"title\",\"due\"] or [\"all\"]) and `omit_empty: true` on read calls to minimize tokens. \
agenda_add accepts English or French natural language with URL, @location, #tags, +calendar, !priority, ~estimate. \
IDs are relative paths (events/2026-10/dentist.md, tasks/projects/app/spec.md). \
Use agenda_refile to move/rename while updating parent/links refs, and agenda_batch for atomic multi-step writes ($0/$1 chaining, single undo). \
Deletes go to .trash/ and agenda_undo reverses the last action.";

fn prop(t: &str, d: &str) -> Json {
    Json::obj().set("type", t).set("description", d)
}

fn arr(d: &str) -> Json {
    Json::obj().set("type", "array").set("items", Json::obj().set("type", "string")).set("description", d)
}

fn schema(props: Vec<(&'static str, Json)>, required: &[&str]) -> Json {
    let mut p = Json::obj();
    for (k, v) in props {
        p.insert(k, v);
    }
    Json::obj()
        .set("type", "object")
        .set("properties", p)
        .set("required", required.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

fn tools() -> Vec<(&'static str, &'static str, Json)> {
    let date = "YYYY-MM-DD or YYYY-MM-DD HH:MM";
    vec![
        (
            "agenda_brief",
            "Compact summary (~450 tokens): today, upcoming days, overdue/due tasks, conflicts.",
            schema(
                vec![
                    ("days", prop("integer", "horizon in days (default 7)")),
                    ("ids", prop("boolean", "append [id] on each line")),
                ],
                &[],
            ),
        ),
        (
            "agenda_list",
            "Expanded event occurrences and tasks in a time window (relative dates supported: today, next-week, +7d…).",
            schema(
                vec![
                    ("from", prop("string", "YYYY-MM-DD, today, this-week, next-week, this-month, +7d…")),
                    ("to", prop("string", "end date/period (inclusive if date)")),
                    ("days", prop("integer", "days from start when `to` omitted (default 7)")),
                    ("calendars", arr("filter by calendar names")),
                    ("include_subscriptions", prop("boolean", "include iCal subscriptions (default true)")),
                    ("fields", arr("return only these fields (or [\"all\"])")),
                    ("omit_empty", prop("boolean", "omit null/empty fields")),
                ],
                &[],
            ),
        ),
        (
            "agenda_search",
            "Accent-insensitive full-text search with 1-typo tolerance on words ≥ 4 chars.",
            schema(
                vec![
                    ("query", prop("string", "search terms")),
                    ("limit", prop("integer", "max results (default 50)")),
                    ("offset", prop("integer", "pagination offset")),
                    ("fuzzy", prop("boolean", "1-typo tolerance (default true)")),
                    ("fields", arr("return only these fields")),
                    ("omit_empty", prop("boolean", "omit null/empty fields")),
                ],
                &["query"],
            ),
        ),
        (
            "agenda_free",
            "Find free time slots between two dates within daily working hours.",
            schema(
                vec![
                    ("from", prop("string", date)),
                    ("to", prop("string", date)),
                    ("min_minutes", prop("integer", "minimum slot length (default 30)")),
                    ("day_start", prop("string", "HH:MM (default 08:00)")),
                    ("day_end", prop("string", "HH:MM (default 20:00)")),
                ],
                &[],
            ),
        ),
        (
            "agenda_calendars",
            "List calendars (name, title, color, default alarms, read-only subscriptions).",
            schema(vec![], &[]),
        ),
        (
            "agenda_folders",
            "Folder tree under events/ and tasks/ with item and open-task counts.",
            schema(vec![], &[]),
        ),
        (
            "agenda_query",
            "Unified composable query across events, subscriptions, and tasks: time window, expanded recurrences, folder, calendars, tags, status, priority, parent, URL, due/scheduled/defer, search, custom YAML `where`, count, group_by, and field projection.",
            schema(
                vec![
                    ("kind", prop("string", "all (default), event, or task")),
                    ("from", prop("string", "window start (YYYY-MM-DD, today, this-week, next-week, this-month, +7d…)")),
                    ("to", prop("string", "window end (inclusive if date/period)")),
                    ("days", prop("integer", "horizon in days from `from`")),
                    ("expand", prop("boolean", "expand recurrences (default true when from/to/days set)")),
                    ("include_subscriptions", prop("boolean", "include iCal subscriptions (default true)")),
                    ("folder", prop("string", "folder prefix, e.g. projects/app")),
                    ("calendars", arr("filter by calendar names")),
                    ("tags", arr("all required tags (accent-insensitive)")),
                    ("status", arr("accepted statuses, e.g. [\"todo\",\"doing\"]")),
                    ("priority", arr("high, medium, low")),
                    ("parent", prop("string", "exact parent ID or \"none\" for root items")),
                    ("has_url", prop("boolean", "true: with URL, false: without")),
                    ("has_due", prop("boolean", "true: with due date, false: without")),
                    ("due_before", prop("string", "due <= date (absolute or relative: yesterday, next-week…)")),
                    ("due_after", prop("string", "due >= date")),
                    ("scheduled_before", prop("string", "scheduled <= date")),
                    ("scheduled_after", prop("string", "scheduled >= date")),
                    ("actionable", prop("boolean", "true: open non-deferred tasks")),
                    ("include_deferred", prop("boolean", "include deferred tasks (default true, false if actionable)")),
                    ("q", prop("string", "optional full-text search")),
                    ("fuzzy", prop("boolean", "1-typo tolerance on q (default false)")),
                    ("where", Json::obj().set("type", "object").set("description", "exact match on any custom YAML key (null = absent)")),
                    ("sort", prop("string", "due, scheduled, start, priority, title, or id")),
                    ("offset", prop("integer", "pagination offset")),
                    ("limit", prop("integer", "max results (default 100)")),
                    ("count_only", prop("boolean", "return only {count}")),
                    ("group_by", prop("string", "status, folder, calendar, priority, kind, or date")),
                    ("fields", arr("project only these fields (e.g. [\"title\",\"due\"], [\"all\"], or custom YAML keys)")),
                    ("omit_empty", prop("boolean", "omit null/empty fields")),
                ],
                &[],
            ),
        ),
        (
            "agenda_add",
            "Create an event or task from natural language (EN or FR: URL, @location, #tags, +calendar, !priority, ~estimate).",
            schema(
                vec![
                    ("text", prop("string", "e.g. \"Standup Friday 2pm https://meet.example.org/a #work\", \"Report tomorrow !high ~45m\"")),
                    ("folder", prop("string", "optional target subfolder (e.g. projects/app)")),
                ],
                &["text"],
            ),
        ),
        (
            "agenda_add_event",
            "Create an event with explicit fields (folder, url, parent, links, custom YAML `extra`).",
            schema(
                vec![
                    ("title", prop("string", "title")),
                    ("start", prop("string", &format!("{date}; date only = all-day"))),
                    ("end", prop("string", "end; all-day = inclusive last day")),
                    ("folder", prop("string", "subfolder under events/ (default YYYY-MM)")),
                    ("location", prop("string", "location")),
                    ("url", prop("string", "primary URL")),
                    ("parent", prop("string", "parent item ID")),
                    ("links", arr("linked item IDs, local paths, or URLs")),
                    ("calendar", prop("string", "calendar name")),
                    ("tags", arr("tags")),
                    ("repeat", prop("string", "RRULE, e.g. FREQ=WEEKLY;BYDAY=TU")),
                    ("alarm", arr("reminders before start, e.g. [\"15m\",\"1d\"]")),
                    ("notes", prop("string", "Markdown notes")),
                    ("extra", Json::obj().set("type", "object").set("description", "custom YAML fields")),
                ],
                &["title", "start"],
            ),
        ),
        (
            "agenda_add_task",
            "Create a task with explicit fields (due, scheduled, defer, estimate, folder, url, parent, links, `extra`).",
            schema(
                vec![
                    ("title", prop("string", "title")),
                    ("due", prop("string", &format!("hard deadline ({date})"))),
                    ("scheduled", prop("string", &format!("planned work date ({date})"))),
                    ("defer", prop("string", &format!("hide until ({date})"))),
                    ("estimate", prop("string", "estimated effort, e.g. 30m, 1h30")),
                    ("folder", prop("string", "subfolder under tasks/ (e.g. projects/app)")),
                    ("status", prop("string", "todo (default), doing, waiting, done, cancelled")),
                    ("priority", prop("string", "high, medium, or low")),
                    ("url", prop("string", "primary URL")),
                    ("parent", prop("string", "parent item ID")),
                    ("links", arr("linked item IDs, paths, or URLs")),
                    ("calendar", prop("string", "calendar name")),
                    ("tags", arr("tags")),
                    ("repeat", prop("string", "RRULE: completing advances due date")),
                    ("alarm", arr("reminders before due, e.g. [\"1h\"]")),
                    ("notes", prop("string", "Markdown notes")),
                    ("extra", Json::obj().set("type", "object").set("description", "custom YAML fields")),
                ],
                &["title"],
            ),
        ),
        (
            "agenda_get",
            "Get one item, optionally projected to specific fields (e.g. [\"status\",\"due\"] or [\"all\"]).",
            schema(
                vec![
                    ("id", prop("string", "item ID (relative path)")),
                    ("fields", arr("return only these fields (default: all parsed fields without duplicating raw)")),
                    ("omit_empty", prop("boolean", "omit null/empty fields")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_update",
            "Partially update an item with 3-way merge (`null` deletes a field; `body` updates Markdown notes).",
            schema(
                vec![
                    ("id", prop("string", "item ID")),
                    ("fields", Json::obj().set("type", "object").set("description", "fields to update (null deletes)")),
                    ("rev", prop("string", "expected revision (optional)")),
                    ("dry_run", prop("boolean", "validate without writing")),
                ],
                &["id", "fields"],
            ),
        ),
        (
            "agenda_move",
            "Reschedule or resize an event (scope=\"one\" detaches one occurrence; scope=\"all\" shifts the series).",
            schema(
                vec![
                    ("id", prop("string", "event ID")),
                    ("start", prop("string", &format!("new start ({date})"))),
                    ("end", prop("string", "new end (optional: preserves duration)")),
                    ("occurrence", prop("string", "occurrence key from agenda_list")),
                    ("scope", prop("string", "one (default) or all")),
                ],
                &["id", "start"],
            ),
        ),
        (
            "agenda_complete_task",
            "Complete or reopen a task (done=false). Repeating tasks advance to the next due date.",
            schema(
                vec![
                    ("id", prop("string", "task ID")),
                    ("done", prop("boolean", "default true")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_delete",
            "Move an item to .trash/, or delete one occurrence of a repeating event.",
            schema(
                vec![
                    ("id", prop("string", "item ID")),
                    ("occurrence", prop("string", "occurrence key to skip")),
                    ("dry_run", prop("boolean", "validate without writing")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_refile",
            "Move/rename a file to another subfolder and automatically rewrite parent/links references (single undo).",
            schema(
                vec![
                    ("id", prop("string", "current item ID")),
                    ("folder", prop("string", "target subfolder (or \"\" for root)")),
                    ("name", prop("string", "new filename stem (without .md)")),
                    ("update_refs", prop("boolean", "update parent/links pointing here (default true)")),
                    ("dry_run", prop("boolean", "preview target path without writing")),
                ],
                &["id"],
            ),
        ),
        (
            "agenda_batch",
            "Execute multiple write ops atomically (single undo, full rollback on error, \"$0\"/\"$1\" ID chaining).",
            schema(
                vec![
                    ("ops", Json::obj().set("type", "array").set("items", Json::obj().set("type", "object")).set("description", "list of {op: create|add|update|move|delete|task_done|refile|calendar_save, ...}")),
                    ("label", prop("string", "undo history label")),
                    ("dry_run", prop("boolean", "validate all steps without writing")),
                ],
                &["ops"],
            ),
        ),
        (
            "agenda_tasks",
            "List open tasks (filterable by status, folder, calendar, tag, parent; supports pagination & fields).",
            schema(
                vec![
                    ("status", prop("string", "todo, doing, waiting, done, cancelled")),
                    ("folder", prop("string", "filter by subfolder")),
                    ("calendar", prop("string", "filter by calendar")),
                    ("tag", prop("string", "filter by tag")),
                    ("parent", prop("string", "filter by parent ID or \"none\"")),
                    ("include_done", prop("boolean", "include completed tasks")),
                    ("include_deferred", prop("boolean", "include deferred tasks (default true)")),
                    ("limit", prop("integer", "max results")),
                    ("offset", prop("integer", "pagination offset")),
                    ("fields", arr("return only these fields")),
                    ("omit_empty", prop("boolean", "omit null/empty fields")),
                ],
                &[],
            ),
        ),
        (
            "agenda_conflicts",
            "List Syncthing or concurrent-edit conflicts with field-by-field diffs.",
            schema(vec![], &[]),
        ),
        (
            "agenda_undo",
            "Undo the last write operation.",
            schema(vec![], &[]),
        ),
        (
            "agenda_redo",
            "Redo the last undone operation.",
            schema(vec![], &[]),
        ),
    ]
}

fn call_tool(ctx: &Ctx, name: &str, a: &Json) -> Result<String, String> {
    let api = |m: &str, p: Json| ctx.api.call_json(m, &p);
    let copy = |keys: &[(&str, &str)]| {
        let mut p = Json::obj();
        for (from, to) in keys {
            if !a.get(from).is_null() {
                p.insert(to, a.get(from).clone());
            }
        }
        p
    };
    let v = match name {
        "agenda_brief" => {
            return api("brief", copy(&[("days", "days"), ("ids", "ids")]))
                .map(|v| v.get("text").str_or("").to_string());
        }
        "agenda_list" => api(
            "list",
            copy(&[
                ("from", "from"),
                ("to", "to"),
                ("days", "days"),
                ("calendars", "calendars"),
                ("include_subscriptions", "include_subscriptions"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ])
            .set("tasks", true),
        )?,
        "agenda_search" => api(
            "search",
            copy(&[
                ("query", "q"),
                ("limit", "limit"),
                ("offset", "offset"),
                ("fuzzy", "fuzzy"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_free" => api(
            "free",
            copy(&[
                ("from", "from"),
                ("to", "to"),
                ("min_minutes", "min"),
                ("day_start", "day_start"),
                ("day_end", "day_end"),
            ]),
        )?,
        "agenda_calendars" => api("calendars", Json::obj())?,
        "agenda_folders" => api("folders", Json::obj())?,
        "agenda_query" => api(
            "query",
            copy(&[
                ("kind", "kind"),
                ("from", "from"),
                ("to", "to"),
                ("days", "days"),
                ("expand", "expand"),
                ("include_subscriptions", "include_subscriptions"),
                ("folder", "folder"),
                ("calendars", "calendars"),
                ("tags", "tags"),
                ("status", "status"),
                ("priority", "priority"),
                ("parent", "parent"),
                ("has_url", "has_url"),
                ("has_due", "has_due"),
                ("due_before", "due_before"),
                ("due_after", "due_after"),
                ("scheduled_before", "scheduled_before"),
                ("scheduled_after", "scheduled_after"),
                ("actionable", "actionable"),
                ("include_deferred", "include_deferred"),
                ("q", "q"),
                ("fuzzy", "fuzzy"),
                ("where", "where"),
                ("sort", "sort"),
                ("offset", "offset"),
                ("limit", "limit"),
                ("count_only", "count_only"),
                ("group_by", "group_by"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_add" => api("add", copy(&[("text", "text"), ("folder", "folder")]))?,
        "agenda_add_event" | "agenda_add_task" => {
            let mut f = Json::obj();
            for (k, v) in a.as_obj() {
                if k == "extra" {
                    for (ek, ev) in v.as_obj() {
                        f.insert(ek, ev.clone());
                    }
                    continue;
                }
                let key = if k == "notes" { "body" } else { k.as_ref() };
                f.insert(key, v.clone());
            }
            api(
                "create",
                Json::obj().set("kind", if name == "agenda_add_event" { "event" } else { "task" }).set("fields", f),
            )?
        }
        "agenda_get" => {
            let mut p = copy(&[("id", "id"), ("fields", "fields"), ("omit_empty", "omit_empty")]);
            if p.get("fields").is_null() {
                p.insert("fields", vec!["all"]);
                if p.get("omit_empty").is_null() {
                    p.insert("omit_empty", true);
                }
            }
            api("get", p)?
        }
        "agenda_update" => {
            api("update", copy(&[("id", "id"), ("fields", "fields"), ("rev", "rev"), ("dry_run", "dry_run")]))?
        }
        "agenda_move" => api(
            "move",
            copy(&[("id", "id"), ("start", "start"), ("end", "end"), ("occurrence", "occurrence"), ("scope", "scope")]),
        )?,
        "agenda_refile" => api(
            "refile",
            copy(&[
                ("id", "id"),
                ("folder", "folder"),
                ("name", "name"),
                ("update_refs", "update_refs"),
                ("dry_run", "dry_run"),
            ]),
        )?,
        "agenda_batch" => api("batch", copy(&[("ops", "ops"), ("label", "label"), ("dry_run", "dry_run")]))?,
        "agenda_complete_task" => api("task_done", copy(&[("id", "id"), ("done", "done")]))?,
        "agenda_delete" => api("delete", copy(&[("id", "id"), ("occurrence", "occurrence"), ("dry_run", "dry_run")]))?,
        "agenda_tasks" => api(
            "tasks",
            copy(&[
                ("status", "status"),
                ("folder", "folder"),
                ("calendar", "calendar"),
                ("tag", "tag"),
                ("parent", "parent"),
                ("include_done", "include_done"),
                ("include_deferred", "include_deferred"),
                ("limit", "limit"),
                ("offset", "offset"),
                ("fields", "fields"),
                ("omit_empty", "omit_empty"),
            ]),
        )?,
        "agenda_conflicts" => api("conflicts", Json::obj())?,
        "agenda_undo" => api("undo", Json::obj())?,
        "agenda_redo" => api("redo", Json::obj())?,
        _ => return Err(format!("outil inconnu : {name}")),
    };
    Ok(v.to_compact())
}

fn reply(out: &mut impl Write, id: &Json, result: Json) {
    let msg = Json::obj().set("jsonrpc", "2.0").set("id", id.clone()).set("result", result);
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

fn error(out: &mut impl Write, id: &Json, code: i64, m: &str) {
    let msg = Json::obj()
        .set("jsonrpc", "2.0")
        .set("id", id.clone())
        .set("error", Json::obj().set("code", code).set("message", m));
    let _ = writeln!(out, "{msg}");
    let _ = out.flush();
}

pub fn handle(ctx: &Ctx, line: &str, out: &mut impl Write) {
    let msg = match Json::parse(line) {
        Ok(m) => m,
        Err(e) => return error(out, &Json::Null, -32700, &e),
    };
    let id = msg.get("id").clone();
    let is_notification = !msg.has("id");
    let method = msg.get("method").str_or("");
    let params = msg.get("params");
    match method {
        "initialize" => {
            let pv = params.get("protocolVersion").as_str().unwrap_or("2025-06-18").to_string();
            reply(
                out,
                &id,
                Json::obj()
                    .set("protocolVersion", pv)
                    .set("capabilities", Json::obj().set("tools", Json::obj().set("listChanged", false)))
                    .set("serverInfo", Json::obj().set("name", "agenda").set("version", agenda_core::VERSION))
                    .set("instructions", INSTRUCTIONS),
            );
        }
        "ping" => reply(out, &id, Json::obj()),
        "tools/list" => {
            let list: Vec<Json> = tools()
                .into_iter()
                .map(|(n, d, s)| Json::obj().set("name", n).set("description", d).set("inputSchema", s))
                .collect();
            reply(out, &id, Json::obj().set("tools", list));
        }
        "tools/call" => {
            let name = params.get("name").str_or("");
            let args = params.get("arguments");
            let (text, is_err) = match call_tool(ctx, name, args) {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            reply(
                out,
                &id,
                Json::obj()
                    .set("content", vec![Json::obj().set("type", "text").set("text", text)])
                    .set("isError", is_err),
            );
        }
        "resources/list" => reply(out, &id, Json::obj().set("resources", Json::Arr(vec![]))),
        "prompts/list" => reply(out, &id, Json::obj().set("prompts", Json::Arr(vec![]))),
        _ if is_notification => {}
        m => error(out, &id, -32601, &format!("méthode inconnue : {m}")),
    }
}

pub fn run(ctx: &Ctx) -> Result<(), String> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        handle(ctx, &line, &mut out);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocole_mcp() {
        let dir = std::env::temp_dir().join(format!("agenda-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Ctx {
            api: agenda_core::Api::new(),
            fmt: crate::Format::Text,
            pretty: false,
            fields: None,
            omit_empty: None,
            dir: dir.clone(),
        };
        ctx.api.open_dir(&dir, true).unwrap();
        let run = |l: &str| {
            let mut out = Vec::new();
            handle(&ctx, l, &mut out);
            String::from_utf8(out).unwrap()
        };
        let r = run(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
        assert!(r.contains("\"protocolVersion\":\"2025-06-18\"") && r.contains("\"tools\""));
        assert_eq!(run(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#), "");
        let r = run(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
        assert!(
            r.contains("agenda_brief")
                && r.contains("agenda_add_event")
                && r.contains("agenda_calendars")
                && r.contains("agenda_folders")
                && r.contains("agenda_query")
                && r.contains("agenda_refile")
                && r.contains("agenda_batch")
                && r.contains("agenda_move")
                && r.contains("agenda_undo")
                && r.contains("agenda_conflicts")
        );
        let r = run(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"agenda_add","arguments":{"text":"Rapport demain !haute https://example.org/rapport","folder":"projets/q4"}}}"#,
        );
        assert!(r.contains("tasks/projets/q4/rapport.md") && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"agenda_add_event","arguments":{"title":"Réunion","start":"2026-10-02 10:00","url":"https://meet.example.org/r","notes":"ordre du jour"}}}"#,
        );
        assert!(r.contains("events/2026-10/reunion.md"), "{r}");
        let raw = std::fs::read_to_string(dir.join("events/2026-10/reunion.md")).unwrap();
        assert!(raw.ends_with("---\nordre du jour\n") && raw.contains("https://meet.example.org/r"));
        let r = run(
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"agenda_move","arguments":{"id":"events/2026-10/reunion.md","start":"2026-10-02 14:00"}}}"#,
        );
        assert!(r.contains("\"isError\":false"), "{r}");
        let r = run(r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"agenda_undo","arguments":{}}}"#);
        assert!(r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"agenda_calendars","arguments":{}}}"#,
        );
        assert!(r.contains("perso") && r.contains("\"isError\":false"), "{r}");
        let r =
            run(r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"agenda_folders","arguments":{}}}"#);
        assert!(r.contains("tasks/projets/q4") && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"agenda_query","arguments":{"has_url":true}}}"#,
        );
        assert!(r.contains("tasks/projets/q4/rapport.md") && r.contains("events/2026-10/reunion.md"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"agenda_batch","arguments":{"ops":[{"op":"create","kind":"task","fields":{"title":"Parent","folder":"projets/q4"}},{"op":"create","kind":"task","fields":{"title":"Enfant","folder":"projets/q4","parent":"$0"}}]}}}"#,
        );
        assert!(r.contains(r#"\"count\":2"#) && r.contains("\"isError\":false"), "{r}");
        let r = run(
            r#"{"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"agenda_refile","arguments":{"id":"tasks/projets/q4/parent.md","folder":"archives"}}}"#,
        );
        assert!(r.contains("tasks/archives/parent.md") && r.contains(r#"\"updated_refs\":1"#), "{r}");
        let r =
            run(r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"agenda_brief","arguments":{}}}"#);
        assert!(r.contains("Rapport"));
        let r = run(
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"agenda_get","arguments":{"id":"../../etc/passwd"}}}"#,
        );
        assert!(r.contains("\"isError\":true"));
        let r = run(r#"{"jsonrpc":"2.0","id":10,"method":"nope"}"#);
        assert!(r.contains("-32601"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
