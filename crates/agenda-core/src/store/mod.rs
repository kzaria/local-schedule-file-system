//! Le dossier agenda : chargement, index compact en mémoire, index temporel et écritures sûres.
//!
//! Garanties :
//! - écriture atomique (fichier temporaire ignoré par Syncthing, puis renommage) ;
//! - suppression = déplacement dans `.trash/` ;
//! - fusion champ par champ avec les modifications externes, sans jamais les écraser ;
//! - chaque opération peut être annulée tant que le fichier n'a pas changé depuis.

pub mod index;
pub mod io;
pub mod journal;
pub mod merge;

pub use io::{
    atomic_write, check_id, conflict_original, fmt_rev, hash, is_conflict_name, rev_hash, rev_of, sanitize_folder,
    skip_name, validate_uri, walk_dirs,
};
pub use journal::{Change, Op};
pub use merge::set_field;

use crate::date::{Date, DateTime, When, DAY};
use crate::json::Json;
use crate::model::{instant, slugify, Calendar, Event, Task};
use crate::tz::Tz;
use crate::yaml::{Doc, FastDoc};
use index::{Interner, TimeIndex};
use io::walk;
use merge::validate;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

pub const AGENDA_MD: &str = include_str!("../../../../docs/AGENDA.md");

#[derive(Clone, Debug)]
pub enum Kind {
    Event(Box<Event>),
    Task(Box<Task>),
    Invalid(Box<str>),
}

/// Entrée compacte en mémoire : ne conserve plus le texte brut `raw` (relu sur disque à la demande),
/// et stocke la révision comme `u64` inline.
#[derive(Clone, Debug)]
pub struct Item {
    pub rev: u64,
    pub mtime: Option<SystemTime>,
    pub len: u64,
    pub kind: Kind,
}

impl Item {
    pub fn rev_string(&self) -> String {
        fmt_rev(self.rev)
    }
}

/// Cache borné des derniers fichiers lus/écrits pour la fusion à trois voies
/// sans garder les milliers de fichiers bruts en mémoire.
#[derive(Default)]
struct HistoryCache {
    order: VecDeque<String>,
    entries: HashMap<String, Vec<(u64, String)>>,
}

const HISTORY_MAX_FILES: usize = 64;
const HISTORY_MAX_REVS: usize = 8;

impl HistoryCache {
    fn remember(&mut self, id: &str, raw: &str) {
        let h = rev_hash(raw);
        if let Some(v) = self.entries.get_mut(id) {
            if v.last().map(|(rh, _)| *rh != h).unwrap_or(true) {
                v.push((h, raw.to_string()));
                if v.len() > HISTORY_MAX_REVS {
                    v.remove(0);
                }
            }
            return;
        }
        if self.order.len() >= HISTORY_MAX_FILES {
            if let Some(old) = self.order.pop_front() {
                self.entries.remove(&old);
            }
        }
        self.order.push_back(id.to_string());
        self.entries.insert(id.to_string(), vec![(h, raw.to_string())]);
    }

    fn find(&self, id: &str, rev_hex: &str) -> Option<String> {
        let target = u64::from_str_radix(rev_hex, 16).ok()?;
        self.entries.get(id)?.iter().rev().find(|(h, _)| *h == target).map(|(_, s)| s.clone())
    }
}

/// Une occurrence calculée d'un événement.
#[derive(Clone, Debug)]
pub struct Occ<'a> {
    pub ev: &'a Event,
    pub start_utc: i64,
    pub end_utc: i64,
    /// heure murale d'affichage (fuseau de l'appareil)
    pub start: DateTime,
    pub end: DateTime,
    pub all_day: bool,
    /// clé de l'occurrence (heure murale de l'événement) pour `except`
    pub key: Option<String>,
}

pub struct Store {
    pub root: PathBuf,
    pub items: HashMap<Arc<str>, Item>,
    pub calendars: BTreeMap<String, Calendar>,
    pub subs: HashMap<String, Vec<Event>>,
    pub sub_mtime: HashMap<String, SystemTime>,
    pub conflicts: Vec<String>,
    pub local: Tz,
    zones: HashMap<String, Option<Tz>>,
    pub time_index: TimeIndex,
    intern: Interner,
    pub version: u64,
    changelog: Vec<(u64, String)>,
    history: Mutex<HistoryCache>,
    pub(crate) undo: Vec<Op>,
    pub(crate) redo: Vec<Op>,
    /// Journal d'annulation persistant (propre à la machine, hors du dossier synchronisé).
    pub journal: Option<PathBuf>,
}

fn now_local_string(local: &Tz) -> String {
    local.to_local(crate::date::now_utc()).to_string()
}

pub(crate) fn ts_compact(local: &Tz) -> String {
    let dt = local.to_local(crate::date::now_utc());
    format!("{}-{:02}{:02}{:02}", dt.date.compact(), dt.hour(), dt.minute(), dt.sec % 60)
}

pub fn parse_item_with(
    id: Arc<str>,
    raw: &str,
    mtime: Option<SystemTime>,
    len: u64,
    intern: Option<&mut Interner>,
) -> Item {
    let rev = rev_hash(raw);
    let kind = if let Some(fast) = FastDoc::parse(raw) {
        if id.starts_with("events/") {
            match Event::from_fast(Arc::clone(&id), &fast, intern) {
                Ok(e) => Kind::Event(Box::new(e)),
                Err(m) => Kind::Invalid(m.into_boxed_str()),
            }
        } else {
            match Task::from_fast(Arc::clone(&id), &fast, intern) {
                Ok(t) => Kind::Task(Box::new(t)),
                Err(m) => Kind::Invalid(m.into_boxed_str()),
            }
        }
    } else {
        let doc = Doc::parse(raw);
        if !doc.had_front_matter {
            Kind::Invalid(Box::from("pas d'en-tête YAML"))
        } else if id.starts_with("events/") {
            match Event::from_doc_with(Arc::clone(&id), &doc, intern) {
                Ok(e) => Kind::Event(Box::new(e)),
                Err(m) => Kind::Invalid(m.into_boxed_str()),
            }
        } else {
            match Task::from_doc_with(Arc::clone(&id), &doc, intern) {
                Ok(t) => Kind::Task(Box::new(t)),
                Err(m) => Kind::Invalid(m.into_boxed_str()),
            }
        }
    };
    Item { rev, mtime, len, kind }
}

pub fn parse_item(id: &str, raw: String, mtime: Option<SystemTime>, len: u64) -> Item {
    parse_item_with(Arc::from(id), &raw, mtime, len, None)
}

/// Lecture optimisée en un seul `open` + `fstat` + `read_to_string` pré-alloué.
fn read_item_with(root: &Path, rel: &str, intern: &mut Interner, buf: &mut String) -> Option<(Arc<str>, Item)> {
    let p = root.join(rel);
    let mut f = fs::File::open(&p).ok()?;
    let meta = f.metadata().ok()?;
    let len = meta.len();
    buf.clear();
    if buf.capacity() < len as usize {
        buf.reserve(len as usize - buf.capacity());
    }
    f.read_to_string(buf).ok()?;
    let id: Arc<str> = Arc::from(rel);
    let item = parse_item_with(Arc::clone(&id), buf, meta.modified().ok(), len, Some(intern));
    Some((id, item))
}

