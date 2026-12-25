//! "Will it run here?": this computer (`hex_platform::Hardware`) next to the requirements on the Steam page of a game, as one
//! judgement (`hex_shop::fit`). For a game without a version for this system the reports of ProtonDB count, on a Steam Deck, a Steam
//! Machine and under SteamOS Valve's own rating. What the computer is made of stays on it: no request here carries anything but a Steam app number.

use crate::details::{cache_dir, details_appid, html_to_paragraphs, proton_tier, read_cache, safe_lang, steam_page, DETAILS_TTL};
use crate::state::AppState;
use hex_platform::drives::DriveKind;
use hex_platform::{Hardware, Os, ValveOs};
use hex_shop::catalog_service::Rated;
use hex_shop::fit::{self, anticheat, Asks, Level, Machine, Part, Verdict};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const GIB: u64 = 1 << 30;
/// The first build of Windows 11, which still calls itself 10.0.
const WINDOWS_11: (u32, u32, u32) = (10, 0, 22000);

/// Answer of `shop_hardware`.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    /// `None`: the page asks for nothing that can be compared, or `via` / `valve` speak instead.
    pub verdict: Option<Verdict>,
    /// Parts of this computer Hex has no class for.
    pub strange: Vec<Part>,
    /// Parts from after Hex's tables: whatever is said is a "probably".
    pub newer: Vec<Part>,
    /// The game has no version for this system: "crossover" or "proton" has to run the Windows one.
    pub via: Option<&'static str>,
    /// ProtonDB tier, with `via`.
    pub tier: Option<String>,
    /// What Valve's rating is about: "deck", "machine" or "steamos". Only with `valve`.
    pub rated: Option<&'static str>,
    /// Valve's rating: 1 does not run, 2 playable, 3 verified. SteamOS on another computer knows only 1 and 2, there 2 is the best.
    pub valve: Option<u8>,
    /// The game asks for Secure Boot ("secureBoot") or a TPM 2.0 ("tpm"), and that is off or missing here.
    pub firmware: Option<&'static str>,
    /// With `via` "proton": the anti-cheat keeps the whole game or its online part from running here.
    pub anti_cheat: Option<anticheat::Blocks>,
    /// The day of the list that says so.
    pub anti_cheat_at: Option<&'static str>,
    /// It will not run here ([`will_not_run`]).
    pub wont: bool,
    pub text: Text,
}

/// The requirements as they are published, one entry a line.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Text {
    pub min: Vec<String>,
    pub rec: Vec<String>,
}

/// The parts, read again after a minute: an external graphics card may have been plugged in.
fn this_computer() -> Option<Hardware> {
    static SEEN: Mutex<Option<(Instant, Hardware)>> = Mutex::new(None);
    let mut seen = SEEN.lock().ok()?;
    if let Some((_, hw)) = seen.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(60)) {
        return Some(hw.clone());
    }
    let hw = crate::platform::get().system().hardware().ok()?;
    *seen = Some((Instant::now(), hw.clone()));
    Some(hw)
}

/// Free space of the emptiest drive that games can go to, in whole GB.
fn most_free_gb() -> Option<u32> {
    let drives = crate::platform::get().system().drives().ok()?;
    drives.iter().filter(|d| d.ready && d.kind != DriveKind::Network).map(|d| (d.free / GIB) as u32).max()
}

fn machine(hw: &Hardware, free_gb: Option<u32>) -> Machine {
    let gpus: Vec<_> = hw.gpus.iter().map(|g| (g.name.clone(), g.vram_bytes)).collect();
    let os = match hw.os {
        Os::Windows => fit::Os::Windows,
        Os::Macos => fit::Os::Macos,
        Os::Linux => fit::Os::Linux,
    };
    Machine { os_version: hw.os_version, arm: hw.arm, ram_gb: hw.ram_bytes.and_then(fit::sold_memory), free_gb, ..Machine::new(os, hw.cpu.as_deref(), &gpus) }
}

