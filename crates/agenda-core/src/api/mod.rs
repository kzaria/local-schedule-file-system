//! API unique : `Api::call(méthode, JSON) -> JSON`.
//!
//! Toutes les interfaces (application Tauri, CLI, serveur HTTP, serveur MCP) passent
//! par ici. La réponse est toujours `{"ok": true, "result": …}` ou
//! `{"ok": false, "error": "…"}`.
//!
//! Les lectures pures utilisent un verrou partagé (`RwLock::read`) dès qu'aucun
//! changement externe n'est en attente, permettant des requêtes concurrentes sans blocage.

mod mutations;
mod queries;

use crate::json::Json;
use crate::store::{rev_of, Store};
use crate::tz::Tz;
use crate::watch::Watcher;
use queries::{info, s, R};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, Instant};

/// List of API methods with short descriptions (served by `help`).
pub const METHODS: &[(&str, &str)] = &[
    ("version", "core version"),
    ("open", "{path, create?, watch?, journal?} open (or create) an agenda folder; journal: persistent undo file"),
    ("info", "status: folder, item counts, conflicts, invalid files, undo/redo"),
    ("set_timezone", "{tz} device IANA timezone (e.g. America/New_York, Europe/Paris)"),
    ("list", "{from?, to?, calendars?, include_hidden?, tasks?, fields?, omit_empty?} event occurrences (and tasks) in a date range"),
    ("get", "{id, fields?, omit_empty?} full item (fields, body, extra, rev)"),
    ("parse", "{text} parse natural language (English/French) without writing (preview)"),
    ("add", "{text, kind?, folder?, fields?} create from natural language; fields override or extend"),
    ("create", "{kind: event|task|calendar, folder?, fields, dry_run?} create an item"),
    ("update", "{id, fields, rev?, dry_run?} update fields (null removes) with three-way merge"),
    ("refile", "{id, folder?, name?, update_refs?, dry_run?} move/rename a file and update parent/links references"),
    ("batch", "{ops, label?, dry_run?} run multiple writes atomically (1 undo, $0/$1… ID chaining)"),
    ("move", "{id, start, end?, occurrence?, scope?: one|all} move/resize an event"),
    ("delete", "{id, occurrence?, dry_run?} move to .trash/ (or delete a single occurrence)"),
    ("task_done", "{id, done?, dry_run?} complete or reopen a task (recurring tasks advance)"),
    ("undo", "undo last operation"),
    ("redo", "redo undone operation"),
    ("search", "{q, limit?, fields?, omit_empty?} accent- and typo-tolerant full-text search"),
    ("query", "{kind?, from?, to?, expand?, include_subscriptions?, folder?, calendars?, tags?, status?, priority?, parent?, has_url?, has_due?, due_before?, due_after?, scheduled_before?, scheduled_after?, actionable?, include_deferred?, q?, where?, sort?, limit?, fields?, omit_empty?, count_only?, group_by?} composable query"),
    ("folders", "folder tree (events/, tasks/) with item counts"),
    ("tasks", "{status?, folder?, calendar?, tag?, parent?, include_done?, include_deferred?, fields?, omit_empty?} list tasks"),
    ("calendars", "list calendars"),
    ("calendar_save", "{name, fields} create or update a calendar"),
    ("free", "{from?, to?, min?, day_start?, day_end?} free time slots"),
    ("brief", "{days?, ids?} compact overview (for humans and AI agents)"),
    ("alarms", "{from?, to?} reminders due in the interval"),
    ("conflicts", "sync or merge conflicts to resolve"),
    ("conflict_resolve", "{path, keep: original|conflict|{field: original|conflict}}"),
    ("ics_export", "{calendars?, include_subscriptions?} iCalendar feed"),
    ("ics_import", "{text, calendar?} import an iCalendar file"),
    ("sub_targets", "subscriptions to fetch {name, url}"),
    ("sub_store", "{name, text} store downloaded subscription content"),
    ("trash", "items in .trash/"),
    ("trash_restore", "{name} restore an item from .trash/"),
    ("changes", "{since, wait?} long-poll (ms) for external changes; returns new version"),
    ("schema", "compact schema of fields, relative dates, filters, and formats (for AI agents)"),
    ("help", "this list"),
];

