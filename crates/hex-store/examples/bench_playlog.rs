//! Times what the Statistics screen asks the library for: 5000 games, 20 000 sessions.
//!   cargo run --release -p hex-store --example bench_playlog -- <empty temp folder>
use hex_core::{ScannedGame, Session, Source};
use hex_store::zone::Zone;
use hex_store::{now_unix, playlog, wrapup, Paths, Store};
use std::time::Instant;

fn main() {
    let Some(root) = std::env::args().nth(1) else { return eprintln!("usage: bench_playlog <temp-folder>") };
    let mut st = Store::open(Paths::new(root)).unwrap();
    let games = (0..5000).map(|i| ScannedGame::new(Source::Steam, i.to_string(), format!("Game number {i}: the story"), i % 3 == 0)).collect();
    st.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info: Default::default(), result: Ok(games) }]).unwrap();
    let now = now_unix();
    for n in 0..20_000i64 {
        let start = now - n * 1800 - 7200;
        st.user_state_mut(&format!("steam:{}", (n * 7919) % 600)).unwrap().sessions.push(Session { start, secs: 1500 });
    }
    let time = |name: &str, f: &mut dyn FnMut() -> usize| {
        let mut v: Vec<f64> = (0..15)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(f());
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        v.sort_by(f64::total_cmp);
        println!("{name}: median {:.2} ms, best {:.2} ms", v[7], v[0]);
    };
    let zone = Zone::fixed(180);
    time("play_log", &mut || st.play_log().rows.len());
    let log = st.play_log();
    time("history", &mut || playlog::history(&log, &zone, 60, None).days.len());
    time("years", &mut || wrapup::years(&log, &zone, now).len());
}