impl Store {
    /// Ouvre un dossier agenda. `create` : crée la structure si besoin.
    pub fn open(root: &Path, create: bool, local: Tz) -> Result<Store, String> {
        if !root.exists() {
            if !create {
                return Err(format!("folder {} does not exist", root.display()));
            }
            fs::create_dir_all(root).map_err(|e| format!("failed to create {}: {e}", root.display()))?;
        }
        if !root.is_dir() {
            return Err(format!("{} is not a folder", root.display()));
        }
        let looks_like_agenda = ["events", "tasks", "calendars", "AGENDA.md"].iter().any(|d| root.join(d).exists());
        let empty = fs::read_dir(root).map(|mut r| r.next().is_none()).unwrap_or(false);
        if !looks_like_agenda && !empty && !create {
            return Err(format!(
                "{} does not look like an agenda folder (no events/, tasks/, or AGENDA.md). Use `agenda init` or create mode to initialize it.",
                root.display()
            ));
        }
        for d in ["events", "tasks", "calendars"] {
            let p = root.join(d);
            if !p.exists() {
                fs::create_dir_all(&p).map_err(|e| format!("failed to create {}: {e}", p.display()))?;
            }
        }
        if !root.join("AGENDA.md").exists() {
            atomic_write(&root.join("AGENDA.md"), AGENDA_MD.as_bytes())?;
        }
        let has_calendar = fs::read_dir(root.join("calendars"))
            .map(|r| r.flatten().any(|e| e.file_name().to_string_lossy().ends_with(".md")))
            .unwrap_or(false);
        if !has_calendar {
            atomic_write(
                &root.join("calendars/personal.md"),
                b"---\ntitle: Personal\ncolor: \"#6d5dfc\"\nalarm: [15m]\n---\n",
            )?;
        }
        let mut s = Store {
            root: root.to_path_buf(),
            items: HashMap::new(),
            calendars: BTreeMap::new(),
            subs: HashMap::new(),
            sub_mtime: HashMap::new(),
            conflicts: vec![],
            local,
            zones: HashMap::new(),
            time_index: TimeIndex::default(),
            intern: Interner::default(),
            version: 1,
            changelog: vec![],
            history: Mutex::new(HistoryCache::default()),
            undo: vec![],
            redo: vec![],
            journal: None,
        };
        s.load_all();
        Ok(s)
    }

    fn load_all(&mut self) {
        let mut files = Vec::new();
        let mut conflicts = Vec::new();
        walk(&self.root, "events", &mut files, &mut conflicts);
        walk(&self.root, "tasks", &mut files, &mut conflicts);
        let root = &self.root;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(1, 8);
        let chunk = files.len().div_ceil(threads).max(64);
        let parsed: Vec<(Arc<str>, Item)> = std::thread::scope(|sc| {
            let handles: Vec<_> = files
                .chunks(chunk)
                .map(|c| {
                    sc.spawn(move || {
                        let mut intern = Interner::default();
                        let mut buf = String::with_capacity(512);
                        let mut out = Vec::with_capacity(c.len());
                        for rel in c {
                            if let Some(pair) = read_item_with(root, rel, &mut intern, &mut buf) {
                                out.push(pair);
                            }
                        }
                        out
                    })
                })
                .collect();
            let mut all = Vec::with_capacity(files.len());
            for h in handles {
                if let Ok(v) = h.join() {
                    all.extend(v);
                }
            }
            all
        });
        self.items = HashMap::with_capacity(parsed.len());
        self.time_index.clear();
        for (id, item) in parsed {
            if let Kind::Event(e) = &item.kind {
                self.time_index.insert(e);
                if let Some(z) = e.tz() {
                    if !self.zones.contains_key(z) {
                        self.zones.insert(z.to_string(), Tz::load(z));
                    }
                }
            }
            self.items.insert(id, item);
        }
        self.items.shrink_to_fit();
        conflicts.sort();
        self.conflicts = conflicts;
        self.load_calendars();
    }

    fn resolve_zone_of(&mut self, id: &str) {
        if let Some(Item { kind: Kind::Event(e), .. }) = self.items.get(id) {
            if let Some(z) = e.tz() {
                if !self.zones.contains_key(z) {
                    self.zones.insert(z.to_string(), Tz::load(z));
                }
            }
        }
    }