struct Inner {
    store: Option<Store>,
    watcher: Option<Arc<Watcher>>,
    tz_override: Option<Tz>,
}

pub struct Api {
    inner: RwLock<Inner>,
    poll: Duration,
}

impl Default for Api {
    fn default() -> Self {
        Api::new()
    }
}

fn ok(v: Json) -> String {
    Json::obj().set("ok", true).set("result", v).to_compact()
}

fn err(m: &str) -> String {
    Json::obj().set("ok", false).set("error", m).to_compact()
}

fn is_readonly_method(method: &str) -> bool {
    matches!(
        method,
        "list"
            | "get"
            | "parse"
            | "search"
            | "query"
            | "folders"
            | "tasks"
            | "calendars"
            | "free"
            | "brief"
            | "alarms"
            | "conflicts"
            | "ics_export"
            | "sub_targets"
            | "trash"
    )
}

impl Api {
    pub fn new() -> Api {
        Api {
            inner: RwLock::new(Inner { store: None, watcher: None, tz_override: None }),
            poll: Duration::from_secs(3),
        }
    }

    /// Période de scrutation (secours quand inotify est indisponible).
    pub fn with_poll(mut self, d: Duration) -> Api {
        self.poll = d;
        self
    }

    fn read(&self) -> RwLockReadGuard<'_, Inner> {
        match self.inner.read() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    fn write(&self) -> RwLockWriteGuard<'_, Inner> {
        match self.inner.write() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    fn sync_watcher(inner: &mut Inner) {
        if let (Some(w), Some(st)) = (&inner.watcher, inner.store.as_mut()) {
            if w.is_dirty() {
                let (paths, full) = w.take();
                if full {
                    st.rescan();
                } else if !paths.is_empty() {
                    st.refresh(&paths);
                }
            }
        }
    }

    /// Ouvre un dossier (raccourci pour les hôtes).
    pub fn open_dir(&self, path: &Path, create: bool) -> Result<(), String> {
        self.call_json("open", &Json::obj().set("path", path.to_string_lossy().to_string()).set("create", create))
            .map(|_| ())
    }

    pub fn call(&self, method: &str, params: &str) -> String {
        let p = match Json::parse(params) {
            Ok(Json::Null) => Json::obj(),
            Ok(p) => p,
            Err(e) => return err(&e),
        };
        // chemin rapide : `list` sérialise directement en JSON sans construire d'arbres Json par occurrence
        let use_fast_list = method == "list"
            && p.get("fields").is_null()
            && !p.get("omit_empty").as_bool().unwrap_or(false)
            && p.get("include_subscriptions").as_bool().unwrap_or(true)
            && p.get("calendar").is_null();
        if use_fast_list {
            let g = self.read();
            let dirty = g.watcher.as_ref().map(|w| w.is_dirty()).unwrap_or(false);
            if !dirty {
                return match g.store.as_ref() {
                    Some(st) => match queries::list_fast_json(st, &p) {
                        Ok(s) => s,
                        Err(e) => err(&e),
                    },
                    None => err("no agenda folder open (call open first)"),
                };
            }
            drop(g);
            let mut g = self.write();
            Self::sync_watcher(&mut g);
            return match g.store.as_ref() {
                Some(st) => match queries::list_fast_json(st, &p) {
                    Ok(s) => s,
                    Err(e) => err(&e),
                },
                None => err("no agenda folder open (call open first)"),
            };
        }
        match self.call_json(method, &p) {
            Ok(v) => ok(v),
            Err(e) => err(&e),
        }
    }

