//! Mutations de l'API : création, modification, déplacement, suppression, corbeille, import.

use super::queries::{now_local, s, trash_original, R};
use crate::date::{DateTime, When, DAY};
use crate::json::Json;
use crate::store::{check_id, Kind, Op, Store};

fn done(st: &mut Store, op: Op) -> Json {
    let label = op.label.clone();
    st.commit(op);
    Json::obj().set("undo", label).set("version", st.version as i64)
}

pub(crate) fn add(st: &mut Store, p: &Json) -> R {
    let parsed = crate::nlp::parse(s(p, "text")?, now_local(st));
    let kind = p.get("kind").as_str().unwrap_or(parsed.get("kind").as_str().unwrap_or("task")).to_string();
    let mut fields = parsed.get("fields").clone();
    // passage événement ↔ tâche demandé par l'aperçu
    if kind == "task" && fields.has("start") {
        let st_ = fields.get("start").as_str().unwrap_or("").to_string();
        fields = Json::Obj(
            fields.as_obj().iter().filter(|(k, _)| k != "start" && k != "end" && k != "repeat").cloned().collect(),
        );
        if !st_.is_empty() {
            fields.insert("due", st_);
        }
    } else if kind == "event" && !fields.has("start") {
        let d = fields.get("due").as_str().map(str::to_string).unwrap_or_else(|| now_local(st).date.to_string());
        fields = Json::Obj(fields.as_obj().iter().filter(|(k, _)| k != "due" && k != "priority").cloned().collect());
        fields.insert("start", d);
    }
    for (k, v) in p.get("fields").as_obj() {
        fields.insert(k, v.clone());
    }
    let mut op = Op::new(&format!("ajouter « {} »", fields.get("title").as_str().unwrap_or("")));
    let id = st.create(&kind, &fields, &mut op)?;
    Ok(done(st, op).set("id", id.as_str()).set("kind", kind).set("summary", parsed.get("summary").clone()))
}

pub(crate) fn create(st: &mut Store, p: &Json) -> R {
    let kind = s(p, "kind")?;
    let fields = p.get("fields");
    let mut op = Op::new(&format!("créer « {} »", fields.get("title").as_str().unwrap_or("")));
    let id = st.create(kind, fields, &mut op)?;
    let rev = st.items.get(id.as_str()).map(|i| i.rev_string());
    Ok(done(st, op).set("id", id.as_str()).set("rev", rev))
}

pub(crate) fn update(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    if id.starts_with("sub:") {
        return Err("abonnement en lecture seule".into());
    }
    check_id(id)?;
    let title = st.items.get(id).map(|i| match &i.kind {
        Kind::Event(e) => e.title.as_ref().to_string(),
        Kind::Task(t) => t.title.as_ref().to_string(),
        _ => id.to_string(),
    });
    let mut op = Op::new(&format!("modifier « {} »", title.unwrap_or_default()));
    let (rev, conflicts) = st.update(id, p.get("fields"), p.get("rev").as_str(), &mut op)?;
    Ok(done(st, op).set("id", id).set("rev", rev).set("conflicts", conflicts))
}

pub(crate) fn delete(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    if id.starts_with("sub:") {
        return Err("abonnement en lecture seule".into());
    }
    check_id(id)?;
    if let Some(occ) = p.get("occurrence").as_str() {
        let ev = st.event(id).ok_or("événement introuvable")?.clone();
        let mut ex: Vec<String> = ev.except().iter().map(|w| w.to_file_string()).collect();
        ex.push(occ.to_string());
        let mut op = Op::new(&format!("supprimer une occurrence de « {} »", ev.title));
        st.update(id, &Json::obj().set("except", ex), None, &mut op)?;
        return Ok(done(st, op));
    }
    let title = st.items.get(id).map(|i| match &i.kind {
        Kind::Event(e) => e.title.as_ref().to_string(),
        Kind::Task(t) => t.title.as_ref().to_string(),
        _ => id.to_string(),
    });
    let mut op = Op::new(&format!("supprimer « {} »", title.unwrap_or_default()));
    st.trash(id, &mut op)?;
    Ok(done(st, op))
}

