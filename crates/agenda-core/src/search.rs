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
                score += if buf.starts_with(term.as_str()) || buf.contains(spaced.as_str()) { 4 } else { 3 };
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
                    if buf.contains(self.terms[i].0.as_str()) {
                        score += 1;
                        missing_mask &= !(1u64 << i);
                    }
                }
            }
            if !missing_extra.is_empty() {
                missing_extra.retain(|&i| {
                    if buf.contains(self.terms[i].0.as_str()) {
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
    }
}
