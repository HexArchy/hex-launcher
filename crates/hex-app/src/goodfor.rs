//! "Good for" in the library filter: controller, several people at one screen, playing together online, without a network, the player's language. Read from
//! the same cached `appdetails` answers as the genres ([`crate::details`]) or, until a game has one, from [`crate::libfacts`]. What an answer does not say stays
//! unknown and is never taken for a no.

use hex_core::{Lang, Source};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct GoodFor {
    /// Can be played with a controller from start to end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad: Option<bool>,
    /// Several people at one screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sofa: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online: Option<bool>,
    /// Should work without a network (its store may still refuse); `false`: only played over the internet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offline: Option<bool>,
    /// Texts or voices in the language the answer was asked in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<bool>,
}

/// Steam's own marks. Split screen: together, against each other, in general.
const SOFA: [u64; 3] = [24, 37, 39];
/// Online against each other, online together, MMO.
const ONLINE: [u64; 3] = [36, 38, 20];
const MMO: u64 = 20;
const LAN: [u64; 2] = [47, 48];
const ALONE: u64 = 2;
/// "Multi-player" and "Co-op" without saying how: older pages have only these.
const SOMEHOW: [u64; 2] = [1, 9];
const FULL_PAD: u64 = 28;

/// By the marks alone. One screen or a home network may do without the internet and may not, and an MMO that can be played alone is still
/// one: that stays unknown.
fn offline(has: impl Fn(&[u64]) -> bool) -> Option<bool> {
    if has(&[ALONE]) {
        return (!has(&[MMO])).then_some(true);
    }
    ((has(&ONLINE) || has(&SOMEHOW)) && !has(&SOFA) && !has(&LAN)).then_some(false)
}

/// `data` of an `appdetails` answer in `lang` (Steam's name of it).
pub fn read(data: &Value, lang: &str) -> GoodFor {
    let ids: Vec<u64> = data.get("categories").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("id")?.as_u64()).collect();
    let full = data.get("controller_support").and_then(Value::as_str) == Some("full");
    from_ids(&ids, full, data.get("supported_languages").and_then(Value::as_str).and_then(|html| speaks(html, lang)))
}

/// By Steam's numbers of categories; none at all is unknown.
pub(crate) fn from_ids(ids: &[u64], full_pad: bool, lang: Option<bool>) -> GoodFor {
    let has = |of: &[u64]| ids.iter().any(|i| of.contains(i));
    let known = |yes: bool| (!ids.is_empty()).then_some(yes);
    GoodFor {
        pad: if full_pad { Some(true) } else { known(has(&[FULL_PAD])) },
        sofa: known(has(&SOFA)),
        online: known(has(&ONLINE) || has(&SOMEHOW) && !has(&SOFA) && !has(&LAN)),
        offline: offline(has),
        lang,
    }
}

/// What the store or the console says about every game of its own: does it work without a network?
pub fn by_source(app: &AppHandle) -> Vec<(String, bool)> {
    let state = app.state::<crate::state::AppState>();
    let Ok(st) = state.store.lock() else { return Vec::new() };
    let known = |s: Source| match s {
        Source::Riot | Source::Wargaming | Source::Lesta | Source::Hoyoplay => Some(false),
        Source::Emulators => Some(true),
        _ => None,
    };
    st.games().into_iter().filter_map(|g| Some((g.id, known(g.source)?))).collect()
}

/// How a language calls itself. Steam lists the languages in the one it is asked in; another kind of it (Latin America) counts.
fn own_name(lang: &str) -> Option<&'static str> {
    Some(match Lang::ALL.into_iter().find(|l| l.steam() == lang)? {
        Lang::En => "english",
        Lang::Ru => "русский",
        Lang::De => "deutsch",
        Lang::Fr => "français",
        Lang::Es => "español",
        Lang::PtBr => "português",
        Lang::Pl => "polski",
        Lang::Tr => "türkçe",
        Lang::Uk => "українська",
        Lang::ZhCn => "简体中文",
        Lang::Ja => "日本語",
        Lang::Ko => "한국어",
    })
}

/// `английский<strong>*</strong>, русский<br><strong>*</strong>озвучивание доступно на этих языках`: the list ends at the line break.
fn speaks(html: &str, lang: &str) -> Option<bool> {
    let list = html.split("<br").next()?.trim().to_lowercase();
    (!list.is_empty()).then_some(list.contains(own_name(lang)?))
}

