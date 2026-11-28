//! Recherche insensible à la casse et aux accents.

/// Plie `s` en minuscules sans accents dans `out` (sans réallocation si `out` a déjà de la capacité).
pub fn fold_into(s: &str, out: &mut String) {
    out.clear();
    if s.is_ascii() {
        out.reserve(s.len());
        for &b in s.as_bytes() {
            out.push(b.to_ascii_lowercase() as char);
        }
        return;
    }
    out.reserve(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        let r: &str = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'ā' | 'ă' | 'ą' | 'Ā' | 'Ă'
            | 'Ą' => "a",
            'æ' | 'Æ' => "ae",
            'ç' | 'Ç' | 'ć' | 'č' | 'Ć' | 'Č' | 'ĉ' | 'ċ' => "c",
            'ď' | 'đ' | 'Ď' | 'Đ' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' | 'ē' | 'ė' | 'ę' | 'ě' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => {
                "e"
            }
            'ğ' | 'Ğ' | 'ģ' => "g",
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' | 'ī' | 'į' | 'ı' | 'İ' => "i",
            'ł' | 'Ł' | 'ľ' | 'ĺ' => "l",
            'ñ' | 'Ñ' | 'ń' | 'ň' | 'Ń' | 'Ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'ō' | 'ő' | 'Ō' | 'Ő' => {
                "o"
            }
            'œ' | 'Œ' => "oe",
            'ř' | 'Ř' | 'ŕ' => "r",
            'ś' | 'š' | 'ş' | 'Ś' | 'Š' | 'Ş' | 'ș' | 'Ș' => "s",
            'ß' => "ss",
            'ť' | 'ţ' | 'Ť' | 'ț' | 'Ț' => "t",
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' | 'ū' | 'ů' | 'ű' | 'ų' | 'Ū' | 'Ů' => "u",
            'ý' | 'ÿ' | 'Ý' | 'Ÿ' => "y",
            'ž' | 'ź' | 'ż' | 'Ž' | 'Ź' | 'Ż' => "z",
            '’' | '‘' | 'ʼ' => "'",
            '«' | '»' | '“' | '”' => "\"",
            '–' | '—' => "-",
            '\u{a0}' | '\u{202f}' => " ",
            _ => {
                for l in c.to_lowercase() {
                    out.push(l);
                }
                continue;
            }
        };
        out.push_str(r);
    }
}

/// Minuscules sans accents : « Été à l'Œuvre » → « ete a l'oeuvre ».
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    fold_into(s, &mut out);
    out
}

/// Requête découpée en termes ; tous doivent apparaître.
pub struct Query {
    /// (terme, " terme") précalculés une seule fois.
    terms: Vec<(String, String)>,
}

/// Distance de Damerau-Levenshtein ≤ 1 (insertion, suppression, substitution ou transposition adjacente).
fn damerau_le_1(a: &[u8], b: &[u8]) -> bool {
    let (la, lb) = (a.len(), b.len());
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let mut i = 0;
    while i < la && i < lb && a[i] == b[i] {
        i += 1;
    }
    if i == la && i == lb {
        return true;
    }
    if la == lb {
        // substitution ou transposition adjacente
        if a[i + 1..] == b[i + 1..] {
            return true;
        }
        return i + 1 < la && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..];
    }
    if la + 1 == lb {
        return a[i..] == b[i + 1..];
    }
    a[i + 1..] == b[i..]
}

fn fuzzy_contains(haystack: &str, term: &str) -> bool {
    let tb = term.as_bytes();
    if tb.len() < 4 || !tb.is_ascii() {
        return false;
    }
    for word in haystack.split(|c: char| !c.is_alphanumeric()) {
        if word.len().abs_diff(tb.len()) <= 1 && word.is_ascii() && damerau_le_1(word.as_bytes(), tb) {
            return true;
        }
    }
    false
}

