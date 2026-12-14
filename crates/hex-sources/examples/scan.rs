//! Prints what every adapter finds on this PC (read-only). Run: `cargo run -p hex-sources --example scan`.
use hex_core::{Game, UserState};
use hex_sources::{all_sources, normalize_title, scan_all};

fn fmt_size(b: u64) -> String {
    format!("{:.1} GB", b as f64 / 1_073_741_824.0)
}

fn main() {
    let sources = all_sources();
    let reports = scan_all(&sources);
    let verbose = std::env::args().any(|a| a == "-v" || a == "--verbose");
    let mut all = Vec::new();
    for (s, r) in sources.iter().zip(&reports) {
        println!(
            "== {} | launcher installed: {} | exe: {}",
            r.source.display_name(),
            r.info.installed,
            r.info.exe.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into())
        );
        match &r.result {
            Err(e) => println!("   ERROR: {e}"),
            Ok(games) => {
                let inst = games.iter().filter(|g| g.installed).count();
                println!("   {} games, {} installed", games.len(), inst);
                for g in games {
                    if !verbose && !g.installed {
                        continue;
                    }
                    let game = Game::merge(g.clone(), &UserState::default());
                    let launch = if g.installed { s.launch_cmd(&game).ok() } else { None };
                    println!(
                        "   [{}] {} ({})  size={} play={}h dir={}",
                        if g.installed { "x" } else { " " },
                        g.title,
                        g.id(),
                        g.size_bytes.map(fmt_size).unwrap_or_else(|| "-".into()),
                        g.playtime_secs / 3600,
                        g.install_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "-".into())
                    );
                    if verbose {
                        println!(
                            "       key='{}' cover={} hero={} logo={} icon={} exeHint={:?} last={:?}",
                            normalize_title(&g.title),
                            g.cover.is_some(),
                            g.hero.is_some(),
                            g.logo.is_some(),
                            g.icon.is_some(),
                            g.exe_hint,
                            g.last_played
                        );
                    }
                    if let Some(l) = launch {
                        println!("       launch: {}", serde_json::to_string(&l).unwrap());
                    }
                }
                all.extend(games.iter().cloned());
            }
        }
        if let Ok(c) = s.open_launcher_cmd() {
            println!("   open launcher: {}", serde_json::to_string(&c).unwrap());
        }
    }
    // same game in several launchers
    let mut by_key: std::collections::BTreeMap<String, Vec<&hex_core::ScannedGame>> = Default::default();
    for g in &all {
        by_key.entry(normalize_title(&g.title)).or_default().push(g);
    }
    println!("== duplicates across launchers");
    for (k, v) in by_key.iter().filter(|(_, v)| v.len() > 1) {
        println!("   '{k}': {}", v.iter().map(|g| format!("{}{}", g.id(), if g.installed { "*" } else { "" })).collect::<Vec<_>>().join("  "));
    }
    // the detection report the app writes to its log (`-r`)
    if std::env::args().any(|a| a == "-r" || a == "--report") {
        println!("== detection report\n{}", hex_sources::report::render());
    }
}
