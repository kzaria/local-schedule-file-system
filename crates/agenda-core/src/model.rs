//! Éléments de l'agenda lus depuis leur en-tête YAML.
//! Représentation compacte : chaînes partagées (`Arc<str>`), champs rares externalisés
//! (`EventExtra`), statuts/priorités statiques sans allocation.

use crate::date::{parse_duration, Date, DateTime, When, DAY};
use crate::json::Json;
use crate::rrule::RRule;
use crate::store::index::Interner;
use crate::tz::Tz;
use crate::yaml::{Doc, FastDoc, Value};
use std::sync::Arc;

/// Champs peu fréquents d'un événement, alloués uniquement si au moins un est présent.
#[derive(Clone, Debug, Default)]
pub struct EventExtra {
    pub duration: Option<i64>,
    pub except: Box<[When]>,
    pub tz: Option<Arc<str>>,
    pub uid: Option<Box<str>>,
    pub url: Option<Box<str>>,
    pub parent: Option<Arc<str>>,
    pub links: Box<[Box<str>]>,
}

/// Champs optionnels d'une tâche, alloués uniquement si au moins un est présent.
#[derive(Clone, Debug, Default)]
pub struct TaskExtra {
    pub done_at: Option<Box<str>>,
    pub repeat: Option<Box<RRule>>,
    pub url: Option<Box<str>>,
    pub parent: Option<Arc<str>>,
    pub links: Box<[Box<str>]>,
    pub scheduled: Option<When>,
    pub defer: Option<When>,
    pub estimate: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub id: Arc<str>,
    pub title: Box<str>,
    pub start: When,
    pub end: Option<When>,
    pub calendar: Option<Arc<str>>,
    pub location: Option<Box<str>>,
    pub tags: Arc<[Arc<str>]>,
    pub repeat: Option<Box<RRule>>,
    /// `None` : rappel par défaut du calendrier ; `Some([])` : aucun rappel.
    pub alarm: Option<Arc<[i64]>>,
    pub body: Box<str>,
    pub extra: Option<Box<EventExtra>>,
    /// 0 = confirmed, 1 = tentative, 2 = cancelled
    status_code: u8,
    pub readonly: bool,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: Arc<str>,
    pub title: Box<str>,
    pub status: &'static str,
    pub due: Option<When>,
    pub priority: Option<&'static str>,
    pub calendar: Option<Arc<str>>,
    pub tags: Arc<[Arc<str>]>,
    pub alarm: Option<Arc<[i64]>>,
    pub body: Box<str>,
    pub extra: Option<Box<TaskExtra>>,
}

#[derive(Clone, Debug)]
pub struct Calendar {
    pub name: String,
    pub title: String,
    pub color: String,
    pub alarm: Vec<i64>,
    pub url: Option<String>,
    pub hidden: bool,
}

pub const STATUSES: [&str; 5] = ["todo", "doing", "waiting", "done", "cancelled"];
pub const PRIORITIES: [&str; 3] = ["high", "medium", "low"];

const PALETTE: [&str; 10] =
    ["#6d5dfc", "#e0527a", "#1f9d8b", "#f08c2e", "#3b82f6", "#9b59b6", "#16a34a", "#d97706", "#0ea5e9", "#db2777"];

pub fn default_color(name: &str) -> &'static str {
    let h = name.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

/// `alarm: [15m, 1d]`, `alarm: 15m`, `alarm: none`.
pub fn parse_alarms(v: &Value) -> Option<Vec<i64>> {
    match v {
        Value::Null => None,
        Value::Str(s) if matches!(s.trim().to_lowercase().as_str(), "none" | "non" | "aucun" | "false" | "off") => {
            Some(vec![])
        }
        _ => {
            let mut a: Vec<i64> = v.as_list().iter().filter_map(|s| parse_duration(s)).collect();
            a.sort();
            a.dedup();
            Some(a)
        }
    }
}