fn lines(html: Option<&Value>) -> Vec<String> {
    let all = html.and_then(Value::as_str).map(html_to_paragraphs).unwrap_or_default();
    // the heading of the block is said by the screen itself
    all.iter().map(|l| l.trim_start_matches(['\u{2022}', ' ']).to_string()).filter(|l| !l.is_empty() && !l.ends_with([':', '\u{ff1a}'])).collect()
}

fn strange(m: &Machine) -> Vec<Part> {
    let mut strange = Vec::new();
    if m.strange_card || m.cards.is_empty() {
        strange.push(Part::Graphics);
    }
    if m.cpu.is_none() {
        strange.push(Part::Processor);
    }
    strange
}

/// `data` of Steam's `appdetails`. Without the ratings, which are asked for elsewhere.
fn check(data: &Value, m: &Machine) -> Option<Fit> {
    let runs = |k: &str| data.pointer(&format!("/platforms/{k}")).and_then(Value::as_bool).unwrap_or(false);
    let block = |k: &str| {
        let req = data.get(k);
        Text { min: lines(req.and_then(|r| r.get("minimum"))), rec: lines(req.and_then(|r| r.get("recommended"))) }
    };
    let (native, key, via) = match m.os {
        fit::Os::Windows => (runs("windows"), "pc_requirements", None),
        fit::Os::Macos => (runs("mac"), "mac_requirements", Some("crossover")),
        fit::Os::Linux => (runs("linux"), "linux_requirements", Some("proton")),
    };
    if !native && (m.os == fit::Os::Windows || !runs("windows")) {
        return None;
    }
    let year = data.pointer("/release_date/date").and_then(Value::as_str).and_then(fit::year_of);
    let own = if native { block(key) } else { Text::default() };
    let (text, os) = if own == Text::default() && m.os != fit::Os::Windows { (block("pc_requirements"), fit::Os::Windows) } else { (own, m.os) };
    let asks = Asks::read(&text.min, &text.rec, os, year);
    let verdict = if os == m.os { fit::judge(m, &asks) } else { fit::shortage(m, &asks) };
    let via = via.filter(|_| !native);
    if text == Text::default() && via.is_none() {
        return None;
    }
    Some(Fit { verdict, strange: strange(m), newer: m.newer.clone(), via, text, ..Fit::default() })
}

/// Windows alone tells, and Linux and macOS are no place for a game that asks. The page has it among the requirements or in the legal text.
fn firmware(data: &Value, hw: &Hardware) -> Option<&'static str> {
    if hw.os != Os::Windows || !data.pointer("/platforms/windows").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let texts = [data.pointer("/pc_requirements/minimum"), data.get("legal_notice")];
    let lines: Vec<String> = texts.into_iter().flatten().filter_map(Value::as_str).flat_map(html_to_paragraphs).map(|l| l.to_lowercase()).collect();
    let tpm = |w: &str| w.strip_prefix("tpm").is_some_and(|r| r.bytes().all(|b| b.is_ascii_digit()));
    if hw.secure_boot == Some(false) && lines.iter().any(|l| l.contains("secure boot")) {
        return Some("secureBoot");
    }
    (hw.tpm2 == Some(false) && lines.iter().any(|l| l.split(|c: char| !c.is_alphanumeric()).any(tpm))).then_some("tpm")
}

/// It was played or is installed on this computer: that says more than any page. Sessions of a synced library may come from
/// another computer, so they do not count then.
fn proven_here(app: &AppHandle, id: &str) -> bool {
    let state = app.state::<AppState>();
    let Ok(st) = state.store.lock() else { return false };
    let mut copies = st.copies(id);
    copies.extend(st.game(id).filter(|_| copies.is_empty()));
    if copies.iter().any(|g| g.installed) {
        return true;
    }
    if copies.is_empty() || crate::sync::is_on(&st.paths().root) {
        return false;
    }
    st.all_sessions().iter().any(|(played, _, _)| copies.iter().any(|g| g.id == *played))
}

