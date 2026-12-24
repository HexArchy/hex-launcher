//! The public achievements page of a game on steamcommunity.com (no login, no key).
//!
//! Since December 2026 it is `/achievements/<appid>` and carries its data as JSON in a script (`valve-ssr-data`); before that it was
//! `/stats/<appid>/achievements/` with one HTML block per achievement. Both are read, and a page that is neither is "unknown", never
//! "no achievements". Everything on it is untrusted: redirects stay on steamcommunity.com, sizes and counts are capped, and a picture is
//! only ever an address that [`icon_url`] builds.

use crate::http::{Http, Resp};
use crate::trophies::{clean, icon_url, lang_ok, SchemaLook, MAX_ITEMS};
use serde_json::Value;
use std::collections::HashMap;

/// The largest page seen has 0.3 MB.
const MAX_PAGE: usize = 6 << 20;
const MAX_HOPS: usize = 3;
const HOST: &str = "steamcommunity.com";

/// What a page says about the game's achievements.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    /// By api name (the new page): names, both pictures, and which ones are hidden.
    pub looks: HashMap<String, SchemaLook>,
    /// Pictures by lower-cased name (the old page).
    pub icons: HashMap<String, String>,
}

/// Where a redirect of `from` leads, if that is another page of Steam's community over HTTPS.
pub(crate) fn hop(from: &str, r: &Resp) -> Option<String> {
    if !matches!(r.status, 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let to = url::Url::parse(from).ok()?.join(r.location.as_deref().filter(|l| !l.is_empty())?).ok()?;
    let ours = to.scheme() == "https" && to.host_str() == Some(HOST) && to.port().is_none() && to.username().is_empty() && to.password().is_none();
    // a private or missing page sends to the sign-in: nothing to read there
    (ours && !to.path().starts_with("/login")).then(|| to.to_string())
}

/// The page at `url`, following redirects within steamcommunity.com by hand. The language is put back when one drops it.
fn read(http: &dyn Http, url: String, lang: &str) -> Option<String> {
    let mut url = url;
    for _ in 0..=MAX_HOPS {
        let r = http.get(&url, &[]).ok()?;
        if r.status == 200 {
            return (r.body.len() <= MAX_PAGE).then_some(r.body);
        }
        let mut to = url::Url::parse(&hop(&url, &r)?).ok()?;
        if !to.query_pairs().any(|(k, _)| k == "l") {
            to.query_pairs_mut().append_pair("l", lang);
        }
        url = to.to_string();
    }
    None
}

/// `None`: Steam gave no page Hex can read; ask again another time.
pub fn fetch(http: &dyn Http, appid: u32, lang: &str) -> Option<Page> {
    let lang = lang_ok(lang);
    let at = |path: String| read(http, format!("https://{HOST}{path}?l={lang}"), lang).and_then(|b| parse(&b, appid));
    at(format!("/achievements/{appid}")).or_else(|| at(format!("/stats/{appid}/achievements/")))
}

pub fn parse(html: &str, appid: u32) -> Option<Page> {
    parse_data(html, appid).or_else(|| {
        let icons = parse_rows(html);
        (!icons.is_empty()).then(|| Page { icons, ..Default::default() })
    })
}

/// The JSON of the new page: `renderContext.queryData` is JSON in a string, with one query `["achievements", <appid>, "schema..."]`.
fn parse_data(html: &str, appid: u32) -> Option<Page> {
    let script = html.split_once("id=\"valve-ssr-data\"")?.1.split_once('>')?.1.split_once("</script")?.0;
    let outer: Value = serde_json::from_str(script).ok()?;
    let data = &outer["renderContext"]["queryData"];
    let inner: Value = match data {
        Value::String(s) => serde_json::from_str(s).ok()?,
        other => other.clone(),
    };
    // a query of its own for the shares of players has the same first two words
    let groups = inner["queries"].as_array()?.iter().find_map(|q| {
        let key = q["queryKey"].as_array()?;
        let ours = key.first()?.as_str() == Some("achievements") && key.get(1)?.as_u64() == Some(u64::from(appid));
        q["state"]["data"]["groups"].as_array().filter(|_| ours)
    })?;
    let mut looks = HashMap::new();
    let all = groups.iter().filter(|g| g["developeronly"] != true).filter_map(|g| g["achievements"].as_array()).flatten();
    for a in all.take(MAX_ITEMS) {
        let Some(id) = a["api_name"].as_str().filter(|n| !n.is_empty() && n.len() <= 300) else { continue };
        let text = |k: &str, max| clean(a[k].as_str().unwrap_or(""), max);
        // only the file name is given; the folder is the game's
        let icon = |k: &str| icon_url(&format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/{appid}/{}", a[k].as_str()?));
        looks.insert(
            id.to_string(),
            SchemaLook {
                name: text("name", 120),
                desc: text("description", 400),
                icon: icon("icon_achieved"),
                icon_locked: icon("icon_unachieved"),
                // not said: treated as a secret, a name shown too early cannot be taken back
                hidden: a["hidden"].as_bool().unwrap_or(true),
            },
        );
    }
    Some(Page { looks, ..Default::default() })
}

pub(crate) fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&#39;", "'").replace("&#039;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// The old page, `<div class="achieveRow">` blocks: the first `<img src>` is the picture, the `<h3>` the name.
pub fn parse_rows(html: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for block in html.split("class=\"achieveRow").skip(1).take(MAX_ITEMS) {
        let Some(src) = block.split_once("<img").and_then(|(_, r)| r.split_once("src=\"")).and_then(|(_, r)| r.split_once('"')).map(|x| x.0) else { continue };
        let Some(name) =
            block.split_once("<h3").and_then(|(_, r)| r.split_once('>')).and_then(|(_, r)| r.split_once("</h3>")).map(|x| clean(&unescape(x.0), 120))
        else {
            continue;
        };
        if let (false, Some(u)) = (name.is_empty(), icon_url(&unescape(src))) {
            out.entry(name.to_lowercase()).or_insert(u);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::mock::MockHttp;

    /// Shortened from the answer of 24 December 2026: two achievements, one of them hidden, and the queries around them.
    const NEW: &str = include_str!("../tests/fixtures/steam_achievements_page.html");

    #[test]
    fn the_new_page_gives_names_both_pictures_and_what_is_hidden() {
        let p = parse(NEW, 1_091_500).unwrap();
        assert_eq!(p.looks.len(), 2);
        let (fool, open) = (&p.looks["TheFool"], &p.looks["TheWorld"]);
        assert!(fool.hidden && !open.hidden);
        assert_eq!(
            fool.icon.as_deref(),
            Some("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/1091500/7975d6e5d790b88f030195e3b1a38e49a5de1c8d.jpg")
        );
        assert!(open.icon_locked.as_deref().is_some_and(|u| u.contains("/1091500/")) && !open.name.is_empty());
        assert!(parse(NEW, 10).is_none(), "the page of another game is no answer about this one");
    }

    #[test]
    fn a_game_without_achievements_is_an_answer_and_a_strange_page_is_none() {
        let page = |q: &str| {
            let outer = serde_json::json!({ "renderContext": { "queryData": q } });
            format!("<script type=\"application/json\" id=\"valve-ssr-data\" nonce=\"x\">{outer}</script>")
        };
        let empty = page(r#"{"queries":[{"queryKey":["achievements",10,"schema_v2"],"state":{"data":{"appid":10,"groups":[]}}}]}"#);
        assert_eq!(parse(&empty, 10), Some(Page::default()));
        for odd in [
            "",
            "<html>Sign in</html>",
            "id=\"valve-ssr-data\"",
            &page("not json"),
            &page("{}"),
            &page(r#"{"queries":[1,{"queryKey":[]},{"queryKey":["achievements",10]}]}"#),
        ] {
            assert_eq!(parse(odd, 10), None, "{odd}");
        }
        let deep = page(&"[".repeat(100_000));
        assert_eq!(parse(&deep, 10), None);
        // values of the wrong kind, a picture that is a path of its own, a list nobody but the developer sees
        let bad = page(
            r#"{"queries":[{"queryKey":["achievements",10,"schema_v2"],"state":{"data":{"groups":[
            {"achievements":[{"api_name":7},{"api_name":"A","name":["x"],"hidden":"no","icon_achieved":"../../../evil.jpg","icon_unachieved":5}]},
            {"developeronly":true,"achievements":[{"api_name":"DEV","name":"x"}]}]}}}]}"#,
        );
        let p = parse(&bad, 10).unwrap();
        assert_eq!(p.looks.len(), 1);
        assert_eq!(p.looks["A"], SchemaLook { hidden: true, ..Default::default() });
    }

    #[test]
    fn redirects_are_followed_inside_steam_only() {
        let h = MockHttp::default();
        h.on("https://steamcommunity.com/achievements/1091500", 404, "");
        h.on("https://steamcommunity.com/stats/1091500/achievements/", 302, "https://steamcommunity.com/achievements/new/1091500");
        h.on("https://steamcommunity.com/achievements/new/1091500", 200, NEW);
        assert_eq!(fetch(&h, 1_091_500, "russian").unwrap().looks.len(), 2);
        assert!(h.full_urls.lock().unwrap().last().unwrap().ends_with("?l=russian"), "the language survives the redirect");

        for to in [
            "https://evil.example/achievements/10",
            "http://steamcommunity.com/x",
            "https://steamcommunity.com.evil.example/",
            "//evil.example/",
            "https://steamcommunity.com:8443/",
            "https://a@steamcommunity.com/",
            "https://steamcommunity.com/login/home/",
            "",
        ] {
            let h = MockHttp::default();
            h.on("https://steamcommunity.com/", 302, to);
            assert!(fetch(&h, 10, "english").is_none());
            assert_eq!(h.log.lock().unwrap().len(), 2, "{to}: not followed, from either address");
        }
        // a circle ends
        let h = MockHttp::default();
        h.on("https://steamcommunity.com/", 302, "/achievements/10");
        assert!(fetch(&h, 10, "english").is_none());
        assert_eq!(h.log.lock().unwrap().len(), 2 * (MAX_HOPS + 1));
    }
}
