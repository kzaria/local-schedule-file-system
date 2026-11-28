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

fn add_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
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
    if let Some(f) = p.get("folder").as_str() {
        fields.insert("folder", f);
    }
    for (k, v) in p.get("fields").as_obj() {
        fields.insert(k, v.clone());
    }
    let id = st.create(&kind, &fields, op)?;
    Ok(Json::obj().set("id", id.as_str()).set("kind", kind).set("summary", parsed.get("summary").clone()))
}

pub(crate) fn add(st: &mut Store, p: &Json) -> R {
    let mut op = Op::new(&format!("ajouter « {} »", p.get("text").as_str().unwrap_or("")));
    let r = add_in(st, p, &mut op)?;
    let title = st
        .items
        .get(r.get("id").str_or(""))
        .map(|i| match &i.kind {
            Kind::Event(e) => e.title.as_ref().to_string(),
            Kind::Task(t) => t.title.as_ref().to_string(),
            _ => String::new(),
        })
        .unwrap_or_default();
    if !title.is_empty() {
        op.label = format!("ajouter « {title} »");
    }
    Ok(done(st, op)
        .set("id", r.get("id").clone())
        .set("kind", r.get("kind").clone())
        .set("summary", r.get("summary").clone()))
}

fn create_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let kind = s(p, "kind")?;
    let mut fields = p.get("fields").clone();
    if let Some(f) = p.get("folder").as_str() {
        if !fields.has("folder") {
            fields.insert("folder", f);
        }
    }
    let id = st.create(kind, &fields, op)?;
    let rev = st.items.get(id.as_str()).map(|i| i.rev_string());
    Ok(Json::obj().set("id", id.as_str()).set("rev", rev))
}

pub(crate) fn create(st: &mut Store, p: &Json) -> R {
    let mut op = Op::new(&format!("créer « {} »", p.get("fields").get("title").as_str().unwrap_or("")));
    let r = create_in(st, p, &mut op)?;
    Ok(done(st, op).set("id", r.get("id").clone()).set("rev", r.get("rev").clone()))
}

fn update_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let id = s(p, "id")?;
    if id.starts_with("sub:") {
        return Err("abonnement en lecture seule".into());
    }
    check_id(id)?;
    let (rev, conflicts) = st.update(id, p.get("fields"), p.get("rev").as_str(), op)?;
    Ok(Json::obj().set("id", id).set("rev", rev).set("conflicts", conflicts))
}

pub(crate) fn update(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    if p.get("dry_run").as_bool().unwrap_or(false) {
        if id.starts_with("sub:") {
            return Err("abonnement en lecture seule".into());
        }
        check_id(id)?;
        if !st.items.contains_key(id) {
            return Err(format!("{id} : introuvable"));
        }
        return Ok(Json::obj().set("dry_run", true).set("id", id).set("fields", p.get("fields").clone()));
    }
    let title = st.items.get(id).map(|i| match &i.kind {
        Kind::Event(e) => e.title.as_ref().to_string(),
        Kind::Task(t) => t.title.as_ref().to_string(),
        _ => id.to_string(),
    });
    let mut op = Op::new(&format!("modifier « {} »", title.unwrap_or_default()));
    let r = update_in(st, p, &mut op)?;
    Ok(done(st, op)
        .set("id", r.get("id").clone())
        .set("rev", r.get("rev").clone())
        .set("conflicts", r.get("conflicts").clone()))
}

fn delete_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let id = s(p, "id")?;
    if id.starts_with("sub:") {
        return Err("abonnement en lecture seule".into());
    }
    check_id(id)?;
    if let Some(occ) = p.get("occurrence").as_str() {
        let ev = st.event(id).ok_or("événement introuvable")?.clone();
        let mut ex: Vec<String> = ev.except().iter().map(|w| w.to_file_string()).collect();
        ex.push(occ.to_string());
        st.update(id, &Json::obj().set("except", ex), None, op)?;
        return Ok(Json::obj().set("id", id));
    }
    st.trash(id, op)?;
    Ok(Json::obj().set("id", id))
}

pub(crate) fn delete(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    if p.get("dry_run").as_bool().unwrap_or(false) {
        if id.starts_with("sub:") {
            return Err("abonnement en lecture seule".into());
        }
        check_id(id)?;
        if !st.items.contains_key(id) {
            return Err(format!("{id} : introuvable"));
        }
        let action = if p.get("occurrence").as_str().is_some() { "except" } else { "trash" };
        return Ok(Json::obj().set("dry_run", true).set("id", id).set("action", action));
    }
    let label = if p.get("occurrence").as_str().is_some() {
        let title = st.event(id).map(|e| e.title.as_ref()).unwrap_or(id);
        format!("supprimer une occurrence de « {title} »")
    } else {
        let title = st.items.get(id).map(|i| match &i.kind {
            Kind::Event(e) => e.title.as_ref().to_string(),
            Kind::Task(t) => t.title.as_ref().to_string(),
            _ => id.to_string(),
        });
        format!("supprimer « {} »", title.unwrap_or_default())
    };
    let mut op = Op::new(&label);
    delete_in(st, p, &mut op)?;
    Ok(done(st, op))
}