fn opt(doc: &Doc, k: &str) -> Option<String> {
    doc.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn opt_fast(doc: &FastDoc<'_>, k: &str) -> Option<String> {
    doc.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn parse_status_code(s: Option<&str>) -> u8 {
    match s.map(|x| x.to_lowercase()).as_deref() {
        Some("cancelled" | "annulé" | "annule") => 2,
        Some("tentative" | "provisoire") => 1,
        _ => 0,
    }
}

fn parse_task_status(s: Option<&str>) -> &'static str {
    let Some(s) = s else { return "todo" };
    match s.trim().to_lowercase().as_str() {
        "todo" | "à faire" | "a faire" | "open" | "needs-action" => "todo",
        "doing" | "en cours" | "in-process" | "in progress" => "doing",
        "waiting" | "attente" | "en attente" => "waiting",
        "done" | "fait" | "fini" | "terminé" | "completed" => "done",
        "cancelled" | "annulé" => "cancelled",
        _ => "todo",
    }
}

fn build_extra(
    duration: Option<i64>,
    except: Vec<When>,
    tz: Option<Arc<str>>,
    uid: Option<Box<str>>,
    url: Option<Box<str>>,
    parent: Option<Arc<str>>,
    links: Vec<Box<str>>,
) -> Option<Box<EventExtra>> {
    if duration.is_none()
        && except.is_empty()
        && tz.is_none()
        && uid.is_none()
        && url.is_none()
        && parent.is_none()
        && links.is_empty()
    {
        None
    } else {
        Some(Box::new(EventExtra {
            duration,
            except: except.into_boxed_slice(),
            tz,
            uid,
            url,
            parent,
            links: links.into_boxed_slice(),
        }))
    }
}

#[allow(clippy::too_many_arguments)]
fn build_task_extra(
    done_at: Option<Box<str>>,
    repeat: Option<Box<RRule>>,
    url: Option<Box<str>>,
    parent: Option<Arc<str>>,
    links: Vec<Box<str>>,
    scheduled: Option<When>,
    defer: Option<When>,
    estimate: Option<i64>,
) -> Option<Box<TaskExtra>> {
    if done_at.is_none()
        && repeat.is_none()
        && url.is_none()
        && parent.is_none()
        && links.is_empty()
        && scheduled.is_none()
        && defer.is_none()
        && estimate.is_none()
    {
        None
    } else {
        Some(Box::new(TaskExtra {
            done_at,
            repeat,
            url,
            parent,
            links: links.into_boxed_slice(),
            scheduled,
            defer,
            estimate,
        }))
    }
}

/// Extrait le dossier logique d'un identifiant (`tasks/cours/maths/dm.md` → `cours/maths`, `tasks/a.md` → `""`).
pub fn folder_of_id(id: &str) -> &str {
    let rest = id.strip_prefix("events/").or_else(|| id.strip_prefix("tasks/")).unwrap_or(id);
    match rest.rsplit_once('/') {
        Some((dir, _)) => dir,
        None => "",
    }
}

impl Event {
    pub fn from_doc(id: &str, doc: &Doc) -> Result<Event, String> {
        Self::from_doc_with(Arc::from(id), doc, None)
    }

    pub fn from_doc_with(id: Arc<str>, doc: &Doc, mut intern: Option<&mut Interner>) -> Result<Event, String> {
        let title = opt(doc, "title").unwrap_or_else(|| "(sans titre)".into()).into_boxed_str();
        let start_s = opt(doc, "start").ok_or("champ start manquant")?;
        let start = When::parse(&start_s).ok_or_else(|| format!("start illisible : {start_s}"))?;
        let end = match opt(doc, "end") {
            Some(s) => Some(When::parse(&s).ok_or_else(|| format!("end illisible : {s}"))?),
            None => None,
        };
        let repeat = match opt(doc, "repeat").or_else(|| opt(doc, "rrule")) {
            Some(r) => Some(Box::new(RRule::parse(&r)?)),
            None => None,
        };
        let duration = opt(doc, "duration").and_then(|d| parse_duration(&d));
        let except: Vec<When> = doc.get("except").as_list().iter().filter_map(|s| When::parse(s)).collect();
        let calendar = opt(doc, "calendar").map(|c| match intern.as_deref_mut() {
            Some(i) => i.str(&c),
            None => Arc::from(c),
        });
        let tz = opt(doc, "tz").map(|z| match intern.as_deref_mut() {
            Some(i) => i.str(&z),
            None => Arc::from(z),
        });
        let raw_tags = doc.get("tags").as_list();
        let tags: Arc<[Arc<str>]> = match intern.as_deref_mut() {
            Some(i) => i.tags(&raw_tags),
            None => Arc::from(raw_tags.into_iter().map(Arc::<str>::from).collect::<Vec<_>>()),
        };
        let alarm = parse_alarms(&doc.get("alarm")).map(|a| match intern.as_deref_mut() {
            Some(i) => i.alarms(a),
            None => Arc::from(a),
        });
        let uid = opt(doc, "uid").map(String::into_boxed_str);
        let url = opt(doc, "url").map(String::into_boxed_str);
        let parent = opt(doc, "parent").map(|p| match intern {
            Some(i) => i.str(&p),
            None => Arc::from(p),
        });
        let links: Vec<Box<str>> = doc.get("links").as_list().into_iter().map(String::into_boxed_str).collect();
        Ok(Event {
            id,
            title,
            start,
            end,
            calendar,
            location: opt(doc, "location").map(String::into_boxed_str),
            tags,
            repeat,
            alarm,
            body: doc.body.clone().into_boxed_str(),
            extra: build_extra(duration, except, tz, uid, url, parent, links),
            status_code: parse_status_code(opt(doc, "status").as_deref()),
            readonly: false,
        })
    }

    pub fn from_fast(id: Arc<str>, doc: &FastDoc<'_>, mut intern: Option<&mut Interner>) -> Result<Event, String> {
        let title = doc
            .plain_str("title")
            .map(Box::<str>::from)
            .or_else(|| opt_fast(doc, "title").map(String::into_boxed_str))
            .unwrap_or_else(|| Box::from("(sans titre)"));
        let start = if let Some(s) = doc.plain_str("start") {
            When::parse(s).ok_or_else(|| format!("start illisible : {s}"))?
        } else {
            let s = opt_fast(doc, "start").ok_or("champ start manquant")?;
            When::parse(&s).ok_or_else(|| format!("start illisible : {s}"))?
        };
        let end = if let Some(s) = doc.plain_str("end") {
            Some(When::parse(s).ok_or_else(|| format!("end illisible : {s}"))?)
        } else {
            match opt_fast(doc, "end") {
                Some(s) => Some(When::parse(&s).ok_or_else(|| format!("end illisible : {s}"))?),
                None => None,
            }
        };
        let repeat = if let Some(r) = doc.plain_str("repeat").or_else(|| doc.plain_str("rrule")) {
            Some(Box::new(RRule::parse(r)?))
        } else {
            match opt_fast(doc, "repeat").or_else(|| opt_fast(doc, "rrule")) {
                Some(r) => Some(Box::new(RRule::parse(&r)?)),
                None => None,
            }
        };
        let duration = doc
            .plain_str("duration")
            .and_then(parse_duration)
            .or_else(|| opt_fast(doc, "duration").and_then(|d| parse_duration(&d)));
        let except: Vec<When> = if doc.raw("except").is_some() {
            doc.value("except").as_list().iter().filter_map(|s| When::parse(s)).collect()
        } else {
            Vec::new()
        };
        let calendar = doc
            .plain_str("calendar")
            .map(|c| match intern.as_deref_mut() {
                Some(i) => i.str(c),
                None => Arc::from(c),
            })
            .or_else(|| {
                opt_fast(doc, "calendar").map(|c| match intern.as_deref_mut() {
                    Some(i) => i.str(&c),
                    None => Arc::from(c),
                })
            });
        let tz = doc
            .plain_str("tz")
            .map(|z| match intern.as_deref_mut() {
                Some(i) => i.str(z),
                None => Arc::from(z),
            })
            .or_else(|| {
                opt_fast(doc, "tz").map(|z| match intern.as_deref_mut() {
                    Some(i) => i.str(&z),
                    None => Arc::from(z),
                })
            });
        let tags: Arc<[Arc<str>]> = if doc.raw("tags").is_some() {
            let raw_tags = doc.value("tags").as_list();
            match intern.as_deref_mut() {
                Some(i) => i.tags(&raw_tags),
                None => Arc::from(raw_tags.into_iter().map(Arc::<str>::from).collect::<Vec<_>>()),
            }
        } else {
            match intern.as_deref_mut() {
                Some(i) => i.empty_tags(),
                None => Arc::from([] as [Arc<str>; 0]),
            }
        };
        let alarm = if doc.raw("alarm").is_some() {
            parse_alarms(&doc.value("alarm")).map(|a| match intern.as_deref_mut() {
                Some(i) => i.alarms(a),
                None => Arc::from(a),
            })
        } else {
            None
        };
        let location = doc
            .plain_str("location")
            .map(Box::<str>::from)
            .or_else(|| opt_fast(doc, "location").map(String::into_boxed_str));
        let uid =
            doc.plain_str("uid").map(Box::<str>::from).or_else(|| opt_fast(doc, "uid").map(String::into_boxed_str));
        let url =
            doc.plain_str("url").map(Box::<str>::from).or_else(|| opt_fast(doc, "url").map(String::into_boxed_str));
        let parent = doc
            .plain_str("parent")
            .map(|p| match intern.as_deref_mut() {
                Some(i) => i.str(p),
                None => Arc::from(p),
            })
            .or_else(|| {
                opt_fast(doc, "parent").map(|p| match intern {
                    Some(i) => i.str(&p),
                    None => Arc::from(p),
                })
            });
        let links: Vec<Box<str>> = if doc.raw("links").is_some() {
            doc.value("links").as_list().into_iter().map(String::into_boxed_str).collect()
        } else {
            Vec::new()
        };
        let status_code = parse_status_code(doc.plain_str("status").or_else(|| doc.raw("status")));
        Ok(Event {
            id,
            title,
            start,
            end,
            calendar,
            location,
            tags,
            repeat,
            alarm,
            body: Box::from(doc.body),
            extra: build_extra(duration, except, tz, uid, url, parent, links),
            status_code,
            readonly: false,
        })
    }

    pub fn status(&self) -> &'static str {
        match self.status_code {
            1 => "tentative",
            2 => "cancelled",
            _ => "confirmed",
        }
    }

    pub fn duration(&self) -> Option<i64> {
        self.extra.as_ref().and_then(|e| e.duration)
    }

    pub fn except(&self) -> &[When] {
        self.extra.as_ref().map(|e| e.except.as_ref()).unwrap_or(&[])
    }

    pub fn tz(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.tz.as_deref())
    }

    pub fn uid(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.uid.as_deref())
    }

    pub fn url(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.url.as_deref())
    }

    pub fn parent(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.parent.as_deref())
    }

    pub fn links(&self) -> &[Box<str>] {
        self.extra.as_ref().map(|e| e.links.as_ref()).unwrap_or(&[])
    }

    pub fn folder(&self) -> &str {
        folder_of_id(&self.id)
    }

    pub fn all_day(&self) -> bool {
        self.start.is_date()
    }

    /// Durée en secondes (journées entières : nombre de jours × 86400).
    pub fn duration_secs(&self, zone: &Tz) -> i64 {
        match (self.start, self.end) {
            (When::Date(s), Some(When::Date(e))) => ((e.days() - s.days()).max(0) + 1) * DAY,
            (When::Date(_), _) => self.duration().map(|d| d.max(DAY)).unwrap_or(DAY),
            (s, Some(e)) if !e.is_date() => (instant(e, zone) - instant(s, zone)).max(0),
            _ => self.duration().unwrap_or(3600),
        }
    }

    /// Heure murale de départ dans le fuseau de l'événement.
    pub fn wall_start(&self) -> DateTime {
        match self.start {
            When::Date(d) => d.midnight(),
            When::Local(dt) => dt,
            When::Utc(t) => DateTime::from_secs(t),
        }
    }

    /// Score de recherche sans allocation de chaîne concaténée.
    pub fn search_score(&self, q: &crate::search::Query, buf: &mut String) -> u32 {
        self.search_score_fuzzy(q, buf, false)
    }

    pub fn search_score_fuzzy(&self, q: &crate::search::Query, buf: &mut String, fuzzy: bool) -> u32 {
        let mut fields: [&str; 16] = [""; 16];
        let mut n = 0usize;
        if let Some(l) = self.location.as_deref() {
            fields[n] = l;
            n += 1;
        }
        if let Some(c) = self.calendar.as_deref() {
            fields[n] = c;
            n += 1;
        }
        if let Some(u) = self.url() {
            fields[n] = u;
            n += 1;
        }
        let folder = self.folder();
        if !folder.is_empty() {
            fields[n] = folder;
            n += 1;
        }
        for tg in self.tags.iter() {
            if n + 1 < fields.len() {
                fields[n] = tg.as_ref();
                n += 1;
            }
        }
        if !self.body.is_empty() {
            fields[n] = &self.body;
            n += 1;
        }
        if self.tags.len() + 5 <= fields.len() && self.links().is_empty() {
            q.score_with_buf_fuzzy(&self.title, &fields[..n], buf, fuzzy)
        } else {
            let mut v: Vec<&str> = Vec::with_capacity(self.tags.len() + self.links().len() + 5);
            if let Some(l) = self.location.as_deref() {
                v.push(l);
            }
            if let Some(c) = self.calendar.as_deref() {
                v.push(c);
            }
            if let Some(u) = self.url() {
                v.push(u);
            }
            if !folder.is_empty() {
                v.push(folder);
            }
            for tg in self.tags.iter() {
                v.push(tg.as_ref());
            }
            for lk in self.links() {
                v.push(lk.as_ref());
            }
            if !self.body.is_empty() {
                v.push(&self.body);
            }
            q.score_with_buf_fuzzy(&self.title, &v, buf, fuzzy)
        }
    }
}

