//! Opérations bas niveau sur le système de fichiers : hachage, écriture atomique,
//! parcours de dossiers et vérification des identifiants.

use std::fs;
use std::io::Write;
use std::path::Path;

pub fn hash(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h ^= x as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

pub fn rev_hash(s: &str) -> u64 {
    hash(s.as_bytes())
}

pub fn fmt_rev(h: u64) -> String {
    format!("{h:016x}")
}

pub fn rev_of(s: &str) -> String {
    fmt_rev(rev_hash(s))
}

pub fn is_conflict_name(name: &str) -> bool {
    name.contains(".sync-conflict-") || name.contains(".agenda-conflict-")
}

pub fn skip_name(name: &str) -> bool {
    name.starts_with('.') || name.starts_with('~') || name.ends_with(".tmp") || name.ends_with('~')
}

/// Fichier d'origine d'un fichier de conflit.
pub fn conflict_original(rel: &str) -> Option<String> {
    let (dir, name) = rel.rsplit_once('/').map(|(d, n)| (format!("{d}/"), n)).unwrap_or((String::new(), rel));
    let i = name.find(".sync-conflict-").or_else(|| name.find(".agenda-conflict-"))?;
    let ext = name.rsplit_once('.').map(|(_, e)| e).unwrap_or("md");
    Some(format!("{dir}{}.{ext}", &name[..i]))
}

/// Écriture atomique : `.syncthing.<nom>.tmp` (ignoré par Syncthing), fsync, renommage.
pub fn atomic_write(path: &Path, content: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("chemin sans dossier parent")?;
    fs::create_dir_all(dir).map_err(|e| format!("création de {} : {e}", dir.display()))?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("nom de fichier invalide")?;
    let tmp = dir.join(format!(".syncthing.{name}.{}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(content)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        // rend le renommage durable
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map_err(|e| format!("écriture de {} : {e}", path.display()))
}

pub fn walk(root: &Path, rel: &str, out: &mut Vec<String>, conflicts: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(root.join(rel)) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if skip_name(&name) {
            continue;
        }
        let r = format!("{rel}/{name}");
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(root, &r, out, conflicts);
        } else if name.ends_with(".md") {
            if is_conflict_name(&name) {
                conflicts.push(r);
            } else {
                out.push(r);
            }
        }
    }
}

/// Parcours récursif des sous-dossiers non cachés (chemins relatifs depuis `root`).
pub fn walk_dirs(root: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(root.join(rel)) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if skip_name(&name) {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            let r = format!("{rel}/{name}");
            out.push(r.clone());
            walk_dirs(root, &r, out);
        }
    }
}

/// Vérifie et normalise un sous-dossier logique (`cours/maths` ou `tasks/cours/maths` → `cours/maths`).
pub fn sanitize_folder(kind: &str, raw: &str) -> Result<String, String> {
    let mut t = raw.trim().trim_matches('/');
    let prefix = if kind == "event" { "events" } else { "tasks" };
    if t == prefix {
        return Ok(String::new());
    }
    if let Some(rest) = t.strip_prefix(&format!("{prefix}/")) {
        t = rest.trim_matches('/');
    }
    if t.is_empty() {
        return Ok(String::new());
    }
    let mut parts = Vec::new();
    for seg in t.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || skip_name(seg) || seg.contains(['\\', '\0', ':', '\n', '\r'])
        {
            return Err(format!("dossier invalide : {raw}"));
        }
        parts.push(seg);
    }
    Ok(parts.join("/"))
}

/// Vérifie qu'une URL ou référence ne contient pas de schéma exécutable dangereux ni de caractère de contrôle.
pub fn validate_uri(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    if s.chars().any(|c| c.is_control()) {
        return Err("URL ou lien invalide (caractère de contrôle)".into());
    }
    let low = s.to_ascii_lowercase();
    if low.starts_with("javascript:") || low.starts_with("vbscript:") || low.starts_with("data:") {
        return Err(format!("schéma d'URL refusé : {s}"));
    }
    Ok(s.to_string())
}

/// Vérifie qu'un identifiant désigne bien un fichier de l'agenda (pas d'évasion du dossier).
pub fn check_id(id: &str) -> Result<(), String> {
    let ok = (id.starts_with("events/") || id.starts_with("tasks/") || id.starts_with("calendars/"))
        && id.ends_with(".md")
        && !id.split('/').any(|c| c.is_empty() || c == ".." || c == "." || c.starts_with('.'))
        && !id.contains('\\')
        && !id.contains('\0');
    if ok {
        Ok(())
    } else {
        Err(format!("identifiant invalide : {id}"))
    }
}