fn check_blocking(app: &AppHandle, key: &str, lang: &str) -> Option<Fit> {
    if proven_here(app, key) {
        return None;
    }
    // not on Steam, also when another store lists one (Epic's VALORANT)
    if let Some(product) = crate::riotinfo::product(app, key) {
        return riot(product, &this_computer()?, most_free_gb());
    }
    let appid = hex_shop::steam_app_id(key).or_else(|| details_appid(app, key))?;
    let dir = cache_dir(app)?;
    let body = steam_page(app, appid, lang).ok()?;
    answer(app, &dir, appid, &body, &this_computer()?, most_free_gb(), true)
}

/// A game of Riot next to what Riot has published. Only for Windows: the list has nothing about another system.
fn riot(product: &str, hw: &Hardware, free_gb: Option<u32>) -> Option<Fit> {
    let asks = fit::riot::wants(product).filter(|_| hw.os == Os::Windows)?;
    let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (m, text) = (machine(hw, free_gb), Text { min: own(asks.min), rec: own(asks.rec) });
    let verdict = fit::judge(&m, &Asks::read(&text.min, &text.rec, m.os, None));
    let firmware = match hw.os_version >= WINDOWS_11 {
        true if asks.secure_boot && hw.secure_boot == Some(false) => Some("secureBoot"),
        true if asks.tpm && hw.tpm2 == Some(false) => Some("tpm"),
        _ => None,
    };
    let mut fit = Fit { verdict, strange: strange(&m), newer: m.newer.clone(), firmware, text, ..Fit::default() };
    fit.wont = will_not_run(&fit);
    Some(fit)
}

/// [`check`] with what the game asks of the firmware, which may be all its page says.
fn judge(data: &Value, hw: &Hardware, free_gb: Option<u32>) -> Option<Fit> {
    let firmware = firmware(data, hw);
    let fit = check(data, &machine(hw, free_gb)).or_else(|| firmware.map(|_| Fit::default()))?;
    Some(Fit { firmware, ..fit })
}

/// Takes in Valve's rating; 0 is none.
fn rate(fit: &mut Fit, on: ValveOs, rating: u8) {
    if rating == 0 {
        return;
    }
    fit.valve = Some(rating);
    fit.rated = Some(match on {
        ValveOs::Deck => "deck",
        ValveOs::Machine => "machine",
        ValveOs::SteamOs => "steamos",
    });
    if on != ValveOs::SteamOs {
        // Valve tried it on this very hardware: only the free space is left to say
        fit.verdict = fit.verdict.take().filter(|v| v.level == Level::No && v.parts == [Part::Disk]);
    }
}

/// `network`: the ratings of ProtonDB and Valve may be asked for, else only what is kept already.
fn answer(app: &AppHandle, dir: &Path, appid: u32, body: &Value, hw: &Hardware, free_gb: Option<u32>, network: bool) -> Option<Fit> {
    let data = body.get(appid.to_string())?.get("data")?;
    let mut fit = judge(data, hw, free_gb)?;
    if let Some(on) = hw.valve {
        let list = match on {
            ValveOs::Deck => Rated::Deck,
            ValveOs::Machine => Rated::Machine,
            ValveOs::SteamOs => Rated::SteamOs,
        };
        rate(&mut fit, on, app.state::<AppState>().shop.valve_rating(appid, list, network));
    }
    if fit.via.is_some() && fit.valve.is_none() {
        fit.tier = proton_tier(dir, appid, network);
    }
    judge_anti_cheat(&mut fit, appid, crate::details::now());
    fit.wont = will_not_run(&fit);
    Some(fit)
}

/// Says nothing about CrossOver: the list is about Linux.
fn judge_anti_cheat(fit: &mut Fit, appid: u32, now: i64) {
    if fit.via == Some("proton") {
        fit.anti_cheat = anticheat::blocks(appid, fit.tier.as_deref(), fit.valve, now);
        fit.anti_cheat_at = fit.anti_cheat.map(|_| anticheat::listed_at());
    }
}