/// Instant d'une valeur temporelle dans un fuseau.
pub fn instant(w: When, zone: &Tz) -> i64 {
    match w {
        When::Date(d) => zone.to_utc(d.midnight()),
        When::Local(dt) => zone.to_utc(dt),
        When::Utc(t) => t,
    }
}

impl Task {
    pub fn from_doc(id: &str, doc: &Doc) -> Result<Task, String> {
        Self::from_doc_with(Arc::from(id), doc, None)
    }

    pub fn from_doc_with(id: Arc<str>, doc: &Doc, mut intern: Option<&mut Interner>) -> Result<Task, String> {
        let status = parse_task_status(opt(doc, "status").as_deref());
        let due = match opt(doc, "due") {
            Some(s) => Some(When::parse(&s).ok_or_else(|| format!("due illisible : {s}"))?),
            None => None,
        };
        let scheduled = match opt(doc, "scheduled") {
            Some(s) => Some(When::parse(&s).ok_or_else(|| format!("scheduled illisible : {s}"))?),
            None => None,
        };
        let defer = match opt(doc, "defer") {
            Some(s) => Some(When::parse(&s).ok_or_else(|| format!("defer illisible : {s}"))?),
            None => None,
        };
        let estimate = opt(doc, "estimate").and_then(|d| parse_duration(&d));
        let priority = opt(doc, "priority").map(|p| normalize_priority_static(&p));
        let calendar = opt(doc, "calendar").map(|c| match intern.as_deref_mut() {
            Some(i) => i.str(&c),
            None => Arc::from(c),
        });
        let raw_tags = doc.get("tags").as_list();
        let tags: Arc<[Arc<str>]> = match intern.as_deref_mut() {
            Some(i) => i.tags(&raw_tags),
            None => Arc::from(raw_tags.into_iter().map(Arc::<str>::from).collect::<Vec<_>>()),
        };
        let alarm = parse_alarms(&doc.get("alarm")).map(|a| match intern.as_deref_mut() {
            Some(i) => i.alarms(a),
            None => Arc::from(a),
        });
        let done_at = opt(doc, "done_at").map(String::into_boxed_str);
        let repeat = match opt(doc, "repeat") {
            Some(r) => Some(Box::new(RRule::parse(&r)?)),
            None => None,
        };
        let url = opt(doc, "url").map(String::into_boxed_str);
        let parent = opt(doc, "parent").map(|p| match intern {
            Some(i) => i.str(&p),
            None => Arc::from(p),
        });
        let links: Vec<Box<str>> = doc.get("links").as_list().into_iter().map(String::into_boxed_str).collect();
        Ok(Task {
            id,
            title: opt(doc, "title").unwrap_or_else(|| "(sans titre)".into()).into_boxed_str(),
            status,
            due,
            priority,
            calendar,
            tags,
            alarm,
            body: doc.body.clone().into_boxed_str(),
            extra: build_task_extra(done_at, repeat, url, parent, links, scheduled, defer, estimate),
        })
    }