fn task_done_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let id = s(p, "id")?;
    let d = p.get("done").as_bool().unwrap_or(true);
    let r = st.task_done(id, d, op)?;
    Ok(Json::obj().set("id", id).set("repeated", r.get("repeated").clone()))
}

pub(crate) fn task_done(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    let d = p.get("done").as_bool().unwrap_or(true);
    let title = st.task(id).map(|t| t.title.as_ref().to_string()).unwrap_or_default();
    let mut op = Op::new(&format!("{} « {title} »", if d { "terminer" } else { "rouvrir" }));
    let r = task_done_in(st, p, &mut op)?;
    Ok(done(st, op).set("repeated", r.get("repeated").clone()))
}

fn calendar_save_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let name = crate::model::slugify(s(p, "name")?);
    let rel = format!("calendars/{name}.md");
    if st.calendars.contains_key(&name) || st.root.join(&rel).exists() {
        st.update(&rel, p.get("fields"), None, op)?;
    } else {
        let mut f = p.get("fields").clone();
        if !f.has("title") {
            f.insert("title", name.as_str());
        }
        f.insert("name", name.as_str());
        st.create("calendar", &f, op)?;
    }
    Ok(Json::obj().set("id", rel).set("name", name))
}

pub(crate) fn calendar_save(st: &mut Store, p: &Json) -> R {
    let name = crate::model::slugify(s(p, "name")?);
    let mut op = Op::new(&format!("calendrier « {name} »"));
    let r = calendar_save_in(st, p, &mut op)?;
    Ok(done(st, op).set("name", r.get("name").clone()))
}

fn refile_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
    let id = s(p, "id")?;
    let folder = p.get("folder").as_str();
    let name = p.get("name").as_str();
    if folder.is_none() && name.is_none() {
        return Err("précisez « folder » et/ou « name »".into());
    }
    let update_refs = p.get("update_refs").as_bool().unwrap_or(true);
    let (new_id, updated_refs) = st.refile(id, folder, name, update_refs, op)?;
    Ok(Json::obj().set("id", new_id).set("old_id", id).set("updated_refs", updated_refs))
}

pub(crate) fn refile(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    if p.get("dry_run").as_bool().unwrap_or(false) {
        if id.starts_with("sub:") {
            return Err("abonnement en lecture seule".into());
        }
        check_id(id)?;
        if !st.items.contains_key(id) {
            return Err(format!("{id} : introuvable"));
        }
        let folder = p.get("folder").as_str();
        let name = p.get("name").as_str();
        if folder.is_none() && name.is_none() {
            return Err("précisez « folder » et/ou « name »".into());
        }
        let root_dir = if id.starts_with("events/") {
            "events"
        } else if id.starts_with("tasks/") {
            "tasks"
        } else {
            return Err("refile s'applique aux événements (events/) ou tâches (tasks/)".into());
        };
        let cur_folder = crate::model::folder_of_id(id);
        let tgt_folder = folder.map(|f| f.trim().trim_matches('/')).unwrap_or(cur_folder);
        let stem = name
            .map(crate::model::slugify)
            .unwrap_or_else(|| id.rsplit('/').next().unwrap_or("element").trim_end_matches(".md").to_string());
        let new_id = if tgt_folder.is_empty() {
            format!("{root_dir}/{stem}.md")
        } else {
            format!("{root_dir}/{tgt_folder}/{stem}.md")
        };
        return Ok(Json::obj().set("dry_run", true).set("old_id", id).set("id", new_id));
    }
    let mut op = Op::new(&format!("classer « {id} »"));
    let r = refile_in(st, p, &mut op)?;
    Ok(done(st, op)
        .set("id", r.get("id").clone())
        .set("old_id", r.get("old_id").clone())
        .set("updated_refs", r.get("updated_refs").clone()))
}

fn subst_refs(v: &Json, ids: &[Option<String>]) -> Json {
    match v {
        Json::Str(s) => {
            if let Some(rest) = s.strip_prefix('$') {
                if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                    if let Ok(idx) = rest.parse::<usize>() {
                        if let Some(Some(id)) = ids.get(idx) {
                            return Json::Str(id.clone());
                        }
                    }
                }
            }
            Json::Str(s.clone())
        }
        Json::Arr(a) => Json::Arr(a.iter().map(|x| subst_refs(x, ids)).collect()),
        Json::Obj(o) => Json::Obj(o.iter().map(|(k, x)| (k.clone(), subst_refs(x, ids))).collect()),
        other => other.clone(),
    }
}

