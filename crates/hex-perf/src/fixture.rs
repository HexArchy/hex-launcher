//! The data folder the app runs on (a throw-away copy, never the user's real one).
use crate::cdp::Res;
use serde_json::{json, Value};
use std::path::Path;

fn copy_dir(from: &Path, to: &Path) -> Res<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// `real`: a data folder with a real library (art paths point at existing files, which are only read); only the small files are copied.
/// Otherwise `tests/e2e/fixture` is multiplied into `games` fake games without art.
pub fn prepare(root: &Path, real: Option<&Path>, work: &Path, games: usize, tray: bool) -> Res<()> {
    // display-size copies made by an earlier run stay: they are a cache of the app, and a steady state without them is not what a user has
    let keep = work.with_file_name("thumbs-keep");
    let _ = std::fs::remove_dir_all(&keep);
    let _ = std::fs::rename(work.join("thumbs"), &keep);
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work)?;
    let _ = std::fs::rename(&keep, work.join("thumbs"));
    if let Some(src) = real {
        for f in ["library.json", "settings.json", "notifications.json", "ea-offers.json", "extras.json"] {
            if src.join(f).exists() {
                std::fs::copy(src.join(f), work.join(f))?;
            }
        }
        for d in ["shop", "store-cache", "wallpapers"] {
            if src.join(d).exists() {
                copy_dir(&src.join(d), &work.join(d))?;
            }
        }
    } else {
        let fx = root.join("tests/e2e/fixture");
        std::fs::copy(fx.join("settings.json"), work.join("settings.json"))?;
        let mut lib: Value = serde_json::from_str(&std::fs::read_to_string(fx.join("library.json"))?)?;
        let scanned = lib["scanned"].as_object().cloned().unwrap_or_default();
        let tpl: Vec<Value> = scanned.values().cloned().collect();
        // HEX_PERF_ART=<folder with pictures>: every game gets one of them as square art, cover and hero (read in place, never written)
        let art: Vec<String> = std::env::var("HEX_PERF_ART")
            .ok()
            .and_then(|d| std::fs::read_dir(d).ok())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "png" || x == "jpg"))
                    .map(|p| p.to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let mut out = serde_json::Map::new();
        for i in 0..games {
            let mut g = tpl[i % tpl.len()].clone();
            let id = 3_000_000 + i;
            g["nativeId"] = json!(id.to_string());
            g["title"] = json!(format!("Perf Game {i:03} {}", ["Meridian", "Harbor", "Courier", "Rally", "Ashes"][i % 5]));
            g["lastPlayed"] = json!(1_797_000_000i64 - (i as i64) * 3600);
            g["installed"] = json!(i % 4 != 3);
            if !art.is_empty() {
                let a = &art[i % art.len()];
                g["square"] = json!(a);
                g["cover"] = json!(a);
                g["hero"] = json!(a);
            }
            out.insert(format!("steam:{id}"), g);
        }
        lib["scanned"] = Value::Object(out);
        std::fs::write(work.join("library.json"), serde_json::to_string(&lib)?)?;
    }
    // settings that keep the run deterministic: no rescan, no art download, nothing that talks to the network
    let p = work.join("settings.json");
    let mut s: Value = serde_json::from_str(&std::fs::read_to_string(&p)?)?;
    for (k, v) in [
        ("rescanOnStart", json!(false)),
        ("downloadArt", json!(false)),
        ("setupDone", json!(true)),
        ("view", json!("home")),
        ("reduceMotion", json!(false)),
        ("language", json!("en")),
        ("tray", json!(tray)),
    ] {
        s["settings"][k] = v;
    }
    std::fs::write(&p, serde_json::to_string_pretty(&s)?)?;
    Ok(())
}
