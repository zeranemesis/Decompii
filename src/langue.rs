//! La langue de l'appareil. Le code parle français ; `langues/` traduit, une ligne par texte, dans l'ordre de `fr.txt`.
use std::{collections::HashMap, fmt::Display, sync::RwLock};

const FR: &str = include_str!("../langues/fr.txt");
/// Le code de la langue, sa place dans l'icône d'un jeu 3DS, et ses textes.
const ALL: [(&str, usize, &str); 12] = [
    ("fr", 2, FR),
    ("en", 1, include_str!("../langues/en.txt")),
    ("de", 3, include_str!("../langues/de.txt")),
    ("es", 5, include_str!("../langues/es.txt")),
    ("it", 4, include_str!("../langues/it.txt")),
    ("ja", 0, include_str!("../langues/ja.txt")),
    ("ko", 7, include_str!("../langues/ko.txt")),
    ("nl", 8, include_str!("../langues/nl.txt")),
    ("pt", 9, include_str!("../langues/pt.txt")),
    ("ru", 10, include_str!("../langues/ru.txt")),
    ("zh", 6, include_str!("../langues/zh.txt")),
    ("zh-tw", 11, include_str!("../langues/zh-tw.txt")),
];

static NOW: RwLock<usize> = RwLock::new(0);
static WORDS: RwLock<Option<HashMap<&'static str, &'static str>>> = RwLock::new(None);

/// « fr-CA », « pt_BR.UTF-8 », « zh-Hant-TW » : la langue la plus proche, et l'anglais pour celles qu'on n'a pas.
fn nearest(tag: &str) -> usize {
    let tag = tag.to_lowercase().replace('_', "-");
    let short = tag.split(['-', '.']).next().unwrap_or_default();
    let old_chinese = short == "zh" && ["hant", "-tw", "-hk", "-mo"].iter().any(|t| tag.contains(t));
    let code = if old_chinese { "zh-tw" } else { short };
    ALL.iter().position(|(c, ..)| *c == code).unwrap_or(1)
}

/// Les fichiers tiennent sur une ligne par texte : un saut de ligne s'y écrit « \n ».
fn lines(text: &'static str) -> &'static str {
    if text.contains("\\n") { text.replace("\\n", "\n").leak() } else { text }
}

fn system() -> String {
    if let Some(asked) = std::env::var("DECOMPII_LANGUE").ok().filter(|l| !l.is_empty()) {
        return asked;
    }
    #[cfg(target_os = "android")]
    return crate::android::call("langue", &[]).unwrap_or_default();
    #[cfg(windows)]
    {
        let mut name = [0u16; 85];
        // SAFETY: la langue d'affichage de Windows est écrite dans `name`, dont la taille est donnée.
        let len = unsafe {
            use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
            LCIDToLocaleName(GetUserDefaultUILanguage() as u32, name.as_mut_ptr(), name.len() as i32, 0)
        };
        String::from_utf16_lossy(&name[..(len.max(1) - 1) as usize])
    }
    #[cfg(not(any(target_os = "android", windows)))]
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|l| !l.is_empty())).unwrap_or_default()
}

/// Prend la langue de l'appareil. Vrai si elle a changé.
pub fn follow() -> bool {
    let found = nearest(&system());
    if *NOW.read().unwrap() == found {
        return false;
    }
    *WORDS.write().unwrap() = (found > 0).then(|| FR.lines().map(lines).zip(ALL[found].2.lines().map(lines)).collect());
    *NOW.write().unwrap() = found;
    true
}

pub fn code() -> &'static str {
    ALL[*NOW.read().unwrap()].0
}

/// La place de la langue parmi les titres d'un jeu 3DS.
pub fn title_rank() -> usize {
    ALL[*NOW.read().unwrap()].1
}

pub fn t(french: &'static str) -> &'static str {
    WORDS.read().unwrap().as_ref().and_then(|w| w.get(french).copied()).unwrap_or(french)
}

/// Remplace `{0}`, `{1}`… en une seule passe : un nom d'ami qui contient « {1} » reste tel quel.
pub fn fill(french: &'static str, args: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut rest = t(french);
    while let Some(at) = rest.find('{') {
        out += &rest[..at];
        let (n, after) = rest[at + 1..].split_once('}').unwrap_or_default();
        if let Some(arg) = n.parse::<usize>().ok().and_then(|n| args.get(n)) {
            out += &arg.to_string();
        }
        rest = after;
    }
    out + rest
}

/// Un texte dans la langue de l'appareil, avec ses valeurs : `tr!("{0} est en ligne", nom)`.
#[macro_export]
macro_rules! tr {
    ($fr:literal) => { $crate::langue::t($fr) };
    ($fr:literal, $($arg:expr),+ $(,)?) => { $crate::langue::fill($fr, &[$(&$arg as &dyn std::fmt::Display),+]) };
}

/// Un texte gardé dans une constante ; `t` le traduit quand il s'affiche.
#[macro_export]
macro_rules! later {
    ($fr:literal) => { $fr };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marks(line: &str) -> Vec<&str> {
        let mut found: Vec<_> = line.match_indices('{').filter_map(|(i, _)| line.get(i..i + 3)).collect();
        found.sort();
        found
    }

    #[test]
    fn every_language_has_every_text() {
        let french: Vec<_> = FR.lines().collect();
        for (code, _, words) in &ALL[1..] {
            let lines: Vec<_> = words.lines().collect();
            assert_eq!(lines.len(), french.len(), "{code}");
            for (fr, line) in french.iter().zip(lines) {
                assert!(!line.trim().is_empty(), "{code} : {fr}");
                // Une valeur collée à un mot n'est que la marque française du pluriel.
                let (want, got) = (marks(fr), marks(line));
                assert!(got.iter().all(|m| want.contains(m)), "{code} : {fr} → {line}");
                for m in want {
                    let plural = fr.match_indices(m).all(|(i, _)| fr[..i].ends_with(char::is_alphabetic));
                    assert!(plural || got.contains(&m), "{code} : {fr} → {line}");
                }
            }
        }
    }

    #[test]
    fn every_text_of_the_code_is_listed() {
        let known: std::collections::HashSet<_> = FR.lines().collect();
        let list = |dir: &std::path::Path| std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()).collect::<Vec<_>>();
        let (dirs, mut files): (Vec<_>, Vec<_>) = list(concat!(env!("CARGO_MANIFEST_DIR"), "/src").as_ref()).into_iter().partition(|p| p.is_dir());
        files.extend(dirs.iter().flat_map(|d| list(d)));
        for file in files {
            if file.ends_with("langue.rs") {
                continue;
            }
            let code = std::fs::read_to_string(&file).unwrap();
            for (at, start) in ["tr!(\"", "later!(\""].iter().flat_map(|m| code.match_indices(m)) {
                if code[..at].ends_with("include_s") {
                    continue;
                }
                let rest = &code[at + start.len()..];
                let text = &rest[..rest.find('"').unwrap()];
                assert!(known.contains(text), "{:?} : {text}", file.file_name());
            }
        }
    }

    #[test]
    fn device_languages_are_understood() {
        for (tag, code) in [("fr-CA", "fr"), ("pt_BR.UTF-8", "pt"), ("zh-Hant-HK", "zh-tw"), ("zh-CN", "zh"), ("ja", "ja"), ("pl-PL", "en"), ("", "en")] {
            assert_eq!(ALL[nearest(tag)].0, code, "{tag}");
        }
    }

    #[test]
    fn values_are_never_read_as_marks() {
        assert_eq!(fill("{0} et {1}", &[&"{1}", &2]), "{1} et 2");
    }
}
