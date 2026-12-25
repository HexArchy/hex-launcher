//! Service-level behaviour with a fake network and the recorded fixtures.

use hex_shop::net::FakeHttp;
use hex_shop::providers::epic::parse_iso;
use hex_shop::*;
use hex_store::Paths;
use std::sync::Arc;

fn fx(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn appdetails(price_minor: i64, initial: i64, discount: u32, cur: &str) -> Vec<u8> {
    format!(
        r#"{{"1245620":{{"success":true,"data":{{"price_overview":{{"currency":"{cur}","initial":{initial},"final":{price_minor},"discount_percent":{discount}}}}}}}}}"#
    )
    .into_bytes()
}

fn net() -> Arc<FakeHttp> {
    Arc::new(
        FakeHttp::new()
            .with_contains("appdetails?appids=1245620&cc=ru", appdetails(359900, 359900, 0, "RUB"))
            .with_contains("appdetails?appids=1245620&cc=kz", appdetails(1500000, 1500000, 0, "KZT"))
            // US / PL / DE / UA: the answer is in RUB, the wrong currency for those regions, and must be ignored
            .with_contains("appdetails?appids=1245620&cc=", appdetails(359900, 359900, 0, "RUB"))
            .with_contains("IStoreBrowseService", fx("steam_getitems.json"))
            .with_contains("plati.market/api/search.ashx", fx("plati_search.json"))
            .with_contains("catalog.gog.com", br#"{"products":[]}"#.to_vec())
            .with_contains("cbr.ru", fx("cbr_xml_daily.xml"))
            .with_contains("freeGamesPromotions", fx("epic_free.json"))
            .with_contains("featuredcategories", fx("steam_specials.json"))
            .with_contains("storesearch", fx("steam_storesearch.json"))
            .with_contains("GetWishlist", fx("steam_wishlist.json")),
    )
}

fn svc(name: &str, http: Arc<FakeHttp>) -> (ShopService, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("hex-shop-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let s = ShopService::with_http(&Paths::new(&d), http);
    s.set_fixed_now(parse_iso("2026-12-12T12:00:00Z").unwrap());
    (s, d)
}

fn nothing() -> Owned {
    Owned::default()
}

#[test]
fn page_best_price_is_buyable_only_and_typed() {
    let (s, d) = svc("page", net());
    let p = s.game_page("steam:1245620", None, &nothing()).unwrap();
    assert_eq!(p.title, "ELDEN RING");
    assert!(p.description.is_some());
    let steam = p.steam.as_ref().unwrap();
    assert!(steam.buyable && steam.price.rub == Some(359900) && steam.kind == OfferKind::Official);
    // plati: the global key at 2 999 beats Steam; its type is explicit
    let best = p.best.as_ref().unwrap();
    assert_eq!((best.provider, best.kind, best.price.rub), (Provider::Plati, OfferKind::Key, Some(299900)));
    assert!(best.buyable && best.url.starts_with("https://plati.market/itm/"));
    assert_eq!((p.plati.note, p.plati.hidden_count), (PlatiNote::Ok, 2));
    // a Turkish key is listed but never best
    assert!(p.plati.offers.iter().any(|o| !o.buyable));
    // GOG answered with nothing: honest "noData"; others have no data either
    assert_eq!(p.official[0].store, "gog");
    assert!(p.official.iter().all(|r| r.offer.is_none() && r.note.as_deref() == Some("noData")));
    // KZ is a real KZT price, the rest answered in the wrong currency and are dropped
    assert_eq!(p.regions.iter().map(|r| r.region.as_str()).collect::<Vec<_>>(), vec!["KZ"]);
    assert!(p.regions[0].price.approx && p.regions[0].price.rub.is_some());
    // not on the wishlist: no history, no verdict
    assert!(p.low.is_none() && p.verdict == Verdict::Unknown && !p.in_wishlist);
    assert_eq!(p.rates_date.as_deref(), Some("12.12.2026"));
    let _ = std::fs::remove_dir_all(d);
}

/// Calls to Steam for other regions than the user's.
fn other_regions(http: &FakeHttp) -> usize {
    http.calls.lock().unwrap().iter().filter(|u| u.contains("price_overview") && !u.contains("cc=ru")).count()
}

#[test]
fn other_regions_are_a_question_of_their_own() {
    let http = net();
    let (s, d) = svc("regions", http.clone());
    let p = s.game_page_as(PageAsk::Short, "steam:1245620", None, "ru", &nothing()).unwrap();
    assert!(p.regions.is_empty() && p.steam.is_some() && p.title == "ELDEN RING");
    assert_eq!(other_regions(&http), 0);
    let r = s.regions("steam:1245620").unwrap();
    assert_eq!(r.iter().map(|r| r.region.as_str()).collect::<Vec<_>>(), ["KZ"], "the others answered in a currency that is not theirs");
    assert_eq!(other_regions(&http), 5);
    // a page that does not know the question still finds them in its answer, from the disk by now
    assert_eq!(s.game_page("steam:1245620", None, &nothing()).unwrap().regions, r);
    assert_eq!(other_regions(&http), 5);
    assert!(s.regions("gog:x").unwrap().is_empty());
    assert!(s.regions("steam:abc").is_err() && s.regions("../x").is_err());
    let _ = std::fs::remove_dir_all(d);
}

/// `FakeHttp` with a host that answers only when it is let.
struct Gated {
    inner: Arc<FakeHttp>,
    host: &'static str,
    gate: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl hex_shop::net::Http for Gated {
    fn get(&self, url: &str) -> Result<Vec<u8>, hex_shop::net::NetError> {
        if url.contains(self.host) {
            let _ = self.gate.lock().unwrap().recv_timeout(std::time::Duration::from_secs(30));
        }
        self.inner.get(url)
    }
}

#[test]
fn slow_exchange_rates_hold_nobody_up() {
    use std::time::{Duration, Instant};
    let (go, gate) = std::sync::mpsc::channel();
    let d = std::env::temp_dir().join(format!("hex-shop-it-rates-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let inner = net();
    let s = ShopService::with_http(&Paths::new(&d), Arc::new(Gated { inner: inner.clone(), host: "cbr.ru", gate: gate.into() }));
    let day = parse_iso("2026-12-12T12:00:00Z").unwrap();
    s.set_fixed_now(day);
    let (tell, late) = std::sync::mpsc::channel();
    s.on_late_news(move |n| {
        let _ = tell.send(n);
    });
    // nothing on disk: two seconds, then the answer without them
    let t0 = Instant::now();
    let p = s.game_page("steam:1245620", None, &nothing()).unwrap();
    assert!(t0.elapsed() >= Duration::from_millis(1900) && t0.elapsed() < Duration::from_secs(15), "{:?}", t0.elapsed());
    assert!(p.rates_date.is_none() && p.steam.is_some());
    go.send(()).unwrap();
    assert_eq!(late.recv_timeout(Duration::from_secs(30)), Ok(LateNews::Rates));
    assert_eq!(s.game_page("steam:1245620", None, &nothing()).unwrap().rates_date.as_deref(), Some("12.12.2026"));
    // old ones are used at once and asked for again behind the answer
    s.set_fixed_now(day + 3 * 86400);
    inner.set_contains("cbr.ru", String::from_utf8_lossy(&fx("cbr_xml_daily.xml")).replace("12.12.2026", "15.12.2026").into_bytes());
    let t0 = Instant::now();
    assert_eq!(s.game_page("steam:1245620", None, &nothing()).unwrap().rates_date.as_deref(), Some("12.12.2026"));
    assert!(t0.elapsed() < Duration::from_millis(1500), "{:?}", t0.elapsed());
    go.send(()).unwrap();
    assert_eq!(late.recv_timeout(Duration::from_secs(30)), Ok(LateNews::Rates));
    assert_eq!(s.rates().unwrap().date, "15.12.2026");
    let _ = std::fs::remove_dir_all(d);
}

/// Everything below the shop's folder, with what is in it.
fn files(d: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(files(&e.path()));
        } else {
            out.push((e.path(), std::fs::read(e.path()).unwrap()));
        }
    }
    out.sort();
    out
}

#[test]
fn a_page_from_the_disk_asks_nobody_and_writes_nothing() {
    let http = net();
    let (s, d) = svc("disk", http.clone());
    s.set_settings(ShopSettings { region: "RU".into(), ..Default::default() }).unwrap();
    let disk = || s.game_page_as(PageAsk::Disk, "steam:1245620", Some("Elden Ring"), "ru", &nothing()).unwrap();
    // never seen: the title of the tile, and every shop still to come
    let before = files(&d);
    let p = disk();
    assert_eq!((p.title.as_str(), p.steam.is_none(), p.best.is_none(), p.info.is_none()), ("Elden Ring", true, true, true));
    assert_eq!(p.pending, ["steam", "gog", "plati"]);
    assert_eq!((http.count(), files(&d)), (0, before));
    // seen: the same page as the full answer, but for the other regions
    s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    let full = s.game_page_as(PageAsk::Short, "steam:1245620", None, "ru", &nothing()).unwrap();
    assert!(full.pending.is_empty() && full.best.is_some());
    let (calls, before) = (http.count(), files(&d));
    assert_eq!(disk(), full);
    // days later the price is still there and says that it is old
    s.set_fixed_now(parse_iso("2026-12-20T12:00:00Z").unwrap());
    let p = disk();
    assert!(p.steam.as_ref().unwrap().price.stale && p.best.as_ref().unwrap().price.stale && p.pending.is_empty());
    assert_eq!((http.count(), files(&d)), (calls, before), "no question, no \"recently viewed\", no point in the price history");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_slow_shop_does_not_hold_the_page_up() {
    use std::time::{Duration, Instant};
    let (go, gate) = std::sync::mpsc::channel();
    let d = std::env::temp_dir().join(format!("hex-shop-it-slowshop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let s = ShopService::with_http(&Paths::new(&d), Arc::new(Gated { inner: net(), host: "plati.market", gate: gate.into() }));
    s.set_fixed_now(parse_iso("2026-12-12T12:00:00Z").unwrap());
    let (tell, late) = std::sync::mpsc::channel();
    s.on_late_news(move |n| _ = tell.send(n));
    s.rates();
    assert_eq!(late.recv_timeout(Duration::from_secs(30)), Ok(LateNews::Rates));
    let t0 = Instant::now();
    let p = s.game_page_as(PageAsk::Short, "steam:1245620", None, "ru", &nothing()).unwrap();
    assert!(t0.elapsed() >= Duration::from_millis(2900) && t0.elapsed() < Duration::from_secs(20), "{:?}", t0.elapsed());
    assert_eq!(p.pending, ["plati"]);
    assert_eq!(p.best.as_ref().map(|o| o.provider), Some(Provider::Steam), "the best so far");
    go.send(()).unwrap();
    assert_eq!(late.recv_timeout(Duration::from_secs(30)), Ok(LateNews::Page("steam:1245620".into())));
    let p = s.game_page_as(PageAsk::Disk, "steam:1245620", None, "ru", &nothing()).unwrap();
    assert!(p.pending.is_empty());
    assert_eq!(p.best.as_ref().map(|o| o.provider), Some(Provider::Plati));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn owned_games_are_not_offered_for_purchase() {
    let (s, d) = svc("owned", net());
    let owned = Owned::new(vec![OwnedRef { id: "steam:1245620".into(), title: "ELDEN RING".into(), installed: true }]);
    let p = s.game_page("steam:1245620", None, &owned).unwrap();
    assert!(p.ownership.owned && p.ownership.installed);
    assert_eq!(p.ownership.game_id.as_deref(), Some("steam:1245620"));
    assert!(p.best.is_none());
    // by title for another store's copy
    let epic_copy = Owned::new(vec![OwnedRef { id: "epic:Sugar".into(), title: "Elden Ring".into(), installed: false }]);
    assert!(s.game_page("steam:1245620", None, &epic_copy).unwrap().ownership.owned);
    // search: owned results are marked
    let hits = s.search("elden", &owned);
    assert_eq!(hits[0].key, "steam:1245620");
    assert!(hits[0].ownership.owned);
    assert!(!hits[1].ownership.owned);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn wishlist_history_drop_badge_and_hero() {
    let http = net();
    let (s, d) = svc("wish", http.clone());
    let w = s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    assert!(w.item.in_wishlist && !w.dropped);
    // the answer does not wait for Steam
    assert!(w.price_now.is_none() && http.count() == 0);
    assert_eq!(s.wishlist(&nothing())[0].price_now.as_ref().unwrap().rub, Some(359900));
    assert!(!s.badge());
    // day 3: the price falls
    s.set_fixed_now(parse_iso("2026-12-15T12:00:00Z").unwrap());
    http.set_contains("appdetails?appids=1245620&cc=ru", appdetails(251900, 359900, 30, "RUB"));
    // 3 days later the 6 h price cache is stale, so the pass refreshes it
    let report = s.refresh_all(&nothing()).unwrap();
    assert_eq!(report.drops.len(), 1);
    assert_eq!((report.drops[0].from.minor, report.drops[0].to.minor), (359900, 251900));
    assert!(report.badge && s.badge());
    assert_eq!(report.new_free, vec!["epic:aaa111".to_string()], "the free game is new to the user too");
    let home = s.store_home(&nothing(), false);
    assert!(home.badge);
    let hero = home.hero.unwrap();
    assert_eq!(hero.kind, HeroKind::WishlistDrop);
    assert_eq!(home.wishlist[0].dropped_from.as_ref().unwrap().minor, 359900);
    assert_eq!(home.wishlist[0].price_now.as_ref().unwrap().discount_percent, 30);
    // the deals tab carries the discounted wishlist game first, then Steam specials (RUB)
    assert_eq!(home.deals[0].source, DealSource::Wishlist);
    assert_eq!(home.deals.iter().filter(|d| d.source == DealSource::SteamSpecial).count(), 1, "one of the two specials expired on Dec 14");
    // opening the tab clears the badge, a second pass reports nothing new
    s.mark_seen();
    assert!(!s.badge());
    let again = s.refresh_all(&nothing()).unwrap();
    assert!(again.drops.is_empty() && again.new_free.is_empty() && !again.badge);
    // removing the game removes its history
    s.wishlist_remove("steam:1245620").unwrap();
    assert!(s.store_home(&nothing(), false).wishlist.is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn wishlist_survives_a_restart() {
    let http = net();
    let (s, d) = svc("restart", http.clone());
    s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    s.set_settings(ShopSettings { region: "kz".into(), hide_risky_sellers: false, ..Default::default() }).unwrap();
    drop(s);
    let s2 = ShopService::with_http(&Paths::new(&d), http);
    assert_eq!(s2.settings().region, "KZ");
    assert!(!s2.settings().hide_risky_sellers);
    assert_eq!(s2.store_home(&nothing(), false).wishlist.len(), 1);
    let _ = std::fs::remove_dir_all(d);
}

/// The heart must not stay red over something that is gone after the next start.
#[test]
fn a_wish_that_cannot_be_saved_is_said_and_not_shown() {
    let (s, d) = svc("nosave", net());
    let file = d.join("shop").join("wishlist.json");
    s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    // a folder in its place: nothing can be written there
    let text = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(s.wishlist_add("steam:7", "Seven", &nothing()).is_err());
    assert!(s.wishlist_remove("steam:1245620").is_err() && s.set_ignored("steam:9", true).is_err() && s.set_target("steam:1245620", Some(5)).is_err());
    assert_eq!(s.store_home(&nothing(), false).wishlist.len(), 1);
    assert!(s.ignored().is_empty());
    // a start while the file cannot be read: the list is there again as soon as it can
    let s = ShopService::with_http(&Paths::new(&d), net());
    assert!(s.wishlist_add("steam:7", "Seven", &nothing()).is_err());
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, text).unwrap();
    s.wishlist_add("steam:7", "Seven", &nothing()).unwrap();
    let s = ShopService::with_http(&Paths::new(&d), net());
    assert_eq!(s.store_home(&nothing(), false).wishlist.len(), 2);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn history_is_not_recorded_for_other_games() {
    let (s, d) = svc("nohist", net());
    let _ = s.game_page("steam:1245620", None, &nothing()).unwrap();
    let file = std::fs::read_to_string(d.join("shop").join("wishlist.json")).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert!(v["items"].as_array().is_none_or(|a| a.is_empty()), "no history entry for a game that is not on the wishlist");
    assert_eq!(v["recent"][0]["key"], "steam:1245620", "only the \"recently viewed\" list remembers it");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn import_from_steam() {
    let http = net();
    let (s, d) = svc("import", http.clone());
    let id = "76561198000000000";
    let owned = Owned::new(vec![OwnedRef { id: "steam:1245620".into(), title: "ELDEN RING".into(), installed: false }]);
    assert_eq!(s.import_steam_wishlist(None, &owned).status, ImportStatus::NotSignedIn);
    let r = s.import_steam_wishlist(Some(id), &owned);
    // only 1245620 has a name in the sample and it is owned
    assert_eq!((r.status, r.added, r.total), (ImportStatus::Ok, 0, 3));
    let r = s.import_steam_wishlist(Some(id), &nothing());
    assert_eq!((r.status, r.added), (ImportStatus::Ok, 1));
    let wishes = s.store_home(&nothing(), true).wishlist;
    assert_eq!((wishes.len(), wishes[0].added_at), (1, 1_700_000_000), "the day it was wished for on Steam");
    let now = parse_iso("2026-12-12T12:00:00Z").unwrap();
    let page = s.game_page("steam:1245620", None, &nothing()).unwrap();
    assert_eq!(page.history.iter().map(|p| p.at).collect::<Vec<_>>(), [now], "prices are known from the import on");
    // a clock that runs behind, or no date at all
    for date in [",\"date_added\":1900000000", ",\"date_added\":0", ""] {
        s.wishlist_remove("steam:1245620").unwrap();
        http.set_contains("GetWishlist", format!(r#"{{"response":{{"items":[{{"appid":1245620{date}}}]}}}}"#));
        assert_eq!(s.import_steam_wishlist(Some(id), &nothing()).added, 1);
        assert_eq!(s.store_home(&nothing(), true).wishlist[0].added_at, now, "{date}");
    }
    assert_eq!(s.import_steam_wishlist(Some("not-an-id"), &nothing()).status, ImportStatus::Failed);
    let (s2, d2) = svc("import2", Arc::new(FakeHttp::new().with_contains("GetWishlist", fx("steam_wishlist_private.json"))));
    assert_eq!(s2.import_steam_wishlist(Some(id), &nothing()).status, ImportStatus::PrivateOrEmpty);
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(d2);
}

#[test]
fn free_games_with_ownership_and_dates() {
    let (s, d) = svc("free", net());
    let owned = Owned::new(vec![OwnedRef { id: "epic:Xyz".into(), title: "Free Now Game".into(), installed: false }]);
    let g = s.free_games(&owned, true);
    assert_eq!(g.len(), 3);
    assert_eq!((g[0].state, g[0].ownership.owned), (FreeState::Now, true), "matched by title: Epic offer ids differ from library ids");
    assert!(g[0].url.starts_with("https://store.epicgames.com/ru/p/"));
    // the hero skips an owned free game
    assert!(s.store_home(&owned, false).hero.is_none());
    assert_eq!(s.store_home(&nothing(), false).hero.unwrap().kind, HeroKind::FreeGame);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn deals_only_for_the_users_region() {
    let (s, d) = svc("deals", net());
    assert_eq!(s.deals(&nothing(), true).len(), 2);
    s.set_settings(ShopSettings { region: "TR".into(), ..Default::default() }).unwrap();
    assert!(s.deals(&nothing(), true).is_empty(), "specials came back in RUB: not the region's prices");
    let (s2, d2) = svc("deals2", net());
    let owned = Owned::new(vec![OwnedRef { id: "steam:361420".into(), title: "ASTRONEER".into(), installed: false }]);
    assert_eq!(s2.deals(&owned, true).len(), 1);
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(d2);
}

#[test]
fn no_network_degrades_to_no_data() {
    let (s, d) = svc("dead", Arc::new(FakeHttp::new()));
    let p = s.game_page("steam:1245620", Some("Elden Ring"), &nothing()).unwrap();
    assert!(p.steam.is_none() && p.best.is_none());
    assert_eq!(p.plati.note, PlatiNote::Unavailable);
    assert_eq!(p.title, "Elden Ring");
    assert!(s.search("elden", &nothing()).is_empty());
    assert!(s.free_games(&nothing(), true).is_empty());
    assert!(s.deals(&nothing(), true).is_empty());
    let h = s.store_home(&nothing(), false);
    assert!(h.hero.is_none() && h.wishlist.is_empty());
    assert!(s.refresh_all(&nothing()).is_some());
    assert!(s.store_home(&nothing(), false).offline);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn bad_arguments_are_errors_not_panics() {
    let (s, d) = svc("bad", net());
    assert!(s.game_page("../../etc", None, &nothing()).is_err());
    assert!(s.game_page("steam:abc", None, &nothing()).is_err());
    assert!(s.game_page("foo:1", None, &nothing()).is_err());
    assert!(s.wishlist_add("epic:abc", "x", &nothing()).is_err());
    assert!(s.set_settings(ShopSettings { region: "RUS".into(), ..Default::default() }).is_err());
    assert!(s.search("a", &nothing()).is_empty(), "one letter is not a search");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn only_one_background_pass_at_a_time() {
    let (s, d) = svc("once", net());
    let s = Arc::new(s);
    let r: Vec<_> = (0..4)
        .map(|_| {
            let s = s.clone();
            std::thread::spawn(move || s.refresh_all(&Owned::default()).is_some())
        })
        .collect();
    let ran = r.into_iter().map(|h| h.join().unwrap()).filter(|x| *x).count();
    assert!(ran >= 1);
    let _ = std::fs::remove_dir_all(d);
}

// -- catalogue --

fn cat_net() -> Arc<FakeHttp> {
    Arc::new(
        FakeHttp::new()
            .with_contains("IStoreQueryService", fx("steam_query.json"))
            .with_contains("GetTagList", fx("steam_taglist.json"))
            .with_contains("featuredcategories", fx("steam_featured.json"))
            .with_contains("IStoreBrowseService", fx("steam_items.json"))
            .with_contains("filters=basic,demos", fx("steam_related.json"))
            .with_contains("cbr.ru", fx("cbr_xml_daily.xml")),
    )
}

#[test]
fn catalogue_page_items_ownership_and_ignore_list() {
    let (s, d) = svc("cat", cat_net());
    let p = s.catalog(&CatalogQuery::default(), &nothing()).unwrap();
    let titles: Vec<&str> = p.items.iter().map(|i| i.item.title.as_str()).collect();
    assert_eq!(titles, ["Baldur's Gate 3", "ASTRONEER", "Dota 2", "Voxel Mines", "Hollow Knight"]);
    assert!(!p.offline && p.total == 6 && !p.has_more);
    let bg3 = &p.items[0];
    assert_eq!((bg3.item.key.as_str(), bg3.score, bg3.item.price.as_ref().map(|p| p.rub)), ("steam:1086940", Some(96), Some(Some(199900))));
    let astro = &p.items[1];
    assert_eq!(astro.item.price.as_ref().map(|p| (p.discount_percent, p.initial.clone().map(|m| m.minor))), Some((90, Some(110000))));
    assert!(p.items[2].item.free && p.items[2].item.price.is_none());
    assert!(p.items[3].coming_soon && p.items[3].item.price.is_none() && !p.items[3].item.free);
    // owned games can be hidden; the flag on the tile is always right
    let owned = Owned::new(vec![OwnedRef { id: "steam:361420".into(), title: "ASTRONEER".into(), installed: true }]);
    let q = CatalogQuery { hide_owned: true, ..Default::default() };
    assert_eq!(s.catalog(&q, &owned).unwrap().items.len(), 4);
    let all = s.catalog(&CatalogQuery::default(), &owned).unwrap();
    assert!(all.items[1].item.ownership.owned);
    // "не интересует"
    s.set_ignored("steam:570", true).unwrap();
    assert!(s.set_ignored("epic:x", true).is_err());
    let hidden = s.catalog(&CatalogQuery::default(), &nothing()).unwrap();
    assert!(hidden.items.iter().all(|i| i.item.key != "steam:570"));
    let shown = s.catalog(&CatalogQuery { hide_ignored: false, ..Default::default() }, &nothing()).unwrap();
    assert!(shown.items.iter().any(|i| i.item.key == "steam:570" && i.ignored));
    assert_eq!(s.ignored(), vec!["steam:570".to_string()]);
    s.set_ignored("steam:570", false).unwrap();
    assert!(s.ignored().is_empty());
    // bad arguments are errors, not panics
    assert!(s.catalog(&CatalogQuery { lang: "xx".into(), ..Default::default() }, &nothing()).is_err());
    assert!(s.catalog(&CatalogQuery { tags: (1..40).collect(), ..Default::default() }, &nothing()).is_err());
    assert!(s.catalog(&CatalogQuery { min_discount: 101, ..Default::default() }, &nothing()).is_err());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn catalogue_meta_front_and_offline() {
    let (s, d) = svc("catmeta", cat_net());
    let m = s.catalog_meta("ru").unwrap();
    assert_eq!(m.currency, "RUB");
    assert_eq!(m.price_steps[0], 300);
    let ids: Vec<u32> = m.genres.iter().map(|g| g.id).collect();
    assert_eq!(ids, [19, 21, 122, 9, 492, 1667], "curated order, only what the list has");
    assert!(m.tags.iter().all(|t| t.id != 12095), "adult tags are never offered");
    assert!(m.tags.windows(2).all(|w| w[0].name.to_lowercase() <= w[1].name.to_lowercase()));
    assert!(s.catalog_meta("xx").is_err());
    let f = s.store_front("ru", &nothing(), true).unwrap();
    assert_eq!(f.top_sellers.len(), 2, "the Prime Status upgrade (type 4) is not a game");
    assert!(f.top_sellers[0].item.free);
    assert_eq!(f.top_sellers[1].item.price.as_ref().map(|p| p.discount_percent), Some(40));
    assert!(f.coming_soon[0].coming_soon && f.coming_soon[0].item.price.is_none());
    assert_eq!(f.genres.len(), 6);
    assert!(!f.offline);
    // second call: cache only
    let calls = s.store_front("ru", &nothing(), false).unwrap();
    assert_eq!(calls.top_sellers.len(), 2);
    // nothing reachable and nothing cached: empty and marked offline
    let (s2, d2) = svc("catoff", Arc::new(FakeHttp::new()));
    let f2 = s2.store_front("ru", &nothing(), true).unwrap();
    assert!(f2.offline && f2.top_sellers.is_empty());
    let c2 = s2.catalog(&CatalogQuery::default(), &nothing()).unwrap();
    assert!(c2.offline && c2.items.is_empty() && !c2.has_more);
    assert!(s2.catalog_meta("ru").unwrap().offline);
    let _ = std::fs::remove_dir_all(d);
    let _ = std::fs::remove_dir_all(d2);
}

#[test]
fn store_page_info_and_related_games() {
    let (s, d) = svc("catpage", cat_net());
    let p = s.game_page_lang("steam:1245620", None, "ru", &nothing()).unwrap();
    let info = p.info.expect("facts from GetItems");
    assert_eq!(info.score, Some(93));
    assert_eq!(info.score_label.as_deref(), Some("Очень положительные"));
    assert_eq!(info.deck, 3);
    assert_eq!(info.controller.as_deref(), Some("full"));
    assert_eq!(info.genres, ["Ролевая игра", "Экшен"]);
    assert!(info.ru.interface && info.ru.subtitles && !info.ru.voice);
    assert_eq!(info.languages[0], "Русский", "Russian first");
    assert_eq!(info.language_count, 4, "unknown ids are counted but not named");
    assert_eq!(info.release_at, Some(1645747200));
    assert_eq!(info.developers, ["FromSoftware, Inc."]);
    let r = s.related("steam:1245620", "ru", &nothing()).unwrap();
    assert_eq!(r.dlc.len(), 1);
    assert_eq!(r.dlc[0].title, "ELDEN RING Shadow of the Erdtree");
    assert_eq!(r.dlc[0].price.as_ref().map(|p| p.rub), Some(Some(239900)));
    let demo = r.demo.expect("demo");
    assert!(demo.free && demo.key == "steam:3730120");
    assert!(r.similar.is_empty(), "the two or three games of the fixture are no row: {:?}", r.similar.len());
    assert!(s.related("epic:x", "ru", &nothing()).is_err());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn target_price_history_and_recent_on_the_page() {
    let (s, d) = svc("target", net());
    assert!(s.set_target("steam:1245620", Some(300000)).is_err(), "not on the wishlist");
    s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    assert!(s.set_target("steam:1245620", Some(0)).is_err());
    let t = s.set_target("steam:1245620", Some(300000)).unwrap().unwrap();
    assert_eq!((t.minor, t.currency.as_str()), (300000, "RUB"));
    let w = s.wishlist(&nothing());
    assert_eq!(w[0].target.as_ref().map(|m| m.minor), Some(300000));
    assert!(!w[0].target_hit, "3 599 > 3 000");
    s.set_target("steam:1245620", Some(400000)).unwrap();
    assert!(s.wishlist(&nothing())[0].target_hit);
    let p = s.game_page("steam:1245620", None, &nothing()).unwrap();
    assert_eq!(p.history.len(), 1);
    assert_eq!(p.history_currency.as_deref(), Some("RUB"));
    assert_eq!(p.target.as_ref().map(|m| m.minor), Some(400000));
    s.set_target("steam:1245620", None).unwrap();
    assert!(s.game_page("steam:1245620", None, &nothing()).unwrap().target.is_none());
    // the page that was opened is "recently viewed"
    let r = s.recent(&nothing());
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].key.as_str(), r[0].title.as_str()), ("steam:1245620", "ELDEN RING"));
    assert!(r[0].in_wishlist);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn import_by_profile_link() {
    let http = net();
    http.set_contains("steamcommunity.com/id/someone/?xml=1", b"<profile><steamID64>76561198000000000</steamID64></profile>".to_vec());
    let (s, d) = svc("profile", http);
    assert_eq!(s.import_profile("not a link at all", &nothing()).status, ImportStatus::BadLink);
    assert_eq!(s.import_profile("https://evil.example/id/x", &nothing()).status, ImportStatus::BadLink);
    let by_id = s.import_profile("https://steamcommunity.com/profiles/76561198000000000/", &nothing());
    assert_eq!(by_id.status, ImportStatus::Ok);
    assert!(by_id.added > 0);
    let again = s.import_profile("https://steamcommunity.com/id/someone/", &nothing());
    assert_eq!((again.status, again.added), (ImportStatus::Ok, 0), "vanity resolved through the profile XML; nothing new to add");
    // a name Steam does not know
    assert_eq!(s.import_profile("nobodyhere", &nothing()).status, ImportStatus::BadLink);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn extra_catalogues_are_flagged_and_fail_quietly() {
    let gog = br#"{"products":[{"slug":"diablo","title":"Diablo + Hellfire","coverHorizontal":"https://images.gog-statics.com/a.png","price":{"finalMoney":{"amount":"359","currency":"RUB"},"baseMoney":{"amount":"449","currency":"RUB"}}}]}"#;
    let http = Arc::new(FakeHttp::new().with_contains("cbr.ru", fx("cbr_xml_daily.xml")).with_contains("catalog.gog.com", gog.to_vec()));
    let (s, d) = svc("extra", http);
    let mut st = s.settings();
    st.gog_catalog = false;
    s.set_settings(st.clone()).unwrap();
    assert!(s.extra_catalog("gog", &nothing()).is_empty(), "flag off = no request, no rows");
    st.gog_catalog = true;
    s.set_settings(st.clone()).unwrap();
    let rows = s.extra_catalog("gog", &nothing());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].item.key, "gog:diablo");
    assert_eq!(rows[0].item.price.as_ref().map(|p| (p.money.minor, p.discount_percent)), Some((35900, 20)));
    assert_eq!(rows[0].item.image.as_deref(), Some("https://images.gog-statics.com/a.png"));
    // Epic: flag on but the endpoint answers with a bot-check page -> empty, no error
    assert!(s.extra_catalog("epic", &nothing()).is_empty());
    st.epic_catalog = true;
    s.set_settings(st).unwrap();
    assert!(s.extra_catalog("epic", &nothing()).is_empty());
    assert!(s.extra_catalog("bogus", &nothing()).is_empty());
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn page_description_is_asked_and_cached_per_ui_language() {
    let http = net();
    let (s, d) = svc("pagelang", http.clone());
    let meta_calls = |h: &FakeHttp, lang: &str| h.calls.lock().unwrap().iter().filter(|u| u.contains("GetItems") && u.contains(lang)).count();
    s.game_page_lang("steam:1245620", None, "en", &nothing()).unwrap();
    assert!(meta_calls(&http, "english") >= 1 && meta_calls(&http, "russian") == 0, "an English page asks Steam in English only");
    s.game_page_lang("steam:1245620", None, "ru", &nothing()).unwrap();
    assert!(meta_calls(&http, "russian") >= 1, "the Russian description is a separate cache entry");
    let (en, ru) = (meta_calls(&http, "english"), meta_calls(&http, "russian"));
    s.game_page_lang("steam:1245620", None, "en", &nothing()).unwrap();
    s.game_page_lang("steam:1245620", None, "ru", &nothing()).unwrap();
    assert_eq!((meta_calls(&http, "english"), meta_calls(&http, "russian")), (en, ru), "both languages come from the cache the second time");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn price_sources_follow_the_region_until_switched_by_hand() {
    let auto = PriceSources::auto;
    assert_eq!(auto("RU"), SourceFlags { steam: true, gog: true, epic: false, plati: true });
    assert_eq!(auto("kz"), SourceFlags { steam: true, gog: true, epic: true, plati: true });
    assert_eq!(auto("US"), SourceFlags { steam: true, gog: true, epic: true, plati: false });
    assert_eq!(auto("DE"), SourceFlags { steam: true, gog: true, epic: true, plati: false });
    let (s, d) = svc("sources", net());
    // first start: the system's country, an unknown one is the US
    s.adopt_region(Some("xx"));
    assert_eq!(s.settings().region, "US");
    assert!(!s.settings().active.plati && s.settings().active.epic);
    s.adopt_region(Some("RU"));
    assert_eq!(s.settings().region, "US", "only the first start adopts a region");
    // a hand choice sticks across regions; untouched sources follow the new region
    let mut set = s.settings();
    set.sources.plati = Some(true);
    let set = s.set_settings(set).unwrap();
    assert!(set.active.plati);
    let ru = s.set_settings(ShopSettings { region: "RU".into(), ..set }).unwrap();
    assert!(ru.active.plati && !ru.active.epic);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_source_switched_off_sends_no_request() {
    let http = net();
    let (s, d) = svc("off", http.clone());
    // outside the CIS plati.ru is off by default; GOG switched off by hand
    let mut set = ShopSettings { region: "US".into(), ..Default::default() };
    set.sources.gog = Some(false);
    s.set_settings(set).unwrap();
    let p = s.game_page("steam:1245620", None, &nothing()).unwrap();
    assert_eq!(p.plati.note, PlatiNote::Off);
    assert!(p.plati.offers.is_empty() && p.official.iter().all(|r| r.store != "gog"));
    let calls = http.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|u| u.contains("plati.") || u.contains("catalog.gog.com")), "{calls:?}");
    assert!(calls.iter().any(|u| u.contains("store.epicgames.com/graphql")), "Epic is on in the US");
    assert!(s.extra_catalog("gog", &nothing()).is_empty());
    // Steam prices off: no Steam price block, no reference regions, no price calls for the page
    let http2 = net();
    let (s2, d2) = svc("off-steam", http2.clone());
    let mut set = s2.settings();
    set.sources.steam = Some(false);
    s2.set_settings(set).unwrap();
    let p = s2.game_page("steam:1245620", None, &nothing()).unwrap();
    assert!(p.steam.is_none() && p.regions.is_empty() && p.low.is_none());
    let calls = http2.calls.lock().unwrap().clone();
    assert!(!calls.iter().any(|u| u.contains("filters=price_overview")), "{calls:?}");
    let _ = std::fs::remove_dir_all(d2);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn epic_price_is_a_real_offer_and_can_be_best() {
    let body = br#"{"data":{"Catalog":{"searchStore":{"elements":[{"title":"ELDEN RING","offerMappings":[{"pageSlug":"elden-ring","pageType":"productHome"}],"price":{"totalPrice":{"discountPrice":100,"originalPrice":5999,"currencyCode":"KZT","currencyInfo":{"decimals":2}}}}]}}}}"#;
    let http = net();
    http.set_contains("store.epicgames.com/graphql", body.to_vec());
    let (s, d) = svc("epicbest", http);
    s.set_settings(ShopSettings { region: "KZ".into(), ..Default::default() }).unwrap();
    let p = s.game_page("steam:1245620", None, &nothing()).unwrap();
    let row = p.official.iter().find(|r| r.store == "epic").unwrap();
    let o = row.offer.as_ref().unwrap();
    assert!(o.buyable && o.url == "https://store.epicgames.com/ru/p/elden-ring" && row.note.is_none());
    assert_eq!(p.best.as_ref().map(|b| b.provider), Some(Provider::Epic));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_wished_game_that_comes_out_is_told_once() {
    let day = |s: &str| parse_iso(s).unwrap();
    let release = |soon: bool, at: i64| {
        format!(
            r#"{{"response":{{"store_items":[{{"id":1245620,"appid":1245620,"success":1,"visible":true,"name":"ELDEN RING","is_coming_soon":{soon},"release":{{"steam_release_date":{at},"is_coming_soon":{soon},"coming_soon_display":"date_full"}}}}]}}}}"#
        )
        .into_bytes()
    };
    let out = day("2026-12-14T17:00:00Z");
    let http = Arc::new(FakeHttp::new().with_contains("include_release", release(true, out)).with_contains("IStoreBrowseService", fx("steam_getitems.json")));
    let (s, d) = svc("release", http.clone());
    s.wishlist_add("steam:1245620", "ELDEN RING", &nothing()).unwrap();
    let w = s.wishlist(&nothing()).remove(0);
    assert!(w.item.coming_soon && w.item.release_at == Some(out) && w.item.release_by.as_deref() == Some("day"));
    assert!(s.refresh_all(&nothing()).unwrap().released.is_empty(), "still ahead");
    s.set_fixed_now(day("2026-12-15T12:00:00Z"));
    http.set_contains("include_release", release(false, out));
    assert_eq!(s.refresh_all(&nothing()).unwrap().released, vec![("steam:1245620".to_string(), "ELDEN RING".to_string())]);
    s.set_fixed_now(day("2026-12-16T12:00:00Z"));
    assert!(s.refresh_all(&nothing()).unwrap().released.is_empty(), "told once");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_giveaway_that_begins_is_asked_for_alone_and_told_by_its_name() {
    let at = |t: &str| parse_iso(&format!("2026-12-20T{t}:00Z")).unwrap();
    let game = |title: &str, id: &str, kind: &str, field: &str, day: u32| {
        format!(
            r#"{{"title":"{title}","id":"{id}","offerType":"{kind}","productSlug":"{id}","price":{{"totalPrice":{{"discountPrice":0}}}},"promotions":{{"{field}":[{{"promotionalOffers":[{{"startDate":"2026-12-{day}T16:00:00Z","endDate":"2026-12-{}T16:00:00Z","discountSetting":{{"discountPercentage":0}}}}]}}]}}}}"#,
            day + 1
        )
    };
    let answer = |games: &[String]| format!(r#"{{"data":{{"Catalog":{{"searchStore":{{"elements":[{}]}}}}}}}}"#, games.join(",")).into_bytes();
    let mystery = |day| game("Mystery Game", &format!("m{day}"), "OTHERS", "upcomingPromotionalOffers", day);
    let http = net();
    http.set_contains("freeGamesPromotions", answer(&[game("Today", "today", "BASE_GAME", "promotionalOffers", 19), mystery(20)]));
    let (s, d) = svc("edge", http.clone());
    s.set_fixed_now(at("15:30"));
    let own = nothing();
    assert_eq!(s.free_next(), None, "nothing is known yet: the whole pass asks");
    assert_eq!(s.refresh_all(&own).unwrap().new_free, ["epic:today"]);
    s.mark_seen();
    assert_eq!(s.free_next(), Some(at("16:00")));
    let whole = http.count();

    // at the hour Epic has no name for it yet: asked again after 1, 5 and 15 minutes, then left to the next pass
    let mut now = at("16:00") + 20;
    s.set_fixed_now(now);
    assert_eq!(s.free_next(), Some(at("16:00")));
    for wait in [Some(60), Some(300), Some(900), None] {
        let r = s.refresh_free(&own).unwrap();
        assert!(r.new_free.is_empty() && r.wish_free.is_empty() && !r.badge, "a game without a name is no news");
        assert_eq!(s.free_next().filter(|t| *t < at("17:00")), wait.map(|w| now + w));
        now += wait.unwrap_or(0);
        s.set_fixed_now(now);
        assert_eq!(s.free_next().filter(|t| *t < at("17:00")), wait.map(|_| now), "the moment does not move away");
    }
    assert_eq!(http.count(), whole + 4, "Epic and nobody else");
    let home = s.store_home(&own, false);
    assert_eq!((home.free.len(), home.free[0].state, home.free[0].mystery), (1, FreeState::Upcoming, true));

    s.set_fixed_now(at("18:00"));
    s.wishlist_add("steam:1245620", "Named At Last", &own).unwrap();
    http.set_contains("freeGamesPromotions", answer(&[game("Named At Last", "named", "BASE_GAME", "promotionalOffers", 20)]));
    let r = s.refresh_free(&own).unwrap();
    assert_eq!((r.new_free, r.badge), (vec!["epic:named".to_string()], true));
    assert_eq!(r.wish_free.iter().map(|f| f.title.as_str()).collect::<Vec<_>>(), ["Named At Last"]);
    assert_eq!(s.free_next(), Some(at("16:00") + 86400));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_slip_of_the_finger_still_finds_the_game() {
    let none = br#"{"total":0,"items":[]}"#;
    let ids = br#"{"response":{"ids":[{"appid":10},{"appid":11},{"appid":12},{"appid":13},{"appid":14}]}}"#;
    let names = r#"{"response":{"store_items":[{"appid":10,"name":"Keylocker"},{"appid":11,"name":"Cyberpunk 2077"},{"appid":12,"name":"Cyberpunk SFX"},
        {"appid":13,"name":"Cyberpong"},{"appid":14,"name":"Cyberpunk Again"}]}}"#;
    let http = Arc::new(
        FakeHttp::new()
            .with_contains("storesearch/?term=elden", fx("steam_storesearch.json"))
            .with_contains("storesearch/?term=broken", b"<html>busy</html>".as_slice())
            .with_contains("storesearch", none.as_slice())
            .with_contains("SearchSuggestions", ids.as_slice())
            .with_contains("GetItems", names),
    );
    let (s, d) = svc("guess", http.clone());
    let asked = || http.calls.lock().unwrap().iter().filter(|u| u.contains("SearchSuggestions")).count();
    let titles = |v: Vec<StoreItem>| v.into_iter().map(|i| (i.title, i.guess)).collect::<Vec<_>>();
    assert!(titles(s.search("elden", &nothing())).iter().all(|(_, guess)| !guess));
    assert!(s.search("broken", &nothing()).is_empty());
    assert!(s.search("cyb", &nothing()).is_empty());
    assert!(hex_shop::net::as_background(|| s.search("cyberpnk", &nothing())).is_empty(), "a picture is not looked for by a guess");
    assert_eq!(asked(), 0, "not after hits, after a failure or for three letters");
    let want = ["Cyberpunk 2077", "Cyberpunk SFX", "Cyberpong"].map(|t| (t.to_string(), true));
    assert_eq!(titles(s.search("cyberpnk", &nothing())), want, "Steam's order, at most three, nothing that only fills the list");
    assert_eq!(titles(s.search("cyberpnk", &nothing())), want);
    assert_eq!(asked(), 1);
    assert!(s.search("qqqqqqqq", &nothing()).is_empty());
    s.search("qqqqqqqq", &nothing());
    assert_eq!(asked(), 2, "that nothing fits is known for a while too");
    let _ = std::fs::remove_dir_all(d);
}
