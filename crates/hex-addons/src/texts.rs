//! The add-on check for texts: what is missing in which language. Everything here is a warning: Hex shows a missing text in English, and an
//! add-on in one language is a good add-on. The languages of Hex itself are in `ui/js/langs.js` (a test compares the two).

use crate::lint::{near, Level, Report};
use crate::manifest::MANIFEST_FILE;
use crate::package::Package;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const LANGS: [&str; 12] = ["en", "ru", "de", "fr", "es", "pt-BR", "pl", "tr", "uk", "zh-CN", "ja", "ko"];
pub(crate) const MAX_KEYS: usize = 300;
pub(crate) const MAX_TEXT: usize = 400;
/// Fields of the manifest that a person reads.
const SHOWN: [&str; 6] = ["name", "title", "label", "description", "whatsNew", "suffix"];

/// The entry for `lang`: exactly it, or the same language without or with another region (`pt` for `pt-BR`).
pub(crate) fn in_lang<'a, V>(all: impl IntoIterator<Item = (&'a String, V)> + Clone, lang: &str) -> Option<V> {
    let base = |s: &str| s.split('-').next().unwrap_or("").to_ascii_lowercase();
    all.clone().into_iter().find(|(l, _)| *l == lang).or_else(|| all.into_iter().find(|(l, _)| base(l) == base(lang))).map(|(_, v)| v)
}

fn some(list: &[&str]) -> String {
    let more = if list.len() > 5 { format!(" and {} more", list.len() - 5) } else { String::new() };
    list[..list.len().min(5)].join(", ") + &more
}

/// The names in `{braces}`.
fn places(text: &str) -> BTreeSet<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|x| x.split_once('}'))
        .map(|x| x.0)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
        .collect()
}

/// Every text of the manifest that is written per language, with its place.
fn maps(v: &Value, at: &str, out: &mut Vec<(String, BTreeSet<String>)>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                let here = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                match x.as_object().filter(|_| SHOWN.contains(&k.as_str())) {
                    Some(m) => out.push((here, m.keys().cloned().collect())),
                    None => maps(x, &here, out),
                }
            }
        }
        Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| maps(x, &format!("{at}[{i}]"), out)),
        _ => {}
    }
}

/// The keys the script asks for by name: `hex.i18n.t('key')`, or `t('key')` where the script gave it that short name.
fn asked(code: &str) -> BTreeSet<&str> {
    let short = code.contains("t = hex.i18n.t") || code.contains("{ t } = hex.i18n");
    let mut out = BTreeSet::new();
    for (i, _) in code.match_indices("t(") {
        let before = &code[..i];
        let own = before.ends_with("i18n.");
        if !own && !(short && !before.ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.'))) {
            continue;
        }
        let rest = code[i + 2..].trim_start();
        let Some(q) = rest.chars().next().filter(|q| matches!(q, '\'' | '"' | '`')) else { continue };
        // only a whole literal: `t('state.' + x)` says nothing about the key
        if let Some((key, after)) = rest[1..].split_once(q) {
            if !key.contains("${") && !key.contains('\\') && after.trim_start().starts_with([',', ')']) {
                out.insert(key);
            }
        }
    }
    out
}