impl Query {
    pub fn new(q: &str) -> Query {
        Query {
            terms: fold(q)
                .split_whitespace()
                .map(|t| t.trim_start_matches('#'))
                .filter(|t| !t.is_empty())
                .map(|t| (t.to_string(), format!(" {t}")))
                .collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Score > 0 si tous les termes sont présents ; bonus si dans le titre.
    pub fn score(&self, title: &str, rest: &str) -> u32 {
        let mut buf = String::new();
        self.score_with_buf(title, &[rest], &mut buf)
    }

    /// Évalue une requête sur un titre et plusieurs champs annexes en réutilisant `buf`
    /// (zéro allocation sur le tas dans la boucle chaude de recherche).
    pub fn score_with_buf(&self, title: &str, extra: &[&str], buf: &mut String) -> u32 {
        self.score_with_buf_fuzzy(title, extra, buf, false)
    }

    /// Variante tolérante aux fautes d'une lettre (Damerau-Levenshtein ≤ 1 sur les mots ≥ 4 lettres).
    /// Les correspondances exactes obtiennent toujours un score strictement supérieur aux floues.
    pub fn score_with_buf_fuzzy(&self, title: &str, extra: &[&str], buf: &mut String, fuzzy: bool) -> u32 {
        if self.terms.is_empty() {
            return 1;
        }
        fold_into(title, buf);
        // jusqu'à 64 termes suivis par masque de bits (au-delà : fallback simple)
        let mut score = 0u32;
        let mut missing_mask = 0u64;
        let mut missing_extra: Vec<usize> = Vec::new();
        for (i, (term, spaced)) in self.terms.iter().enumerate() {
            if buf.contains(term.as_str()) {
                score += if buf.starts_with(term.as_str()) || buf.contains(spaced.as_str()) { 8 } else { 6 };
            } else if fuzzy && fuzzy_contains(buf, term) {
                score += 2;
            } else if i < 64 {
                missing_mask |= 1u64 << i;
            } else {
                missing_extra.push(i);
            }
        }
        if missing_mask == 0 && missing_extra.is_empty() {
            return score;
        }
        for &field in extra {
            if field.is_empty() {
                continue;
            }
            fold_into(field, buf);
            if missing_mask != 0 {
                let mut m = missing_mask;
                while m != 0 {
                    let i = m.trailing_zeros() as usize;
                    m &= m - 1;
                    let term = self.terms[i].0.as_str();
                    if buf.contains(term) {
                        score += 2;
                        missing_mask &= !(1u64 << i);
                    } else if fuzzy && fuzzy_contains(buf, term) {
                        score += 1;
                        missing_mask &= !(1u64 << i);
                    }
                }
            }
            if !missing_extra.is_empty() {
                missing_extra.retain(|&i| {
                    let term = self.terms[i].0.as_str();
                    if buf.contains(term) {
                        score += 2;
                        false
                    } else if fuzzy && fuzzy_contains(buf, term) {
                        score += 1;
                        false
                    } else {
                        true
                    }
                });
            }
            if missing_mask == 0 && missing_extra.is_empty() {
                return score;
            }
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repli() {
        assert_eq!(fold("Été à l’Œuvre ÇA"), "ete a l'oeuvre ca");
        let q = Query::new("reunion ÉQUIPE");
        assert!(q.score("Réunion d'équipe", "") > 0);
        assert_eq!(q.score("Réunion", "rien"), 0);
        assert!(q.score("Point", "réunion équipe") > 0);
        assert!(Query::new("  ").is_empty());
        let mut buf = String::new();
        assert!(q.score_with_buf("Réunion", &["salle", "équipe projet"], &mut buf) > 0);
        assert_eq!(q.score_with_buf("Réunion", &["salle", "autre"], &mut buf), 0);

        // tolérance 1 faute (transposition / substitution / oubli) sur mots ≥ 4 lettres
        let typo = Query::new("matsh");
        assert_eq!(typo.score_with_buf("Maths spé", &[], &mut buf), 0);
        assert!(typo.score_with_buf_fuzzy("Maths spé", &[], &mut buf, true) > 0);
        // exact bat toujours flou
        let exact = Query::new("maths");
        assert!(
            exact.score_with_buf_fuzzy("Maths spé", &[], &mut buf, true)
                > typo.score_with_buf_fuzzy("Maths spé", &[], &mut buf, true)
        );
        // mot trop court ou trop différent : pas de faux positif
        assert_eq!(Query::new("rien").score_with_buf_fuzzy("Réunion", &[], &mut buf, true), 0);
    }
}