/// This computer next to the requirements of a game (a store key or a library id). `null`: nothing published, or the game is installed
/// or was played here.
#[tauri::command]
pub async fn shop_hardware(app: AppHandle, key: String, lang: String) -> Result<Option<Fit>, String> {
    tauri::async_runtime::spawn_blocking(move || check_blocking(&app, &key, &lang)).await.map_err(|e| e.to_string())
}

/// More than "may be slow": the game asks for what is not here, or the reports say that it does not start. Free space is no reason, it
/// can be made.
fn will_not_run(fit: &Fit) -> bool {
    let lacks = fit.verdict.as_ref().is_some_and(|v| v.level == Level::No && v.parts.first() != Some(&Part::Disk));
    lacks || fit.valve == Some(1) || (fit.via.is_some() && fit.valve.is_none() && fit.tier.as_deref() == Some("borked"))
}

/// The page of a game in any language and of any age: requirements hardly ever change.
fn kept_page(dir: &Path, appid: u32, lang: &str) -> Option<Value> {
    [safe_lang(lang), "english", "russian"].iter().find_map(|l| read_cache(&dir.join(format!("{appid}-{l}.json")), DETAILS_TTL, true))
}

/// Between two games whose pages are not here yet, and how many of them in one go.
const FETCH_EVERY: Duration = Duration::from_secs(15);
const FETCH_MOST: usize = 60;

/// Gets the missing pages one after another; what they say shows the next time the wishlist is opened. Stops at the first failure, when
/// a game starts and when the window goes away.
fn fetch_quietly(app: &AppHandle, missing: Vec<u32>, lang: &str) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if missing.is_empty() || crate::shop::switched_off() || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let (app, lang) = (app.clone(), lang.to_string());
    std::thread::spawn(move || {
        for appid in missing.into_iter().take(FETCH_MOST) {
            std::thread::sleep(FETCH_EVERY);
            if app.state::<AppState>().launch.any_active() || crate::background::is_background() {
                break;
            }
            let Some((dir, hw)) = cache_dir(&app).zip(this_computer()) else { break };
            let page = kept_page(&dir, appid, &lang).map_or_else(|| steam_page(&app, appid, &lang), Ok);
            let Ok(body) = page else { break };
            // for a game of another system the ratings decide
            answer(&app, &dir, appid, &body, &hw, None, true);
        }
        BUSY.store(false, Ordering::SeqCst);
    });
}

fn wont_run_blocking(app: &AppHandle, lang: &str) -> Option<Vec<String>> {
    let (dir, hw) = (cache_dir(app)?, this_computer()?);
    let (mut wont, mut missing) = (Vec::new(), Vec::new());
    for (key, appid) in app.state::<AppState>().shop.wished_apps() {
        let Some(body) = kept_page(&dir, appid, lang) else {
            missing.push(appid);
            continue;
        };
        let Some(fit) = answer(app, &dir, appid, &body, &hw, None, false) else { continue };
        if fit.via.is_some() && fit.valve.is_none() && !dir.join(format!("{appid}-proton.json")).exists() {
            missing.push(appid);
        }
        if fit.wont && !proven_here(app, &key) {
            wont.push(key);
        }
    }
    fetch_quietly(app, missing, lang);
    Some(wont)
}

