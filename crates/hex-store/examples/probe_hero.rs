//! Live check of the Xbox / PSN wide-hero lookup for one title, printing every step.
//!   cargo run -p hex-store --example probe_hero -- "VALORANT"
use hex_store::squareart::*;
fn main() {
    let title = std::env::args().nth(1).expect("title");
    let net = HttpNet::new().unwrap();
    let q = store_query(&title);
    println!("query: {q}");
    match net.get(&suggest_url(&q)) {
        Err(_) => println!("suggest: error"),
        Ok(b) => {
            let sug = parse_suggest(&b);
            for s in &sug {
                println!("  suggest: {:?}", s);
            }
            match pick_match(&q, &sug, false) {
                None => println!("xbox: NO MATCH"),
                Some(h) => {
                    println!("xbox match: {} {}", h.title, h.id);
                    match net.get(&product_url(&h.id)) {
                        Err(_) => println!("product: error"),
                        Ok(pb) => match parse_hero_art(&pb, &q, false) {
                            None => {
                                println!("xbox: no hero art in product; images:");
                                let v: serde_json::Value = serde_json::from_slice(&pb).unwrap_or_default();
                                for i in v["Products"][0]["LocalizedProperties"][0]["Images"].as_array().into_iter().flatten() {
                                    println!("    {} {}x{}", i["ImagePurpose"], i["Width"], i["Height"]);
                                }
                            }
                            Some(u) => {
                                println!("xbox hero url: {u}");
                                println!("usable: {}", net.get(&u).ok().and_then(|b| usable_hero(&b)).is_some());
                            }
                        },
                    }
                }
            }
        }
    }
    match net.get(&psn_search_url(&q)) {
        Err(_) => println!("psn search: error"),
        Ok(b) => match parse_psn_id(&b, &q) {
            None => println!("psn: NO MATCH"),
            Some(id) => {
                println!("psn id {id}");
                if let Ok(c) = net.get(&psn_container_url(&id)) {
                    match parse_psn_hero(&c) {
                        None => println!("psn: no hero"),
                        Some(u) => {
                            println!("psn hero url: {u}");
                            println!("usable: {}", net.get(&u).ok().and_then(|b| usable_hero(&b)).is_some());
                        }
                    }
                }
            }
        },
    }
}
