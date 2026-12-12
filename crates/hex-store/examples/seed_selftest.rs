//! Fills a SELFTEST data folder (never the real one) with a play log and one hidden game, so the Stats screen
//! (per-day chart, top games, year in review) and the "Скрытые" segment can be checked in screenshots.
//! cargo run -p hex-store --example seed_selftest -- <data-root>
//! Does nothing when the folder already has sessions / a hidden game. The root is required: there is no default.
use hex_core::Session;
use hex_store::{now_unix, Paths, Store};

fn main() {
    let Some(root) = std::env::args().nth(1) else { return eprintln!("usage: seed_selftest <data-root>") };
    let mut st = Store::open(Paths::new(root)).unwrap();
    let games = st.games();
    let pool: Vec<_> = games.iter().filter(|g| g.installed && !g.hidden).take(12).collect();
    if st.all_sessions().is_empty() && !pool.is_empty() {
        let now = now_unix();
        let mut seed: u64 = 7;
        let mut rnd = move || {
            seed = (seed.wrapping_mul(1103515245).wrapping_add(12345)) & 0x7fff_ffff;
            seed as f64 / 2147483647.0
        };
        let mut n = 0;
        for d in 0..430i64 {
            if rnd() < 0.42 && d > 1 {
                continue;
            }
            for _ in 0..(1 + (rnd() < 0.3) as usize) {
                let g = pool[(rnd() * rnd() * pool.len() as f64) as usize];
                let mins = 20.0 + rnd() * if rnd() < 0.15 { 260.0 } else { 110.0 };
                let start = now - d * 86_400 - (rnd() * 14.0 * 3600.0) as i64 - 1800;
                st.record_session(&g.id, Session { start, secs: (mins * 60.0) as u64 }).unwrap();
                n += 1;
            }
        }
        println!("recorded {n} sessions");
    }
    if !games.iter().any(|g| g.hidden) {
        if let Some(g) = games.iter().filter(|g| !g.installed && !g.favorite).nth(3) {
            st.set_hidden(&g.id, true).unwrap();
            println!("hidden: {}", g.title);
        }
    }
}
