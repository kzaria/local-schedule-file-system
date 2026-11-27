//! Requêtes en lecture seule de l'API (avec sérialisation JSON directe sur le chemin critique `list`).

use crate::date::{format_duration, human_date, now_utc, Date, DateTime, When, DAY, WEEKDAYS_FR};
use crate::json::{write_str, Json};
use crate::model::{default_color, Calendar, Event, Task};
use crate::search::Query;
use crate::store::{Kind, Occ, Store};
use std::fmt::Write as _;

pub(crate) type R = Result<Json, String>;

pub(crate) fn s<'a>(p: &'a Json, k: &str) -> Result<&'a str, String> {
    p.get(k).as_str().filter(|x| !x.is_empty()).ok_or_else(|| format!("paramètre « {k} » manquant"))
}

/// `2026-10-02` ou `2026-10-02 14:00` → heure murale.
pub(crate) fn parse_dt(v: &str) -> Result<DateTime, String> {
    match When::parse(v) {
        Some(When::Date(d)) => Ok(d.midnight()),
        Some(When::Local(dt)) => Ok(dt),
        Some(When::Utc(t)) => Ok(DateTime::from_secs(t)),
        None => Err(format!("date illisible : {v}")),
    }
}

pub(crate) fn date_label(d: Date, today: Date) -> String {
    match d.days() - today.days() {
        0 => "aujourd'hui".into(),
        1 => "demain".into(),
        -1 => "hier".into(),
        _ => format!("{} {}", &WEEKDAYS_FR[d.weekday() as usize][..3], d.d),
    }
}

pub(crate) fn now_local(st: &Store) -> DateTime {
    st.local.to_local(now_utc())
}

pub(crate) fn calendar_of<'a>(st: &'a Store, name: Option<&str>) -> Option<&'a Calendar> {
    name.and_then(|n| st.calendars.get(n))
}

pub(crate) fn visible(st: &Store, cal: Option<&str>, filter: &Option<Vec<String>>, include_hidden: bool) -> bool {
    if let Some(f) = filter {
        return f.iter().any(|c| Some(c.as_str()) == cal || (c.is_empty() && cal.is_none()));
    }
    include_hidden || !calendar_of(st, cal).map(|c| c.hidden).unwrap_or(false)
}

pub(crate) fn range(st: &Store, p: &Json, default_days: i64) -> Result<(DateTime, DateTime), String> {
    let today = now_local(st).date;
    let from = match p.get("from").as_str() {
        Some(f) => parse_dt(f)?,
        None => today.midnight(),
    };
    let to = match p.get("to").as_str() {
        Some(t) => {
            let dt = parse_dt(t)?;
            // une date seule en borne de fin est incluse
            if t.trim().len() == 10 {
                dt.date.add_days(1).midnight()
            } else {
                dt
            }
        }
        None => from.date.add_days(p.get("days").as_i64().unwrap_or(default_days)).midnight(),
    };
    if to <= from {
        return Err("« to » doit être après « from »".into());
    }
    if to.date.days() - from.date.days() > 3700 {
        return Err("intervalle trop long (10 ans maximum)".into());
    }
    Ok((from, to))
}

pub(crate) fn info(st: &Store) -> Json {
    let invalid: Vec<Json> = st.invalid().iter().map(|(id, e)| Json::obj().set("id", *id).set("error", *e)).collect();
    Json::obj()
        .set("path", st.root.to_string_lossy().to_string())
        .set("version", st.version as i64)
        .set("events", st.events().count())
        .set("tasks", st.tasks().count())
        .set("subscriptions", st.subs.values().map(|v| v.len()).sum::<usize>())
        .set("calendars", st.calendars.len())
        .set("conflicts", st.conflicts.len())
        .set("invalid", invalid)
        .set("timezone", st.local.name.as_str())
        .set("undo", st.undo_label().map(str::to_string))
        .set("redo", st.redo_label().map(str::to_string))
}

