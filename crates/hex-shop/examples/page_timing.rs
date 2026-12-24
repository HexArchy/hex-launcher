//! Times a cold store page and its second screen against recorded answers: every host has its delay and Steam its real pause between
//! two calls (`RateGate::steam`). Nothing is asked of a real store.
//!   cargo run --release -p hex-shop --example page_timing -- <empty-temp-dir> [ms Steam takes for an answer]
use hex_shop::net::{FakeHttp, Http, NetError, RateGate};
use hex_shop::{Owned, PageAsk, ShopService, ShopSettings};
use hex_store::Paths;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEY: &str = "steam:1245620";

struct Slow {
    inner: FakeHttp,
    gate: RateGate,
    zero: Mutex<Instant>,
    /// Address, start and end of every call to Steam.
    steam: Mutex<Vec<(String, u128, u128)>>,
    cbr: Duration,
    steam_ms: Duration,
}

impl Slow {
    fn ms(&self) -> u128 {
        self.zero.lock().unwrap().elapsed().as_millis()
    }
    fn restart(&self) {
        *self.zero.lock().unwrap() = Instant::now();
        self.steam.lock().unwrap().clear();
    }
    fn tell(&self, name: &str) {
        let total = self.ms();
        let s = self.steam.lock().unwrap();
        let price = s.iter().find(|c| c.0.contains("price_overview") && c.0.contains("cc=ru")).map_or(0, |c| c.2);
        let last = s.iter().map(|c| c.1).max().unwrap_or(0);
        println!("{name:<34} {total:>6} ms  Steam: {} calls, last start {last} ms, own price at {price} ms", s.len());
    }
}

impl Http for Slow {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        let host = url.split('/').nth(2).unwrap_or("");
        let steam = host.ends_with("steampowered.com");
        if steam && !self.gate.acquire() {
            return Err(NetError::Capped);
        }
        let at = self.ms();
        std::thread::sleep(match host {
            "www.cbr.ru" => self.cbr,
            "plati.market" | "plati.io" => Duration::from_millis(900),
            "store.epicgames.com" => Duration::from_millis(500),
            _ => self.steam_ms,
        });
        let r = self.inner.get(url);
        if steam {
            self.steam.lock().unwrap().push((url.to_string(), at, self.ms()));
        }
        r
    }
}

fn fx(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn price(cur: &str) -> Vec<u8> {
    format!(r#"{{"1245620":{{"success":true,"data":{{"price_overview":{{"currency":"{cur}","initial":359900,"final":359900,"discount_percent":0}}}}}}}}"#)
        .into_bytes()
}

fn shop(root: &Path, name: &str, cbr_ms: u64) -> (Arc<ShopService>, Arc<Slow>, PathBuf) {
    let inner = FakeHttp::new()
        .with_contains("filters=basic,demos", fx("steam_related.json"))
        .with_contains("appdetails?appids=1245620&cc=ru", price("RUB"))
        .with_contains("appdetails?appids=1245620&cc=kz", price("KZT"))
        .with_contains("appdetails?appids=1245620&cc=", price("USD"))
        .with_contains("IStoreBrowseService", fx("steam_items.json"))
        .with_contains("IStoreQueryService", fx("steam_query.json"))
        .with_contains("search/results/?developer=", br#"{"items":[{"name":"x","logo":"https://x/apps/361420/a.jpg"}]}"#.to_vec())
        .with_contains("GetTagList", fx("steam_taglist.json"))
        .with_contains("plati.market/api/search.ashx", fx("plati_search.json"))
        .with_contains("catalog.gog.com", fx("gog_catalog.json"))
        .with_contains("cbr.ru", fx("cbr_xml_daily.xml"));
    let http = Arc::new(Slow {
        inner,
        gate: RateGate::steam(),
        zero: Mutex::new(Instant::now()),
        steam: Mutex::default(),
        cbr: Duration::from_millis(cbr_ms),
        steam_ms: Duration::from_millis(std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(180)),
    });
    let dir = root.join(name);
    let s = ShopService::with_http(&Paths::new(&dir), http.clone());
    s.set_settings(ShopSettings { region: "RU".into(), ..Default::default() }).unwrap();
    (Arc::new(s), http, dir)
}

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("empty temp dir"));
    let owned = Owned::default();
    let (s, h, _) = shop(&root, "page", 150);
    s.rates();
    h.restart();
    let _ = s.game_page_lang(KEY, None, "ru", &owned).unwrap();
    h.tell("page with its regions, cold");
    let (s, h, _) = shop(&root, "short", 150);
    s.rates();
    h.restart();
    let _ = s.game_page_as(PageAsk::Short, KEY, None, "ru", &owned).unwrap();
    h.tell("page, cold");
    h.restart();
    let _ = s.game_page_as(PageAsk::Disk, KEY, None, "ru", &owned).unwrap();
    h.tell("the same from the disk");
    h.restart();
    let _ = s.regions(KEY).unwrap();
    h.tell("the row of other regions, cold");
    h.restart();
    let _ = s.related(KEY, "ru", &owned).unwrap();
    h.tell("second screen, cold");
    h.restart();
    let _ = s.wishlist_add(KEY, "ELDEN RING", &owned).unwrap();
    h.tell("wishlist, prices known");
    let (s, h, _) = shop(&root, "wish", 150);
    s.rates();
    h.restart();
    let _ = s.wishlist_add(KEY, "ELDEN RING", &owned).unwrap();
    h.tell("wishlist, cold");
    let (s, h, _) = shop(&root, "cbr", 10_000);
    h.restart();
    let _ = s.catalog_meta("ru").unwrap();
    h.tell("first command, cbr.ru blocked");
}
