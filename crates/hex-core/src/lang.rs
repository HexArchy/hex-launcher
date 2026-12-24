//! The languages Hex speaks, and the texts of the native side (tray, notifications, message boxes, setup) in the languages that live in
//! files of their own. Only `std`: `hex-setup` takes this file as it is. How to add a language: `docs/languages.md`.

use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    En,
    Ru,
    De,
    Fr,
    Es,
    PtBr,
    Pl,
    Tr,
    Uk,
    ZhCn,
    Ja,
    Ko,
}

impl Lang {
    pub const ALL: [Lang; 12] = [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::PtBr, Lang::Pl, Lang::Tr, Lang::Uk, Lang::ZhCn, Lang::Ja, Lang::Ko];

    /// The value of `settings.language` and `<html lang>`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Es => "es",
            Lang::PtBr => "pt-BR",
            Lang::Pl => "pl",
            Lang::Tr => "tr",
            Lang::Uk => "uk",
            Lang::ZhCn => "zh-CN",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
        }
    }

    /// The two letters of Wikipedia, Epic and others that know no Brazil.
    pub fn short(self) -> &'static str {
        &self.code()[..2]
    }

    /// The name Steam uses in `l=` and `language=`.
    pub fn steam(self) -> &'static str {
        match self {
            Lang::En => "english",
            Lang::Ru => "russian",
            Lang::De => "german",
            Lang::Fr => "french",
            Lang::Es => "spanish",
            Lang::PtBr => "brazilian",
            Lang::Pl => "polish",
            Lang::Tr => "turkish",
            Lang::Uk => "ukrainian",
            Lang::ZhCn => "schinese",
            Lang::Ja => "japanese",
            Lang::Ko => "koreana",
        }
    }

    /// Languages that came after Russian and English. The store shows their players the support of their own language; the English
    /// interface goes on showing the Russian one.
    pub fn is_newer(self) -> bool {
        !matches!(self, Lang::En | Lang::Ru)
    }

    /// `de-AT`, `pt_PT.UTF-8`, `fr:en`, or a Steam name (`german`). Another kind of the same language counts: better than English.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let low = tag.trim().to_ascii_lowercase();
        if let Some(l) = Lang::ALL.into_iter().find(|l| l.steam() == low) {
            return Some(l);
        }
        let first = low.split(|c: char| !c.is_ascii_alphanumeric()).next()?;
        Lang::ALL.into_iter().find(|l| l.short() == first)
    }

    /// A Windows LANGID: the lower ten bits are the language.
    pub fn from_langid(id: u16) -> Option<Lang> {
        Some(match id & 0x3ff {
            0x09 => Lang::En,
            0x19 => Lang::Ru,
            0x07 => Lang::De,
            0x0c => Lang::Fr,
            0x0a => Lang::Es,
            0x16 => Lang::PtBr,
            0x15 => Lang::Pl,
            0x1f => Lang::Tr,
            0x22 => Lang::Uk,
            0x04 => Lang::ZhCn,
            0x11 => Lang::Ja,
            0x12 => Lang::Ko,
            _ => return None,
        })
    }

    /// The setting (`auto` or a code) and the language of the system.
    pub fn choose(setting: &str, system: &str) -> Lang {
        Lang::ALL.into_iter().find(|l| l.code() == setting).or_else(|| Lang::from_tag(system)).unwrap_or_default()
    }
}

/// One file of texts: `key = text` lines, `\n` for a new line, `#` for a comment. Read the first time a text is asked for.
pub struct Words {
    src: &'static str,
    map: OnceLock<HashMap<&'static str, String>>,
}

impl Words {
    pub const fn new(src: &'static str) -> Words {
        Words { src, map: OnceLock::new() }
    }