    pub fn from_fast(id: Arc<str>, doc: &FastDoc<'_>, mut intern: Option<&mut Interner>) -> Result<Task, String> {
        let status = parse_task_status(doc.plain_str("status").or_else(|| doc.raw("status")));
        let due = if let Some(s) = doc.plain_str("due") {
            Some(When::parse(s).ok_or_else(|| format!("due illisible : {s}"))?)
        } else {
            match opt_fast(doc, "due") {
                Some(s) => Some(When::parse(&s).ok_or_else(|| format!("due illisible : {s}"))?),
                None => None,
            }
        };
        let scheduled = if let Some(s) = doc.plain_str("scheduled") {
            Some(When::parse(s).ok_or_else(|| format!("scheduled illisible : {s}"))?)
        } else {
            match opt_fast(doc, "scheduled") {
                Some(s) => Some(When::parse(&s).ok_or_else(|| format!("scheduled illisible : {s}"))?),
                None => None,
            }
        };
        let defer = if let Some(s) = doc.plain_str("defer") {
            Some(When::parse(s).ok_or_else(|| format!("defer illisible : {s}"))?)
        } else {
            match opt_fast(doc, "defer") {
                Some(s) => Some(When::parse(&s).ok_or_else(|| format!("defer illisible : {s}"))?),
                None => None,
            }
        };
        let estimate = doc
            .plain_str("estimate")
            .and_then(parse_duration)
            .or_else(|| opt_fast(doc, "estimate").and_then(|d| parse_duration(&d)));
        let priority = doc
            .plain_str("priority")
            .map(normalize_priority_static)
            .or_else(|| opt_fast(doc, "priority").map(|p| normalize_priority_static(&p)));
        let calendar = doc
            .plain_str("calendar")
            .map(|c| match intern.as_deref_mut() {
                Some(i) => i.str(c),
                None => Arc::from(c),
            })
            .or_else(|| {
                opt_fast(doc, "calendar").map(|c| match intern.as_deref_mut() {
                    Some(i) => i.str(&c),
                    None => Arc::from(c),
                })
            });
        let tags: Arc<[Arc<str>]> = if doc.raw("tags").is_some() {
            let raw_tags = doc.value("tags").as_list();
            match intern.as_deref_mut() {
                Some(i) => i.tags(&raw_tags),
                None => Arc::from(raw_tags.into_iter().map(Arc::<str>::from).collect::<Vec<_>>()),
            }
        } else {
            match intern.as_deref_mut() {
                Some(i) => i.empty_tags(),
                None => Arc::from([] as [Arc<str>; 0]),
            }
        };
        let alarm = if doc.raw("alarm").is_some() {
            parse_alarms(&doc.value("alarm")).map(|a| match intern.as_deref_mut() {
                Some(i) => i.alarms(a),
                None => Arc::from(a),
            })
        } else {
            None
        };
        let title = doc
            .plain_str("title")
            .map(Box::<str>::from)
            .or_else(|| opt_fast(doc, "title").map(String::into_boxed_str))
            .unwrap_or_else(|| Box::from("(sans titre)"));
        let done_at = doc
            .plain_str("done_at")
            .map(Box::<str>::from)
            .or_else(|| opt_fast(doc, "done_at").map(String::into_boxed_str));
        let repeat = if let Some(r) = doc.plain_str("repeat") {
            Some(Box::new(RRule::parse(r)?))
        } else {
            match opt_fast(doc, "repeat") {
                Some(r) => Some(Box::new(RRule::parse(&r)?)),
                None => None,
            }
        };
        let url =
            doc.plain_str("url").map(Box::<str>::from).or_else(|| opt_fast(doc, "url").map(String::into_boxed_str));
        let parent = doc
            .plain_str("parent")
            .map(|p| match intern.as_deref_mut() {
                Some(i) => i.str(p),
                None => Arc::from(p),
            })
            .or_else(|| {
                opt_fast(doc, "parent").map(|p| match intern {
                    Some(i) => i.str(&p),
                    None => Arc::from(p),
                })
            });
        let links: Vec<Box<str>> = if doc.raw("links").is_some() {
            doc.value("links").as_list().into_iter().map(String::into_boxed_str).collect()
        } else {
            Vec::new()
        };
        Ok(Task {
            id,
            title,
            status,
            due,
            priority,
            calendar,
            tags,
            alarm,
            body: Box::from(doc.body),
            extra: build_task_extra(done_at, repeat, url, parent, links, scheduled, defer, estimate),
        })
    }

