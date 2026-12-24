use super::*;

fn lines(s: &str) -> Vec<String> {
    s.split('|').map(|l| l.trim().to_string()).collect()
}
fn pc(cpu: &str, gpu: &str, vram: u64, ram: u32) -> Machine {
    let gpus: Vec<_> = gpu.split('+').map(|g| (g.trim().to_string(), Some(vram << 30))).collect();
    Machine { ram_gb: Some(ram), free_gb: Some(500), os_version: (10, 0, 26100), ..Machine::new(Os::Windows, Some(cpu), &gpus) }
}
fn says(m: &Machine, min: &str, rec: &str) -> Verdict {
    judge(m, &Asks::read(&lines(min), &lines(rec), m.os, Some(2022))).unwrap()
}

const MIN: &str = "OS: Windows 10 | Processor: INTEL CORE I5-8400 or AMD RYZEN 3 3300X | Memory: 12 GB RAM | Graphics: NVIDIA GEFORCE GTX 1060 3 GB or AMD RADEON RX 580 4 GB | Storage: 60 GB available space";
const REC: &str = "OS: Windows 10/11 | Processor: INTEL CORE I7-8700K or AMD RYZEN 5 3600X | Memory: 16 GB RAM | Graphics: NVIDIA GEFORCE GTX 1070 8 GB or AMD RADEON RX VEGA 56 8 GB | Storage: 60 GB available space";

#[test]
fn one_answer_for_every_kind_of_pc() {
    let good = says(&pc("AMD Ryzen 7 5800X 8-Core Processor", "NVIDIA GeForce RTX 3070", 8, 32), MIN, REC);
    assert_eq!(good.level, Level::Well);
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce GTX 1060 6GB", 6, 32), MIN, REC);
    assert_eq!((v.level, v.parts), (Level::Below, vec![Part::Graphics]));
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 8), MIN, REC);
    assert_eq!((v.level, v.parts, v.need, v.have), (Level::No, vec![Part::Memory], Some(12.0), Some(8.0)));
    let v = says(&pc("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz", "Intel(R) UHD Graphics 620", 1, 16), MIN, REC);
    assert_eq!((v.level, v.parts), (Level::No, vec![Part::Graphics]));
    let v = says(&pc("Intel(R) Core(TM) i5-2500K CPU @ 3.30GHz", "NVIDIA GeForce RTX 3070", 8, 16), MIN, REC);
    assert_eq!((v.level, v.parts), (Level::No, vec![Part::Processor]));
    let full = Machine { free_gb: Some(20), ..pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 32) };
    assert_eq!(says(&full, MIN, REC).parts, vec![Part::Disk]);
}

#[test]
fn what_is_not_known_is_never_a_yes_or_a_no() {
    let v = says(&pc("AMD Ryzen 7 5800X", "Moore Threads MTT S80", 48, 32), MIN, REC);
    assert_eq!((v.level, v.parts), (Level::Partly, vec![Part::Graphics]));
    // a known weak one next to it does not turn it into a no
    let v = says(&pc("AMD Ryzen 7 5800X", "Intel(R) UHD Graphics 620 + Moore Threads MTT S80", 48, 32), MIN, REC);
    assert_eq!(v.level, Level::Partly);
    let v = says(&pc("Intel(R) Xeon(R) CPU E5-2680 v4", "NVIDIA GeForce RTX 3070", 8, 32), MIN, REC);
    assert_eq!((v.level, v.parts), (Level::Partly, vec![Part::Processor]));
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 32), "Memory: tba | Graphics: tba | Processor: Intel Core i5-8400", "");
    assert_eq!((v.level, v.parts), (Level::Partly, vec![Part::Memory, Part::Graphics]));
    let arm = Machine { arm: true, ..pc("Snapdragon(R) X Elite - X1E80100", "Qualcomm(R) Adreno(TM) X1-85 GPU", 0, 32) };
    assert_eq!(says(&arm, "Memory: 4 GB RAM | Graphics: Intel HD 4000 | Processor: Dual core 2 GHz", "").level, Level::Unsure);
    assert!(judge(&arm, &Asks::read(&lines("OS: Windows 7"), &[], Os::Windows, None)).is_none());
}

#[test]
fn two_cards_and_a_laptop() {
    let v = says(&pc("AMD Ryzen 7 5800X", "Intel(R) UHD Graphics 770 + NVIDIA GeForce RTX 3070", 8, 32), MIN, REC);
    assert_eq!(v.level, Level::Well, "the better of the two draws");
    let v = says(&pc("AMD Ryzen 7 5800H with Radeon Graphics", "AMD Radeon(TM) Graphics + NVIDIA GeForce RTX 3050 Laptop GPU", 4, 16), MIN, REC);
    assert_eq!(v.level, Level::Partly, "between the two classes of the minimum");
}