/// Per game of the library, from the disk cache only. A game nothing is known about is absent.
#[tauri::command]
pub async fn library_good_for(app: AppHandle, lang: String) -> Result<std::collections::BTreeMap<String, GoodFor>, String> {
    tauri::async_runtime::spawn_blocking(move || crate::details::good_for_by_id(&app, &lang)).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cats(ids: &[u64]) -> Value {
        json!({ "categories": ids.iter().map(|i| json!({ "id": i })).collect::<Vec<_>>() })
    }
    fn of(ids: &[u64]) -> (Option<bool>, Option<bool>, Option<bool>) {
        let g = read(&cats(ids), "english");
        (g.pad, g.sofa, g.online)
    }

    #[test]
    fn marks_of_steam() {
        let (yes, no) = (Some(true), Some(false));
        assert_eq!(of(&[2, 28]), (yes, no, no));
        assert_eq!(of(&[2, 18]), (no, no, no), "partial support needs a keyboard somewhere");
        assert_eq!(of(&[1, 9, 24, 39]), (no, yes, no), "one screen only");
        assert_eq!(of(&[1, 38, 39]), (no, yes, yes));
        assert_eq!((of(&[1]).2, of(&[9]).2, of(&[1, 48]).2), (yes, yes, no));
    }

    #[test]
    fn without_a_network() {
        let of = |ids: &[u64]| read(&cats(ids), "english").offline;
        assert_eq!((of(&[2, 22]), of(&[1, 2, 36, 38])), (Some(true), Some(true)));
        assert_eq!((of(&[1, 36]), of(&[1, 20]), of(&[9]), of(&[1, 49])), (Some(false), Some(false), Some(false), Some(false)));
        assert_eq!((of(&[2, 20]), of(&[1, 36, 37]), of(&[1, 47]), of(&[22, 29]), of(&[])), (None, None, None, None, None), "cannot be told");
    }

    #[test]
    fn what_a_page_does_not_say_is_unknown() {
        assert_eq!(read(&json!({}), "russian"), GoodFor::default());
        assert_eq!(of(&[]), (None, None, None));
        assert_eq!(read(&json!({ "controller_support": "full" }), "x"), GoodFor { pad: Some(true), ..GoodFor::default() });
        assert_eq!(serde_json::to_value(GoodFor { sofa: Some(false), ..GoodFor::default() }).unwrap(), json!({ "sofa": false }));
    }

    /// The lists as Steam writes them in each language, shortened.
    #[test]
    fn my_language_is_found_in_the_list_of_that_language() {
        let end = "<br><strong>*</strong>";
        for (lang, list, foot) in [
            ("english", "English<strong>*</strong>, French", "languages with full audio support"),
            ("russian", "английский<strong>*</strong>, испанский — Испания, русский", "озвучивание доступно на этих языках"),
            ("german", "Englisch<strong>*</strong>, Deutsch", "Sprachen mit voller Audiounterstützung"),
            ("french", "Anglais, Français", "Langues avec support audio complet"),
            ("spanish", "Inglés, Español (Latinoamérica)", "idiomas con localización de audio"),
            ("brazilian", "Inglês, Português (Brasil)", "idiomas com suporte total de áudio"),
            ("polish", "Angielski<strong>*</strong>, Polski", "języki z pełnym udźwiękowieniem"),
            ("turkish", "İngilizce<strong>*</strong>, Türkçe", "seslendirme destekli diller"),
            ("ukrainian", "англійська<strong>*</strong>, українська", "повністю озвучено цими мовами"),
            ("schinese", "英语<strong>*</strong>, 简体中文", "具有完全音频支持的语言"),
            ("japanese", "英語<strong>*</strong>, 日本語", "フル音声対応言語"),
            ("koreana", "영어<strong>*</strong>, 한국어", "음성이 지원되는 언어"),
        ] {
            let ask = |list: &str| read(&json!({ "supported_languages": format!("{list}{end}{foot}") }), lang).lang;
            assert_eq!(ask(list), Some(true), "{lang}");
            assert_eq!(ask(list.split(',').next().unwrap()), Some(lang == "english"), "{lang}: English only");
        }
        assert_eq!(speaks("", "english"), None);
        assert_eq!(speaks("English<br>русский", "russian"), Some(false), "the note below is not the list");
    }
}
