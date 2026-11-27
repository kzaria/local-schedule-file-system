//! Validation de champs, fusion à trois voies et résolution des conflits Syncthing / Agenda.

use super::io::{check_id, conflict_original, rev_of, validate_uri};
use super::{ts_compact, Op, Store};
use crate::date::When;
use crate::json::Json;
use crate::model::{normalize_priority, Event, Task, STATUSES};
use crate::rrule::RRule;
use crate::yaml::Doc;

pub(crate) fn field_repr(d: &Doc, k: &str) -> Option<String> {
    if k == "body" {
        return Some(d.body.clone());
    }
    d.raw(k).map(|r| r.trim_end().to_string())
}

pub(crate) fn validate(id: &str, doc: &Doc) -> Result<(), String> {
    if id.starts_with("events/") {
        Event::from_doc(id, doc).map(|_| ())
    } else if id.starts_with("tasks/") {
        Task::from_doc(id, doc).map(|_| ())
    } else {
        Ok(())
    }
}

/// Écrit un champ dans un en-tête, avec validation et normalisation.
pub fn set_field(doc: &mut Doc, k: &str, v: &Json) -> Result<(), String> {
    if k.is_empty() || k.contains([':', '\n', '#']) || k.starts_with(['-', ' ']) {
        return Err(format!("nom de champ invalide : {k:?}"));
    }
    if v.is_null() {
        if k == "body" {
            doc.body.clear();
        } else {
            doc.remove(k);
        }
        return Ok(());
    }
    match k {
        "body" => {
            let mut b = v.as_str().unwrap_or_default().to_string();
            if !b.is_empty() && !b.ends_with('\n') {
                b.push('\n');
            }
            doc.body = b;
        }
        "start" | "end" | "due" | "done_at" | "scheduled" | "defer" => {
            let s = v.as_str().ok_or_else(|| format!("{k} : texte attendu"))?;
            if s.trim().is_empty() {
                doc.remove(k);
            } else {
                let w = When::parse(s).ok_or_else(|| format!("{k} : date illisible « {s} »"))?;
                doc.set_plain(k, &w.to_file_string());
            }
        }
        "repeat" => {
            let s = v.as_str().ok_or("repeat : texte attendu")?;
            if s.trim().is_empty() {
                doc.remove(k);
            } else {
                let r = RRule::parse(s)?;
                doc.set_str(k, &r.to_rule_string());
            }
        }
        "status" => {
            let s = v.as_str().ok_or("status : texte attendu")?.trim().to_lowercase();
            if !STATUSES.contains(&s.as_str()) && !matches!(s.as_str(), "confirmed" | "tentative") {
                return Err(format!("status inconnu : {s}"));
            }
            doc.set_str(k, &s);
        }
        "priority" => {
            let s = v.as_str().ok_or("priority : texte attendu")?;
            if s.trim().is_empty() {
                doc.remove(k);
            } else {
                doc.set_str(k, &normalize_priority(s));
            }
        }
        "duration" | "estimate" => {
            if let Some(s) = v.as_str() {
                if s.trim().is_empty() {
                    doc.remove(k);
                    return Ok(());
                }
            }
            let s = match v {
                Json::Num(n) => format!("{}m", *n as i64),
                _ => v.as_str().unwrap_or_default().to_string(),
            };
            let d = crate::date::parse_duration(&s).ok_or_else(|| format!("{k} illisible"))?;
            doc.set_plain(k, &crate::date::format_duration(d));
        }
        "url" => {
            let s = v.as_str().ok_or("url : texte attendu")?;
            let clean = validate_uri(s)?;
            if clean.is_empty() {
                doc.remove(k);
            } else {
                doc.set_str(k, &clean);
            }
        }
        "parent" => {
            let s = v.as_str().ok_or("parent : texte attendu")?.trim();
            if s.is_empty() {
                doc.remove(k);
            } else if s.starts_with('/') || s.contains("..") || s.contains(['\\', '\0', '\n', '\r']) {
                return Err(format!("parent invalide : {s}"));
            } else {
                doc.set_str(k, s);
            }
        }
        "links" => {
            let raw = v.str_list().ok_or("links : liste attendue")?;
            let mut items = Vec::new();
            for item in raw {
                let clean = validate_uri(&item)?;
                if !clean.is_empty() && !items.contains(&clean) {
                    items.push(clean);
                }
            }
            if items.is_empty() {
                doc.remove(k);
            } else {
                doc.set_list(k, &items);
            }
        }
        "alarm" => match v {
            Json::Str(s) if matches!(s.trim().to_lowercase().as_str(), "none" | "aucun" | "non") => {
                doc.set_plain(k, "none")
            }
            _ => {
                let items = v.str_list().ok_or("alarm : liste attendue")?;
                let mut out = Vec::new();
                for i in items {
                    let d = crate::date::parse_duration(&i).ok_or_else(|| format!("rappel illisible : {i}"))?;
                    out.push(crate::date::format_duration(d));
                }
                if out.is_empty() {
                    doc.set_plain(k, "none");
                } else {
                    doc.set_list(k, &out);
                }
            }
        },
        "except" => {
            let items = v.str_list().ok_or("except : liste attendue")?;
            let mut out = Vec::new();
            for i in items {
                out.push(When::parse(&i).ok_or_else(|| format!("exception illisible : {i}"))?.to_file_string());
            }
            out.sort();
            out.dedup();
            if out.is_empty() {
                doc.remove(k);
            } else {
                doc.set_list(k, &out);
            }
        }
        "tags" => {
            let mut items: Vec<String> = v
                .str_list()
                .ok_or("tags : liste attendue")?
                .into_iter()
                .map(|t| t.trim_start_matches('#').to_string())
                .filter(|t| !t.is_empty())
                .collect();
            items.dedup();
            if items.is_empty() {
                doc.remove(k);
            } else {
                doc.set_list(k, &items);
            }
        }
        _ => match v {
            Json::Str(s) => doc.set_str(k, s),
            Json::Bool(b) => doc.set_plain(k, if *b { "true" } else { "false" }),
            Json::Num(_) => doc.set_plain(k, &v.to_string()),
            Json::Arr(_) => doc.set_list(k, &v.str_list().unwrap_or_default()),
            _ => return Err(format!("{k} : valeur non gérée")),
        },
    }
    Ok(())
}