    pub fn call_json(&self, method: &str, p: &Json) -> R {
        match method {
            "version" => return Ok(Json::from(crate::VERSION)),
            "schema" => return Ok(queries::schema()),
            "help" => {
                return Ok(Json::Arr(
                    METHODS.iter().map(|(n, d)| Json::obj().set("method", *n).set("description", *d)).collect(),
                ));
            }
            "open" => return self.open(p),
            "changes" => return self.changes(p),
            "set_timezone" => {
                let name = s(p, "tz")?;
                let tz = Tz::load(name).ok_or_else(|| format!("unknown timezone: {name}"))?;
                let mut g = self.write();
                g.tz_override = Some(tz.clone());
                if let Some(st) = g.store.as_mut() {
                    st.set_local(tz);
                }
                return Ok(Json::from(name));
            }
            _ => {}
        }
        if is_readonly_method(method) {
            let g = self.read();
            let dirty = g.watcher.as_ref().map(|w| w.is_dirty()).unwrap_or(false);
            if !dirty {
                let st = g.store.as_ref().ok_or("no agenda folder open (call open first)")?;
                return dispatch_read(st, method, p);
            }
            drop(g);
            let mut g = self.write();
            Self::sync_watcher(&mut g);
            let st = g.store.as_ref().ok_or("no agenda folder open (call open first)")?;
            return dispatch_read(st, method, p);
        }
        let mut g = self.write();
        Self::sync_watcher(&mut g);
        let st = g.store.as_mut().ok_or("no agenda folder open (call open first)")?;
        let res = dispatch_write(st, method, p);
        if let Some(w) = &g.watcher {
            w.poke();
        }
        res
    }

    fn open(&self, p: &Json) -> R {
        let path = PathBuf::from(s(p, "path")?);
        let path = if let Some(rest) = path.to_str().and_then(|x| x.strip_prefix("~/")) {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(rest)).unwrap_or(path)
        } else {
            path
        };
        let create = p.get("create").as_bool().unwrap_or(false);
        let tz = self.read().tz_override.clone().unwrap_or_else(Tz::local);
        let started = Instant::now();
        let mut store = Store::open(&path, create, tz)?;
        store.journal = p.get("journal").as_str().map(PathBuf::from);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let watcher = if p.get("watch").as_bool().unwrap_or(true) {
            Some(Arc::new(Watcher::start(&path, self.poll)))
        } else {
            None
        };
        let mut g = self.write();
        g.store = Some(store);
        g.watcher = watcher;
        let st = g.store.as_ref().ok_or("ouverture impossible")?;
        Ok(info(st).set("open_ms", (ms * 10.0).round() / 10.0))
    }

    fn changes(&self, p: &Json) -> R {
        let since = p.get("since").as_i64().unwrap_or(0).max(0) as u64;
        let wait = Duration::from_millis(p.get("wait").as_i64().unwrap_or(0).clamp(0, 60_000) as u64);
        let deadline = Instant::now() + wait;
        loop {
            let watcher = {
                // évite un verrou d'écriture tant que rien n'est en attente côté watcher
                let needs_sync = {
                    let g = self.read();
                    g.watcher.as_ref().map(|w| w.is_dirty()).unwrap_or(false)
                };
                if needs_sync {
                    let mut g = self.write();
                    Self::sync_watcher(&mut g);
                }
                let g = self.read();
                let st = g.store.as_ref().ok_or("no agenda folder open")?;
                if st.version > since || Instant::now() >= deadline {
                    let ids = st.changes_since(since);
                    return Ok(Json::obj()
                        .set("version", st.version as i64)
                        .set("full", ids.is_none())
                        .set("ids", ids.unwrap_or_default())
                        .set("conflicts", st.conflicts.len()));
                }
                g.watcher.clone()
            };
            let left = deadline.saturating_duration_since(Instant::now());
            match watcher {
                Some(w) => {
                    w.wait(left.min(Duration::from_secs(5)));
                }
                None => std::thread::sleep(left.min(Duration::from_millis(500))),
            }
        }
    }
}

fn dispatch_read(st: &Store, method: &str, p: &Json) -> R {
    match method {
        "list" => queries::list(st, p),
        "get" => queries::item_json_params(st, p),
        "parse" => Ok(crate::nlp::parse(s(p, "text")?, queries::now_local(st))),
        "search" => queries::search(st, p),
        "query" => queries::query(st, p),
        "folders" => queries::folders(st, p),
        "tasks" => queries::tasks(st, p),
        "calendars" => queries::calendars(st, p),
        "free" => queries::free(st, p),
        "brief" => queries::brief(st, p),
        "alarms" => queries::alarms(st, p),
        "conflicts" => Ok(Json::Arr(st.conflict_list())),
        "ics_export" => queries::ics_export(st, p),
        "sub_targets" => queries::sub_targets(st),
        "trash" => queries::trash_list(st),
        _ => Err(format!("unknown method: {method} (see \"help\")")),
    }
}