pub(crate) fn check(p: &Package, code: Option<&str>, r: &mut Report) {
    let mut files: BTreeMap<&String, (&String, BTreeMap<String, String>)> = BTreeMap::new();
    for (lang, path) in &p.manifest.contributes.locales {
        let Some((_, bytes)) = p.files.iter().find(|(f, _)| f == path) else { continue };
        let raw: BTreeMap<String, Value> = serde_json::from_slice(bytes).unwrap_or_default();
        let lost: Vec<&str> = raw.iter().filter(|(_, v)| !v.is_string()).map(|(k, _)| k.as_str()).collect();
        if !lost.is_empty() {
            r.add(
                Level::Warning,
                path,
                None,
                format!("not a text: {}", some(&lost)),
                Some("Every value is text in double quotes; there are no groups.".into()),
            );
        }
        let texts: BTreeMap<String, String> = raw.into_iter().filter_map(|(k, v)| Some((k, v.as_str()?.to_string()))).collect();
        if texts.len() > MAX_KEYS {
            r.add(Level::Warning, path, None, format!("{} texts: Hex reads the first {MAX_KEYS} in the order of the alphabet", texts.len()), None);
        }
        let long: Vec<&str> = texts.iter().filter(|(_, t)| t.chars().count() > MAX_TEXT).map(|(k, _)| k.as_str()).collect();
        if !long.is_empty() {
            r.add(Level::Warning, path, None, format!("cut at {MAX_TEXT} characters: {}", some(&long)), None);
        }
        files.insert(lang, (path, texts));
    }
    let every: BTreeSet<&str> = files.values().flat_map(|f| f.1.keys().map(String::as_str)).collect();
    let en = in_lang(files.iter().map(|(l, f)| (*l, f)), "en");

    // the languages: known to Hex, and English for everybody else
    let mut shown = Vec::new();
    let whole: Value = p.files.iter().find(|(f, _)| f == MANIFEST_FILE).and_then(|(_, b)| serde_json::from_slice(b).ok()).unwrap_or_default();
    maps(&whole, "", &mut shown);
    let used: BTreeSet<String> = shown.iter().flat_map(|(_, l)| l.iter().cloned()).chain(files.keys().map(|l| (*l).clone())).collect();
    for l in &used {
        if in_lang(LANGS.map(String::from).iter().map(|x| (x, ())), l).is_none() {
            let hint = near(l, LANGS).filter(|_| l.len() == 2).map_or_else(String::new, |h| h + " ");
            r.add(Level::Warning, MANIFEST_FILE, None, format!("Hex does not speak \"{l}\""), Some(format!("{hint}It speaks {}.", LANGS.join(", "))));
        }
    }
    let one = |l: &str| BTreeMap::from([(l.to_string(), ())]);
    if !files.is_empty() && en.is_none() {
        let hint = "Whoever has another language than yours sees English, and without it any language there is.";
        r.add(Level::Warning, MANIFEST_FILE, Some("contributes.locales"), "there is no English", Some(hint.into()));
    }
    for l in &used {
        let gaps: Vec<&str> = shown.iter().filter(|(_, m)| in_lang(m.iter().map(|x| (x, ())), l).is_none()).map(|(at, _)| at.as_str()).collect();
        if !gaps.is_empty() {
            r.add(
                Level::Warning,
                MANIFEST_FILE,
                None,
                format!("no \"{l}\" in {}", some(&gaps)),
                Some("Hex shows English there, or else another language.".into()),
            );
        }
        if !files.is_empty() && !files.keys().any(|f| in_lang(one(f).iter().map(|(k, v)| (k, *v)), l).is_some()) {
            r.add(Level::Warning, MANIFEST_FILE, Some("contributes.locales"), format!("the manifest speaks \"{l}\", the script has no texts in it"), None);
        }
    }

    // the texts
    for (path, texts) in files.values() {
        let gone: Vec<&str> = every.iter().filter(|k| !texts.contains_key(**k)).copied().collect();
        if !gone.is_empty() {
            let hint = "Hex shows English there, or else another language.";
            r.add(Level::Warning, path, None, format!("missing: {}", some(&gone)), Some(hint.into()));
        }
        let Some((en_path, en)) = en.filter(|e| e.0 != *path) else { continue };
        for (k, t) in texts {
            let Some(e) = en.get(k) else { continue };
            let (a, b) = (places(t), places(e));
            if a != b {
                let odd: Vec<String> = a.symmetric_difference(&b).map(|n| format!("{{{n}}}")).collect();
                let say = format!("{} is in only one of {path} and {en_path}", odd.join(", "));
                r.add(Level::Warning, path, Some(k), say, Some("Both need the same names in braces.".into()));
            }
        }
    }
    let (Some(code), Some(entry)) = (code, &p.manifest.entry) else { return };
    for k in asked(code).into_iter().filter(|k| !every.contains(k)) {
        let hint =
            near(k, every.iter().copied()).unwrap_or_else(|| "The user would see the key itself. Add it to the files in \"contributes.locales\".".into());
        r.add(Level::Warning, entry, None, format!("no language file has the text \"{k}\""), Some(hint));
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::check_folder;

    fn say(tag: &str, manifest: &str, files: &[(&str, &str)]) -> String {
        let dir = std::env::temp_dir().join(format!("hexaddon-texts-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let head = r#"{ "id": "dev.t.x", "version": "1.0.0", "apiVersion": 2, "author": "a", "entry": "main.js", "permissions": ["commands"], "#;
        std::fs::write(dir.join("hexaddon.json"), format!("{head}{manifest}}}")).unwrap();
        for (n, t) in files {
            std::fs::write(dir.join(n), t).unwrap();
        }
        let r = check_folder(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        r.problems.iter().map(|p| format!("{:?} {} {:?} {} {:?}\n", p.level, p.file, p.field, p.message, p.hint)).collect()
    }

    const TWO: &str = r#""name": { "en": "X", "de": "X" }, "contributes": { "commands": [{ "id": "a", "title": { "en": "A", "de": "A" } }], "locales": { "en": "en.json", "de": "de.json" } }"#;

    #[test]
    fn whole_translations_pass_without_a_word() {
        let js = "const t = hex.i18n.t; hex.on('command.run', async () => ({ toast: await t('hi', { n: 1 }) + await t('a.' + x) + format('no') }));";
        assert_eq!(say("good", TWO, &[("main.js", js), ("en.json", r#"{ "hi": "Hi {n}" }"#), ("de.json", r#"{ "hi": "Hallo {n}" }"#)]), "");
    }

    #[test]
    fn gaps_are_named() {
        let js = "hex.on('command.run', async () => ({ toast: await hex.i18n.t('helo') }));";
        let t = say(
            "gaps",
            TWO,
            &[("main.js", js), ("en.json", r#"{ "hello": "Hi {name}", "bye": "Bye" }"#), ("de.json", r#"{ "hello": "Hallo {nme}", "n": 5 }"#)],
        );
        for needle in ["missing: bye", "{name}, {nme}", "not a text: n", "no language file has the text \"helo\"", "Did you mean \\\"hello\\\""] {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
        let odd = r#""name": { "ru": "X" }, "contributes": { "commands": [{ "id": "a", "title": { "ru": "A", "ge": "A", "pt": "A" } }], "locales": { "ru": "ru.json" } }"#;
        let t = say("odd", odd, &[("main.js", "hex.on('command.run', () => null);"), ("ru.json", "{}")]);
        for needle in ["Hex does not speak \"ge\"", "there is no English", "no \"pt\" in name", "the manifest speaks \"pt\""] {
            assert!(t.contains(needle), "{needle} in\n{t}");
        }
        assert!(!t.contains("speak \"pt\"\""), "pt is taken for pt-BR\n{t}");
    }

    #[test]
    fn a_broken_file_names_its_line() {
        let t = say("broken", TWO, &[("main.js", "hex.on('command.run', () => null);"), ("en.json", "{\n \"a\": \"b\",\n}"), ("de.json", "{}")]);
        assert!(t.contains("Error en.json") && t.contains("line 3"), "{t}");
        let t = say("gone", TWO, &[("main.js", "hex.on('command.run', () => null);"), ("en.json", "{}")]);
        assert!(t.contains("Error de.json") && t.contains("the file is missing"), "{t}");
    }

    #[test]
    fn the_languages_are_those_of_hex() {
        let js = include_str!("../../hex-app/ui/js/langs.js");
        let mut ids: Vec<&str> = js.split("{ id: '").skip(1).map(|x| x.split('\'').next().unwrap()).collect();
        let mut own = super::LANGS.to_vec();
        ids.sort_unstable();
        own.sort_unstable();
        assert_eq!(ids, own);
    }
}