impl Store {
    /// Modifie des champs avec fusion à trois voies.
    /// Retourne la nouvelle révision et la liste des champs en conflit (version externe conservée).
    pub fn update(
        &mut self,
        id: &str,
        patch: &Json,
        base_rev: Option<&str>,
        op: &mut Op,
    ) -> Result<(String, Vec<String>), String> {
        check_id(id)?;
        let disk = self.read_disk(id).ok_or_else(|| format!("{id} n'existe plus (supprimé ou renommé entre-temps)"))?;
        let theirs = Doc::parse(&disk);
        let base_raw = match base_rev {
            Some(r) if r == rev_of(&disk) => disk.clone(),
            Some(r) => self.find_history(id, r).unwrap_or_else(|| disk.clone()),
            None => disk.clone(),
        };
        let base = Doc::parse(&base_raw);
        let mut merged = theirs.clone();
        let mut ours_full = base.clone();
        let mut conflicts = Vec::new();
        for (k, v) in patch.as_obj() {
            if matches!(k.as_ref(), "id" | "rev" | "kind") {
                continue;
            }
            if k == "folder" {
                return Err("utilisez « refile » pour déplacer un fichier dans un autre dossier".into());
            }
            let mut probe = base.clone();
            set_field(&mut probe, k, v)?;
            set_field(&mut ours_full, k, v)?;
            let b = field_repr(&base, k);
            let t = field_repr(&theirs, k);
            let o = field_repr(&probe, k);
            if t != b && t != o {
                conflicts.push(k.to_string());
            } else {
                set_field(&mut merged, k, v)?;
            }
        }
        let text = merged.to_text();
        validate(id, &merged)?;
        self.write(id, &text, op)?;
        if !conflicts.is_empty() {
            let (dir, name) = id.rsplit_once('/').unwrap_or(("", id));
            let stem = name.strip_suffix(".md").unwrap_or(name);
            let cpath = format!("{dir}/{stem}.agenda-conflict-{}.md", ts_compact(&self.local));
            self.write(&cpath, &ours_full.to_text(), op)?;
        }
        Ok((rev_of(&text), conflicts))
    }

    pub fn conflict_list(&self) -> Vec<Json> {
        let mut out = Vec::new();
        for c in &self.conflicts {
            let orig = conflict_original(c).unwrap_or_default();
            let a = self.read_disk(&orig);
            let b = self.read_disk(c).unwrap_or_default();
            let da = Doc::parse(a.as_deref().unwrap_or(""));
            let db = Doc::parse(&b);
            let mut keys: Vec<String> = da.keys().chain(db.keys()).map(str::to_string).collect();
            keys.sort();
            keys.dedup();
            keys.push("body".into());
            let fields: Vec<Json> = keys
                .iter()
                .filter(|k| field_repr(&da, k) != field_repr(&db, k))
                .map(|k| {
                    let val = |d: &Doc| {
                        if k == "body" {
                            Json::from(d.body.clone())
                        } else {
                            Json::from(d.str(k).or_else(|| d.raw(k).map(|r| r.trim().to_string())))
                        }
                    };
                    Json::obj().set("field", k.as_str()).set("original", val(&da)).set("conflict", val(&db))
                })
                .collect();
            out.push(
                Json::obj()
                    .set("path", c.as_str())
                    .set("original", orig.as_str())
                    .set("original_exists", a.is_some())
                    .set("title", da.str("title").or_else(|| db.str("title")))
                    .set("source", if c.contains(".sync-conflict-") { "syncthing" } else { "agenda" })
                    .set("fields", fields),
            );
        }
        out
    }

    /// `keep` : "original", "conflict", ou un objet {champ: "original"|"conflict"}.
    pub fn conflict_resolve(&mut self, path: &str, keep: &Json, op: &mut Op) -> Result<(), String> {
        if !self.conflicts.iter().any(|c| c == path) {
            return Err(format!("{path} n'est pas un conflit connu"));
        }
        let orig = conflict_original(path).ok_or("nom de conflit invalide")?;
        check_id(&orig)?;
        let theirs = self.read_disk(path).ok_or("fichier de conflit introuvable")?;
        match keep {
            Json::Str(s) if s == "original" => {}
            Json::Str(s) if s == "conflict" => {
                self.write(&orig, &theirs, op)?;
            }
            Json::Obj(fields) => {
                let mut doc = Doc::parse(&self.read_disk(&orig).unwrap_or_default());
                let other = Doc::parse(&theirs);
                for (k, v) in fields {
                    if v.as_str() == Some("conflict") {
                        if k == "body" {
                            doc.body = other.body.clone();
                        } else {
                            doc.set_raw(k, other.raw(k));
                        }
                    }
                }
                self.write(&orig, &doc.to_text(), op)?;
            }
            _ => return Err("keep : « original », « conflict » ou choix par champ".into()),
        }
        self.trash(path, op)?;
        Ok(())
    }
}
