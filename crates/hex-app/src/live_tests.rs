//! Asks the real public addresses with the real questions and reads the answers with the real parsers: the other tests answer
//! themselves, and a service that has moved looks fine to them. Nothing is sent but the names of a few known games.
//! `cargo test -p hex-app public_addresses -- --ignored --nocapture`, before a release.

use hex_core::Lang;
use hex_shop::net::{Http, NetError};
use hex_shop::providers::{catalog, cbr, epic, gog, plati, steam, Ctx};
use std::io::Read;
use std::time::Duration;

/// A plain client: it says nothing about Hex.
struct Plain(ureq::Agent);

impl Plain {
    fn new() -> Plain {
        let tls = hex_sources::tls::connector().unwrap();
        let agent = ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(Duration::from_secs(25)).redirects(10);
        Plain(agent.user_agent("game-library/1.0").build())
    }
    fn read(r: Result<ureq::Response, ureq::Error>) -> Result<Vec<u8>, NetError> {
        std::thread::sleep(Duration::from_millis(400));
        if let Err(e) = &r {
            println!("     {}", e.to_string().chars().take(160).collect::<String>());
        }
        match r {
            Ok(r) => {
                let mut b = Vec::new();
                r.into_reader().take(2 * 1024 * 1024).read_to_end(&mut b).map_err(|e| NetError::Net(e.to_string()))?;
                Ok(b)
            }
            Err(ureq::Error::Status(404 | 410, _)) => Err(NetError::NotFound),
            Err(ureq::Error::Status(c, _)) => Err(NetError::Status(c)),
            Err(e) => Err(NetError::Net(e.to_string())),
        }
    }
}

impl Http for Plain {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        assert!(hex_shop::net::allowed(url), "Hex itself would not ask {url}");
        Self::read(self.0.get(url).call())
    }
    fn post_form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Vec<u8>, NetError> {
        assert!(hex_shop::net::allowed(url), "Hex itself would not ask {url}");
        Self::read(self.0.post(url).send_form(fields))
    }
}

impl hex_accounts::Http for Plain {
    fn get(&self, url: &str, _: &[(&str, &str)]) -> hex_accounts::Result<hex_accounts::http::Resp> {
        let (status, body) = match Self::read(self.0.get(url).call()) {
            Ok(b) => (200, String::from_utf8_lossy(&b).into_owned()),
            Err(_) => (500, String::new()),
        };
        Ok(hex_accounts::http::Resp { status, body, location: None })
    }
    fn post_form(&self, _: &str, _: &[(&str, &str)], _: &[(&str, &str)]) -> hex_accounts::Result<hex_accounts::http::Resp> {
        unreachable!("only reads")
    }
    fn post_json(&self, _: &str, _: &[(&str, &str)], _: &str) -> hex_accounts::Result<hex_accounts::http::Resp> {
        unreachable!("only reads")
    }
    fn delete(&self, _: &str, _: &[(&str, &str)]) -> hex_accounts::Result<hex_accounts::http::Resp> {
        unreachable!("only reads")
    }
}

