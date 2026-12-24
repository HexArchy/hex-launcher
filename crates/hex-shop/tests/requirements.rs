//! Reads several hundred real requirement texts (`fixtures/requirements.json`, collected in December 2026 from the public pages of 277
//! games) and holds the share that is understood. `cargo run -p hex-shop --example fit_survey` prints the whole picture.

use hex_shop::fit::{self, req, Asks, Level, Machine, Os};
use serde_json::Value;

fn lines(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

#[test]
fn most_real_texts_are_understood() {
    let list: Vec<Value> = serde_json::from_str(include_str!("fixtures/requirements.json")).unwrap();
    let (mut memory, mut graphics, mut processor) = ((0, 0), (0, 0), (0, 0));
    for g in &list {
        let os = match g["os"].as_str() {
            Some("macos") => Os::Macos,
            Some("linux") => Os::Linux,
            _ => Os::Windows,
        };
        for part in ["min", "rec"] {
            let b = req::read(&lines(&g[part]), os);
            let note = |n: &mut (u32, u32), says: bool, ok: bool| *n = (n.0 + u32::from(says && ok), n.1 + u32::from(says));
            note(&mut memory, b.says_memory, b.memory.is_some());
            note(&mut graphics, b.says_graphics, b.graphics.is_some());
            note(&mut processor, b.says_cpu, !b.cpus.is_empty());
        }
    }
    for (what, (ok, all), floor) in [("memory", memory, 97), ("graphics", graphics, 95), ("processor", processor, 96)] {
        assert!(all > 700 && ok * 100 >= all * floor, "{what}: {ok} of {all}");
    }
}

/// A computer that is better in everything is never told less.
#[test]
fn a_better_computer_never_gets_a_worse_answer() {
    let list: Vec<Value> = serde_json::from_str(include_str!("fixtures/requirements.json")).unwrap();
    let pc = |cpu: &str, gpu: &str, vram: u64, ram: u32| Machine {
        ram_gb: Some(ram),
        free_gb: Some(900),
        os_version: (10, 0, 26100),
        ..Machine::new(Os::Windows, Some(cpu), &[(gpu.to_string(), Some(vram << 30))])
    };
    let weak = pc("Intel(R) Core(TM) i5-4460 CPU @ 3.20GHz", "NVIDIA GeForce GTX 960", 2, 8);
    let strong = pc("AMD Ryzen 7 7800X3D 8-Core Processor", "NVIDIA GeForce RTX 4090", 24, 64);
    let mut no = 0;
    for g in list.iter().filter(|g| g["os"] == "windows") {
        let asks = Asks::read(&lines(&g["min"]), &lines(&g["rec"]), Os::Windows, None);
        let (Some(a), Some(b)) = (fit::judge(&weak, &asks), fit::judge(&strong, &asks)) else { continue };
        no += u32::from(a.level == Level::No);
        assert!(b.level != Level::No && b.level != Level::Below, "{}: {b:?}", g["id"]);
        assert!(a.level != Level::Well || matches!(b.level, Level::Well | Level::Enough), "{}: {a:?} {b:?}", g["id"]);
    }
    assert!(no > 50, "{no}");
}