/// Exécute une suite d'opérations d'écriture de manière atomique (un seul `undo`, rollback en cas d'erreur).
/// Les références `"$0"`, `"$1"`… sont remplacées par l'`id` retourné par l'étape correspondante.
pub(crate) fn batch(st: &mut Store, p: &Json) -> R {
    let ops = p.get("ops").as_arr();
    if ops.is_empty() {
        return Err("paramètre « ops » vide ou manquant".into());
    }
    if ops.len() > 200 {
        return Err("lot trop grand (200 opérations maximum)".into());
    }
    if p.get("dry_run").as_bool().unwrap_or(false) {
        let mut preview = Vec::with_capacity(ops.len());
        for (idx, step) in ops.iter().enumerate() {
            let method = step.get("op").as_str().or_else(|| step.get("method").as_str()).unwrap_or("");
            match method {
                "add" => {
                    let parsed = crate::nlp::parse(s(step, "text")?, now_local(st));
                    preview.push(
                        Json::obj()
                            .set("step", idx)
                            .set("op", "add")
                            .set("kind", parsed.get("kind").clone())
                            .set("summary", parsed.get("summary").clone()),
                    );
                }
                "create" => {
                    let kind = s(step, "kind")?;
                    if !matches!(kind, "event" | "task" | "calendar") {
                        return Err(format!("étape {idx} (create) : type inconnu {kind:?}"));
                    }
                    preview.push(
                        Json::obj()
                            .set("step", idx)
                            .set("op", "create")
                            .set("kind", kind)
                            .set("title", step.get("fields").get("title").clone()),
                    );
                }
                "update" | "move" | "delete" | "task_done" | "refile" => {
                    let id = s(step, "id")?;
                    if !id.starts_with('$') {
                        if id.starts_with("sub:") {
                            return Err(format!("étape {idx} ({method}) : abonnement en lecture seule"));
                        }
                        check_id(id).map_err(|e| format!("étape {idx} ({method}) : {e}"))?;
                        if !st.items.contains_key(id) {
                            return Err(format!("étape {idx} ({method}) : {id} introuvable"));
                        }
                    }
                    preview.push(Json::obj().set("step", idx).set("op", method).set("id", id));
                }
                "calendar_save" => {
                    let name = s(step, "name")?;
                    preview.push(Json::obj().set("step", idx).set("op", "calendar_save").set("name", name));
                }
                _ => return Err(format!("étape {idx} : opération batch non gérée : {method:?}")),
            }
        }
        return Ok(Json::obj()
            .set("dry_run", true)
            .set("valid", true)
            .set("count", preview.len())
            .set("steps", preview));
    }
    let label =
        p.get("label").as_str().map(str::to_string).unwrap_or_else(|| format!("lot ({} opérations)", ops.len()));
    let mut op = Op::new(&label);
    let mut ids: Vec<Option<String>> = Vec::with_capacity(ops.len());
    let mut results: Vec<Json> = Vec::with_capacity(ops.len());

    for (idx, raw_step) in ops.iter().enumerate() {
        let step = subst_refs(raw_step, &ids);
        let method = step.get("op").as_str().or_else(|| step.get("method").as_str()).unwrap_or("");
        let r = match method {
            "add" => add_in(st, &step, &mut op),
            "create" => create_in(st, &step, &mut op),
            "update" => update_in(st, &step, &mut op),
            "move" => move_event_in(st, &step, &mut op),
            "delete" => delete_in(st, &step, &mut op),
            "task_done" => task_done_in(st, &step, &mut op),
            "refile" => refile_in(st, &step, &mut op),
            "calendar_save" => calendar_save_in(st, &step, &mut op),
            _ => Err(format!("opération batch non gérée : {method:?}")),
        };
        match r {
            Ok(res) => {
                ids.push(res.get("id").as_str().map(str::to_string));
                results.push(res);
            }
            Err(e) => {
                st.rollback(op);
                return Err(format!("étape {idx} ({method}) : {e}"));
            }
        }
    }
    let count = results.len();
    Ok(done(st, op).set("results", results).set("count", count))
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

fn move_event_in(st: &mut Store, p: &Json, op: &mut Op) -> R {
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
            let new = st.detach(id, occ, &patch, op)?;
            Ok(Json::obj().set("id", new))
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
            st.update(id, &patch, p.get("rev").as_str(), op)?;
            Ok(Json::obj().set("id", id))
        }
        _ => {
            let (_, conflicts) = st.update(id, &patch, p.get("rev").as_str(), op)?;
            Ok(Json::obj().set("id", id).set("conflicts", conflicts))
        }
    }
}

pub(crate) fn move_event(st: &mut Store, p: &Json) -> R {
    let id = s(p, "id")?;
    let title = st.event(id).map(|e| e.title.as_ref().to_string()).unwrap_or_else(|| id.to_string());
    let mut op = Op::new(&format!("déplacer « {title} »"));
    let r = move_event_in(st, p, &mut op)?;
    let mut out = done(st, op).set("id", r.get("id").clone());
    if r.has("conflicts") {
        out.insert("conflicts", r.get("conflicts").clone());
    }
    Ok(out)
}