fn dispatch_write(st: &mut Store, method: &str, p: &Json) -> R {
    match method {
        "info" => {
            st.load_journal();
            Ok(info(st))
        }
        "add" => mutations::add(st, p),
        "create" => mutations::create(st, p),
        "update" => mutations::update(st, p),
        "refile" => mutations::refile(st, p),
        "batch" => mutations::batch(st, p),
        "move" => mutations::move_event(st, p),
        "delete" => mutations::delete(st, p),
        "task_done" => mutations::task_done(st, p),
        "undo" => {
            let l = st.undo()?;
            Ok(Json::obj().set("undone", l).set("version", st.version as i64))
        }
        "redo" => {
            let l = st.redo()?;
            Ok(Json::obj().set("redone", l).set("version", st.version as i64))
        }
        "calendar_save" => mutations::calendar_save(st, p),
        "conflict_resolve" => mutations::conflict_resolve(st, p),
        "ics_import" => mutations::ics_import(st, p),
        "sub_store" => mutations::sub_store(st, p),
        "trash_restore" => mutations::trash_restore(st, p),
        _ => Err(format!("unknown method: {method} (see \"help\")")),
    }
}

/// Chaîne JSON d'un identifiant de révision (utilisé par les hôtes).
pub fn rev(s: &str) -> String {
    rev_of(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::{now_utc, DateTime};

    fn api(name: &str) -> (Api, PathBuf) {
        let dir = crate::store::tests::tmpdir(name);
        let api = Api::new();
        api.call_json("set_timezone", &Json::obj().set("tz", "Europe/Paris")).unwrap();
        api.call_json("open", &Json::obj().set("path", dir.to_string_lossy().to_string()).set("create", true)).unwrap();
        (api, dir)
    }

    #[test]
    fn protocole() {
        let a = Api::new();
        assert_eq!(a.call("version", ""), format!("{{\"ok\":true,\"result\":\"{}\"}}", crate::VERSION));
        assert!(a.call("list", "{}").contains("no agenda folder"));
        assert!(a.call("x", "{").contains("\"ok\":false"));
        assert!(a.call("inconnue", "{}").contains("\"ok\":false"));
    }

    #[test]
    fn list_fast_equivaut_list_json() {
        let (a, dir) = api("fast-list");
        a.call_json("add", &Json::obj().set("text", "Dentiste \"Cabinet\" demain 14h-15h @Paris #santé")).unwrap();
        let today = Tz::load("Europe/Paris").unwrap().to_local(now_utc()).date;
        let params = Json::obj().set("from", today.to_string()).set("days", 7i64).set("tasks", true);
        let slow = Json::obj().set("ok", true).set("result", a.call_json("list", &params).unwrap());
        let fast = Json::parse(&a.call("list", &params.to_compact())).unwrap();
        assert_eq!(fast, slow);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parcours_complet() {
        let (a, dir) = api("api");
        let r =
            a.call_json("add", &Json::obj().set("text", "Sport tous les mardis 18h30 pendant 1h30 #sport")).unwrap();
        let id = r.get("id").as_str().unwrap().to_string();
        let r = a.call_json("add", &Json::obj().set("text", "Rapport demain !haute")).unwrap();
        let tid = r.get("id").as_str().unwrap().to_string();
        assert!(tid.starts_with("tasks/"));
        let today = Tz::load("Europe/Paris").unwrap().to_local(now_utc()).date;
        let l = a.call_json("list", &Json::obj().set("from", today.to_string()).set("days", 15i64)).unwrap();
        assert!(l.get("events").as_arr().len() >= 2);
        let occ = l.get("events").as_arr()[0].clone();
        assert_eq!(occ.get("recurring").as_bool(), Some(true));
        // déplacer une seule occurrence
        let o = occ.get("occurrence").as_str().unwrap().to_string();
        let start = DateTime::parse(&o).unwrap();
        let ns = start.add_secs(3600);
        let r = a
            .call_json(
                "move",
                &Json::obj()
                    .set("id", id.as_str())
                    .set("occurrence", o.as_str())
                    .set("start", ns.to_string())
                    .set("end", ns.add_secs(5400).to_string())
                    .set("scope", "one"),
            )
            .unwrap();
        assert_ne!(r.get("id").as_str(), Some(id.as_str()));
        a.call_json("undo", &Json::obj()).unwrap();
        // recherche insensible aux accents
        let s = a.call_json("search", &Json::obj().set("q", "RAPPORT")).unwrap();
        assert_eq!(s.as_arr()[0].get("id").as_str(), Some(tid.as_str()));
        // tâche terminée puis annulation
        a.call_json("task_done", &Json::obj().set("id", tid.as_str())).unwrap();
        assert_eq!(
            a.call_json("get", &Json::obj().set("id", tid.as_str())).unwrap().get("status").as_str(),
            Some("done")
        );
        a.call_json("undo", &Json::obj()).unwrap();
        assert_eq!(
            a.call_json("get", &Json::obj().set("id", tid.as_str())).unwrap().get("status").as_str(),
            Some("todo")
        );
        // brief, free, alarms
        let b = a.call_json("brief", &Json::obj()).unwrap();
        assert!(b.get("text").as_str().unwrap().contains("Rapport"));
        assert!(b.get("text").as_str().unwrap().len() < 4000);
        let f = a
            .call_json(
                "free",
                &Json::obj().set("from", today.add_days(1).to_string()).set("to", today.add_days(1).to_string()),
            )
            .unwrap();
        assert!(!f.as_arr().is_empty());
        let al = a
            .call_json("alarms", &Json::obj().set("from", today.to_string()).set("to", today.add_days(14).to_string()))
            .unwrap();
        assert!(al.as_arr().is_empty());
        a.call_json("update", &Json::obj().set("id", id.as_str()).set("fields", Json::obj().set("alarm", vec!["15m"])))
            .unwrap();
        let al = a
            .call_json("alarms", &Json::obj().set("from", today.to_string()).set("to", today.add_days(14).to_string()))
            .unwrap();
        assert!(al.as_arr().len() >= 2);
        // export / import
        let ics = a.call_json("ics_export", &Json::obj()).unwrap();
        assert!(ics.as_str().unwrap().contains("RRULE:FREQ=WEEKLY;BYDAY=TU"));
        let (b2, dir2) = api("api2");
        let r = b2.call_json("ics_import", &Json::obj().set("text", ics.as_str().unwrap())).unwrap();
        assert_eq!(r.get("created").as_i64(), Some(2));
        let r = b2.call_json("ics_import", &Json::obj().set("text", ics.as_str().unwrap())).unwrap();
        assert_eq!(r.get("created").as_i64(), Some(1));
        // suppression + corbeille
        a.call_json("delete", &Json::obj().set("id", tid.as_str())).unwrap();
        let t = a.call_json("trash", &Json::obj()).unwrap();
        let name = t.as_arr()[0].get("name").as_str().unwrap().to_string();
        a.call_json("trash_restore", &Json::obj().set("name", name.as_str())).unwrap();
        assert!(dir.join(&tid).exists());
        // sécurité des identifiants
        assert!(a.call_json("update", &Json::obj().set("id", "../../etc/passwd").set("fields", Json::obj())).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&dir2).unwrap();
    }

    #[test]
    fn changements_externes() {
        let (a, dir) = api("changes");
        let v0 = a.call_json("info", &Json::obj()).unwrap().get("version").as_i64().unwrap();
        let h = std::thread::spawn({
            let dir = dir.clone();
            move || {
                std::thread::sleep(Duration::from_millis(150));
                std::fs::write(dir.join("tasks/externe.md"), "---\ntitle: Ajoutée par Hermes\n---\n").unwrap();
            }
        });
        let r = a.call_json("changes", &Json::obj().set("since", v0).set("wait", 5000i64)).unwrap();
        h.join().unwrap();
        assert!(r.get("version").as_i64().unwrap() > v0);
        assert!(r.get("ids").str_list().unwrap().contains(&"tasks/externe.md".to_string()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn abonnement() {
        let (a, dir) = api("sub");
        a.call_json(
            "calendar_save",
            &Json::obj().set("name", "Fériés").set("fields", Json::obj().set("url", "webcal://example.org/f.ics")),
        )
        .unwrap();
        let t = a.call_json("sub_targets", &Json::obj()).unwrap();
        assert_eq!(t.as_arr()[0].get("url").as_str(), Some("https://example.org/f.ics"));
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Noël\r\nDTSTART;VALUE=DATE:20261225\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        a.call_json("sub_store", &Json::obj().set("name", "feries").set("text", ics)).unwrap();
        let l = a.call_json("list", &Json::obj().set("from", "2026-12-01").set("to", "2026-12-31")).unwrap();
        let e = &l.get("events").as_arr()[0];
        assert_eq!(e.get("title").as_str(), Some("Noël"));
        assert_eq!(e.get("readonly").as_bool(), Some(true));
        let id = e.get("id").as_str().unwrap();
        assert!(a.call_json("delete", &Json::obj().set("id", id)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn briques_composables_query_refile_batch() {
        let (a, dir) = api("composable");
        let today = Tz::load("Europe/Paris").unwrap().to_local(now_utc()).date;
        let tomorrow = today.add_days(1).to_string();
        let next_week = today.add_days(7).to_string();

        // batch atomique : crée un projet, une sous-tâche liée ($0), une tâche différée et un événement avec URL
        let res = a
            .call_json(
                "batch",
                &Json::obj().set("label", "initialiser cours").set(
                    "ops",
                    vec![
                        Json::obj().set("op", "create").set("kind", "task").set(
                            "fields",
                            Json::obj()
                                .set("title", "Réviser contrôle maths")
                                .set("folder", "cours/maths")
                                .set("due", tomorrow.as_str())
                                .set("scheduled", today.to_string())
                                .set("estimate", "1h30")
                                .set("priority", "high")
                                .set("tags", vec!["lycée", "maths"])
                                .set("url", "https://ent.example.org/maths")
                                .set("coef", "3"),
                        ),
                        Json::obj().set("op", "create").set("kind", "task").set(
                            "fields",
                            Json::obj()
                                .set("title", "Faire fiche suites")
                                .set("folder", "cours/maths")
                                .set("parent", "$0")
                                .set("links", vec!["$0", "notes/suites.md"])
                                .set("coef", "3"),
                        ),
                        Json::obj().set("op", "create").set("kind", "task").set(
                            "fields",
                            Json::obj()
                                .set("title", "Inscription concours")
                                .set("folder", "orientation")
                                .set("defer", next_week.as_str())
                                .set("due", today.add_days(30).to_string()),
                        ),
                        Json::obj()
                            .set("op", "add")
                            .set("text", "Visio tutorat demain 18h-19h https://meet.example.org/tut #maths")
                            .set("folder", "cours/maths"),
                    ],
                ),
            )
            .unwrap();
        assert_eq!(res.get("count").as_i64(), Some(4));
        let proj_id = res.get("results").as_arr()[0].get("id").as_str().unwrap().to_string();
        let child_id = res.get("results").as_arr()[1].get("id").as_str().unwrap().to_string();
        let ev_id = res.get("results").as_arr()[3].get("id").as_str().unwrap().to_string();
        assert_eq!(proj_id, "tasks/cours/maths/reviser-controle-maths.md");
        assert_eq!(ev_id, "events/cours/maths/visio-tutorat.md");

        // folders renvoie l'arborescence et les compteurs
        let folders = a.call_json("folders", &Json::obj()).unwrap();
        assert!(folders
            .as_arr()
            .iter()
            .any(|f| f.get("path").as_str() == Some("tasks/cours/maths") && f.get("count").as_i64() == Some(2)));

        // query composable : dossier + parent + champs YAML libres (`where`) + actionable + has_url
        let q1 = a
            .call_json("query", &Json::obj().set("folder", "cours/maths").set("where", Json::obj().set("coef", "3")))
            .unwrap();
        assert_eq!(q1.as_arr().len(), 2);

        let q_children = a.call_json("query", &Json::obj().set("parent", proj_id.as_str())).unwrap();
        assert_eq!(q_children.as_arr().len(), 1);
        assert_eq!(q_children.as_arr()[0].get("id").as_str(), Some(child_id.as_str()));

        let q_act = a.call_json("query", &Json::obj().set("kind", "task").set("actionable", true)).unwrap();
        assert_eq!(q_act.as_arr().len(), 2); // la tâche différée est masquée

        let q_url = a.call_json("query", &Json::obj().set("has_url", true)).unwrap();
        assert_eq!(q_url.as_arr().len(), 2);

        // brief masque les tâches différées et indique le compteur
        let br = a.call_json("brief", &Json::obj()).unwrap();
        assert_eq!(br.get("deferred").as_i64(), Some(1));
        assert!(!br.get("text").as_str().unwrap().contains("Inscription concours"));

        // list_fast_json reste strictement identique à list même avec URL et scheduled
        let params = Json::obj().set("from", today.to_string()).set("days", 3i64).set("tasks", true);
        let slow = Json::obj().set("ok", true).set("result", a.call_json("list", &params).unwrap());
        let fast = Json::parse(&a.call("list", &params.to_compact())).unwrap();
        assert_eq!(fast, slow);

        // refile déplace le parent et met à jour l'enfant
        let rf =
            a.call_json("refile", &Json::obj().set("id", proj_id.as_str()).set("folder", "cours/maths/ds1")).unwrap();
        let moved_id = rf.get("id").as_str().unwrap().to_string();
        assert_eq!(rf.get("updated_refs").as_i64(), Some(1));
        assert_eq!(
            a.call_json("get", &Json::obj().set("id", child_id.as_str())).unwrap().get("parent").as_str(),
            Some(moved_id.as_str())
        );

        // batch en erreur → rollback complet sans trace sur disque
        let bad = a.call_json(
            "batch",
            &Json::obj().set(
                "ops",
                vec![
                    Json::obj()
                        .set("op", "create")
                        .set("kind", "task")
                        .set("fields", Json::obj().set("title", "Ne doit pas persister")),
                    Json::obj()
                        .set("op", "create")
                        .set("kind", "task")
                        .set("fields", Json::obj().set("title", "URL invalide").set("url", "javascript:alert(1)")),
                ],
            ),
        );
        assert!(bad.is_err());
        assert!(!dir.join("tasks/ne-doit-pas-persister.md").exists());

        // undo annule le refile, puis un second undo annule tout le batch initial
        a.call_json("undo", &Json::obj()).unwrap();
        assert!(dir.join(&proj_id).exists());
        a.call_json("undo", &Json::obj()).unwrap();
        assert!(!dir.join(&proj_id).exists());
        assert!(!dir.join(&child_id).exists());
        assert!(!dir.join(&ev_id).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ai_native_projection_periodes_abonnements_et_dry_run() {
        let (a, dir) = api("ai-native");
        let today = Tz::load("Europe/Paris").unwrap().to_local(now_utc()).date;
        let next_mon = today.week_start(0).add_days(7);
        let next_tue = next_mon.add_days(1);

        // créer une tâche avec champ YAML libre + un événement récurrent + un abonnement
        let t = a
            .call_json(
                "create",
                &Json::obj().set("kind", "task").set(
                    "fields",
                    Json::obj()
                        .set("title", "DM Maths Suites")
                        .set("folder", "cours/maths")
                        .set("due", next_tue.to_string())
                        .set("priority", "high")
                        .set("coef", "3")
                        .set("body", "Exercices 1 et 2."),
                ),
            )
            .unwrap();
        let tid = t.get("id").as_str().unwrap().to_string();

        a.call_json(
            "create",
            &Json::obj().set("kind", "event").set(
                "fields",
                Json::obj()
                    .set("title", "Sport")
                    .set("start", format!("{today} 18:00"))
                    .set("end", format!("{today} 19:00"))
                    .set("repeat", "FREQ=DAILY"),
            ),
        )
        .unwrap();

        a.call_json(
            "calendar_save",
            &Json::obj().set("name", "classes").set("fields", Json::obj().set("url", "https://example.org/p.ics")),
        )
        .unwrap();
        let ics = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:p1\r\nSUMMARY:Philosophy Class\r\nDTSTART:{}T080000\r\nDTEND:{}T100000\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
            next_mon.compact(),
            next_mon.compact()
        );
        a.call_json("sub_store", &Json::obj().set("name", "classes").set("text", ics)).unwrap();

        // 1. Projection exacte à 2 champs (+ champ YAML libre direct)
        let p2 = a
            .call_json("get", &Json::obj().set("id", tid.as_str()).set("fields", vec!["status", "due", "coef"]))
            .unwrap();
        assert_eq!(p2.as_obj().len(), 3);
        assert_eq!(p2.get("status").as_str(), Some("todo"));
        assert_eq!(p2.get("due").as_str(), Some(next_tue.to_string().as_str()));
        assert_eq!(p2.get("coef").as_str(), Some("3"));

        // 2. Projection "all" + omit_empty : inclut body et extra sans dupliquer raw ni les champs null
        let pall = a
            .call_json("get", &Json::obj().set("id", tid.as_str()).set("fields", vec!["all"]).set("omit_empty", true))
            .unwrap();
        assert!(!pall.has("raw"));
        assert_eq!(pall.get("body").as_str().map(str::trim), Some("Exercices 1 et 2."));
        assert_eq!(pall.get("extra").get("coef").as_str(), Some("3"));
        assert!(!pall.has("scheduled"));

        // 3. query unifié sur "next-week" : événements répétés + abonnement + tâches
        let q_all = a
            .call_json(
                "query",
                &Json::obj().set("from", "next-week").set("expand", true).set("fields", vec!["kind", "title"]),
            )
            .unwrap();
        let titles: Vec<&str> = q_all.as_arr().iter().filter_map(|x| x.get("title").as_str()).collect();
        assert!(titles.contains(&"DM Maths Suites"), "{titles:?}");
        assert!(titles.contains(&"Philosophy Class"), "{titles:?}");
        assert!(titles.iter().filter(|&&x| x == "Sport").count() == 7, "{titles:?}");

        // 4. query sans abonnements
        let q_nosub =
            a.call_json("query", &Json::obj().set("q", "Philosophy").set("include_subscriptions", false)).unwrap();
        assert!(q_nosub.as_arr().is_empty());

        // 5. count_only & group_by
        let cnt = a
            .call_json("query", &Json::obj().set("kind", "task").set("from", "next-week").set("count_only", true))
            .unwrap();
        assert_eq!(cnt.get("count").as_i64(), Some(1));
        let grp = a.call_json("query", &Json::obj().set("from", "next-week").set("group_by", "kind")).unwrap();
        assert_eq!(grp.as_arr().len(), 2);

        // 6. brief avec ids
        let b = a.call_json("brief", &Json::obj().set("days", 14i64).set("ids", true)).unwrap();
        assert!(b.get("text").as_str().unwrap().contains(&format!("[{tid}]")));

        // 7. search tolérant aux fautes (matsh → Maths)
        let sf = a.call_json("search", &Json::obj().set("q", "matsh")).unwrap();
        assert_eq!(sf.as_arr().len(), 1);
        assert_eq!(sf.as_arr()[0].get("id").as_str(), Some(tid.as_str()));

        // 8. dry_run sur update, refile, delete, batch : rien n'est modifié sur disque
        let dr = a
            .call_json(
                "update",
                &Json::obj()
                    .set("id", tid.as_str())
                    .set("fields", Json::obj().set("status", "done"))
                    .set("dry_run", true),
            )
            .unwrap();
        assert_eq!(dr.get("dry_run").as_bool(), Some(true));
        assert_eq!(
            a.call_json("get", &Json::obj().set("id", tid.as_str()).set("fields", vec!["status"]))
                .unwrap()
                .get("status")
                .as_str(),
            Some("todo")
        );
        let drb = a
            .call_json(
                "batch",
                &Json::obj()
                    .set("dry_run", true)
                    .set("ops", vec![Json::obj().set("op", "add").set("text", "Test demain ~30m")]),
            )
            .unwrap();
        assert_eq!(drb.get("valid").as_bool(), Some(true));

        // 9. schema compact
        let sc = a.call_json("schema", &Json::obj()).unwrap();
        assert!(sc.get("relative_dates").as_arr().iter().any(|x| x.as_str() == Some("next-week")));

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