    pub fn is_open(&self) -> bool {
        matches!(self.status, "todo" | "doing" | "waiting")
    }

    pub fn done_at(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.done_at.as_deref())
    }

    pub fn repeat(&self) -> Option<&RRule> {
        self.extra.as_ref().and_then(|e| e.repeat.as_deref())
    }

    pub fn url(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.url.as_deref())
    }

    pub fn parent(&self) -> Option<&str> {
        self.extra.as_ref().and_then(|e| e.parent.as_deref())
    }

    pub fn links(&self) -> &[Box<str>] {
        self.extra.as_ref().map(|e| e.links.as_ref()).unwrap_or(&[])
    }

    pub fn scheduled(&self) -> Option<When> {
        self.extra.as_ref().and_then(|e| e.scheduled)
    }

    pub fn defer(&self) -> Option<When> {
        self.extra.as_ref().and_then(|e| e.defer)
    }

    pub fn estimate(&self) -> Option<i64> {
        self.extra.as_ref().and_then(|e| e.estimate)
    }

    pub fn folder(&self) -> &str {
        folder_of_id(&self.id)
    }

    fn when_date(w: When) -> Date {
        match w {
            When::Date(d) => d,
            When::Local(dt) => dt.date,
            When::Utc(t) => DateTime::from_secs(t).date,
        }
    }

    pub fn due_date(&self) -> Option<Date> {
        self.due.map(Self::when_date)
    }

    pub fn scheduled_date(&self) -> Option<Date> {
        self.scheduled().map(Self::when_date)
    }

    pub fn defer_date(&self) -> Option<Date> {
        self.defer().map(Self::when_date)
    }

    pub fn is_deferred(&self, today: Date) -> bool {
        self.defer_date().map(|d| d > today).unwrap_or(false)
    }

    pub fn search_score(&self, q: &crate::search::Query, buf: &mut String) -> u32 {
        self.search_score_fuzzy(q, buf, false)
    }

    pub fn search_score_fuzzy(&self, q: &crate::search::Query, buf: &mut String, fuzzy: bool) -> u32 {
        let mut fields: [&str; 16] = [""; 16];
        let mut n = 0usize;
        if let Some(c) = self.calendar.as_deref() {
            fields[n] = c;
            n += 1;
        }
        if let Some(u) = self.url() {
            fields[n] = u;
            n += 1;
        }
        let folder = self.folder();
        if !folder.is_empty() {
            fields[n] = folder;
            n += 1;
        }
        for tg in self.tags.iter() {
            if n + 1 < fields.len() {
                fields[n] = tg.as_ref();
                n += 1;
            }
        }
        if !self.body.is_empty() {
            fields[n] = &self.body;
            n += 1;
        }
        if self.tags.len() + 4 <= fields.len() && self.links().is_empty() {
            q.score_with_buf_fuzzy(&self.title, &fields[..n], buf, fuzzy)
        } else {
            let mut v: Vec<&str> = Vec::with_capacity(self.tags.len() + self.links().len() + 4);
            if let Some(c) = self.calendar.as_deref() {
                v.push(c);
            }
            if let Some(u) = self.url() {
                v.push(u);
            }
            if !folder.is_empty() {
                v.push(folder);
            }
            for tg in self.tags.iter() {
                v.push(tg.as_ref());
            }
            for lk in self.links() {
                v.push(lk.as_ref());
            }
            if !self.body.is_empty() {
                v.push(&self.body);
            }
            q.score_with_buf_fuzzy(&self.title, &v, buf, fuzzy)
        }
    }

    pub fn to_json(&self, local: &Tz) -> Json {
        let fmt_when = |w: When| match w {
            When::Utc(t) => local.to_local(t).to_string(),
            o => o.to_file_string(),
        };
        let due = self.due.map(fmt_when);
        let scheduled = self.scheduled().map(fmt_when);
        let defer = self.defer().map(fmt_when);
        Json::obj()
            .set("id", self.id.as_ref())
            .set("kind", "task")
            .set("folder", self.folder())
            .set("title", self.title.as_ref())
            .set("status", self.status)
            .set("due", due)
            .set("scheduled", scheduled)
            .set("defer", defer)
            .set("estimate", self.estimate().map(crate::date::format_duration))
            .set("priority", self.priority)
            .set("calendar", self.calendar.as_deref())
            .set("tags", self.tags.iter().map(|t| Json::from(t.as_ref())).collect::<Vec<_>>())
            .set("url", self.url())
            .set("parent", self.parent())
            .set("links", self.links().iter().map(|l| Json::from(l.as_ref())).collect::<Vec<_>>())
            .set("done_at", self.done_at())
            .set("repeat", self.repeat().map(|r| r.to_rule_string()))
            .set("body", self.body.as_ref())
    }
}