    pub fn get(&'static self, key: &str) -> Option<&'static str> {
        let map = self.map.get_or_init(|| {
            let line = |l: &'static str| l.split_once(" = ").filter(|(k, _)| !k.starts_with('#')).map(|(k, v)| (k.trim(), v.trim_end().replace("\\n", "\n")));
            self.src.lines().filter_map(line).collect()
        });
        map.get(key).map(String::as_str)
    }
}

/// Puts values into `{name}` places. A value is put in as it is, also when it looks like a place itself.
pub fn fill(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('{') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let hit = rest.find('}').and_then(|end| values.iter().find(|(k, _)| *k == &rest[1..end]).map(|(_, v)| (end, *v)));
        match hit {
            Some((end, v)) => {
                out.push_str(v);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// A table of texts: Russian and English stand here, other languages in `lang/<code>.txt` of the crate (`tools/i18n.mjs` reads both).
/// A text a file does not have yet is shown in English.
#[macro_export]
macro_rules! lang_texts {
    ($($name:ident: $ru:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(non_camel_case_types)]
        pub enum T { $($name),* }
        impl T {
            #[allow(dead_code)]
            pub const ALL: &'static [T] = &[$(T::$name),*];
            pub fn key(self) -> &'static str {
                match self { $(T::$name => stringify!($name)),* }
            }
        }
        pub fn t(lang: Lang, key: T) -> &'static str {
            static DE: Words = Words::new(include_str!("../lang/de.txt"));
            static FR: Words = Words::new(include_str!("../lang/fr.txt"));
            static ES: Words = Words::new(include_str!("../lang/es.txt"));
            static PT_BR: Words = Words::new(include_str!("../lang/pt-BR.txt"));
            static PL: Words = Words::new(include_str!("../lang/pl.txt"));
            static TR: Words = Words::new(include_str!("../lang/tr.txt"));
            static UK: Words = Words::new(include_str!("../lang/uk.txt"));
            static ZH_CN: Words = Words::new(include_str!("../lang/zh-CN.txt"));
            static JA: Words = Words::new(include_str!("../lang/ja.txt"));
            static KO: Words = Words::new(include_str!("../lang/ko.txt"));
            let own = match lang {
                Lang::Ru | Lang::En => None,
                Lang::De => DE.get(key.key()),
                Lang::Fr => FR.get(key.key()),
                Lang::Es => ES.get(key.key()),
                Lang::PtBr => PT_BR.get(key.key()),
                Lang::Pl => PL.get(key.key()),
                Lang::Tr => TR.get(key.key()),
                Lang::Uk => UK.get(key.key()),
                Lang::ZhCn => ZH_CN.get(key.key()),
                Lang::Ja => JA.get(key.key()),
                Lang::Ko => KO.get(key.key()),
            };
            own.unwrap_or(match (key, lang == Lang::Ru) { $((T::$name, true) => $ru, (T::$name, false) => $en),* })
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_setting_and_system() {
        for (tag, want) in [
            ("de-AT", Some(Lang::De)),
            ("pt_PT.UTF-8", Some(Lang::PtBr)),
            ("pt-BR", Some(Lang::PtBr)),
            ("fr:en", Some(Lang::Fr)),
            ("brazilian", Some(Lang::PtBr)),
            ("ES", Some(Lang::Es)),
            ("tr_TR.UTF-8", Some(Lang::Tr)),
            ("uk_UA.UTF-8", Some(Lang::Uk)),
            ("est", None),
            ("zh-Hant-TW", Some(Lang::ZhCn)),
            ("zh_CN.UTF-8", Some(Lang::ZhCn)),
            ("koreana", Some(Lang::Ko)),
            ("ja-JP", Some(Lang::Ja)),
            ("xx-JP", None),
            ("", None),
        ] {
            assert_eq!(Lang::from_tag(tag), want, "{tag}");
        }
        assert_eq!(Lang::from_langid(0x0c07), Some(Lang::De), "German (Austria)");
        assert_eq!(Lang::from_langid(0x0804), Some(Lang::ZhCn));
        assert_eq!(Lang::from_langid(0x0412), Some(Lang::Ko));
        assert_eq!(Lang::from_langid(0x0411), Some(Lang::Ja));
        assert_eq!(Lang::from_langid(0x0436), None);
        assert_eq!(Lang::choose("auto", "fr-CA"), Lang::Fr);
        assert_eq!(Lang::choose("ru", "de"), Lang::Ru);
        assert_eq!(Lang::choose("xx", "eu"), Lang::En);
        for l in Lang::ALL {
            assert_eq!((Lang::from_tag(l.code()), Lang::from_tag(l.steam())), (Some(l), Some(l)));
        }
    }

    #[test]
    fn words_and_places() {
        static W: Words = Words::new("# note = no\na = one\\ntwo\nb.c = x = y\nbroken\n");
        assert_eq!((W.get("a"), W.get("b.c"), W.get("broken"), W.get("# note")), (Some("one\ntwo"), Some("x = y"), None, None));
        assert_eq!(fill("{a} {b} {c} {", &[("a", "{b}"), ("b", "2")]), "{b} 2 {c} {");
    }
}
