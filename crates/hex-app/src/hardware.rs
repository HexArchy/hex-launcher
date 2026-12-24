//! "Will it run?": this PC (RAM, CPU, GPU) next to the Steam `pc_requirements` of a store game.
//! Memory, video memory and free disk are compared with numbers; CPU / GPU names are shown side by side (models cannot be ranked reliably offline).

use crate::details::{cache_dir, cached_json, html_to_paragraphs, number_with_unit, storage_bytes, DETAILS_TTL};
use hex_shop::{HardwareCheck, HwVerdict, PcSpec, Requirements};
use serde_json::Value;
use tauri::AppHandle;

const GIB: u64 = 1 << 30;

fn gb_ceil(bytes: u64) -> u32 {
    bytes.div_ceil(GIB) as u32
}

/// Text after the first `:` of a requirements line, when the line starts with one of `labels`.
fn labelled<'a>(line: &'a str, low: &str, labels: &[&str]) -> Option<&'a str> {
    let l = low.trim_start_matches(['\u{2022}', '-', ' ']);
    let hit = labels.iter().find(|x| l.starts_with(*x))?;
    let off = line.len() - line.trim_start_matches(['\u{2022}', '-', ' ']).len();
    let rest = &line[off + hit.len()..];
    let rest = rest.trim_start_matches([':', ' ', '\u{a0}']).trim();
    (!rest.is_empty()).then_some(rest)
}

/// One block of Steam's requirements HTML (`minimum` / `recommended`).
pub fn parse_requirements(html: &str) -> Requirements {
    let mut r = Requirements { storage_gb: storage_bytes(html).map(gb_ceil), ..Default::default() };
    for line in html_to_paragraphs(html) {
        let low = line.to_lowercase().replace('\u{451}', "\u{435}");
        // "Memory: 8 GB RAM", "Оперативная память: 8 ГБ"
        if r.ram_gb.is_none() {
            if let Some(rest) = labelled(
                &low,
                &low,
                &[
                    "memory",
                    "arbeitsspeicher",
                    "mémoire vive",
                    "mémoire",
                    "memoria",
                    "memória",
                    "ram",
                    "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430}\u{44f} \u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}",
                    "\u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}",
                    "\u{43e}\u{437}\u{443}",
                ],
            ) {
                r.ram_gb = number_with_unit(rest).map(gb_ceil).filter(|g| (1..=256).contains(g));
            }
        }
        if r.cpu.is_none() {
            r.cpu = labelled(
                &line,
                &low,
                &[
                    "processor",
                    "cpu",
                    "prozessor",
                    "processeur",
                    "procesador",
                    "processador",
                    "\u{43f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{441}\u{43e}\u{440}",
                ],
            )
            .map(clip);
        }
        if r.gpu.is_none() {
            r.gpu = labelled(
                &line,
                &low,
                &[
                    "graphics",
                    "grafikkarte",
                    "grafik",
                    "graphiques",
                    "carte graphique",
                    "gráficos",
                    "tarjeta gráfica",
                    "placa de vídeo",
                    "video card",
                    "gpu",
                    "\u{432}\u{438}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}",
                    "\u{433}\u{440}\u{430}\u{444}\u{438}\u{43a}\u{430}",
                ],
            )
            .map(clip);
        }
    }
    r
}

fn clip(s: &str) -> String {
    s.chars().take(90).collect()
}

fn is_empty(r: &Requirements) -> bool {
    *r == Requirements::default()
}

/// Needed video memory in whole GB, when a GPU requirement line names it ("GTX 1060 3 GB", "... 4GB VRAM").
fn vram_need_gb(gpu: &str) -> Option<u32> {
    let low = gpu.to_lowercase();
    let toks: Vec<&str> = low.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')').filter(|s| !s.is_empty()).collect();
    let mut figures: Vec<u32> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let (num, unit_in_tok) = match t.find(|c: char| !c.is_ascii_digit()) {
            Some(p) if p > 0 => (&t[..p], &t[p..]),
            None => (*t, ""),
            _ => continue,
        };
        let unit = if unit_in_tok.is_empty() { toks.get(i + 1).copied().unwrap_or("") } else { unit_in_tok };
        if matches!(unit, "gb" | "\u{433}\u{431}") {
            if let Some(g) = num.parse::<u32>().ok().filter(|g| (1..=48).contains(g)) {
                figures.push(g);
            }
        }
    }
    // "GTX 1060 (6GB) or RX 580 (4GB)": either card passes, so the smaller figure is the need
    figures.into_iter().min()
}