#[test]
fn a_computer_newer_than_the_tables_is_never_too_weak() {
    let top = MIN.replace("GTX 1060 3 GB", "RTX 5080 16 GB").replace("RX 580", "RX 9070 XT").replace("I5-8400", "I9-14900K");
    for (cpu, gpu) in [
        ("AMD Ryzen 9 11950X 16-Core Processor", "NVIDIA GeForce RTX 6090"),
        ("Intel(R) Core(TM) Ultra 5 335", "Intel(R) Graphics"),
        ("Intel(R) Core(TM) Ultra 7 465K", "NVIDIA GeForce RTX 7060"),
        ("AMD Ryzen AI 9 HX 670", "AMD Radeon(TM) Graphics"),
        ("AMD Ryzen AI 9 HX 670", "AMD Radeon 990M Graphics + AMD Radeon RX 10060 XT"),
    ] {
        for (min, rec) in [(MIN, REC), (&top, "")] {
            let v = says(&pc(cpu, gpu, 16, 32), min, rec);
            assert_ne!(v.level, Level::No, "{cpu}, {gpu}: {v:?}");
            assert!(v.level != Level::Below, "{cpu}, {gpu}: {v:?}");
        }
    }
    let m = pc("Intel(R) Core(TM) Ultra 7 465K", "NVIDIA GeForce RTX 7060", 12, 32);
    assert_eq!((says(&m, MIN, REC).level, m.newer), (Level::Well, vec![Part::Processor, Part::Graphics]));
    assert_eq!(says(&pc("Intel(R) Core(TM) Ultra 7 465K", "NVIDIA GeForce RTX 7060", 12, 8), MIN, REC).parts, vec![Part::Memory], "what is counted stays a no");
}

#[test]
fn only_a_minimum() {
    let small = "OS: Windows 7 | Processor: Dual Core 2 GHz | Memory: 4 GB RAM | Graphics: Intel HD Graphics 4000 | Storage: 500 MB available space";
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 32), small, "");
    assert_eq!(v.level, Level::Well, "far above it");
    let v = says(&pc("Intel(R) Core(TM) i5-8250U CPU @ 1.60GHz", "Intel(R) UHD Graphics 620", 1, 8), small, "");
    assert_eq!(v.level, Level::Enough);
    // a game that needs a card of its own
    let v =
        says(&pc("Intel(R) Core(TM) i5-8250U", "Intel(R) UHD Graphics 620", 1, 8), "Memory: 4 GB RAM | Graphics: Dedicated graphics card with DirectX 11", "");
    assert_eq!(v.level, Level::Partly);
}

#[test]
fn memory_of_the_card() {
    let need = "Memory: 8 GB RAM | Graphics: GTX 1060 6 GB or RX 580 8 GB";
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce GTX 1650 SUPER", 4, 16), need, "");
    assert_eq!((v.level, v.parts), (Level::No, vec![Part::VideoMemory]));
    let v = says(&pc("AMD Ryzen 7 5800X", "NVIDIA GeForce GTX 1060 6GB", 6, 16), need, "");
    assert_eq!(v.level, Level::Enough);
}

#[test]
fn windows_11_and_macs() {
    let ten = Machine { os_version: (10, 0, 19045), ..pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 32) };
    assert_eq!(says(&ten, &MIN.replace("Windows 10", "Windows 11"), REC).parts, vec![Part::System]);
    assert_eq!(says(&ten, MIN, REC).level, Level::Well);
    let mac = Machine {
        os_version: (15, 2, 0),
        ram_gb: Some(16),
        arm: true,
        free_gb: Some(100),
        ..Machine::new(Os::Macos, Some("Apple M2"), &[("Apple M2".into(), None)])
    };
    let v = says(
        &mac,
        "OS: macOS 12 | Processor: Apple M1 | Memory: 8 GB RAM | Graphics: Apple M1",
        "OS: macOS 13 | Processor: Apple M1 Pro | Memory: 16 GB RAM | Graphics: Apple M1 Pro",
    );
    assert_eq!((v.level, v.parts), (Level::Below, vec![Part::Graphics]));
    assert_eq!(says(&mac, "OS: OS X 10.7 | Processor: Intel Core i5 | Memory: 4 GB RAM", "").level, Level::Unsure);
    assert_eq!(says(&mac, "OS: macOS 26 | Memory: 4 GB RAM", "").parts, vec![Part::System]);
    // a Windows game through CrossOver: memory counts, the PC's processor names do not
    let a = Asks::read(&lines("OS: Windows 11 | Processor: Intel Core i9-13900K | Memory: 16 GB RAM | Graphics: GTX 960 4 GB"), &[], Os::Windows, None);
    assert_eq!(shortage(&mac, &a), None);
    assert_eq!(shortage(&Machine { ram_gb: Some(8), ..mac }, &a).unwrap().parts, vec![Part::Memory]);
}

#[test]
fn a_page_that_contradicts_itself() {
    let v = says(
        &pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 2060", 6, 16),
        "Memory: 16 GB RAM | Graphics: RTX 2060 | Processor: Ryzen 5 3600",
        "Memory: 8 GB RAM | Graphics: GTX 960 | Processor: Ryzen 5 1600",
    );
    assert_eq!(v.level, Level::Enough);
}

#[test]
fn memory_as_sold_and_years() {
    let gb = |g: f64| sold_memory((g * f64::from(1u32 << 30)) as u64);
    assert_eq!((gb(15.9), gb(14.5), gb(13.9), gb(7.7), gb(31.8), gb(16.0)), (Some(16), Some(16), Some(16), Some(8), Some(32), Some(16)));
    assert_eq!((year_of("11 Sep, 2017"), year_of("Coming soon")), (Some(2017), None));
}

#[test]
fn only_a_recommendation() {
    let strong = pc("AMD Ryzen 7 5800X", "NVIDIA GeForce RTX 3070", 8, 32);
    assert_eq!(says(&strong, "OS: Windows 10", REC).level, Level::Well);
    let weak = pc("Intel(R) Core(TM) i5-8250U", "Intel(R) UHD Graphics 620", 1, 8);
    assert_eq!(says(&weak, "OS: Windows 10", REC).level, Level::Unsure, "below a recommendation is not below the minimum");
}