    pub fn load_calendars(&mut self) {
        self.calendars.clear();
        if let Ok(rd) = fs::read_dir(self.root.join("calendars")) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if skip_name(&n) || is_conflict_name(&n) {
                    if is_conflict_name(&n) && !self.conflicts.contains(&format!("calendars/{n}")) {
                        self.conflicts.push(format!("calendars/{n}"));
                    }
                    continue;
                }
                if let Some(stem) = n.strip_suffix(".md") {
                    if let Ok(raw) = fs::read_to_string(e.path()) {
                        self.calendars.insert(stem.to_string(), Calendar::from_doc(stem, &Doc::parse(&raw)));
                    }
                }
            }
        }
        let names: Vec<String> = self.calendars.values().filter(|c| c.url.is_some()).map(|c| c.name.clone()).collect();
        self.subs.retain(|k, _| names.contains(k));
        for n in names {
            self.load_sub(&n);
        }
    }

    pub fn sub_path(&self, name: &str) -> PathBuf {
        self.root.join(".cache/subscriptions").join(format!("{name}.ics"))
    }

    pub fn load_sub(&mut self, name: &str) {
        let p = self.sub_path(name);
        let Ok(text) = fs::read_to_string(&p) else {
            self.subs.remove(name);
            return;
        };
        if let Ok(m) = fs::metadata(&p).and_then(|m| m.modified()) {
            self.sub_mtime.insert(name.to_string(), m);
        }
        let cal_arc = self.intern.str(name);
        let mut evs = Vec::new();
        for (i, j) in crate::ical::parse(&text).into_iter().enumerate() {
            if j.get("kind").as_str() != Some("event") {
                continue;
            }
            let mut doc = Doc::new();
            for (k, v) in j.as_obj() {
                if k != "kind" {
                    let _ = set_field(&mut doc, k, v);
                }
            }
            let id: Arc<str> = Arc::from(format!("sub:{name}/{i}"));
            if let Ok(mut e) = Event::from_doc_with(id, &doc, Some(&mut self.intern)) {
                e.calendar = Some(Arc::clone(&cal_arc));
                e.readonly = true;
                if let Some(z) = e.tz() {
                    if !self.zones.contains_key(z) {
                        self.zones.insert(z.to_string(), Tz::load(z));
                    }
                }
                evs.push(e);
            }
        }
        self.subs.insert(name.to_string(), evs);
    }

    pub fn zone(&self, name: Option<&str>) -> &Tz {
        name.and_then(|n| self.zones.get(n)).and_then(|z| z.as_ref()).unwrap_or(&self.local)
    }

    pub fn set_local(&mut self, tz: Tz) {
        self.local = tz;
        self.bump("*");
    }

    // ------------------------------------------------------------ lecture

    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.items.values().filter_map(|i| match &i.kind {
            Kind::Event(e) => Some(e.as_ref()),
            _ => None,
        })
    }

    pub fn all_events(&self) -> impl Iterator<Item = &Event> {
        self.events().chain(self.subs.values().flatten())
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.items.values().filter_map(|i| match &i.kind {
            Kind::Task(t) => Some(t.as_ref()),
            _ => None,
        })
    }

    pub fn event(&self, id: &str) -> Option<&Event> {
        if let Some(rest) = id.strip_prefix("sub:") {
            let (name, _) = rest.split_once('/')?;
            return self.subs.get(name)?.iter().find(|e| e.id.as_ref() == id);
        }
        match &self.items.get(id)?.kind {
            Kind::Event(e) => Some(e),
            _ => None,
        }
    }

    pub fn task(&self, id: &str) -> Option<&Task> {
        match &self.items.get(id)?.kind {
            Kind::Task(t) => Some(t),
            _ => None,
        }
    }

    pub fn invalid(&self) -> Vec<(&str, &str)> {
        let mut v: Vec<(&str, &str)> = self
            .items
            .iter()
            .filter_map(|(id, i)| match &i.kind {
                Kind::Invalid(m) => Some((id.as_ref(), m.as_ref())),
                _ => None,
            })
            .collect();
        v.sort();
        v
    }

    /// Lit le contenu brut d'un fichier sur disque et le mémorise dans le cache LRU de fusion.
    pub fn read_raw(&self, rel: &str) -> Option<String> {
        let raw = self.read_disk(rel)?;
        self.remember(rel, &raw);
        Some(raw)
    }

    /// Occurrences dont l'intervalle croise `[from, to)` (heures murales locales).
    /// Utilise l'index temporel par mois pour ne visiter que les événements candidats.
    pub fn occurrences<'a>(&'a self, from: DateTime, to: DateTime) -> Vec<Occ<'a>> {
        let fu = self.local.to_utc(from);
        let tu = self.local.to_utc(to);
        let utc = Tz::utc();
        let mut out: Vec<Occ<'a>> = Vec::new();
        let (fw, tw) = (from.secs() - 2 * DAY, to.secs() + 2 * DAY);

        let mut check_event = |ev: &'a Event| {
            // préfiltre en heure murale (les décalages horaires restent sous 26 h) :
            // évite tout calcul de fuseau pour les événements ponctuels hors fenêtre
            if ev.repeat.is_none() {
                let ws = ev.wall_start().secs();
                let we = match ev.end {
                    Some(When::Local(e)) => e.secs(),
                    Some(When::Utc(t)) => t,
                    Some(When::Date(d)) => d.add_days(1).midnight().secs(),
                    None => ws + ev.duration().unwrap_or(DAY).max(DAY),
                };
                if ws > tw || we.max(ws) < fw {
                    return;
                }
            }
            let zone = self.zone(ev.tz());
            let wzone = if matches!(ev.start, When::Utc(_)) { &utc } else { zone };
            let dur = ev.duration_secs(zone);
            if ev.all_day() {
                let When::Date(sd) = ev.start else { return };
                let ndays = (dur / DAY).max(1);
                let mut push = |d: Date, key: Option<String>| {
                    let last_excl = d.add_days(ndays);
                    if d < to.date.add_days(if to.sec > 0 { 1 } else { 0 }) && last_excl > from.date {
                        out.push(Occ {
                            ev,
                            start_utc: self.local.to_utc(d.midnight()),
                            end_utc: self.local.to_utc(last_excl.midnight()),
                            start: d.midnight(),
                            end: last_excl.midnight(),
                            all_day: true,
                            key,
                        });
                    }
                };
                match &ev.repeat {
                    None => push(sd, None),
                    Some(r) => {
                        let occs = r.between(
                            sd.midnight(),
                            from.date.add_days(-ndays).midnight(),
                            to.date.add_days(1).midnight(),
                            None,
                            5000,
                        );
                        let except = ev.except();
                        for o in occs {
                            if except.iter().any(|x| except_matches(*x, o, wzone)) {
                                continue;
                            }
                            push(o.date, Some(o.date.to_string()));
                        }
                    }
                }
                return;
            }
            match &ev.repeat {
                None => {
                    let s = instant(ev.start, zone);
                    let e = s + dur;
                    if s < tu && (e > fu || (e == s && s >= fu)) {
                        out.push(Occ {
                            ev,
                            start_utc: s,
                            end_utc: e,
                            start: self.local.to_local(s),
                            end: self.local.to_local(e),
                            all_day: false,
                            key: None,
                        });
                    }
                }
                Some(r) => {
                    let wf = wzone.to_local(fu - dur - 1);
                    let wt = wzone.to_local(tu).add_secs(1);
                    let until = match r.until {
                        Some(When::Utc(t)) => Some(wzone.to_local(t)),
                        _ => None,
                    };
                    let except = ev.except();
                    for o in r.between(ev.wall_start(), wf, wt, until, 5000) {
                        if except.iter().any(|x| except_matches(*x, o, wzone)) {
                            continue;
                        }
                        let s = wzone.to_utc(o);
                        let e = s + dur;
                        if s < tu && (e > fu || (e == s && s >= fu)) {
                            out.push(Occ {
                                ev,
                                start_utc: s,
                                end_utc: e,
                                start: self.local.to_local(s),
                                end: self.local.to_local(e),
                                all_day: false,
                                key: Some(o.to_string()),
                            });
                        }
                    }
                }
            }
        };

        self.time_index.candidates(from.date, to.date, |id| {
            if let Some(Item { kind: Kind::Event(ev), .. }) = self.items.get(id) {
                check_event(ev);
            }
        });
        for ev in self.subs.values().flatten() {
            check_event(ev);
        }
        out.sort_by(|a, b| {
            (!a.all_day, a.start_utc, a.ev.title.as_ref()).cmp(&(!b.all_day, b.start_utc, b.ev.title.as_ref()))
        });
        out
    }

    // ------------------------------------------------------------ écriture

    pub(crate) fn read_disk(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.root.join(rel)).ok()
    }

    pub(crate) fn bump(&mut self, id: &str) {
        self.version += 1;
        self.changelog.push((self.version, id.to_string()));
        if self.changelog.len() > 2000 {
            self.changelog.drain(..1000);
        }
    }

    /// Identifiants modifiés depuis `since` ; `None` si l'historique ne remonte pas assez loin.
    pub fn changes_since(&self, since: u64) -> Option<Vec<String>> {
        if since >= self.version {
            return Some(vec![]);
        }
        if self.changelog.first().map(|(v, _)| *v > since + 1).unwrap_or(true) && since + 1 < self.version {
            return None;
        }
        let mut ids: Vec<String> = self.changelog.iter().filter(|(v, _)| *v > since).map(|(_, i)| i.clone()).collect();
        ids.sort();
        ids.dedup();
        Some(ids)
    }

    pub(crate) fn remember(&self, id: &str, raw: &str) {
        if let Ok(mut h) = self.history.lock() {
            h.remember(id, raw);
        }
    }

    pub(crate) fn find_history(&self, id: &str, rev_hex: &str) -> Option<String> {
        self.history.lock().ok()?.find(id, rev_hex)
    }

    fn insert_item(&mut self, id: Arc<str>, item: Item) {
        if let Some(old) = self.items.remove(&id) {
            if let Kind::Event(ev) = &old.kind {
                self.time_index.remove(ev);
            }
        }
        if let Kind::Event(ev) = &item.kind {
            self.time_index.insert(ev);
        }
        self.items.insert(id, item);
    }

    fn remove_item(&mut self, rel: &str) -> bool {
        if let Some(old) = self.items.remove(rel) {
            if let Kind::Event(ev) = &old.kind {
                self.time_index.remove(ev);
            }
            true
        } else {
            false
        }
    }

    fn index(&mut self, rel: &str, content: &str) {
        if rel.starts_with("calendars/") {
            self.load_calendars();
        } else {
            let meta = fs::metadata(self.root.join(rel)).ok();
            let id: Arc<str> = Arc::from(rel);
            let item = parse_item_with(
                Arc::clone(&id),
                content,
                meta.as_ref().and_then(|m| m.modified().ok()),
                meta.map(|m| m.len()).unwrap_or(0),
                Some(&mut self.intern),
            );
            self.remember(rel, content);
            self.insert_item(id, item);
            self.resolve_zone_of(rel);
        }
        self.bump(rel);
    }

    /// Écrit un fichier et consigne le changement pour l'annulation.
    pub fn write(&mut self, rel: &str, content: &str, op: &mut Op) -> Result<(), String> {
        let before = self.read_disk(rel);
        if before.as_deref() == Some(content) {
            return Ok(());
        }
        atomic_write(&self.root.join(rel), content.as_bytes())?;
        op.changes.push(Change { path: rel.into(), before, after: Some(content.into()) });
        if is_conflict_name(rel) {
            if !self.conflicts.contains(&rel.to_string()) {
                self.conflicts.push(rel.into());
                self.conflicts.sort();
            }
            self.bump(rel);
        } else {
            self.index(rel, content);
        }
        Ok(())
    }

    /// Déplace un fichier dans `.trash/`.
    pub fn trash(&mut self, rel: &str, op: &mut Op) -> Result<(), String> {
        let src = self.root.join(rel);
        let before = self.read_disk(rel);
        if before.is_none() {
            return Err(format!("{rel} n'existe pas"));
        }
        let tdir = self.root.join(".trash");
        fs::create_dir_all(&tdir).map_err(|e| format!("corbeille : {e}"))?;
        let base = format!("{}__{}", ts_compact(&self.local), rel.replace('/', "__"));
        let mut dst = tdir.join(&base);
        let mut n = 2;
        while dst.exists() {
            dst = tdir.join(format!("{n}-{base}"));
            n += 1;
        }
        fs::rename(&src, &dst).map_err(|e| format!("déplacement vers la corbeille : {e}"))?;
        op.changes.push(Change { path: rel.into(), before, after: None });
        self.remove_item(rel);
        self.conflicts.retain(|c| c != rel);
        if rel.starts_with("calendars/") {
            self.load_calendars();
        }
        self.bump(rel);
        Ok(())
    }

    /// Chemin libre pour un nouvel élément (dans `folder` si précisé).
    pub fn new_path_in(
        &self,
        kind: &str,
        title: &str,
        date: Option<Date>,
        folder: Option<&str>,
    ) -> Result<String, String> {
        let slug = slugify(title);
        let dir = match (kind, folder) {
            ("calendar", _) => "calendars".to_string(),
            ("task", Some(f)) => {
                let clean = sanitize_folder("task", f)?;
                if clean.is_empty() {
                    "tasks".to_string()
                } else {
                    format!("tasks/{clean}")
                }
            }
            ("event", Some(f)) => {
                let clean = sanitize_folder("event", f)?;
                if clean.is_empty() {
                    "events".to_string()
                } else {
                    format!("events/{clean}")
                }
            }
            ("task", None) => "tasks".to_string(),
            _ => {
                let d = date.unwrap_or_else(|| self.local.to_local(crate::date::now_utc()).date);
                format!("events/{:04}-{:02}", d.y, d.m)
            }
        };
        let mut n = 1;
        loop {
            let rel = if n == 1 { format!("{dir}/{slug}.md") } else { format!("{dir}/{slug}-{n}.md") };
            if !self.items.contains_key(rel.as_str()) && !self.root.join(&rel).exists() {
                return Ok(rel);
            }
            n += 1;
        }
    }

    /// Chemin libre pour un nouvel élément (dossier par défaut).
    pub fn new_path(&self, kind: &str, title: &str, date: Option<Date>) -> String {
        self.new_path_in(kind, title, date, None).unwrap_or_else(|_| format!("tasks/{}.md", slugify(title)))
    }

    /// Crée un élément à partir de champs JSON (clés du format de fichier).
    pub fn create(&mut self, kind: &str, fields: &Json, op: &mut Op) -> Result<String, String> {
        let mut doc = Doc::new();
        let order = [
            "title",
            "start",
            "end",
            "due",
            "scheduled",
            "defer",
            "estimate",
            "status",
            "priority",
            "calendar",
            "location",
            "url",
            "parent",
            "links",
            "tags",
            "repeat",
            "except",
            "tz",
            "alarm",
        ];
        for k in order {
            if fields.has(k) && !fields.get(k).is_null() {
                set_field(&mut doc, k, fields.get(k))?;
            }
        }
        for (k, v) in fields.as_obj() {
            if !order.contains(&k.as_ref()) && !matches!(k.as_ref(), "kind" | "id" | "rev" | "folder") && !v.is_null() {
                set_field(&mut doc, k, v)?;
            }
        }
        let title = doc.str("title").ok_or("un titre est nécessaire")?;
        let text = doc.to_text();
        let date = match kind {
            "event" => {
                let e = Event::from_doc("events/x.md", &doc)?;
                Some(match e.start {
                    When::Date(d) => d,
                    When::Local(dt) => dt.date,
                    When::Utc(t) => self.local.to_local(t).date,
                })
            }
            "task" => {
                Task::from_doc("tasks/x.md", &doc)?;
                None
            }
            "calendar" => None,
            _ => return Err(format!("type inconnu : {kind}")),
        };
        let folder = fields.get("folder").as_str();
        let rel = match (kind, fields.get("name").as_str()) {
            ("calendar", Some(n)) => format!("calendars/{}.md", slugify(n)),
            _ => self.new_path_in(kind, &title, date, folder)?,
        };
        if kind == "calendar" && self.root.join(&rel).exists() {
            return Err(format!("le calendrier {rel} existe déjà"));
        }
        self.write(&rel, &text, op)?;
        Ok(rel)
    }

    /// Supprime un fichier sans passer par `.trash/` (usage interne : déplacement `refile`, rollback `batch`).
    fn remove_direct(&mut self, rel: &str, op: &mut Op) -> Result<(), String> {
        let before = self.read_disk(rel);
        if before.is_none() {
            return Err(format!("{rel} n'existe pas"));
        }
        fs::remove_file(self.root.join(rel)).map_err(|e| format!("suppression de {rel} : {e}"))?;
        op.changes.push(Change { path: rel.into(), before, after: None });
        self.remove_item(rel);
        self.conflicts.retain(|c| c != rel);
        self.bump(rel);
        Ok(())
    }

    /// Annule en place une opération partielle qui n'a pas encore été validée (rollback atomique de `batch`).
    pub fn rollback(&mut self, op: Op) {
        for c in op.changes.into_iter().rev() {
            match c.before {
                Some(b) => {
                    if atomic_write(&self.root.join(&c.path), b.as_bytes()).is_ok() {
                        if !is_conflict_name(&c.path) {
                            self.index(&c.path, &b);
                        } else {
                            self.bump(&c.path);
                        }
                    }
                }
                None => {
                    let _ = fs::remove_file(self.root.join(&c.path));
                    self.remove_item(&c.path);
                    if c.path.starts_with("calendars/") {
                        self.load_calendars();
                    }
                    self.bump(&c.path);
                }
            }
        }
    }

    /// Déplace et/ou renomme un fichier dans un autre sous-dossier (conservé dans `op` pour `undo`).
    /// Si `update_refs` est vrai, met à jour `parent` et `links` dans les éléments qui pointent vers `id`.
    pub fn refile(
        &mut self,
        id: &str,
        folder: Option<&str>,
        name: Option<&str>,
        update_refs: bool,
        op: &mut Op,
    ) -> Result<(String, usize), String> {
        if id.starts_with("sub:") {
            return Err("abonnement en lecture seule".into());
        }
        check_id(id)?;
        let kind = if id.starts_with("events/") {
            "event"
        } else if id.starts_with("tasks/") {
            "task"
        } else {
            return Err("seuls les événements et les tâches peuvent être déplacés".into());
        };
        let raw = self.read_disk(id).ok_or_else(|| format!("{id} : introuvable"))?;
        let root_dir = if kind == "event" { "events" } else { "tasks" };
        let (cur_dir, cur_file) = id.rsplit_once('/').unwrap_or((root_dir, id));
        let target_dir = match folder {
            Some(f) => {
                let clean = sanitize_folder(kind, f)?;
                if clean.is_empty() {
                    root_dir.to_string()
                } else {
                    format!("{root_dir}/{clean}")
                }
            }
            None => cur_dir.to_string(),
        };
        let new_id = match name {
            Some(n) => {
                let stem = n.trim().strip_suffix(".md").unwrap_or(n.trim());
                if stem.is_empty() {
                    return Err("nom de fichier vide".into());
                }
                let candidate = format!("{target_dir}/{}.md", slugify(stem));
                check_id(&candidate)?;
                if candidate != id
                    && (self.items.contains_key(candidate.as_str()) || self.root.join(&candidate).exists())
                {
                    return Err(format!("le fichier {candidate} existe déjà"));
                }
                candidate
            }
            None => {
                let base_stem = cur_file.strip_suffix(".md").unwrap_or(cur_file);
                let mut n = 1usize;
                loop {
                    let cand = if n == 1 {
                        format!("{target_dir}/{base_stem}.md")
                    } else {
                        format!("{target_dir}/{base_stem}-{n}.md")
                    };
                    if cand == id || (!self.items.contains_key(cand.as_str()) && !self.root.join(&cand).exists()) {
                        check_id(&cand)?;
                        break cand;
                    }
                    n += 1;
                }
            }
        };
        if new_id == id {
            return Ok((new_id, 0));
        }
        self.write(&new_id, &raw, op)?;
        self.remove_direct(id, op)?;

        let mut updated_refs = 0usize;
        if update_refs {
            let mut refs: Vec<(String, bool, Option<Vec<String>>)> = Vec::new();
            for (other_id, it) in &self.items {
                match &it.kind {
                    Kind::Event(e) => {
                        let p_match = e.parent() == Some(id);
                        let l_match = e.links().iter().any(|l| l.as_ref() == id);
                        if p_match || l_match {
                            let new_links = l_match.then(|| {
                                e.links()
                                    .iter()
                                    .map(|l| if l.as_ref() == id { new_id.clone() } else { l.to_string() })
                                    .collect()
                            });
                            refs.push((other_id.to_string(), p_match, new_links));
                        }
                    }
                    Kind::Task(t) => {
                        let p_match = t.parent() == Some(id);
                        let l_match = t.links().iter().any(|l| l.as_ref() == id);
                        if p_match || l_match {
                            let new_links = l_match.then(|| {
                                t.links()
                                    .iter()
                                    .map(|l| if l.as_ref() == id { new_id.clone() } else { l.to_string() })
                                    .collect()
                            });
                            refs.push((other_id.to_string(), p_match, new_links));
                        }
                    }
                    Kind::Invalid(_) => {}
                }
            }
            refs.sort_by(|a, b| a.0.cmp(&b.0));
            for (ref_id, upd_parent, upd_links) in refs {
                let mut patch = Json::obj();
                if upd_parent {
                    patch.insert("parent", new_id.as_str());
                }
                if let Some(links) = upd_links {
                    patch.insert("links", links);
                }
                self.update(&ref_id, &patch, None, op)?;
                updated_refs += 1;
            }
        }
        Ok((new_id, updated_refs))
    }

    /// Arborescence des dossiers (`events/`, `tasks/`) avec le nombre d'éléments par dossier.
    pub fn folders(&self) -> Vec<Json> {
        let mut stats: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        stats.insert("events".into(), (0, 0));
        stats.insert("tasks".into(), (0, 0));
        let mut disk_dirs = Vec::new();
        walk_dirs(&self.root, "events", &mut disk_dirs);
        walk_dirs(&self.root, "tasks", &mut disk_dirs);
        for d in disk_dirs {
            stats.entry(d).or_insert((0, 0));
        }
        for (id, it) in &self.items {
            if let Some((dir, _)) = id.rsplit_once('/') {
                let e = stats.entry(dir.to_string()).or_insert((0, 0));
                e.0 += 1;
                if let Kind::Task(t) = &it.kind {
                    if t.is_open() {
                        e.1 += 1;
                    }
                }
            }
        }
        stats
            .into_iter()
            .map(|(path, (count, open_tasks))| {
                let (root, folder) = match path.split_once('/') {
                    Some((r, f)) => (r, f),
                    None => (path.as_str(), ""),
                };
                Json::obj()
                    .set("path", path.as_str())
                    .set("root", root)
                    .set("folder", folder)
                    .set("count", count)
                    .set("open_tasks", open_tasks)
            })
            .collect()
    }

    /// Détache une occurrence d'une série : ajoute l'exception et crée un événement séparé.
    pub fn detach(&mut self, id: &str, key: &str, patch: &Json, op: &mut Op) -> Result<String, String> {
        let ev = self.event(id).ok_or_else(|| format!("{id} : événement introuvable"))?.clone();
        if ev.readonly {
            return Err("abonnement en lecture seule".into());
        }
        let occ = When::parse(key).ok_or("occurrence invalide")?;
        let zone = self.zone(ev.tz()).clone();
        let dur = ev.duration_secs(&zone);
        let mut ex: Vec<String> = ev.except().iter().map(|w| w.to_file_string()).collect();
        ex.push(occ.to_file_string());
        self.update(id, &Json::obj().set("except", ex), None, op)?;
        let raw = self.read_disk(id).ok_or("élément disparu")?;
        let mut doc = Doc::parse(&raw);
        for k in ["repeat", "rrule", "except", "uid"] {
            doc.remove(k);
        }
        match occ {
            When::Date(d) => {
                doc.set_plain("start", &d.to_string());
                if dur > DAY {
                    doc.set_plain("end", &d.add_days(dur / DAY - 1).to_string());
                } else {
                    doc.remove("end");
                }
            }
            When::Local(dt) => {
                doc.set_plain("start", &dt.to_string());
                doc.set_plain("end", &dt.add_secs(dur).to_string());
            }
            When::Utc(t) => {
                doc.set_plain("start", &When::Utc(t).to_file_string());
                doc.set_plain("end", &When::Utc(t + dur).to_file_string());
            }
        }
        doc.remove("duration");
        for (k, v) in patch.as_obj() {
            set_field(&mut doc, k, v)?;
        }
        validate("events/x.md", &doc)?;
        let date = match When::parse(&doc.str("start").unwrap_or_default()) {
            Some(When::Date(d)) => Some(d),
            Some(When::Local(dt)) => Some(dt.date),
            _ => None,
        };
        let rel = self.new_path("event", &doc.str("title").unwrap_or_default(), date);
        self.write(&rel, &doc.to_text(), op)?;
        Ok(rel)
    }

    /// Termine (ou rouvre) une tâche. Une tâche répétée passe à l'échéance suivante.
    pub fn task_done(&mut self, id: &str, done: bool, op: &mut Op) -> Result<Json, String> {
        let t = self.task(id).ok_or_else(|| format!("{id} : tâche introuvable"))?.clone();
        let now = now_local_string(&self.local);
        let mut patch = Json::obj();
        if done {
            if let (Some(r), Some(due)) = (t.repeat(), t.due) {
                let wall = match due {
                    When::Date(d) => d.midnight(),
                    When::Local(dt) => dt,
                    When::Utc(u) => self.local.to_local(u),
                };
                let far = wall.add_secs(400 * 366 * DAY);
                if let Some(next) = r.between(wall, wall.add_secs(1), far, None, 1).first() {
                    let nd = match due {
                        When::Date(_) => next.date.to_string(),
                        _ => next.to_string(),
                    };
                    patch.insert("due", nd);
                    patch.insert("done_at", now);
                    patch.insert("status", "todo");
                    self.update(id, &patch, None, op)?;
                    return Ok(Json::obj().set("repeated", true));
                }
            }
            patch.insert("status", "done");
            patch.insert("done_at", now);
        } else {
            patch.insert("status", "todo");
            patch.insert("done_at", Json::Null);
        }
        self.update(id, &patch, None, op)?;
        Ok(Json::obj().set("repeated", false))
    }

    // ------------------------------------------------------------ changements externes

    /// Relit les fichiers indiqués (chemins relatifs). Retourne les identifiants modifiés.
    pub fn refresh(&mut self, rels: &[String]) -> Vec<String> {
        let mut changed = Vec::new();
        let mut cal = false;
        for rel in rels {
            let name = rel.rsplit('/').next().unwrap_or(rel);
            if rel.starts_with(".cache/subscriptions/") {
                if let Some(n) = name.strip_suffix(".ics") {
                    self.load_sub(n);
                    changed.push(format!("sub:{n}"));
                }
                continue;
            }
            if rel.starts_with("calendars/") {
                cal = true;
                continue;
            }
            if !(rel.starts_with("events/") || rel.starts_with("tasks/")) || skip_name(name) {
                continue;
            }
            if !name.ends_with(".md") {
                changed.extend(self.rescan());
                continue;
            }
            if is_conflict_name(name) {
                let exists = self.root.join(rel).exists();
                let known = self.conflicts.contains(rel);
                if exists && !known {
                    self.conflicts.push(rel.clone());
                    self.conflicts.sort();
                } else if !exists && known {
                    self.conflicts.retain(|c| c != rel);
                } else {
                    continue;
                }
                self.bump(rel);
                changed.push(rel.clone());
                continue;
            }
            let p = self.root.join(rel);
            match fs::File::open(&p).and_then(|mut f| {
                let meta = f.metadata()?;
                let mut raw = String::with_capacity(meta.len() as usize);
                f.read_to_string(&mut raw)?;
                Ok((meta, raw))
            }) {
                Ok((meta, raw)) => {
                    let rev = rev_hash(&raw);
                    if self.items.get(rel.as_str()).map(|i| i.rev == rev).unwrap_or(false) {
                        if let Some(i) = self.items.get_mut(rel.as_str()) {
                            i.mtime = meta.modified().ok();
                        }
                        continue;
                    }
                    let id: Arc<str> = Arc::from(rel.as_str());
                    let item = parse_item_with(
                        Arc::clone(&id),
                        &raw,
                        meta.modified().ok(),
                        meta.len(),
                        Some(&mut self.intern),
                    );
                    self.remember(rel, &raw);
                    self.insert_item(id, item);
                    self.resolve_zone_of(rel);
                    self.bump(rel);
                    changed.push(rel.clone());
                }
                Err(_) => {
                    if self.remove_item(rel) {
                        self.bump(rel);
                        changed.push(rel.clone());
                    }
                }
            }
        }
        if cal {
            self.load_calendars();
            self.bump("calendars");
            changed.push("calendars".into());
        }
        changed
    }

    /// Compare le disque à l'index (taille et date de modification) et relit ce qui a changé.
    pub fn rescan(&mut self) -> Vec<String> {
        let mut files = Vec::new();
        let mut conflicts = Vec::new();
        walk(&self.root, "events", &mut files, &mut conflicts);
        walk(&self.root, "tasks", &mut files, &mut conflicts);
        let mut todo: Vec<String> = Vec::new();
        for f in &files {
            let meta = fs::metadata(self.root.join(f)).ok();
            let (mt, len) = (meta.as_ref().and_then(|m| m.modified().ok()), meta.map(|m| m.len()).unwrap_or(0));
            match self.items.get(f.as_str()) {
                Some(i) if i.mtime == mt && i.len == len => {}
                _ => todo.push(f.clone()),
            }
        }
        let present: std::collections::HashSet<&str> = files.iter().map(String::as_str).collect();
        todo.extend(self.items.keys().filter(|k| !present.contains(k.as_ref())).map(|k| k.to_string()));
        conflicts.sort();
        let cal_conf: Vec<String> = self.conflicts.iter().filter(|c| c.starts_with("calendars/")).cloned().collect();
        conflicts.extend(cal_conf);
        let mut changed = Vec::new();
        if conflicts != self.conflicts {
            self.conflicts = conflicts;
            self.bump("conflicts");
            changed.push("conflicts".into());
        }
        // calendriers et abonnements : peu nombreux, on compare les dates
        let cal_changed =
            fs::read_dir(self.root.join("calendars")).map(|r| r.count()).unwrap_or(0) != self.calendars.len()
                || self
                    .sub_mtime
                    .iter()
                    .any(|(n, m)| fs::metadata(self.sub_path(n)).and_then(|x| x.modified()).ok() != Some(*m))
                || self.calendars.values().any(|c| {
                    c.url.is_some() && !self.sub_mtime.contains_key(&c.name) && self.sub_path(&c.name).exists()
                });
        if cal_changed {
            self.load_calendars();
            self.bump("calendars");
            changed.push("calendars".into());
        }
        if !todo.is_empty() {
            changed.extend(self.refresh(&todo));
        }
        changed
    }
}