/// Memory, video memory (when the requirement names it) and free disk are compared with numbers; a value missing on either side is
/// skipped. `Ok` needs at least one comparison made; the worst shortfall wins (RAM, then video memory, then disk).
pub fn verdict(pc: &PcSpec, min: &Requirements) -> HwVerdict {
    let mut judged = false;
    let mut worst: Option<HwVerdict> = None;
    let mut note = |judge: Option<bool>, bad: HwVerdict| {
        if let Some(short) = judge {
            judged = true;
            if short && worst.is_none() {
                worst = Some(bad);
            }
        }
    };
    // +1: Windows hides iGPU/firmware-reserved memory
    note(pc.ram_gb.zip(min.ram_gb).map(|(have, need)| have + 1 < need), HwVerdict::LowRam);
    note(pc.vram_gb.zip(min.gpu.as_deref().and_then(vram_need_gb)).map(|(have, need)| have + 1 < need), HwVerdict::LowGpu);
    note(pc.free_gb.zip(min.storage_gb).map(|(have, need)| have < need), HwVerdict::LowDisk);
    match worst {
        Some(w) => w,
        None if judged => HwVerdict::Ok,
        None => HwVerdict::Unknown,
    }
}

/// Field-wise: the minimum block, with the recommended one filling what it does not state.
fn merged(min: &Requirements, rec: &Requirements) -> Requirements {
    Requirements {
        ram_gb: min.ram_gb.or(rec.ram_gb),
        storage_gb: min.storage_gb.or(rec.storage_gb),
        cpu: min.cpu.clone().or_else(|| rec.cpu.clone()),
        gpu: min.gpu.clone().or_else(|| rec.gpu.clone()),
    }
}

#[cfg(windows)]
fn read_pc() -> PcSpec {
    use winreg::enums::*;
    use winreg::RegKey;
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut pc = PcSpec { ram_gb: ram_gb(), ..PcSpec::default() };
    pc.cpu = lm
        .open_subkey(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0")
        .ok()
        .and_then(|k| k.get_value::<String, _>("ProcessorNameString").ok())
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());
    // display adapters: the one with the most video memory wins (skips the basic / remote adapters)
    if let Ok(class) = lm.open_subkey(r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}") {
        let mut best: Option<(u64, String)> = None;
        for name in class.enum_keys().flatten().filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit())) {
            let Ok(k) = class.open_subkey(&name) else { continue };
            let Ok(desc) = k.get_value::<String, _>("DriverDesc") else { continue };
            if desc.contains("Basic Display") || desc.contains("Remote Display") || desc.contains("Virtual") {
                continue;
            }
            let vram: u64 = k.get_value::<u64, _>("HardwareInformation.qwMemorySize").unwrap_or(0);
            if best.as_ref().is_none_or(|(v, _)| vram > *v) {
                best = Some((vram, desc));
            }
        }
        if let Some((v, d)) = best {
            pc.gpu = Some(d);
            pc.vram_gb = (v > 0).then(|| ((v as f64) / GIB as f64).round() as u32).filter(|g| *g > 0);
        }
    }
    pc
}

/// Linux / macOS: RAM from the platform; the CPU name from `/proc/cpuinfo` (Linux). No GPU / VRAM yet: the check then says "unknown".
#[cfg(not(windows))]
fn read_pc() -> PcSpec {
    let cpu = std::fs::read_to_string("/proc/cpuinfo").ok().and_then(|t| {
        t.lines().find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).map(|(_, v)| v.split_whitespace().collect::<Vec<_>>().join(" ")))
    });
    PcSpec { ram_gb: ram_gb(), cpu: cpu.filter(|s| !s.is_empty()), ..PcSpec::default() }
}