pub(crate) fn task_done(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    let d = p.get("done").as_bool().unwrap_or(true);
    let title = st.task(id).map(|t| t.title.as_ref().to_string()).unwrap_or_default();
    let mut op = Op::new(&format!("{} « {title} »", if d { "terminer" } else { "rouvrir" }));
    let r = st.task_done(id, d, &mut op)?;
    Ok(done(st, op).set("repeated", r.get("repeated").clone()))
}

pub(crate) fn calendar_save(st: &mut Store, p: &Json) -> R {
    let name = crate::model::slugify(s(p, "name")?);
    let rel = format!("calendars/{name}.md");
    let mut op = Op::new(&format!("calendrier « {name} »"));
    if st.calendars.contains_key(&name) || st.root.join(&rel).exists() {
        st.update(&rel, p.get("fields"), None, &mut op)?;
    } else {
        let mut f = p.get("fields").clone();
        if !f.has("title") {
            f.insert("title", name.as_str());
        }
        f.insert("name", name.as_str());
        st.create("calendar", &f, &mut op)?;
    }
    Ok(done(st, op).set("name", name))
}

pub(crate) fn conflict_resolve(st: &mut Store, p: &Json) -> R {
    let path = s(p, "path")?;
    let mut op = Op::new("résoudre un conflit");
    st.conflict_resolve(path, p.get("keep"), &mut op)?;
    Ok(done(st, op))
}

pub(crate) fn ics_import(st: &mut Store, p: &Json) -> R {
    let items = crate::ical::parse(s(p, "text")?);
    let cal = p.get("calendar").as_str().map(str::to_string);
    let uids: std::collections::HashSet<String> = st.events().filter_map(|e| e.uid().map(str::to_string)).collect();
    let mut op = Op::new("importer un fichier iCalendar");
    let (mut created, mut skipped, mut errors) = (0, 0, Vec::new());
    for mut it in items {
        if it.get("uid").as_str().map(|u| uids.contains(u)).unwrap_or(false) {
            skipped += 1;
            continue;
        }
        let kind = it.get("kind").as_str().unwrap_or("event").to_string();
        if let Some(c) = &cal {
            it.insert("calendar", c.as_str());
        }
        match st.create(&kind, &it, &mut op) {
            Ok(_) => created += 1,
            Err(e) => errors.push(Json::from(format!("{} : {e}", it.get("title").as_str().unwrap_or("?")))),
        }
    }
    Ok(done(st, op).set("created", created).set("skipped", skipped).set("errors", errors))
}

pub(crate) fn sub_store(st: &mut Store, p: &Json) -> R {
    let name = s(p, "name")?;
    let text = s(p, "text")?;
    if !st.calendars.get(name).map(|c| c.url.is_some()).unwrap_or(false) {
        return Err(format!("{name} n'est pas un abonnement"));
    }
    if !text.contains("BEGIN:VCALENDAR") {
        return Err("le contenu reçu n'est pas un calendrier iCalendar".into());
    }
    crate::store::atomic_write(&st.sub_path(name), text.as_bytes())?;
    st.load_sub(name);
    let n = st.subs.get(name).map(|v| v.len()).unwrap_or(0);
    st.refresh(&[format!(".cache/subscriptions/{name}.ics")]);
    Ok(Json::obj().set("name", name).set("events", n))
}

pub(crate) fn trash_restore(st: &mut Store, p: &Json) -> R {
    let name = s(p, "name")?;
    if name.contains('/') || name.contains("..") {
        return Err("nom invalide".into());
    }
    let src = st.root.join(".trash").join(name);
    let raw = std::fs::read_to_string(&src).map_err(|e| format!("{name} : {e}"))?;
    let mut orig = trash_original(name).ok_or("nom de corbeille inattendu")?;
    check_id(&orig)?;
    if st.root.join(&orig).exists() {
        orig = orig.replace(".md", "-restaure.md");
    }
    let mut op = Op::new("restaurer depuis la corbeille");
    st.write(&orig, &raw, &mut op)?;
    std::fs::remove_file(&src).map_err(|e| e.to_string())?;
    Ok(done(st, op).set("id", orig))
}

