//! "Will it run?": this PC (RAM, CPU, GPU) next to the Steam `pc_requirements` of a store game.
//! Only memory is compared with a number; CPU / GPU names are shown side by side (models cannot be ranked reliably offline).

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
    let rest = rest.trim_start_matches(|c: char| c == ':' || c == ' ' || c == '\u{a0}').trim();
    (!rest.is_empty()).then_some(rest)
}

/// One block of Steam's requirements HTML (`minimum` / `recommended`).
pub fn parse_requirements(html: &str) -> Requirements {
    let mut r = Requirements { storage_gb: storage_bytes(html).map(gb_ceil), ..Default::default() };
    for line in html_to_paragraphs(html) {
        let low = line.to_lowercase().replace('\u{451}', "\u{435}");
        // "Memory: 8 GB RAM", "Оперативная память: 8 ГБ"
        if r.ram_gb.is_none() {
            if let Some(rest) = labelled(&low, &low, &["memory", "ram", "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430}\u{44f} \u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}", "\u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}", "\u{43e}\u{437}\u{443}"]) {
                r.ram_gb = number_with_unit(rest).map(gb_ceil).filter(|g| (1..=256).contains(g));
            }
        }
        if r.cpu.is_none() {
            r.cpu = labelled(&line, &low, &["processor", "cpu", "\u{43f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{441}\u{43e}\u{440}"]).map(|s| clip(s));
        }
        if r.gpu.is_none() {
            r.gpu = labelled(&line, &low, &["graphics", "video card", "gpu", "\u{432}\u{438}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}", "\u{433}\u{440}\u{430}\u{444}\u{438}\u{43a}\u{430}"]).map(|s| clip(s));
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

/// Memory is the only number compared; no memory figure on either side = unknown.
pub fn verdict(pc: &PcSpec, min: &Requirements) -> HwVerdict {
    match (pc.ram_gb, min.ram_gb) {
        (Some(have), Some(need)) if have + 1 < need => HwVerdict::LowRam, // +1: Windows hides iGPU/firmware-reserved memory
        (Some(_), Some(_)) => HwVerdict::Ok,
        _ => HwVerdict::Unknown,
    }
}

#[cfg(windows)]
fn read_pc() -> PcSpec {
    use winreg::enums::*;
    use winreg::RegKey;
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut pc = PcSpec::default();
    // physical memory (a "16 GB" PC reports ~15.9: round to the nearest GB)
    unsafe {
        let mut m: windows_sys::Win32::System::SystemInformation::MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of_val(&m) as u32;
        if windows_sys::Win32::System::SystemInformation::GlobalMemoryStatusEx(&mut m) != 0 {
            pc.ram_gb = Some(((m.ullTotalPhys as f64) / GIB as f64).round() as u32).filter(|g| *g > 0);
        }
    }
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

#[cfg(not(windows))]
fn read_pc() -> PcSpec {
    PcSpec::default()
}

/// Free space (whole GB, rounded down) on the drive of `path`, `None` when it cannot be read.
#[cfg(windows)]
fn free_gb_at(path: &std::path::Path) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut free: u64 = 0;
    // SAFETY: `wide` is NUL-terminated and outlives the call; the other two out pointers may be null.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then(|| (free / GIB) as u32).filter(|g| *g > 0)
}

#[cfg(not(windows))]
fn free_gb_at(_: &std::path::Path) -> Option<u32> {
    None
}

/// Free space where games go: the Steam folder's drive, else the system drive.
fn install_drive_free_gb(app: &AppHandle) -> Option<u32> {
    use tauri::Manager;
    let steam = hex_store::steamart::steam_root_from(&app.state::<crate::state::AppState>().sources);
    steam
        .and_then(|p| free_gb_at(&p))
        .or_else(|| std::env::var_os("SystemDrive").and_then(|d| free_gb_at(&std::path::PathBuf::from(format!("{}\\", d.to_string_lossy())))))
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
    let verdict = verdict(&pc, if is_empty(&min) || (min.ram_gb.is_none() && rec.ram_gb.is_some()) { &rec } else { &min });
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
    fn verdict_compares_memory_only() {
        let pc = |g| PcSpec { ram_gb: g, ..Default::default() };
        let need = |g| Requirements { ram_gb: g, ..Default::default() };
        assert_eq!(verdict(&pc(Some(16)), &need(Some(8))), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(8)), &need(Some(8))), HwVerdict::Ok);
        assert_eq!(verdict(&pc(Some(8)), &need(Some(12))), HwVerdict::LowRam);
        assert_eq!(verdict(&pc(None), &need(Some(12))), HwVerdict::Unknown);
        assert_eq!(verdict(&pc(Some(8)), &need(None)), HwVerdict::Unknown);
    }
}