pub(crate) fn occ_json(st: &Store, o: &Occ) -> Json {
    let e = o.ev;
    let cal = calendar_of(st, e.calendar.as_deref());
    let fmt = |dt: DateTime| if o.all_day { dt.date.to_string() } else { dt.fast_string() };
    let mut j = Json::obj()
        .set("id", e.id.as_ref())
        .set("title", e.title.as_ref())
        .set("start", fmt(o.start))
        .set("end", fmt(o.end))
        .set("all_day", o.all_day)
        .set("calendar", e.calendar.as_deref())
        .set(
            "color",
            cal.map(|c| c.color.as_str()).unwrap_or_else(|| default_color(e.calendar.as_deref().unwrap_or(""))),
        )
        .set("location", e.location.as_deref())
        .set("tags", e.tags.iter().map(|t| Json::from(t.as_ref())).collect::<Vec<_>>())
        .set("recurring", e.repeat.is_some())
        .set("readonly", e.readonly || cal.map(|c| c.url.is_some()).unwrap_or(false))
        .set("status", e.status());
    if let Some(k) = &o.key {
        j.insert("occurrence", k.as_str());
    }
    j
}

fn push_opt_str(out: &mut String, v: Option<&str>) {
    match v {
        Some(s) => write_str(out, s),
        None => out.push_str("null"),
    }
}

fn push_dt_str(out: &mut String, dt: DateTime, all_day: bool) {
    out.push('"');
    if all_day {
        dt.date.push_to(out);
    } else {
        dt.push_to(out);
    }
    out.push('"');
}