fn except_matches(x: When, occ: DateTime, wzone: &Tz) -> bool {
    match x {
        When::Date(d) => d == occ.date,
        When::Local(dt) => dt == occ,
        When::Utc(t) => wzone.to_utc(occ) == t,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn tmpdir(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("agenda-test-{name}-{}-{}", std::process::id(), crate::date::now_utc()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn open(p: &Path) -> Store {
        Store::open(p, true, Tz::fixed("Europe/Paris", 7200)).unwrap()
    }

    #[test]
    fn creation_modification_annulation() {
        let dir = tmpdir("crud");
        let mut s = open(&dir);
        assert!(dir.join("AGENDA.md").exists());
        assert!(dir.join("calendars/personal.md").exists());
        let mut op = Op::new("créer");
        let id = s
            .create(
                "event",
                &Json::obj()
                    .set("title", "Dentiste")
                    .set("start", "2026-10-02 14:00")
                    .set("end", "2026-10-02 15:00")
                    .set("tags", vec!["santé"]),
                &mut op,
            )
            .unwrap();
        s.commit(op);
        assert_eq!(id, "events/2026-10/dentiste.md");
        let raw = fs::read_to_string(dir.join(&id)).unwrap();
        assert_eq!(raw, "---\ntitle: Dentiste\nstart: 2026-10-02 14:00\nend: 2026-10-02 15:00\ntags: [santé]\n---\n");
        // un champ inconnu ajouté à la main est conservé
        fs::write(dir.join(&id), raw.replace("tags:", "projet: thèse\ntags:")).unwrap();
        s.refresh(std::slice::from_ref(&id));
        let mut op = Op::new("déplacer");
        let (_, conf) = s
            .update(&id, &Json::obj().set("start", "2026-10-03 09:00").set("end", "2026-10-03 10:00"), None, &mut op)
            .unwrap();
        s.commit(op);
        assert!(conf.is_empty());
        let raw = fs::read_to_string(dir.join(&id)).unwrap();
        assert!(raw.contains("projet: thèse\n") && raw.contains("start: 2026-10-03 09:00\n"));
        assert_eq!(s.undo().unwrap(), "déplacer");
        assert!(fs::read_to_string(dir.join(&id)).unwrap().contains("start: 2026-10-02 14:00"));
        assert_eq!(s.redo().unwrap(), "déplacer");
        assert!(fs::read_to_string(dir.join(&id)).unwrap().contains("start: 2026-10-03 09:00"));
        // suppression = corbeille, et annulable
        let mut op = Op::new("supprimer");
        s.trash(&id, &mut op).unwrap();
        s.commit(op);
        assert!(!dir.join(&id).exists());
        assert_eq!(fs::read_dir(dir.join(".trash")).unwrap().count(), 1);
        s.undo().unwrap();
        assert!(dir.join(&id).exists());
        // annulation refusée si le fichier a changé entre-temps
        let mut op = Op::new("renommer");
        s.update(&id, &Json::obj().set("title", "Dentiste !"), None, &mut op).unwrap();
        s.commit(op);
        fs::write(dir.join(&id), "---\ntitle: Modifié ailleurs\nstart: 2026-10-03\n---\n").unwrap();
        assert!(s.undo().is_err());
        assert!(fs::read_to_string(dir.join(&id)).unwrap().contains("Modifié ailleurs"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fusion_trois_voies() {
        let dir = tmpdir("merge");
        let mut s = open(&dir);
        let mut op = Op::new("c");
        let id = s.create("task", &Json::obj().set("title", "Rapport").set("due", "2026-10-02"), &mut op).unwrap();
        let rev0 = s.items[id.as_str()].rev_string();
        // modification externe du titre (Hermes, Syncthing…)
        fs::write(dir.join(&id), "---\ntitle: Rapport final\ndue: 2026-10-02\n---\n").unwrap();
        // l'interface, qui voyait rev0, change l'échéance : pas de conflit, les deux sont gardés
        let (_, c) = s.update(&id, &Json::obj().set("due", "2026-10-05"), Some(&rev0), &mut op).unwrap();
        assert!(c.is_empty());
        let raw = fs::read_to_string(dir.join(&id)).unwrap();
        assert!(raw.contains("title: Rapport final") && raw.contains("due: 2026-10-05"));
        // même champ modifié des deux côtés : la version externe est conservée, conflit signalé
        let rev1 = rev_of(&raw);
        fs::write(dir.join(&id), raw.replace("Rapport final", "Rapport (Hermes)")).unwrap();
        let (_, c) = s.update(&id, &Json::obj().set("title", "Rapport (moi)"), Some(&rev1), &mut op).unwrap();
        assert_eq!(c, vec!["title"]);
        assert!(fs::read_to_string(dir.join(&id)).unwrap().contains("Rapport (Hermes)"));
        assert_eq!(s.conflicts.len(), 1);
        let list = s.conflict_list();
        assert_eq!(list[0].get("fields").as_arr()[0].get("field").as_str(), Some("title"));
        // résolution : on choisit « ma » version pour le titre
        let path = s.conflicts[0].clone();
        s.conflict_resolve(&path, &Json::obj().set("title", "conflict"), &mut op).unwrap();
        assert!(fs::read_to_string(dir.join(&id)).unwrap().contains("Rapport (moi)"));
        assert!(s.conflicts.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn fusion_trois_voies_apres_reouverture() {
        let dir = tmpdir("merge-reopen");
        {
            let mut s = open(&dir);
            let mut op = Op::new("c");
            s.create("task", &Json::obj().set("title", "Note").set("due", "2026-10-02"), &mut op).unwrap();
        }
        // réouverture sans `raw` en mémoire : read_raw alimente le cache LRU de fusion
        let mut s = open(&dir);
        let id = "tasks/note.md";
        let raw0 = s.read_raw(id).unwrap();
        let rev0 = rev_of(&raw0);
        fs::write(dir.join(id), "---\ntitle: Note externe\ndue: 2026-10-02\n---\n").unwrap();
        let mut op = Op::new("u");
        let (_, c) = s.update(id, &Json::obj().set("due", "2026-10-08"), Some(&rev0), &mut op).unwrap();
        assert!(c.is_empty());
        let final_raw = fs::read_to_string(dir.join(id)).unwrap();
        assert!(final_raw.contains("title: Note externe") && final_raw.contains("due: 2026-10-08"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn conflits_syncthing_et_rescan() {
        let dir = tmpdir("sync");
        let mut s = open(&dir);
        fs::create_dir_all(dir.join("tasks")).unwrap();
        fs::write(dir.join("tasks/a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("tasks/a.sync-conflict-20260924-101010-ABCDEFG.md"), "---\ntitle: A bis\n---\n").unwrap();
        let ch = s.rescan();
        assert!(ch.contains(&"tasks/a.md".to_string()));
        assert_eq!(s.conflicts, vec!["tasks/a.sync-conflict-20260924-101010-ABCDEFG.md"]);
        assert_eq!(conflict_original(&s.conflicts[0]).as_deref(), Some("tasks/a.md"));
        let mut op = Op::new("r");
        s.conflict_resolve("tasks/a.sync-conflict-20260924-101010-ABCDEFG.md", &Json::from("original"), &mut op)
            .unwrap();
        assert!(!dir.join("tasks/a.sync-conflict-20260924-101010-ABCDEFG.md").exists());
        assert!(s.rescan().is_empty());
        fs::remove_file(dir.join("tasks/a.md")).unwrap();
        assert_eq!(s.rescan(), vec!["tasks/a.md"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn occurrences_et_detachement() {
        let dir = tmpdir("occ");
        let mut s = open(&dir);
        let mut op = Op::new("c");
        let id = s
            .create(
                "event",
                &Json::obj()
                    .set("title", "Sport")
                    .set("start", "2026-09-22 18:30")
                    .set("end", "2026-09-22 20:00")
                    .set("repeat", "FREQ=WEEKLY;BYDAY=TU"),
                &mut op,
            )
            .unwrap();
        s.create(
            "event",
            &Json::obj().set("title", "Vacances").set("start", "2026-10-20").set("end", "2026-10-24"),
            &mut op,
        )
        .unwrap();
        let from = DateTime::parse("2026-10-01 00:00").unwrap();
        let to = DateTime::parse("2026-11-01 00:00").unwrap();
        let occ = s.occurrences(from, to);
        assert_eq!(occ.iter().filter(|o| o.ev.title.as_ref() == "Sport").count(), 4);
        let v = occ.iter().find(|o| o.ev.title.as_ref() == "Vacances").unwrap();
        assert!(v.all_day && v.end.date == Date::new(2026, 10, 25).unwrap());
        let new = s
            .detach(
                &id,
                "2026-10-13 18:30",
                &Json::obj().set("start", "2026-10-14 18:30").set("end", "2026-10-14 20:00"),
                &mut op,
            )
            .unwrap();
        let occ = s.occurrences(from, to);
        let sport: Vec<String> =
            occ.iter().filter(|o| o.ev.title.as_ref() == "Sport").map(|o| o.start.to_string()).collect();
        assert_eq!(sport, ["2026-10-06 18:30", "2026-10-14 18:30", "2026-10-20 18:30", "2026-10-27 18:30"]);
        assert!(s.event(&new).unwrap().repeat.is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn taches_repetees() {
        let dir = tmpdir("tasks");
        let mut s = open(&dir);
        let mut op = Op::new("c");
        let id = s
            .create(
                "task",
                &Json::obj().set("title", "Loyer").set("due", "2026-10-05").set("repeat", "FREQ=MONTHLY"),
                &mut op,
            )
            .unwrap();
        s.task_done(&id, true, &mut op).unwrap();
        let t = s.task(&id).unwrap();
        assert_eq!(t.due, When::parse("2026-11-05"));
        assert_eq!(t.status, "todo");
        let id2 = s.create("task", &Json::obj().set("title", "Unique"), &mut op).unwrap();
        s.task_done(&id2, true, &mut op).unwrap();
        assert_eq!(s.task(&id2).unwrap().status, "done");
        s.task_done(&id2, false, &mut op).unwrap();
        assert!(s.task(&id2).unwrap().done_at().is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn securite() {
        assert!(check_id("events/2026-10/a.md").is_ok());
        for bad in ["../x.md", "events/../../etc/passwd.md", "events/.trash/x.md", "/etc/x.md", "events/a.txt", "x.md"]
        {
            assert!(check_id(bad).is_err(), "{bad}");
        }
        let dir = tmpdir("refus");
        fs::write(dir.join("autre.txt"), "x").unwrap();
        assert!(Store::open(&dir, false, Tz::utc()).is_err());
        assert!(sanitize_folder("task", "../etc").is_err());
        assert!(sanitize_folder("task", "cours/.secret").is_err());
        assert_eq!(sanitize_folder("task", "tasks/cours/maths/").unwrap(), "cours/maths");
        assert!(validate_uri("javascript:alert(1)").is_err());
        assert!(validate_uri("data:text/html,x").is_err());
        assert!(validate_uri("https://example.org/a").is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dossiers_refile_et_references() {
        let dir = tmpdir("refile");
        let mut s = open(&dir);
        let mut op = Op::new("créer");
        let proj =
            s.create("task", &Json::obj().set("title", "Projet Alpha").set("folder", "projets"), &mut op).unwrap();
        assert_eq!(proj, "tasks/projets/projet-alpha.md");
        let child = s
            .create(
                "task",
                &Json::obj()
                    .set("title", "Maquette")
                    .set("folder", "projets")
                    .set("parent", proj.as_str())
                    .set("links", vec![proj.as_str(), "https://figma.example.org/1"]),
                &mut op,
            )
            .unwrap();
        s.commit(op);
        assert_eq!(s.folders().iter().filter(|f| f.get("path").as_str() == Some("tasks/projets")).count(), 1);
        // refile déplace le parent ET met à jour les références dans l'enfant en une opération annulable
        let mut op = Op::new("classer");
        let (moved, refs) = s.refile(&proj, Some("archives/2026"), Some("alpha-v1"), true, &mut op).unwrap();
        s.commit(op);
        assert_eq!(moved, "tasks/archives/2026/alpha-v1.md");
        assert_eq!(refs, 1);
        assert!(!dir.join(&proj).exists());
        assert!(dir.join(&moved).exists());
        assert_eq!(s.task(&child).unwrap().parent(), Some(moved.as_str()));
        assert_eq!(s.task(&child).unwrap().links()[0].as_ref(), moved.as_str());
        // un seul undo rétablit le fichier et ses références
        s.undo().unwrap();
        assert!(dir.join(&proj).exists());
        assert!(!dir.join(&moved).exists());
        assert_eq!(s.task(&child).unwrap().parent(), Some(proj.as_str()));
        fs::remove_dir_all(&dir).unwrap();
    }
}