pub fn normalize_priority_static(p: &str) -> &'static str {
    match p.trim().to_lowercase().as_str() {
        "high" | "haute" | "h" | "1" | "urgent" | "urgente" | "!" | "!!!" | "a" => "high",
        "low" | "basse" | "b" | "3" | "faible" | "c" => "low",
        _ => "medium",
    }
}

pub fn normalize_priority(p: &str) -> String {
    normalize_priority_static(p).into()
}

impl Calendar {
    pub fn from_doc(name: &str, doc: &Doc) -> Calendar {
        let color = opt(doc, "color")
            .filter(|c| {
                c.starts_with('#') && (c.len() == 7 || c.len() == 4) && c[1..].chars().all(|x| x.is_ascii_hexdigit())
            })
            .unwrap_or_else(|| default_color(name).to_string());
        Calendar {
            name: name.to_string(),
            title: opt(doc, "title").unwrap_or_else(|| name.to_string()),
            color,
            alarm: parse_alarms(&doc.get("alarm")).unwrap_or_default(),
            url: opt(doc, "url"),
            hidden: matches!(opt(doc, "hidden").as_deref(), Some("true" | "yes" | "oui")),
        }
    }

    pub fn default_named(name: &str) -> Calendar {
        Calendar {
            name: name.into(),
            title: name.into(),
            color: default_color(name).into(),
            alarm: vec![],
            url: None,
            hidden: false,
        }
    }