/// Chemin critique : sérialise `list` directement en JSON sans construire d'arbre `Json` par occurrence.
pub(crate) fn list_fast_json(st: &Store, p: &Json) -> Result<String, String> {
    let (from, to) = range(st, p, 7)?;
    let filter = p.get("calendars").str_list();
    let hidden = p.get("include_hidden").as_bool().unwrap_or(false);
    let limit = p.get("limit").as_i64().unwrap_or(5000).max(0) as usize;
    let occs = st.occurrences(from, to);

    let mut out = String::with_capacity(occs.len().min(limit) * 240 + 128);
    out.push_str(r#"{"ok":true,"result":{"from":"#);
    push_dt_str(&mut out, from, false);
    out.push_str(r#","to":"#);
    push_dt_str(&mut out, to, false);
    out.push_str(r#","events":["#);

    let mut emitted = 0usize;
    for o in &occs {
        if !visible(st, o.ev.calendar.as_deref(), &filter, hidden) {
            continue;
        }
        if emitted >= limit {
            break;
        }
        if emitted > 0 {
            out.push(',');
        }
        emitted += 1;
        let e = o.ev;
        let cal = calendar_of(st, e.calendar.as_deref());
        let color = cal.map(|c| c.color.as_str()).unwrap_or_else(|| default_color(e.calendar.as_deref().unwrap_or("")));
        let readonly = e.readonly || cal.map(|c| c.url.is_some()).unwrap_or(false);

        out.push_str(r#"{"id":"#);
        write_str(&mut out, &e.id);
        out.push_str(r#","title":"#);
        write_str(&mut out, &e.title);
        out.push_str(r#","start":"#);
        push_dt_str(&mut out, o.start, o.all_day);
        out.push_str(r#","end":"#);
        push_dt_str(&mut out, o.end, o.all_day);
        out.push_str(r#","all_day":"#);
        out.push_str(if o.all_day { "true" } else { "false" });
        out.push_str(r#","calendar":"#);
        push_opt_str(&mut out, e.calendar.as_deref());
        out.push_str(r#","color":"#);
        write_str(&mut out, color);
        out.push_str(r#","location":"#);
        push_opt_str(&mut out, e.location.as_deref());
        out.push_str(r#","tags":["#);
        for (i, tg) in e.tags.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write_str(&mut out, tg);
        }
        out.push_str(r#"],"recurring":"#);
        out.push_str(if e.repeat.is_some() { "true" } else { "false" });
        out.push_str(r#","readonly":"#);
        out.push_str(if readonly { "true" } else { "false" });
        out.push_str(r#","status":"#);
        write_str(&mut out, e.status());
        if let Some(k) = &o.key {
            out.push_str(r#","occurrence":"#);
            write_str(&mut out, k);
        }
        out.push('}');
    }
    out.push(']');

    if p.get("tasks").as_bool().unwrap_or(false) {
        let tasks: Vec<Json> = st
            .tasks()
            .filter(|t| {
                t.due_date()
                    .map(|d| d >= from.date && d < to.date.add_days(if to.sec > 0 { 1 } else { 0 }))
                    .unwrap_or(false)
            })
            .filter(|t| visible(st, t.calendar.as_deref(), &filter, hidden))
            .map(|t| t.to_json(&st.local))
            .collect();
        out.push_str(r#","tasks":"#);
        let _ = write!(out, "{}", Json::Arr(tasks).to_compact());
    }
    out.push_str("}}");
    Ok(out)
}

pub(crate) fn list(st: &Store, p: &Json) -> R {
    let (from, to) = range(st, p, 7)?;
    let filter = p.get("calendars").str_list();
    let hidden = p.get("include_hidden").as_bool().unwrap_or(false);
    let events: Vec<Json> = st
        .occurrences(from, to)
        .iter()
        .filter(|o| visible(st, o.ev.calendar.as_deref(), &filter, hidden))
        .take(p.get("limit").as_i64().unwrap_or(5000).max(0) as usize)
        .map(|o| occ_json(st, o))
        .collect();
    let mut out = Json::obj().set("from", from.fast_string()).set("to", to.fast_string()).set("events", events);
    if p.get("tasks").as_bool().unwrap_or(false) {
        let tasks: Vec<Json> = st
            .tasks()
            .filter(|t| {
                t.due_date()
                    .map(|d| d >= from.date && d < to.date.add_days(if to.sec > 0 { 1 } else { 0 }))
                    .unwrap_or(false)
            })
            .filter(|t| visible(st, t.calendar.as_deref(), &filter, hidden))
            .map(|t| t.to_json(&st.local))
            .collect();
        out.insert("tasks", tasks);
    }
    Ok(out)
}

pub(crate) fn item_json(st: &Store, id: &str) -> R {
    if let Some(e) = st.event(id).filter(|e| e.readonly) {
        return Ok(event_json(st, e).set("rev", Json::Null).set("readonly", true));
    }
    let it = st.items.get(id).ok_or_else(|| format!("{id} : introuvable"))?;
    let raw = st.read_raw(id).unwrap_or_default();
    let doc = crate::yaml::Doc::parse(&raw);
    let mut extra = Json::obj();
    let known = [
        "title", "start", "end", "calendar", "location", "tags", "repeat", "except", "tz", "alarm", "status", "due",
        "priority", "done_at", "duration", "uid",
    ];
    for k in doc.keys() {
        if !known.contains(&k) {
            extra.insert(
                k,
                doc.str(k).map(Json::from).unwrap_or_else(|| Json::from(doc.raw(k).unwrap_or("").trim().to_string())),
            );
        }
    }
    let base = match &it.kind {
        Kind::Event(e) => event_json(st, e),
        Kind::Task(t) => t.to_json(&st.local),
        Kind::Invalid(m) => Json::obj().set("id", id).set("kind", "invalid").set("error", m.as_ref()),
    };
    Ok(base.set("rev", it.rev_string()).set("raw", raw).set("extra", extra).set("readonly", false))
}

pub(crate) fn event_json(st: &Store, e: &Event) -> Json {
    let cal = calendar_of(st, e.calendar.as_deref());
    Json::obj()
        .set("id", e.id.as_ref())
        .set("kind", "event")
        .set("title", e.title.as_ref())
        .set("start", e.start.to_file_string())
        .set("end", e.end.map(|w| w.to_file_string()))
        .set("duration", e.duration().map(format_duration))
        .set("all_day", e.all_day())
        .set("calendar", e.calendar.as_deref())
        .set("color", cal.map(|c| c.color.as_str()))
        .set("location", e.location.as_deref())
        .set("tags", e.tags.iter().map(|t| Json::from(t.as_ref())).collect::<Vec<_>>())
        .set("repeat", e.repeat.as_ref().map(|r| r.to_rule_string()))
        .set("repeat_text", e.repeat.as_ref().map(|r| r.describe()))
        .set("except", e.except().iter().map(|w| w.to_file_string()).collect::<Vec<_>>())
        .set("tz", e.tz())
        .set(
            "alarm",
            match e.alarm.as_deref() {
                None => Json::Null,
                Some([]) => Json::from("none"),
                Some(a) => Json::from(a.iter().map(|x| format_duration(*x)).collect::<Vec<_>>()),
            },
        )
        .set("status", e.status())
        .set("body", e.body.as_ref())
}

pub(crate) fn search(st: &Store, p: &Json) -> R {
    let q = Query::new(s(p, "q")?);
    let limit = p.get("limit").as_i64().unwrap_or(50).max(0) as usize;
    let today = now_local(st).date;
    let mut hits: Vec<(u32, i64, Json)> = Vec::new();
    let mut buf = String::with_capacity(256);
    for e in st.all_events() {
        let sc = e.search_score(&q, &mut buf);
        if sc > 0 {
            let d = match e.start {
                When::Date(d) => d,
                When::Local(dt) => dt.date,
                When::Utc(t) => st.local.to_local(t).date,
            };
            let dist = (d.days() - today.days()).abs();
            hits.push((
                sc,
                dist,
                Json::obj()
                    .set("id", e.id.as_ref())
                    .set("kind", "event")
                    .set("title", e.title.as_ref())
                    .set("when", e.start.to_file_string())
                    .set("recurring", e.repeat.is_some())
                    .set("calendar", e.calendar.as_deref()),
            ));
        }
    }
    for t in st.tasks() {
        let sc = t.search_score(&q, &mut buf);
        if sc > 0 {
            let dist = t.due_date().map(|d| (d.days() - today.days()).abs()).unwrap_or(9999)
                + if t.is_open() { 0 } else { 5000 };
            hits.push((
                sc,
                dist,
                Json::obj()
                    .set("id", t.id.as_ref())
                    .set("kind", "task")
                    .set("title", t.title.as_ref())
                    .set("when", t.due.map(|w| w.to_file_string()))
                    .set("status", t.status),
            ));
        }
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Ok(Json::Arr(hits.into_iter().take(limit).map(|h| h.2).collect()))
}

pub(crate) fn task_order(t: &Task) -> (u8, i64, u8, &str) {
    let st = match t.status {
        "doing" => 0,
        "todo" => 1,
        "waiting" => 2,
        "done" => 3,
        _ => 4,
    };
    let due = t.due_date().map(|d| d.days()).unwrap_or(i64::MAX);
    let pr = match t.priority {
        Some("high") => 0,
        Some("medium") => 1,
        Some("low") => 3,
        _ => 2,
    };
    (st, due, pr, t.title.as_ref())
}

pub(crate) fn tasks(st: &Store, p: &Json) -> R {
    let incl = p.get("include_done").as_bool().unwrap_or(false);
    let status = p.get("status").as_str();
    let mut v: Vec<&Task> = st
        .tasks()
        .filter(|t| match status {
            Some(s) => t.status == s,
            None => incl || t.is_open(),
        })
        .collect();
    v.sort_by(|a, b| task_order(a).cmp(&task_order(b)));
    Ok(Json::Arr(v.iter().map(|t| t.to_json(&st.local)).collect()))
}

pub(crate) fn calendars(st: &Store) -> R {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for e in st.events() {
        if let Some(c) = e.calendar.as_deref() {
            *counts.entry(c).or_insert(0) += 1;
        }
    }
    let mut v: Vec<Json> = st
        .calendars
        .values()
        .map(|c| {
            let n = counts.get(c.name.as_str()).copied().unwrap_or(0) + st.subs.get(&c.name).map(|x| x.len()).unwrap_or(0);
            c.to_json().set("count", n)
        })
        .collect();
    // calendriers cités par des événements mais sans fichier
    let mut extra: Vec<&str> = counts.keys().copied().filter(|c| !st.calendars.contains_key(*c)).collect();
    extra.sort();
    for c in extra {
        v.push(Calendar::default_named(c).to_json().set("missing_file", true));
    }
    Ok(Json::Arr(v))
}

pub(crate) fn free(st: &Store, p: &Json) -> R {
    let (from, to) = range(st, p, 7)?;
    let min = p
        .get("min")
        .as_i64()
        .or_else(|| p.get("min").as_str().and_then(crate::date::parse_duration).map(|s| s / 60))
        .unwrap_or(30)
        .max(5);
    let ds =
        crate::date::parse_time(p.get("day_start").as_str().unwrap_or("08:00")).ok_or("day_start illisible")? as i64;
    let de = crate::date::parse_time(p.get("day_end").as_str().unwrap_or("20:00")).ok_or("day_end illisible")? as i64;
    let now = now_local(st);
    let mut busy: Vec<(i64, i64)> = st
        .occurrences(from, to)
        .iter()
        .filter(|o| {
            !o.all_day
                && o.ev.status() != "cancelled"
                && !calendar_of(st, o.ev.calendar.as_deref()).map(|c| c.hidden).unwrap_or(false)
        })
        .map(|o| (o.start.secs(), o.end.secs()))
        .collect();
    busy.sort();
    let mut slots = Vec::new();
    let mut d = from.date;
    while d < to.date || (d == to.date && to.sec > 0) {
        let day0 = d.midnight().secs();
        let mut cur = (day0 + ds).max(from.secs()).max(now.secs());
        let end = (day0 + de).min(to.secs());
        // arrondi au quart d'heure suivant
        cur = (cur + 899) / 900 * 900;
        for &(bs, be) in busy.iter() {
            if be <= cur || bs >= end {
                continue;
            }
            if bs - cur >= min * 60 {
                slots.push((cur, bs));
            }
            cur = cur.max(be);
        }
        if end - cur >= min * 60 {
            slots.push((cur, end));
        }
        d = d.add_days(1);
    }
    Ok(Json::Arr(
        slots
            .into_iter()
            .map(|(a, b)| {
                Json::obj()
                    .set("start", DateTime::from_secs(a).fast_string())
                    .set("end", DateTime::from_secs(b).fast_string())
                    .set("minutes", (b - a) / 60)
            })
            .collect(),
    ))
}

pub(crate) fn brief(st: &Store, p: &Json) -> R {
    let now = now_local(st);
    let today = now.date;
    let days = p.get("days").as_i64().unwrap_or(7).clamp(1, 31);
    let occ = st.occurrences(today.midnight(), today.add_days(days).midnight());
    let mut lines: Vec<String> =
        vec![format!("Agenda — {} {}, {} ({})", human_date(today), today.y, now.hm(), st.local.name)];
    let fmt_occ = |o: &Occ| -> String {
        let t = if o.all_day {
            if o.end.date.days() - o.start.date.days() > 1 {
                format!("jusqu'au {}", date_label(o.end.date.add_days(-1), today))
            } else {
                "journée".into()
            }
        } else {
            format!("{}–{}", o.start.hm(), o.end.hm())
        };
        let mut s = format!("- {t} {}", o.ev.title);
        if let Some(l) = o.ev.location.as_deref() {
            s.push_str(&format!(" @{l}"));
        }
        if o.ev.status() == "cancelled" {
            s.push_str(" (annulé)");
        }
        s
    };
    let todays: Vec<&Occ> = occ.iter().filter(|o| o.start.date <= today && o.end > today.midnight()).collect();
    if todays.is_empty() {
        lines.push("Aujourd'hui : rien de prévu.".into());
    } else {
        lines.push("Aujourd'hui :".into());
        let now_u = now_utc();
        for o in &todays {
            let mut l = fmt_occ(o);
            if !o.all_day && o.end_utc <= now_u {
                l.push_str(" ✓");
            } else if !o.all_day && o.start_utc <= now_u {
                l.push_str(" (en cours)");
            }
            lines.push(l);
        }
    }
    let later: Vec<&Occ> = occ.iter().filter(|o| o.start.date > today).collect();
    if !later.is_empty() {
        lines.push(format!("{} prochains jours ({} événements) :", days - 1, later.len()));
        let mut cur = None;
        for o in later.iter().take(14) {
            if cur != Some(o.start.date) {
                cur = Some(o.start.date);
                lines.push(format!("{} :", date_label(o.start.date, today)));
            }
            lines.push(fmt_occ(o));
        }
        if later.len() > 14 {
            lines.push(format!("… et {} autres", later.len() - 14));
        }
    }
    let mut open: Vec<&Task> = st.tasks().filter(|t| t.is_open()).collect();
    open.sort_by(|a, b| task_order(a).cmp(&task_order(b)));
    let fmt_task = |t: &Task| -> String {
        let mut s = format!("- {}", t.title);
        if let Some(d) = t.due_date() {
            s.push_str(&format!(" ({})", date_label(d, today)));
        }
        match t.priority {
            Some("high") => s.push_str(" !haute"),
            Some("low") => s.push_str(" !basse"),
            _ => {}
        }
        if t.status == "doing" {
            s.push_str(" [en cours]");
        }
        if t.status == "waiting" {
            s.push_str(" [en attente]");
        }
        s
    };
    let overdue: Vec<&&Task> = open.iter().filter(|t| t.due_date().map(|d| d < today).unwrap_or(false)).collect();
    let soon: Vec<&&Task> =
        open.iter().filter(|t| t.due_date().map(|d| d >= today && d < today.add_days(days)).unwrap_or(false)).collect();
    let doing: Vec<&&Task> = open
        .iter()
        .filter(|t| t.status == "doing" && t.due_date().map(|d| d >= today.add_days(days)).unwrap_or(true))
        .collect();
    if !overdue.is_empty() {
        lines.push(format!("Tâches en retard ({}) :", overdue.len()));
        lines.extend(overdue.iter().take(8).map(|t| fmt_task(t)));
    }
    if !soon.is_empty() {
        lines.push(format!("Tâches à échéance ({}) :", soon.len()));
        lines.extend(soon.iter().take(10).map(|t| fmt_task(t)));
    }
    if !doing.is_empty() {
        lines.push("En cours :".into());
        lines.extend(doing.iter().take(5).map(|t| fmt_task(t)));
    }
    let undated = open.iter().filter(|t| t.due.is_none()).count();
    if undated > 0 {
        let high: Vec<&&Task> = open.iter().filter(|t| t.due.is_none() && t.priority == Some("high")).collect();
        lines.push(format!(
            "{undated} tâche(s) sans échéance{}",
            if high.is_empty() {
                String::new()
            } else {
                format!(
                    ", dont prioritaires : {}",
                    high.iter().take(5).map(|t| t.title.as_ref()).collect::<Vec<_>>().join(", ")
                )
            }
        ));
    }
    if !st.conflicts.is_empty() {
        lines.push(format!("⚠ {} conflit(s) de synchronisation à résoudre dans l'application.", st.conflicts.len()));
    }
    let inv = st.invalid();
    if !inv.is_empty() {
        lines.push(format!(
            "⚠ {} fichier(s) illisible(s) : {}",
            inv.len(),
            inv.iter().take(3).map(|(i, _)| *i).collect::<Vec<_>>().join(", ")
        ));
    }
    let text = lines.join("\n");
    Ok(Json::obj()
        .set("text", text)
        .set("events", occ.len())
        .set("overdue", overdue.len())
        .set("due_soon", soon.len())
        .set("conflicts", st.conflicts.len()))
}

pub(crate) fn alarms(st: &Store, p: &Json) -> R {
    let now = now_utc();
    let from_utc = match p.get("from").as_str() {
        Some(f) => st.local.to_utc(parse_dt(f)?),
        None => p.get("from_utc").as_i64().unwrap_or(now),
    };
    let to_utc = match p.get("to").as_str() {
        Some(t) => st.local.to_utc(parse_dt(t)?),
        None => p.get("to_utc").as_i64().unwrap_or(from_utc + DAY),
    };
    if to_utc <= from_utc || to_utc - from_utc > 400 * DAY {
        return Err("intervalle de rappels invalide".into());
    }
    let sub_max = st
        .subs
        .values()
        .flatten()
        .filter_map(|e| e.alarm.as_deref())
        .flatten()
        .copied()
        .max()
        .unwrap_or(0);
    let cal_max = st.calendars.values().flat_map(|c| c.alarm.iter()).copied().max().unwrap_or(0);
    let max_off = st.time_index.max_alarm_off.max(sub_max).max(cal_max).clamp(0, 60 * DAY);
    let wf = st.local.to_local(from_utc - DAY);
    let wt = st.local.to_local(to_utc + max_off + DAY);
    let mut out: Vec<(i64, Json)> = Vec::new();
    for o in st.occurrences(wf, wt) {
        if o.ev.status() == "cancelled" {
            continue;
        }
        let cal = calendar_of(st, o.ev.calendar.as_deref());
        if cal.map(|c| c.hidden).unwrap_or(false) {
            continue;
        }
        let offsets: &[i64] = match o.ev.alarm.as_deref() {
            Some(a) => a,
            None => cal.map(|c| c.alarm.as_slice()).unwrap_or(&[]),
        };
        if offsets.is_empty() {
            continue;
        }
        let base = if o.all_day { st.local.to_utc(o.start.date.at(9, 0)) } else { o.start_utc };
        for &off in offsets {
            let at = base - off;
            if at >= from_utc && at < to_utc {
                let when = if o.all_day {
                    format!("{} (journée)", human_date(o.start.date))
                } else {
                    format!("{} à {}", date_label(o.start.date, st.local.to_local(at).date), o.start.hm())
                };
                let key = format!("{}|{}|{}", o.ev.id, o.key.as_deref().unwrap_or(""), off);
                out.push((
                    at,
                    Json::obj()
                        .set("key", key)
                        .set("id", o.ev.id.as_ref())
                        .set("kind", "event")
                        .set("title", o.ev.title.as_ref())
                        .set("at", st.local.to_local(at).fast_string())
                        .set("at_utc", at)
                        .set("start", if o.all_day { o.start.date.to_string() } else { o.start.fast_string() })
                        .set("location", o.ev.location.as_deref())
                        .set(
                            "body",
                            format!("{when}{}", o.ev.location.as_deref().map(|l| format!(" · {l}")).unwrap_or_default()),
                        )
                        .set("offset", format_duration(off)),
                ));
            }
        }
    }
    for t in st.tasks().filter(|t| t.is_open()) {
        let Some(due) = t.due else { continue };
        if due.is_date() && t.alarm.is_none() {
            continue;
        }
        let base = match due {
            When::Date(d) => st.local.to_utc(d.at(9, 0)),
            When::Local(dt) => st.local.to_utc(dt),
            When::Utc(u) => u,
        };
        let offsets: &[i64] = t.alarm.as_deref().unwrap_or(&[0]);
        for &off in offsets {
            let at = base - off;
            if at >= from_utc && at < to_utc {
                out.push((
                    at,
                    Json::obj()
                        .set("key", format!("{}|{}|{}", t.id, due.to_file_string(), off))
                        .set("id", t.id.as_ref())
                        .set("kind", "task")
                        .set("title", t.title.as_ref())
                        .set("at", st.local.to_local(at).fast_string())
                        .set("at_utc", at)
                        .set("start", due.to_file_string())
                        .set(
                            "body",
                            format!(
                                "Échéance : {}",
                                match due {
                                    When::Date(d) => human_date(d),
                                    _ => st.local.to_local(base).fast_string(),
                                }
                            ),
                        )
                        .set("offset", format_duration(off)),
                ));
            }
        }
    }
    out.sort_by_key(|x| x.0);
    Ok(Json::Arr(out.into_iter().map(|x| x.1).collect()))
}

pub(crate) fn ics_export(st: &Store, p: &Json) -> R {
    let filter = p.get("calendars").str_list();
    let subs = p.get("include_subscriptions").as_bool().unwrap_or(false);
    let evs: Vec<&Event> = (if subs {
        Box::new(st.all_events()) as Box<dyn Iterator<Item = &Event>>
    } else {
        Box::new(st.events())
    })
    .filter(|e| visible(st, e.calendar.as_deref(), &filter, true))
    .collect();
    let tasks: Vec<&Task> = if p.get("tasks").as_bool().unwrap_or(true) {
        st.tasks().filter(|t| visible(st, t.calendar.as_deref(), &filter, true)).collect()
    } else {
        vec![]
    };
    Ok(Json::from(crate::ical::export(
        &evs,
        &tasks,
        &st.local,
        p.get("name").as_str().unwrap_or("Agenda"),
        now_utc(),
    )))
}

pub(crate) fn sub_targets(st: &Store) -> R {
    Ok(Json::Arr(
        st.calendars
            .values()
            .filter_map(|c| c.url.as_ref().map(|u| (c, u)))
            .map(|(c, u)| {
                let url = if let Some(r) = u.strip_prefix("webcal://") { format!("https://{r}") } else { u.clone() };
                let age = st.sub_mtime.get(&c.name).and_then(|m| m.elapsed().ok()).map(|d| d.as_secs() as i64);
                Json::obj()
                    .set("name", c.name.as_str())
                    .set("url", url)
                    .set("age", age)
                    .set("events", st.subs.get(&c.name).map(|v| v.len()).unwrap_or(0))
            })
            .collect(),
    ))
}

pub(crate) fn trash_original(name: &str) -> Option<String> {
    let (_, rest) = name.split_once("__")?;
    Some(rest.replace("__", "/"))
}

pub(crate) fn trash_list(st: &Store) -> R {
    let mut v = Vec::new();
    if let Ok(rd) = std::fs::read_dir(st.root.join(".trash")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let raw = std::fs::read_to_string(e.path()).unwrap_or_default();
            let doc = crate::yaml::Doc::parse(&raw);
            v.push(
                Json::obj()
                    .set("name", name.as_str())
                    .set("original", trash_original(&name))
                    .set("title", doc.str("title")),
            );
        }
    }
    v.sort_by(|a, b| b.get("name").as_str().cmp(&a.get("name").as_str()));
    Ok(Json::Arr(v))
}