/// Physical memory (a "16 GB" PC reports ~15.9: round to the nearest GB).
fn ram_gb() -> Option<u32> {
    let bytes = crate::platform::get().system().total_ram_bytes().ok()?;
    Some(((bytes as f64) / GIB as f64).round() as u32).filter(|g| *g > 0)
}

/// Free space (whole GB, rounded down) on the drive of `path`, `None` when it cannot be read.
fn free_gb_at(path: &std::path::Path) -> Option<u32> {
    let free = crate::platform::get().system().free_bytes(path).ok()?;
    Some((free / GIB) as u32).filter(|g| *g > 0)
}

/// Free space where games go: the Steam folder's drive, else the system drive.
fn install_drive_free_gb(app: &AppHandle) -> Option<u32> {
    use tauri::Manager;
    let steam = hex_store::steamart::steam_root_from(&app.state::<crate::state::AppState>().sources);
    steam.and_then(|p| free_gb_at(&p)).or_else(|| {
        if cfg!(windows) {
            std::env::var_os("SystemDrive").and_then(|d| free_gb_at(&std::path::PathBuf::from(format!("{}\\", d.to_string_lossy()))))
        } else {
            crate::platform::get().paths().home_dir().and_then(|h| free_gb_at(&h))
        }
    })
}

pub fn pc_spec() -> PcSpec {
    static PC: std::sync::OnceLock<PcSpec> = std::sync::OnceLock::new();
    PC.get_or_init(read_pc).clone()
}

fn check_blocking(app: &AppHandle, key: &str) -> Option<HardwareCheck> {
    let appid = hex_shop::steam_app_id(key)?;
    let dir = cache_dir(app)?;
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&l=english");
    let body = cached_json(dir.join(format!("{appid}-english.json")), DETAILS_TTL, &url).ok()?;
    let req = body.get(appid.to_string())?.get("data")?.get("pc_requirements")?;
    let block = |k: &str| req.get(k).and_then(Value::as_str).map(parse_requirements).unwrap_or_default();
    let (min, rec) = (block("minimum"), block("recommended"));
    if is_empty(&min) && is_empty(&rec) {
        return None;
    }
    let mut pc = pc_spec();
    pc.free_gb = install_drive_free_gb(app);
    let verdict = verdict(&pc, &merged(&min, &rec));
    Some(HardwareCheck { pc, min, rec, verdict })
}

