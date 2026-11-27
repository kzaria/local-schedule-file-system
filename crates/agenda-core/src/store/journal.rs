//! Journal d'annulation / rétablissement persistant (hors du dossier synchronisé).

use super::io::{atomic_write, check_id, is_conflict_name};
use super::Store;
use crate::json::Json;
use std::fs;

#[derive(Clone, Debug)]
pub struct Change {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Op {
    pub label: String,
    pub changes: Vec<Change>,
}

impl Op {
    pub fn new(label: &str) -> Op {
        Op { label: label.into(), changes: vec![] }
    }
}

impl Store {
    pub fn commit(&mut self, op: Op) {
        if !op.changes.is_empty() {
            self.load_journal();
            self.undo.push(op);
            if self.undo.len() > 100 {
                self.undo.remove(0);
            }
            self.redo.clear();
            self.save_journal();
        }
    }

    pub fn load_journal(&mut self) {
        let Some(p) = &self.journal else { return };
        let Ok(text) = fs::read_to_string(p) else { return };
        let Ok(j) = Json::parse(&text) else { return };
        if j.get("root").as_str() != Some(&*self.root.to_string_lossy()) {
            return;
        }
        let ops = |k: &str| -> Vec<Op> {
            j.get(k)
                .as_arr()
                .iter()
                .map(|o| Op {
                    label: o.get("label").str_or("").to_string(),
                    changes: o
                        .get("changes")
                        .as_arr()
                        .iter()
                        .map(|c| Change {
                            path: c.get("path").str_or("").to_string(),
                            before: c.get("before").as_str().map(str::to_string),
                            after: c.get("after").as_str().map(str::to_string),
                        })
                        .collect(),
                })
                .filter(|o: &Op| o.changes.iter().all(|c| check_id(&c.path).is_ok() || is_conflict_name(&c.path)))
                .collect()
        };
        self.undo = ops("undo");
        self.redo = ops("redo");
    }

    fn save_journal(&self) {
        let Some(p) = &self.journal else { return };
        let ser = |v: &[Op]| -> Json {
            // on ne journalise pas les très grosses opérations (import massif)
            let keep = v.iter().filter(|o| {
                o.changes
                    .iter()
                    .map(|c| c.before.as_ref().map_or(0, |b| b.len()) + c.after.as_ref().map_or(0, |a| a.len()))
                    .sum::<usize>()
                    < 4 << 20
            });
            Json::Arr(
                keep.map(|o| {
                    Json::obj().set("label", o.label.as_str()).set(
                        "changes",
                        Json::Arr(
                            o.changes
                                .iter()
                                .map(|c| {
                                    Json::obj()
                                        .set("path", c.path.as_str())
                                        .set("before", c.before.clone())
                                        .set("after", c.after.clone())
                                })
                                .collect(),
                        ),
                    )
                })
                .collect(),
            )
        };
        let j = Json::obj()
            .set("root", self.root.to_string_lossy().to_string())
            .set("undo", ser(&self.undo))
            .set("redo", ser(&self.redo));
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        let _ = atomic_write(p, j.to_compact().as_bytes());
    }

    fn replay(&mut self, op: Op) -> Result<Op, (Op, String)> {
        for c in &op.changes {
            if self.read_disk(&c.path) != c.after {
                let m =
                    format!("« {} » a été modifié depuis : annulation impossible sans écraser ce changement", c.path);
                return Err((op, m));
            }
        }
        let mut inverse = Op::new(&op.label);
        for c in op.changes.iter().rev() {
            let r = match &c.before {
                Some(b) => self.write(&c.path, b, &mut inverse),
                None => self.trash(&c.path, &mut inverse),
            };
            if let Err(e) = r {
                return Err((op, e));
            }
        }
        inverse.changes.reverse();
        Ok(inverse)
    }

    pub fn undo(&mut self) -> Result<String, String> {
        self.load_journal();
        let op = self.undo.pop().ok_or("rien à annuler")?;
        let r = match self.replay(op) {
            Ok(inv) => {
                let l = inv.label.clone();
                self.redo.push(inv);
                Ok(l)
            }
            Err((op, m)) => {
                self.undo.push(op);
                Err(m)
            }
        };
        self.save_journal();
        r
    }

    pub fn redo(&mut self) -> Result<String, String> {
        self.load_journal();
        let op = self.redo.pop().ok_or("rien à rétablir")?;
        let r = match self.replay(op) {
            Ok(inv) => {
                let l = inv.label.clone();
                self.undo.push(inv);
                Ok(l)
            }
            Err((op, m)) => {
                self.redo.push(op);
                Err(m)
            }
        };
        self.save_journal();
        r
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|o| o.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|o| o.label.as_str())
    }
}
