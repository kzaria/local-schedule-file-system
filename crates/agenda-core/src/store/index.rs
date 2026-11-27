//! Interning mémoire (chaînes, listes de tags et rappels partagés) et index temporel par mois.

use crate::date::{Date, DateTime, When, DAY};
use crate::model::Event;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Partage les valeurs répétées entre les milliers d'éléments d'un agenda
/// (noms de calendriers, fuseaux, tags, combinaisons de tags, rappels).
#[derive(Default)]
pub struct Interner {
    strings: HashSet<Arc<str>>,
    tag_lists: HashSet<Arc<[Arc<str>]>>,
    alarms: HashSet<Arc<[i64]>>,
    empty_tags: Option<Arc<[Arc<str>]>>,
    empty_alarms: Option<Arc<[i64]>>,
}

impl Interner {
    pub fn str(&mut self, s: &str) -> Arc<str> {
        if let Some(existing) = self.strings.get(s) {
            return Arc::clone(existing);
        }
        let arc: Arc<str> = Arc::from(s);
        self.strings.insert(Arc::clone(&arc));
        arc
    }

    pub fn empty_tags(&mut self) -> Arc<[Arc<str>]> {
        Arc::clone(self.empty_tags.get_or_insert_with(|| Arc::from([] as [Arc<str>; 0])))
    }

    pub fn tags(&mut self, list: &[String]) -> Arc<[Arc<str>]> {
        if list.is_empty() {
            return self.empty_tags();
        }
        let v: Vec<Arc<str>> = list.iter().map(|s| self.str(s)).collect();
        if let Some(existing) = self.tag_lists.get(v.as_slice()) {
            return Arc::clone(existing);
        }
        let arc: Arc<[Arc<str>]> = Arc::from(v);
        self.tag_lists.insert(Arc::clone(&arc));
        arc
    }

    pub fn alarms(&mut self, list: Vec<i64>) -> Arc<[i64]> {
        if list.is_empty() {
            return Arc::clone(self.empty_alarms.get_or_insert_with(|| Arc::from([] as [i64; 0])));
        }
        if let Some(existing) = self.alarms.get(list.as_slice()) {
            return Arc::clone(existing);
        }
        let arc: Arc<[i64]> = Arc::from(list);
        self.alarms.insert(Arc::clone(&arc));
        arc
    }
}

/// Clé de mois civil `y * 12 + (m - 1)`.
#[inline]
pub fn ym_of(d: Date) -> i32 {
    d.y * 12 + (d.m as i32 - 1)
}

/// Intervalle de mois couverts par un événement ponctuel, ou `None` si récurrent / très long.
fn event_months(ev: &Event) -> Option<(i32, i32)> {
    if ev.repeat.is_some() {
        return None;
    }
    let sd = match ev.start {
        When::Date(d) => d,
        When::Local(dt) => dt.date,
        When::Utc(t) => DateTime::from_secs(t).date,
    };
    let ed = match ev.end {
        Some(When::Date(d)) => d,
        Some(When::Local(dt)) => dt.date,
        Some(When::Utc(t)) => DateTime::from_secs(t).date,
        None => {
            let secs = ev.duration().unwrap_or(DAY).max(DAY);
            sd.add_days(secs / DAY + 1)
        }
    };
    let a = ym_of(sd);
    let b = ym_of(ed).max(a);
    // événements de plus de 24 mois → liste dédiée pour éviter d'enfler les buckets
    if b - a > 24 {
        return None;
    }
    Some((a, b))
}

/// Index temporel des événements du dossier : évite de parcourir tous les événements hors fenêtre.
#[derive(Default)]
pub struct TimeIndex {
    /// Événements ponctuels regroupés par mois civil (clé `y * 12 + m - 1`).
    pub buckets: BTreeMap<i32, Vec<Arc<str>>>,
    /// Événements récurrents ou très longs (> 24 mois).
    pub always: Vec<Arc<str>>,
    /// Plus grand décalage de rappel vu parmi les événements (secondes).
    pub max_alarm_off: i64,
}

impl TimeIndex {
    pub fn clear(&mut self) {
        self.buckets.clear();
        self.always.clear();
        self.max_alarm_off = 0;
    }

    pub fn insert(&mut self, ev: &Event) {
        if let Some(a) = &ev.alarm {
            for &off in a.iter() {
                if off > self.max_alarm_off {
                    self.max_alarm_off = off;
                }
            }
        }
        match event_months(ev) {
            Some((a, b)) => {
                for ym in a..=b {
                    self.buckets.entry(ym).or_default().push(Arc::clone(&ev.id));
                }
            }
            None => self.always.push(Arc::clone(&ev.id)),
        }
    }

    pub fn remove(&mut self, ev: &Event) {
        match event_months(ev) {
            Some((a, b)) => {
                for ym in a..=b {
                    if let Some(v) = self.buckets.get_mut(&ym) {
                        if let Some(pos) = v.iter().position(|id| *id == ev.id) {
                            v.swap_remove(pos);
                        }
                        if v.is_empty() {
                            self.buckets.remove(&ym);
                        }
                    }
                }
            }
            None => {
                if let Some(pos) = self.always.iter().position(|id| *id == ev.id) {
                    self.always.swap_remove(pos);
                }
            }
        }
    }

    /// Parcourt les identifiants candidats pour la fenêtre `[from, to)` (avec marge de 1 mois
    /// de chaque côté pour couvrir tous les décalages horaires).
    pub fn candidates<'a>(&'a self, from: Date, to: Date, mut visit: impl FnMut(&'a Arc<str>)) {
        let a = ym_of(from.add_days(-2));
        let b = ym_of(to.add_days(2));
        if a == b {
            if let Some(v) = self.buckets.get(&a) {
                for id in v {
                    visit(id);
                }
            }
        } else {
            let mut seen: HashSet<&'a str> = HashSet::new();
            for (_, v) in self.buckets.range(a..=b) {
                for id in v {
                    if seen.insert(id.as_ref()) {
                        visit(id);
                    }
                }
            }
        }
        for id in &self.always {
            visit(id);
        }
    }
}