pub(crate) fn move_event(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    let ev = st.event(id).ok_or_else(|| format!("{id} : événement introuvable"))?.clone();
    if ev.readonly {
        return Err("abonnement en lecture seule".into());
    }
    let new_start = When::parse(s(p, "start")?).ok_or("start illisible")?;
    let new_end = match p.get("end").as_str() {
        Some(e) => Some(When::parse(e).ok_or("end illisible")?),
        None => None,
    };
    let scope = p.get("scope").as_str().unwrap_or("one");
    let occurrence = p.get("occurrence").as_str();
    let mut op = Op::new(&format!("déplacer « {} »", ev.title));
    let mut patch = Json::obj().set("start", new_start.to_file_string());
    let zone = st.zone(ev.tz()).clone();
    // fin : conservée si non fournie (même durée)
    let end = new_end.map(|e| e.to_file_string()).or_else(|| {
        let dur = ev.duration_secs(&zone);
        match new_start {
            When::Date(d) => (dur > DAY).then(|| d.add_days(dur / DAY - 1).to_string()),
            When::Local(dt) => Some(dt.add_secs(dur).to_string()),
            When::Utc(t) => Some(When::Utc(t + dur).to_file_string()),
        }
    });
    patch.insert("end", end.map(Json::from).unwrap_or(Json::Null));
    if ev.duration().is_some() {
        patch.insert("duration", Json::Null);
    }
    match (&ev.repeat, occurrence, scope) {
        (Some(_), Some(occ), "one") => {
            let new = st.detach(id, occ, &patch, &mut op)?;
            Ok(done(st, op).set("id", new))
        }
        (Some(_), Some(occ), _) => {
            // toute la série : même décalage appliqué au début de la série
            let occ_w = When::parse(occ).ok_or("occurrence illisible")?;
            let shift = |w: When| -> i64 {
                match w {
                    When::Date(d) => d.days() * DAY,
                    When::Local(dt) => dt.secs(),
                    When::Utc(t) => t,
                }
            };
            let delta = shift(new_start) - shift(occ_w);
            let ms = match (ev.start, new_start) {
                (When::Date(d), When::Date(_)) => When::Date(d.add_days(delta / DAY)),
                (When::Date(d), When::Local(nd)) => {
                    When::Local(DateTime { date: d.add_days(delta.div_euclid(DAY)), sec: nd.sec })
                }
                (When::Date(_), When::Utc(t)) => When::Utc(t),
                (When::Local(dt), When::Date(_)) => When::Date(dt.date.add_days(delta.div_euclid(DAY))),
                (When::Local(dt), _) => When::Local(dt.add_secs(delta)),
                (When::Utc(t), _) => When::Utc(t + delta),
            };
            let dur = match (new_start, new_end) {
                (When::Local(a), Some(When::Local(b))) => b.secs() - a.secs(),
                (When::Date(a), Some(When::Date(b))) => (b.days() - a.days() + 1) * DAY,
                _ => ev.duration_secs(&zone),
            };
            let mut patch = Json::obj().set("start", ms.to_file_string());
            patch.insert(
                "end",
                match ms {
                    When::Date(d) => {
                        if dur > DAY {
                            Json::from(d.add_days(dur / DAY - 1).to_string())
                        } else {
                            Json::Null
                        }
                    }
                    When::Local(dt) => Json::from(dt.add_secs(dur).to_string()),
                    When::Utc(t) => Json::from(When::Utc(t + dur).to_file_string()),
                },
            );
            // les exceptions suivent le décalage
            let ex: Vec<String> = ev
                .except()
                .iter()
                .map(|w| match *w {
                    When::Date(d) => When::Date(d.add_days(delta.div_euclid(DAY))).to_file_string(),
                    When::Local(dt) => When::Local(dt.add_secs(delta)).to_file_string(),
                    When::Utc(t) => When::Utc(t + delta).to_file_string(),
                })
                .collect();
            if !ex.is_empty() {
                patch.insert("except", ex);
            }
            st.update(id, &patch, p.get("rev").as_str(), &mut op)?;
            Ok(done(st, op).set("id", id))
        }
        _ => {
            let (_, conflicts) = st.update(id, &patch, p.get("rev").as_str(), &mut op)?;
            Ok(done(st, op).set("id", id).set("conflicts", conflicts))
        }
    }
}
