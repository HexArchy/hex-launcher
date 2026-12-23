//! How much of real requirement texts is understood: `cargo run -p hex-shop --example fit_survey [-- gaps|all|judge]`.
//! Reads `tests/fixtures/requirements.json`; `gaps` lists every line that was not understood, `all` every reading next to its text,
//! `judge` what a few typical computers are told, and where a page contradicts itself.

use hex_shop::fit::{self, req, Asks, Machine, Os};
use serde_json::Value;
use std::collections::BTreeMap;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let list: Vec<Value> = serde_json::from_str(include_str!("../tests/fixtures/requirements.json")).expect("fixture");
    let lines = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    if mode == "judge" {
        return judge_all(&list);
    }
    let mut rates: BTreeMap<(String, &str), (u32, u32)> = BTreeMap::new();
    for g in &list {
        let os = match g["os"].as_str() {
            Some("macos") => Os::Macos,
            Some("linux") => Os::Linux,
            _ => Os::Windows,
        };
        let lang = if g["lang"] == "english" || g["lang"] == "russian" { g["lang"].as_str().unwrap_or("") } else { "other" };
        for part in ["min", "rec"] {
            let text = lines(&g[part]);
            if text.is_empty() {
                continue;
            }
            let b = req::read(&text, os);
            let has = |keys: &[&str]| text.iter().find(|l| keys.iter().any(|k| l.to_lowercase().starts_with(k))).cloned();
            let mut note = |what: &'static str, line: Option<String>, ok: bool, read: String| {
                let Some(line) = line else { return };
                let r = rates.entry((format!("{:?} {lang}", os), what)).or_default();
                r.0 += u32::from(ok);
                r.1 += 1;
                if mode == "all" || (mode == "gaps" && !ok) {
                    println!("{} {} {part} {what} | {line} | {read}", g["id"], g["lang"].as_str().unwrap_or(""));
                }
            };
            note(
                "memory",
                has(&["memory", "оперативная", "arbeitsspeicher", "mémoire", "memoria", "memória", "pamięć", "内存"]),
                b.memory.is_some(),
                format!("{:?}", b.memory),
            );
            note(
                "disk",
                has(&["storage", "hard", "место", "speicherplatz", "espace", "almacen", "armazen", "miejsce", "存储"]),
                b.disk.is_some(),
                format!("{:?}", b.disk),
            );
            let cpus: Vec<_> = b.cpus.iter().map(|c| (c.rank.lo, c.rank.hi)).collect();
            note(
                "processor",
                has(&["processor", "процессор", "prozessor", "processeur", "procesador", "processador", "procesor", "处理器"]),
                !cpus.is_empty(),
                format!("{cpus:?}"),
            );
            let g2 = b
                .graphics
                .as_ref()
                .map(|g| (g.cards.iter().map(|c| (c.rank.lo, c.rank.hi, c.vram)).collect::<Vec<_>>(), g.vram, g.any, g.feature, g.no_integrated));
            note(
                "graphics",
                has(&["graphics", "video card", "видеокарта", "grafik", "graphiques", "gráficos", "placa", "karta", "显卡"]),
                b.graphics.is_some(),
                format!("{g2:?}"),
            );
            if os != Os::Linux {
                note("system", has(&["os", "ос", "betriebs", "syst", "so:", "so *", "操作"]), b.os.is_some(), format!("{:?}", b.os));
            }
        }
    }
    println!("{:<18} {:<10} understood", "", "");
    for ((who, what), (ok, all)) in rates {
        println!("{who:<18} {what:<10} {ok}/{all} = {:.1} %", f64::from(ok) * 100.0 / f64::from(all));
    }
}

/// Name, processor, cards with GB of their own, memory.
type Pc = (&'static str, &'static str, &'static [(&'static str, u64)], u32);
const PCS: [Pc; 7] = [
    ("office laptop", "Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz", &[("Intel(R) UHD Graphics 620", 0)], 8),
    ("old desktop", "Intel(R) Core(TM) i5-4460  CPU @ 3.20GHz", &[("NVIDIA GeForce GTX 960", 2)], 8),
    ("middle", "AMD Ryzen 5 3600 6-Core Processor", &[("NVIDIA GeForce GTX 1660 SUPER", 6)], 16),
    ("gaming laptop", "13th Gen Intel(R) Core(TM) i7-13620H", &[("Intel(R) UHD Graphics", 0), ("NVIDIA GeForce RTX 4060 Laptop GPU", 8)], 16),
    ("strong", "AMD Ryzen 7 7800X3D 8-Core Processor", &[("NVIDIA GeForce RTX 4080", 16)], 32),
    ("handheld", "AMD Ryzen Z1 Extreme", &[("AMD Radeon(TM) Graphics", 0)], 16),
    ("new, unknown", "AMD Ryzen 7 5800X 8-Core Processor", &[("NVIDIA GeForce RTX 6090", 32)], 32),
];

fn judge_all(list: &[Value]) {
    let lines = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    for (name, cpu, gpus, ram) in PCS {
        let gpus: Vec<_> = gpus.iter().map(|g| (g.0.to_string(), Some(g.1 << 30))).collect();
        let m = Machine { ram_gb: Some(ram), free_gb: Some(400), os_version: (10, 0, 26100), ..Machine::new(Os::Windows, Some(cpu), &gpus) };
        let mut count: BTreeMap<String, u32> = BTreeMap::new();
        let mut seen: BTreeMap<u64, String> = BTreeMap::new();
        for g in list.iter().filter(|g| g["os"] != "macos" && g["os"] != "linux") {
            let a = Asks::read(&lines(&g["min"]), &lines(&g["rec"]), Os::Windows, g["year"].as_u64().map(|y| y as u32));
            let v = fit::judge(&m, &a);
            let said = v.as_ref().map_or("nothing to compare".into(), |v| format!("{:?} {:?}", v.level, v.parts));
            if g["lang"] == "english" {
                *count.entry(v.map_or("-".into(), |v| format!("{:?}", v.level))).or_default() += 1;
                println!("{name} | {} | {said}", g["id"]);
            }
            let id = g["id"].as_u64().unwrap_or(0);
            if let Some(other) = seen.insert(id, said.clone()).filter(|o| *o != said) {
                println!("LANGUAGES {name} | {id} {} | {other} | {said}", g["lang"]);
            }
        }
        println!("TOTAL {name}: {count:?}");
    }
    for g in list {
        let os = if g["os"] == "macos" { Os::Macos } else { Os::Windows };
        let (min, rec) = (lines(&g["min"]), lines(&g["rec"]));
        let (a, b) = (req::read(&min, os), req::read(&rec, os));
        let lo = |b: &req::Block| b.graphics.as_ref().and_then(|g| g.cards.iter().map(|c| c.rank.lo).min());
        let cpu = |b: &req::Block| b.cpus.iter().map(|c| c.rank.lo).min();
        let less = |x: Option<f32>, y: Option<f32>| x.zip(y).is_some_and(|(x, y)| y < x);
        let part = |what: &str, bad: bool| {
            if bad {
                println!("CONTRA {what} {} {} {}\n   {min:?}\n   {rec:?}", g["id"], g["os"], g["lang"]);
            }
        };
        part("memory", less(a.memory, b.memory));
        part("disk", less(a.disk, b.disk));
        part("graphics", lo(&a).zip(lo(&b)).is_some_and(|(x, y)| y < x));
        part("processor", cpu(&a).zip(cpu(&b)).is_some_and(|(x, y)| y < x));
    }
}