/// Keys of the wished games that will not run on this computer, from the pages kept on disk. Missing ones are fetched slowly for the
/// next time.
#[tauri::command]
pub async fn shop_wont_run(app: AppHandle, lang: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || wont_run_blocking(&app, &lang).unwrap_or_default()).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hex_platform::Gpu;
    use serde_json::json;

    fn hw(os: Os) -> Hardware {
        let mut h = Hardware::new(os);
        h.arm = os == Os::Macos;
        h.ram_bytes = Some(16 * GIB - 90_000_000);
        let (cpu, gpu, version) = match os {
            Os::Macos => ("Apple M2", "Apple M2", (15, 1, 0)),
            _ => ("AMD Ryzen 7 5800X 8-Core Processor", "NVIDIA GeForce RTX 3070", (10, 0, 26100)),
        };
        (h.cpu, h.os_version) = (Some(cpu.into()), version);
        h.gpus = vec![Gpu { name: gpu.into(), vram_bytes: (os != Os::Macos).then_some(8 * GIB) }];
        h
    }

    fn game(mac: bool) -> Value {
        let html = "<strong>Minimum:</strong><br><ul class=\"bb_ul\"><li><strong>OS *:</strong> Windows 10<br></li><li><strong>Processor:</strong> Intel Core i5-8400<br></li><li><strong>Memory:</strong> 12 GB RAM<br></li><li><strong>Graphics:</strong> NVIDIA GeForce GTX 1060 3 GB<br></li><li><strong>Storage:</strong> 60 GB available space<br></li></ul>";
        json!({
            "platforms": { "windows": true, "mac": mac, "linux": false },
            "release_date": { "date": "24 Feb, 2022" },
            "pc_requirements": { "minimum": html, "recommended": html.replace("Minimum", "Recommended").replace("1060 3", "1070 8") },
            "mac_requirements": if mac { json!({ "minimum": "<ul><li>OS: macOS 12</li><li>Processor: Apple M1</li><li>Memory: 8 GB RAM</li><li>Graphics: Apple M1</li></ul>" }) } else { json!([]) },
        })
    }

    #[test]
    fn a_game_for_this_system() {
        let f = check(&game(false), &machine(&hw(Os::Windows), Some(184))).unwrap();
        assert_eq!((f.verdict.unwrap().level, f.via), (Level::Well, None));
        assert_eq!(f.text.min.len(), 5);
        assert_eq!(f.text.min[2], "Memory: 12 GB RAM");
        let full = check(&game(false), &machine(&hw(Os::Windows), Some(13))).unwrap().verdict.unwrap();
        assert_eq!((full.level, full.parts, full.need), (Level::No, vec![Part::Disk], Some(60.0)));
        let f = check(&game(true), &machine(&hw(Os::Macos), Some(100))).unwrap();
        assert_eq!((f.via, f.verdict.unwrap().level), (None, Level::Enough));
        assert_eq!(f.text.min.len(), 4, "the Mac's own text");
    }

    #[test]
    fn a_windows_game_elsewhere() {
        let mac = check(&game(false), &machine(&hw(Os::Macos), Some(100))).unwrap();
        assert_eq!((mac.via, mac.verdict), (Some("crossover"), None));
        let small = Hardware { ram_bytes: Some(8 * GIB), ..hw(Os::Macos) };
        assert_eq!(check(&game(false), &machine(&small, Some(100))).unwrap().verdict.unwrap().parts, vec![Part::Memory]);
        let linux = check(&game(false), &machine(&hw(Os::Linux), Some(100))).unwrap();
        assert_eq!((linux.via, linux.verdict), (Some("proton"), None));
    }

    #[test]
    fn anti_cheat_is_a_matter_of_linux() {
        let on = |os| {
            let mut f = Fit { tier: Some("gold".into()), ..check(&game(false), &machine(&hw(os), None)).unwrap() };
            judge_anti_cheat(&mut f, 271590, 1_796_000_000); // Grand Theft Auto V, December 2026
            (f.anti_cheat, f.anti_cheat_at.is_some(), will_not_run(&f))
        };
        assert_eq!(on(Os::Linux), (Some(anticheat::Blocks::Online), true, false), "it can still be installed and played alone");
        assert_eq!((on(Os::Macos), on(Os::Windows)), ((None, false, false), (None, false, false)));
    }

    #[test]
    fn nothing_published_and_unknown_parts() {
        let bare = json!({ "platforms": { "windows": true }, "pc_requirements": [] });
        assert_eq!(check(&bare, &machine(&hw(Os::Windows), None)), None);
        assert_eq!(check(&json!({ "platforms": { "mac": true } }), &machine(&hw(Os::Windows), None)), None);
        let mut h = hw(Os::Windows);
        h.gpus[0].name = "Moore Threads S80".into();
        assert_eq!(check(&game(false), &machine(&h, None)).unwrap().strange, vec![Part::Graphics]);
    }

    #[test]
    fn only_a_real_obstacle_marks_a_wished_game() {
        let on = |h: &Hardware, free| check(&game(false), &machine(h, free)).unwrap();
        let small = Hardware { ram_bytes: Some(8 * GIB), ..hw(Os::Windows) };
        assert!(will_not_run(&on(&small, None)));
        assert!(!will_not_run(&on(&hw(Os::Windows), None)));
        assert!(!will_not_run(&on(&hw(Os::Windows), Some(3))), "room can be made");
        let mac = on(&hw(Os::Macos), None);
        assert!(!will_not_run(&mac), "no reports yet");
        assert!(will_not_run(&Fit { tier: Some("borked".into()), ..mac.clone() }));
        assert!(!will_not_run(&Fit { tier: Some("borked".into()), valve: Some(2), ..mac.clone() }), "Valve tried it");
        assert!(will_not_run(&Fit { valve: Some(1), ..mac }));
        let mut new = hw(Os::Windows);
        new.gpus[0].name = "NVIDIA GeForce RTX 6070".into();
        let f = on(&new, None);
        assert_eq!((f.newer.clone(), will_not_run(&f)), (vec![Part::Graphics], false));
    }

    #[test]
    fn one_game_three_answers_of_valve() {
        // Resident Evil 4: Deck 1, SteamOS 2, Steam Machine 3
        let weak = Hardware { ram_bytes: Some(8 * GIB), ..hw(Os::Linux) };
        let on = |hw: &Hardware, valve, n| {
            let mut f = judge(&game(false), hw, None).unwrap();
            rate(&mut f, valve, n);
            (f.rated, f.valve, f.verdict.is_some(), will_not_run(&f))
        };
        assert_eq!(on(&weak, ValveOs::Deck, 1), (Some("deck"), Some(1), false, true));
        assert_eq!(on(&weak, ValveOs::Machine, 3), (Some("machine"), Some(3), false, false));
        assert_eq!(on(&weak, ValveOs::SteamOs, 2), (Some("steamos"), Some(2), true, true), "Valve did not try this computer");
        assert_eq!(on(&hw(Os::Linux), ValveOs::SteamOs, 2), (Some("steamos"), Some(2), false, false));
        assert_eq!(on(&hw(Os::Linux), ValveOs::SteamOs, 0), (None, None, false, false));
    }

    #[test]
    fn a_game_that_asks_for_secure_boot_or_a_tpm() {
        // Battlefield 6 and Call of Duty: Black Ops 7 on Steam, December 2026, cut down
        let page = |min: &str, legal: &str| json!({ "platforms": { "windows": true }, "pc_requirements": { "minimum": min }, "legal_notice": legal });
        let bf = page("<ul><li><strong>Additional Notes:</strong> TPM 2.0 Enabled UEFI SECURE  BOOT Enabled HVCI Capable</li></ul>", "**Internet connection");
        let bf_ru = page("<ul><li><strong>Дополнительно:</strong> TPM 2.0 Enabled UEFI SECURE BOOT Enabled</li></ul>", "");
        let cod =
            page("<ul><li><strong>Memory:</strong> 8 GB RAM</li></ul>", "TPM 2.0 and Secure Boot required, other security measures may be enforced.<br />");
        let cod_ru = page("", "Требуется TPM 2.0 и Secure Boot, могут использоваться другие меры безопасности.");
        let with = |os, secure_boot, tpm2| Hardware { secure_boot, tpm2, ..hw(os) };
        for p in [&bf, &bf_ru, &cod, &cod_ru] {
            let said = |hw: &Hardware| firmware(p, hw);
            assert_eq!(said(&with(Os::Windows, Some(false), Some(false))), Some("secureBoot"));
            assert_eq!(said(&with(Os::Windows, Some(true), Some(false))), Some("tpm"));
            assert_eq!(said(&with(Os::Windows, Some(true), Some(true))), None);
            assert_eq!(said(&with(Os::Windows, None, None)), None, "not known is not off");
            assert_eq!((said(&with(Os::Linux, Some(false), Some(false))), said(&with(Os::Macos, Some(false), Some(false)))), (None, None));
        }
        let off = with(Os::Windows, Some(false), Some(false));
        assert_eq!((firmware(&game(false), &off), firmware(&page("<li>Boots a secure tpmx</li>", ""), &off)), (None, None));
        let f = judge(&cod_ru, &off, None).unwrap();
        assert_eq!((f.firmware, f.verdict.is_none(), will_not_run(&f)), (Some("secureBoot"), true, false), "it can be switched on");
        assert_eq!(judge(&page("", ""), &off, None), None);
    }

    #[test]
    fn a_game_of_riot_next_to_its_own_list() {
        let with = |build, secure_boot, tpm2| Hardware { os_version: (10, 0, build), secure_boot, tpm2, ..hw(Os::Windows) };
        let said = |p, hw: &Hardware| riot(p, hw, Some(100)).unwrap().firmware;
        let (on, off) = (Some(true), Some(false));
        assert_eq!(said("valorant", &with(26100, off, off)), Some("secureBoot"));
        assert_eq!(said("valorant", &with(22000, on, off)), Some("tpm"));
        assert_eq!((said("valorant", &with(26100, on, on)), said("valorant", &with(26100, None, None))), (None, None), "not known is not off");
        assert_eq!(said("valorant", &with(19045, off, off)), None, "Windows 10: only from a rank up, which Hex does not know");
        assert_eq!((said("league_of_legends", &with(26100, off, on)), said("league_of_legends", &with(26100, off, off))), (None, Some("tpm")));
        for p in ["valorant", "league_of_legends"] {
            let f = riot(p, &with(26100, on, on), Some(100)).unwrap();
            assert_eq!((f.verdict.unwrap().level, f.wont, f.strange), (Level::Well, false, vec![]), "{p}");
            // every line of the list is understood: an old PC is told that it is too weak
            let mut old = with(19045, on, on);
            old.cpu = Some("Intel(R) Core(TM)2 Duo CPU E6550 @ 2.33GHz".into());
            assert_eq!(riot(p, &old, Some(100)).unwrap().verdict.unwrap().parts, vec![Part::Processor], "{p}");
            let mut small = with(26100, on, on);
            small.ram_bytes = Some(GIB);
            assert_eq!(riot(p, &small, Some(100)).unwrap().verdict.unwrap().parts, vec![Part::Memory], "{p}");
            let mut card = with(26100, on, on);
            card.gpus = vec![Gpu { name: "NVIDIA GeForce 210".into(), vram_bytes: Some(GIB) }];
            assert_eq!(riot(p, &card, Some(100)).unwrap().verdict.unwrap().parts, vec![Part::Graphics], "{p}");
        }
        assert_eq!((riot("valorant", &hw(Os::Linux), None), riot("valorant", &hw(Os::Macos), None), riot("bacon", &hw(Os::Windows), None)), (None, None, None));
    }

    /// The real computer answers and its card has a name (checked by hand on the test PCs; here only that nothing fails).
    #[test]
    fn this_computer_can_be_read() {
        if cfg!(windows) {
            let hw = this_computer().unwrap();
            assert!(hw.cpu.is_some() && hw.ram_bytes.is_some());
        }
    }
}