/// This PC vs the requirements of a Steam store game; `None` = no requirements published.
#[tauri::command]
pub async fn shop_hardware(app: AppHandle, key: String) -> Result<Option<HardwareCheck>, String> {
    if hex_shop::steam_app_id(&key).is_none() {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || check_blocking(&app, &key)).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_block() {
        let html = "<strong>Minimum:</strong><br><ul class=\"bb_ul\"><li><strong>OS *:</strong> Windows 10<br></li><li><strong>Processor:</strong> Intel Core i5-8400 or AMD Ryzen 3 3300X<br></li><li><strong>Memory:</strong> 12 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 3 GB<br></li><li><strong>Storage:</strong> 60 GB available space<br></li></ul>";
        let r = parse_requirements(html);
        assert_eq!(r.ram_gb, Some(12));
        assert_eq!(r.storage_gb, Some(60));
        assert_eq!(r.cpu.as_deref(), Some("Intel Core i5-8400 or AMD Ryzen 3 3300X"));
        assert_eq!(r.gpu.as_deref(), Some("NVIDIA GeForce GTX 1060 3 GB"));
    }

    #[test]
    fn video_memory_is_not_ram_and_mb_counts() {
        let r = parse_requirements("<ul><li>Video Memory: 4 GB</li><li>Memory: 512 MB RAM</li></ul>");
        assert_eq!(r.ram_gb, Some(1), "512 MB rounds up to 1 GB; video memory is ignored");
        assert_eq!(parse_requirements("<ul><li>OS: Windows 7</li></ul>"), Requirements::default());
    }

    #[test]
    fn russian_labels() {
        let r = parse_requirements("<ul><li>Процессор: Intel Core i5</li><li>Оперативная память: 8 ГБ</li><li>Видеокарта: GTX 960</li></ul>");
        assert_eq!((r.ram_gb, r.cpu.as_deref(), r.gpu.as_deref()), (Some(8), Some("Intel Core i5"), Some("GTX 960")));
    }

    #[test]
    fn verdict_covers_ram_vram_and_disk() {
        let pc = |r, v, d| PcSpec { ram_gb: r, vram_gb: v, free_gb: d, ..Default::default() };
        let need = |r, s, g: Option<&str>| Requirements { ram_gb: r, storage_gb: s, gpu: g.map(String::from), ..Default::default() };
        assert_eq!(verdict(&pc(Some(16), None, None), &need(Some(8), None, None)), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(8), None, None), &need(Some(8), None, None)), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(8), None, None), &need(Some(12), None, None)), HwVerdict::LowRam);
        assert_eq!(verdict(&pc(None, None, None), &need(Some(12), None, None)), HwVerdict::Unknown);
        assert_eq!(verdict(&pc(Some(8), None, None), &need(None, None, None)), HwVerdict::Unknown);
        // enough memory, not enough disk: the shortfall must not be hidden
        assert_eq!(verdict(&pc(Some(32), None, Some(13)), &need(Some(12), Some(60), None)), HwVerdict::LowDisk);
        assert_eq!(verdict(&pc(Some(32), None, Some(184)), &need(Some(12), Some(60), None)), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(32), None, Some(13)), &need(None, Some(60), None)), HwVerdict::LowDisk);
        assert_eq!(verdict(&pc(Some(32), Some(2), Some(184)), &need(Some(12), Some(60), Some("GTX 1060 6 GB"))), HwVerdict::LowGpu);
        assert_eq!(verdict(&pc(Some(32), Some(8), Some(184)), &need(Some(12), Some(60), Some("GTX 1060 6 GB"))), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(4), Some(8), Some(13)), &need(Some(12), Some(60), None)), HwVerdict::LowRam);
    }

    #[test]
    fn vram_from_gpu_line() {
        assert_eq!(vram_need_gb("NVIDIA GeForce GTX 1060 3 GB"), Some(3));
        assert_eq!(vram_need_gb("RX 580 (4GB VRAM)"), Some(4));
        assert_eq!(vram_need_gb("GeForce GTX 1060"), None);
        assert_eq!(vram_need_gb("GTX 970 or equivalent"), None);
        assert_eq!(vram_need_gb("GTX 1060 (6GB) or RX 580 (4GB)"), Some(4));
    }

    /// The lines as Steam writes them (Elden Ring, December 2026).
    #[test]
    fn requirements_in_every_language() {
        for html in [
            "<ul><li><strong>Prozessor:</strong> INTEL CORE I5-8400<br></li><li><strong>Arbeitsspeicher:</strong> 12 GB RAM<br></li><li><strong>Grafik:</strong> GTX 1060 3 GB<br></li><li><strong>Speicherplatz:</strong> 60 GB verfügbarer Speicherplatz</li></ul>",
            "<ul><li><strong>Processeur :</strong> INTEL CORE I5-8400<br></li><li><strong>Mémoire vive :</strong> 12 GB de mémoire<br></li><li><strong>Graphiques :</strong> GTX 1060 3 GB<br></li><li><strong>Espace disque :</strong> 60 GB d'espace disque disponible</li></ul>",
            "<ul><li><strong>Procesador:</strong> INTEL CORE I5-8400<br></li><li><strong>Memoria:</strong> 12 GB de RAM<br></li><li><strong>Gráficos:</strong> GTX 1060 3 GB<br></li><li><strong>Almacenamiento:</strong> 60 GB de espacio disponible</li></ul>",
            "<ul><li><strong>Processador:</strong> INTEL CORE I5-8400<br></li><li><strong>Memória:</strong> 12 GB de RAM<br></li><li><strong>Placa de vídeo:</strong> GTX 1060 3 GB<br></li><li><strong>Armazenamento:</strong> 60 GB de espaço disponível</li></ul>",
        ] {
            let r = parse_requirements(html);
            assert_eq!((r.cpu.as_deref(), r.ram_gb, r.gpu.as_deref(), r.storage_gb), (Some("INTEL CORE I5-8400"), Some(12), Some("GTX 1060 3 GB"), Some(60)), "{html}");
        }
    }
}
