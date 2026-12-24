//! Which places "Guides and maps" finds for real games: `cargo run -p hex-shop --example guides_probe -- <cache folder> [ru] < numbers`.
//! One Steam app number (or the title of a launcher game) a line. Asks Steam and Wikidata, slowly, and nobody else.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use hex_shop::cache::Cache;
use hex_shop::guides::{facts, guides, known_id, places, Facts, Id, Known};
use hex_shop::net::{Http, UreqHttp};
use std::io::BufRead;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cache, ru, now) = (Cache::new(&args[0]), args.iter().any(|a| a == "ru"), hex_store::now_unix());
    let http = UreqHttp::new().unwrap();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let line = line.trim();
        let Some(id) = line.parse().ok().map(Id::Steam).or_else(|| known_id(line)) else { continue };
        let (f, no_facts) = facts(Some(&http), &cache, id, now);
        let steam = match id {
            Id::Steam(app) => {
                let site = http
                    .get(&format!("https://store.steampowered.com/api/appdetails?appids={app}&l=english"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .and_then(|v| v[app.to_string()]["data"].as_object().cloned());
                let (g, no_guides) = guides(Some(&http), &cache, app, ru, now);
                Some((app, g, no_guides, site))
            }
            Id::Item(_) => None,
        };
        let data = steam.as_ref().and_then(|s| s.3.as_ref());
        let known = Known { site: data.and_then(|d| d["website"].as_str().map(str::to_string)), fixes: None };
        let f = f.unwrap_or_else(Facts::default);
        let list = places(steam.as_ref().and_then(|s| Some((s.0, s.1?))), &f, &known, ru);
        let out = serde_json::json!({
            "id": line, "title": data.and_then(|d| d["name"].as_str()), "item": f.item, "failed": no_facts || steam.as_ref().is_some_and(|s| s.2),
            "website": known.site, "facts": f, "places": list,
        });
        println!("{out}");
        std::thread::sleep(Duration::from_millis(if no_facts { 15_000 } else { 1500 }));
    }
}