    pub fn to_json(&self) -> Json {
        Json::obj()
            .set("name", &self.name)
            .set("title", &self.title)
            .set("color", &self.color)
            .set("alarm", self.alarm.iter().map(|a| crate::date::format_duration(*a)).collect::<Vec<_>>())
            .set("url", self.url.clone())
            .set("hidden", self.hidden)
            .set("readonly", self.url.is_some())
    }
}

/// Nom de fichier lisible : `rendez-vous-dentiste`.
pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in crate::search::fold(s).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "element".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evenement() {
        let d = Doc::parse("---\ntitle: Sport\nstart: 2026-09-22 18:30\nend: 2026-09-22 20:00\nrepeat: FREQ=WEEKLY;BYDAY=TU\nexcept: [2026-10-06]\nalarm: [1h, 15m]\ntags: sport\n---\n");
        let e = Event::from_doc("events/x.md", &d).unwrap();
        assert_eq!(e.duration_secs(&Tz::utc()), 5400);
        assert_eq!(e.alarm.as_deref(), Some(&[900, 3600][..]));
        assert_eq!(e.tags.iter().map(|s| s.as_ref()).collect::<Vec<_>>(), vec!["sport"]);
        assert_eq!(e.except().len(), 1);
        assert!(e.repeat.is_some());
        let d = Doc::parse("---\ntitle: Vacances\nstart: 2026-10-20\nend: 2026-10-24\nalarm: none\n---\n");
        let e = Event::from_doc("x", &d).unwrap();
        assert!(e.all_day());
        assert_eq!(e.duration_secs(&Tz::utc()), 5 * DAY);
        assert_eq!(e.alarm.as_deref(), Some(&[][..]));
        assert!(Event::from_doc("x", &Doc::parse("---\ntitle: x\n---\n")).is_err());
    }

    #[test]
    fn tache() {
        let d = Doc::parse("---\ntitle: Rapport\nstatus: fait\npriority: haute\ndue: 2026-09-25\n---\n");
        let t = Task::from_doc("tasks/r.md", &d).unwrap();
        assert_eq!(t.status, "done");
        assert_eq!(t.priority, Some("high"));
        assert_eq!(t.due_date(), Date::new(2026, 9, 25));
    }

    #[test]
    fn briques_composables_modele() {
        let raw = "---\ntitle: Soutenance\nstart: 2026-10-15 10:00\nurl: \"https://meet.example.org/soutenance\"\nparent: tasks/projets/memoire.md\nlinks: [notes/slides.md, \"https://example.org/sujet\"]\n---\n";
        let e1 = Event::from_doc("events/projets/soutenance.md", &Doc::parse(raw)).unwrap();
        let e2 =
            Event::from_fast(Arc::from("events/projets/soutenance.md"), &FastDoc::parse(raw).unwrap(), None).unwrap();
        for e in [&e1, &e2] {
            assert_eq!(e.url(), Some("https://meet.example.org/soutenance"));
            assert_eq!(e.parent(), Some("tasks/projets/memoire.md"));
            assert_eq!(e.links().len(), 2);
            assert_eq!(e.folder(), "projets");
        }
        let raw_t = "---\ntitle: Exercices maths\nstatus: todo\ndue: 2026-10-20\nscheduled: 2026-10-18 14:00\ndefer: 2026-10-16\nestimate: 1h30\nurl: \"https://ent.example.org/dm3\"\nparent: tasks/cours/maths/chapitre4.md\nlinks: [notes/cours4.md]\n---\n";
        let t1 = Task::from_doc("tasks/cours/maths/dm3.md", &Doc::parse(raw_t)).unwrap();
        let t2 = Task::from_fast(Arc::from("tasks/cours/maths/dm3.md"), &FastDoc::parse(raw_t).unwrap(), None).unwrap();
        for t in [&t1, &t2] {
            assert_eq!(t.url(), Some("https://ent.example.org/dm3"));
            assert_eq!(t.parent(), Some("tasks/cours/maths/chapitre4.md"));
            assert_eq!(t.links().len(), 1);
            assert_eq!(t.scheduled_date(), Date::new(2026, 10, 18));
            assert_eq!(t.defer_date(), Date::new(2026, 10, 16));
            assert_eq!(t.estimate(), Some(5400));
            assert_eq!(t.folder(), "cours/maths");
            assert!(t.is_deferred(Date::new(2026, 10, 15).unwrap()));
            assert!(!t.is_deferred(Date::new(2026, 10, 16).unwrap()));
        }
    }

    #[test]
    fn slug() {
        assert_eq!(slugify("Réunion d'équipe : budget 2027 !"), "reunion-d-equipe-budget-2027");
        assert_eq!(slugify("!!!"), "element");
    }
}