#[test]
#[ignore = "network"]
fn public_addresses() {
    let http = Plain::new();
    let dir = std::env::temp_dir().join(format!("hex-live-{}", std::process::id()));
    let cache = hex_shop::cache::Cache::new(&dir);
    let settings = hex_shop::types::ShopSettings::default();
    let now = hex_store::now_unix();
    let c = Ctx { http: &http, cache: &cache, now, rates: None, settings: &settings };
    let mut bad = Vec::new();
    let mut say = |what: &str, ok: bool, more: String| {
        println!("{} {what}: {more}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            bad.push(what.to_string());
        }
    };
    const ELDEN: u32 = 1_245_620;

    let r = cbr::rates(&c, true).value;
    say("exchange rates", r.is_some(), String::new());
    let r = steam::search(&c, "elden ring", "US", true).value.unwrap_or_default();
    say("steam search", r.iter().any(|h| h.id == ELDEN), format!("{} hits", r.len()));
    let r = steam::suggest(&c, "elden", "US");
    say("steam suggest", !r.is_empty(), format!("{}", r.len()));
    let r = steam::price_of(&c, ELDEN, "US", true).value;
    say("steam price", r.is_some(), String::new());
    let r = steam::specials(&c, "US", true).value.unwrap_or_default();
    say("steam specials", !r.is_empty(), format!("{}", r.len()));
    let r = steam::releases(&c, &[ELDEN], "US", true);
    say("steam releases", !r.is_empty(), String::new());
    let r = steam::meta(&c, &[ELDEN], "US", "en", true);
    say("steam names", !r.is_empty(), String::new());
    let r = catalog::page(&c, &Default::default(), "US", true, &|_| false);
    say("steam catalogue", !r.games.is_empty(), format!("{}", r.games.len()));
    let r = catalog::tag_list(&c, "en", true).value.unwrap_or_default();
    say("steam tags", r.len() > 50, format!("{}", r.len()));
    let r = catalog::featured(&c, "US", "en", true).value;
    say("steam featured", r.is_some(), String::new());
    let r = catalog::game_info(&c, ELDEN, "US", "en", true).value;
    say("steam game", r.is_some(), String::new());
    let r = catalog::related_ids(&c, ELDEN, "US", "en", true).value;
    say("steam related", r.is_some(), String::new());
    let r = catalog::developer_ids(&c, "FromSoftware, Inc.", "US", true).value.unwrap_or_default();
    say("steam maker", !r.is_empty(), format!("{}", r.len()));
    let r = epic::free_cached(&c, "US", "en-US", true).value.unwrap_or_default();
    say("epic free games", !r.is_empty(), format!("{}", r.len()));
    let r = epic::catalog(&c, "US", "en-US", true).value.unwrap_or_default();
    say("epic catalogue", r.iter().any(|p| p.image.is_some()), format!("{}", r.len()));
    let r = epic::find(&c, "Hades", "US", "en-US", true).value.unwrap_or_default();
    say("epic search", !r.is_empty(), format!("{}", r.len()));
    let r = gog::search(&c, "The Witcher 3: Wild Hunt", "US", true).value.unwrap_or_default();
    say("gog search", r.iter().any(|p| p.cover.is_some()), format!("{}", r.len()));
    let r = gog::trending(&c, "US", true).value.unwrap_or_default();
    say("gog trending", !r.is_empty(), format!("{}", r.len()));
    let r = plati::search(&c, "Elden Ring", true).value.unwrap_or_default();
    say("plati", !r.is_empty(), format!("{}", r.len()));
    let r = hex_shop::news::updates(Some(&http), &cache, ELDEN, Lang::Ru, now);
    say("steam news", r.posts.as_ref().is_some_and(|p| !p.is_empty()), String::new());
    let (r, _) = hex_shop::guides::guides(Some(&http), &cache, ELDEN, true, now);
    say("steam guides", r.is_some(), format!("{r:?}"));
    let (r, _) = hex_shop::guides::facts(Some(&http), &cache, hex_shop::guides::Id::Steam(ELDEN), now);
    say("wikidata facts", r.is_some(), format!("{r:?}"));
    let r = hex_accounts::trophies::fetch_global(&http, ELDEN);
    say("trophy rarity", r.as_ref().is_some_and(|r| r.len() > 5), String::new());
    let r = crate::extras::fetch_pcgw(&http, ELDEN);
    say("pcgamingwiki", matches!(r, Ok(Some(_))), format!("{r:?}").chars().take(200).collect());
    let r = crate::extras::fetch_pcgw_title(&http, "Fortnite");
    say("pcgamingwiki by title", matches!(r, Ok(Some(_))), String::new());
    let r = crate::extras::resolve_vanity(&http, "gabelogannewell");
    say("steam profile name", r.is_some(), String::new());
    let r = crate::gamelookup::search_steam(&http, "Hades");
    say("steam lookup", r == Ok(Some(1_145_360)), format!("{r:?}"));
    let r = crate::gamelookup::epic_details(&http, "Alan Wake 2", Lang::En);
    say("epic details", r.as_ref().is_some_and(|d| d.has_data && !d.screenshots.is_empty()), String::new());
    let r = crate::gamelookup::gog_details(&http, "Stardew Valley");
    say("gog details", r.as_ref().is_some_and(|d| d.has_data), format!("{}", r.is_some()));
    let r = crate::wikiinfo::lookup(&http, None, "Minecraft", Lang::Ru);
    say("wikipedia", r.as_ref().is_some_and(|d| d.has_data && !d.about.is_empty()), String::new());
    let r = crate::libfacts::ask(&http, &[ELDEN], "US", now);
    say("library facts", r.is_ok_and(|f| !f.is_empty()), String::new());
    let r = crate::mods::ask_names(&http, &["2169435993"]);
    say("workshop names", r.as_ref().is_ok_and(|m| m.values().any(Option::is_some)), format!("{r:?}"));
    let r = crate::details::ask_reviews(|u| Plain::read(http.0.get(u).call()).map_err(|e| e.to_string()), ELDEN, "russian");
    say(
        "steam reviews",
        r.is_ok_and(|b| {
            let r = crate::details::parse_reviews(&serde_json::from_slice(&b).unwrap());
            r.has_data && !r.items.is_empty()
        }),
        String::new(),
    );
    let r =
        Http::get(&http, &format!("https://store.steampowered.com/api/appdetails?appids={ELDEN}&l=english")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let d = r.map(|b| crate::details::parse_details(ELDEN, &b)).unwrap_or_default();
    say("steam details", d.has_data && !d.screenshots.is_empty() && !d.movies.is_empty(), String::new());
    for (what, url) in [("valorant", "https://playvalorant.com/ru-ru/"), ("league", "https://www.leagueoflegends.com/en-us/")] {
        say(what, crate::riotinfo::fetch(&http, url).is_some(), String::new());
    }
    // a page may want an account or a browser (a sign-in goes round in circles for a client without cookies); it must be there
    for url in crate::redeem::pages() {
        let r = Plain::read(http.0.get(url).call());
        let there = match &r {
            Err(NetError::NotFound) => false,
            Err(NetError::Net(e)) => e.contains("Too Many Redirects"),
            _ => true,
        };
        say(url, there, String::new());
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{bad:?}");
}

/// ureq has no TLS of its own in this build: an agent made without a connector fails every https request before it leaves the PC, and one
/// with a bare connector gets 403 from Cloudflare (`hex_sources::tls`). No test with a server of its own notices.
#[test]
fn every_web_client_is_given_its_tls() {
    fn look(dir: &std::path::Path, seen: &mut usize) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                look(&p, seen);
            } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("live_tests.rs") {
                let text = std::fs::read_to_string(&p).unwrap();
                let code = text.split("#[cfg(test)]\nmod ").next().unwrap().split("#[cfg(test)]\r\nmod ").next().unwrap();
                for made in code.split("AgentBuilder::new()").skip(1) {
                    *seen += 1;
                    let until = made.split(".build()").next().unwrap();
                    assert!(until.contains(".tls_connector("), "{}: a web client without TLS", p.display());
                }
                assert!(!code.contains("TlsConnector::new()"), "{}: TLS without the name of the protocol", p.display());
                assert!(
                    !["ureq::agent()", "ureq::get(", "ureq::post(", "ureq::request("].iter().any(|f| code.contains(f)),
                    "{}: ureq's own client",
                    p.display()
                );
            }
        }
    }
    let mut seen = 0;
    for krate in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap().flatten() {
        if krate.path().join("src").is_dir() {
            look(&krate.path().join("src"), &mut seen);
        }
    }
    assert!(seen >= 9, "{seen}: the clients were not found");
}
