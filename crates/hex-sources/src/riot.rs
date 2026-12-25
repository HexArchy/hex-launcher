//! Riot Games adapter: read-only. `%ProgramData%\Riot Games\RiotClientInstalls.json` gives the Riot Client,
//! `Metadata\<product>.<patchline>\*.product_settings.yaml` gives each installed product and its folder.
//! Launching is data: `RiotClientServices.exe --launch-product=<p> --launch-patchline=<l>`.
//! That command only starts the game when it also starts the client: an already running client takes it as "show this
//! game's page" (its log: "Client is already running. Explicitly request focus instead of launching"). The running
//! client is then asked through its own local API (`launch_via_client`), the same request its Play button sends.
//! macOS (League of Legends and Teamfight Tactics; VALORANT has no Mac version): the same files below `/Users/Shared/Riot Games`, the
//! client is a program inside `Riot Client.app` that takes the same arguments. Written from the client's known layout, not tried with a
//! real one.

use crate::reg;
use crate::report;
use crate::util::{in_reach, is_away, kept, program_data, read_text, there, unix_store_root, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct RiotSource {
    program_data: Option<PathBuf>,
}

impl RiotSource {
    pub fn new() -> Self {
        Self { program_data: None }
    }
    pub fn with_program_data(p: impl Into<PathBuf>) -> Self {
        Self { program_data: Some(p.into()) }
    }
    /// Folder with one subfolder per product (`Metadata\valorant.live`).
    pub fn metadata_dir(&self) -> Option<PathBuf> {
        self.dir().map(|d| d.join("Metadata")).filter(|p| p.is_dir())
    }
    fn dir(&self) -> Option<PathBuf> {
        let shared = self.program_data.clone().or_else(program_data).map(|p| p.join("Riot Games"));
        shared.or_else(|| unix_store_root(hex_platform::StoreId::Riot))
    }
    pub fn client_exe(&self) -> Option<PathBuf> {
        let json = self.dir().and_then(|d| read_text(&d.join("RiotClientInstalls.json")).ok());
        let from_json = json.as_deref().and_then(parse_client_installs);
        // the client may live anywhere: its own uninstall entry, the program every game's uninstall entry calls, and the handler
        // of its riotclient:// links all name the real place
        let un = reg::uninstall_entries();
        let from_reg = un
            .iter()
            .find(|u| u.key == "Riot Game Riot_Client.")
            .and_then(|u| u.location.as_deref())
            .map(|l| win_path(l.trim_matches('"')).join("RiotClientServices.exe"));
        let from_games = un
            .iter()
            .filter(|u| u.key.starts_with("Riot Game "))
            .filter_map(|u| u.uninstall.as_deref().and_then(crate::util::exe_from_command))
            .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("RiotClientServices.exe")));
        let from_link = reg::protocol_command("riotclient").as_deref().and_then(crate::util::exe_from_command);
        let from_app = self.dir().map(|d| d.join(MAC_CLIENT));
        from_json.into_iter().chain(from_reg).chain(from_games).chain(from_link).chain(from_app).find(|p| p.is_file())
    }
}

/// The client's program below `Riot Games` on a Mac.
const MAC_CLIENT: &str = "Riot Client.app/Contents/MacOS/RiotClientServices";

/// The client's settings, logs and lockfile are below it: `%LOCALAPPDATA%`, on a Mac `~/Library/Application Support`.
fn local_data() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(crate::util::unix_config_dir)
}

/// `rc_live` / `rc_default` / first patchline of `RiotClientInstalls.json`.
pub fn parse_client_installs(json: &str) -> Option<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    ["rc_live", "rc_default"]
        .iter()
        .find_map(|k| v.get(k).and_then(|x| x.as_str()))
        .or_else(|| v.get("patchlines")?.as_object()?.values().find_map(|x| x.as_str()))
        .map(win_path)
}

/// Top-level `key: "value"` pairs of a product_settings.yaml (nested blocks are ignored).
pub fn yaml_top_level(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if line.starts_with(' ') || line.starts_with('\t') || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == key {
                let v = v.trim();
                let v =
                    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') { yaml_unescape(&v[1..v.len() - 1]) } else { v.trim_matches('\'').to_string() };
                return (!v.is_empty()).then_some(v);
            }
        }
    }
    None
}

/// A YAML double-quoted string body: `\\`, `\"`, `\/`, `\t`, `\xXX`, `\uXXXX`, `\UXXXXXXXX` (a folder like `D:/Игры` may be
/// written with escapes).
fn yaml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let hex = |it: &mut std::str::Chars, n: usize| -> Option<char> {
            let h: String = it.by_ref().take(n).collect();
            (h.len() == n).then(|| u32::from_str_radix(&h, 16).ok().and_then(char::from_u32)).flatten()
        };
        match it.next() {
            Some('x') => out.extend(hex(&mut it, 2)),
            Some('u') => out.extend(hex(&mut it, 4)),
            Some('U') => out.extend(hex(&mut it, 8)),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

/// `D:/Riot Games/VALORANT/live/` -> `valorant.live`: the product from the game's folder name (Riot's own folder names), the
/// patchline from the last part. None for a folder that is not one of Riot's games.
pub fn native_from_folder(dir: &str) -> Option<String> {
    let parts: Vec<&str> = dir.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let (game, patchline) = match parts.as_slice() {
        [.., g, p] => (g.to_ascii_lowercase(), p.to_ascii_lowercase()),
        _ => return None,
    };
    let product = match game.as_str() {
        "valorant" => "valorant",
        "league of legends" => "league_of_legends",
        "lor" | "legends of runeterra" => "bacon",
        "2xko" => "lion",
        _ => return None,
    };
    is_id_part(&patchline).then(|| format!("{product}.{patchline}"))
}

/// A product or patchline name: letters, digits, `_` and `-` only.
fn is_id_part(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Folders of `associated_client` in RiotClientInstalls.json (one per installed game).
pub fn associated_folders(json: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json.trim_start_matches('\u{feff}')) else { return Vec::new() };
    v.get("associated_client").and_then(|a| a.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default()
}

/// Riot's product for a game title from any launcher ("VALORANT" on Epic is Riot's `valorant`). Riot's games are always
/// started, updated and described by the Riot Client, whichever store listed them.
pub fn product_for_title(title: &str) -> Option<&'static str> {
    match crate::util::normalize_title(title).as_str() {
        "valorant" => Some("valorant"),
        "league of legends" | "teamfight tactics" => Some("league_of_legends"),
        "legends of runeterra" => Some("bacon"),
        "2xko" => Some("lion"),
        _ => None,
    }
}

/// The Riot Client command that starts `<product>.<patchline>`, when the Riot Client is installed (anywhere).
pub fn client_launch_cmd(native: &str) -> Option<LaunchCmd> {
    let exe = RiotSource::new().client_exe()?;
    Some(LaunchCmd::exe(exe.to_string_lossy(), args_for(native).ok()?))
}

/// `(display title, main exe name)` for the products Riot ships. League has no one exe: Play opens the League client
/// (`LeagueClient.exe`), and `League of Legends.exe` runs only during a match.
pub fn product_info(product: &str) -> (String, Option<&'static str>) {
    match product {
        "valorant" => ("VALORANT".into(), Some("VALORANT-Win64-Shipping.exe")),
        "league_of_legends" => ("League of Legends".into(), None),
        "bacon" => ("Legends of Runeterra".into(), Some("LoR.exe")),
        "lion" => ("2XKO".into(), None),
        other => (other.replace('_', " "), None),
    }
}

/// `valorant.live.product_settings.yaml` -> `("valorant", "live")`.
pub fn split_settings_name(file: &str) -> Option<(String, String)> {
    let stem = file.strip_suffix(".product_settings.yaml")?;
    let (product, patchline) = stem.rsplit_once('.')?;
    (!product.is_empty() && !patchline.is_empty()).then(|| (product.to_string(), patchline.to_string()))
}

pub fn scan_metadata(meta: &Path) -> Vec<ScannedGame> {
    let mut out = Vec::new();
    const FILES: &str = "Metadata/*/*.product_settings.yaml";
    let open = |p: &Path| {
        // no such folder: no Riot game was ever installed
        std::fs::read_dir(p).map_err(|e| {
            if e.kind() != std::io::ErrorKind::NotFound {
                report::unreadable(FILES, &e);
            }
        })
    };
    let Ok(rd) = open(meta) else { return out };
    let (mut all, mut bad) = (0, 0);
    for d in rd.flatten().filter(|d| d.path().is_dir()) {
        let Ok(files) = open(&d.path()) else { continue };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            let Some((product, patchline)) = split_settings_name(&name) else { continue };
            if product.starts_with("riot_client") {
                continue;
            }
            all += 1;
            let Some(path) = read_text(&f.path()).ok().and_then(|t| yaml_top_level(&t, "product_install_full_path")) else {
                bad += 1;
                continue;
            };
            let dir = win_path(&path);
            if !kept(&dir) {
                continue;
            }
            let (title, exe) = product_info(&product);
            let mut g = ScannedGame::new(Source::Riot, format!("{product}.{patchline}"), title, true);
            g.install_dir = Some(dir);
            g.exe_hint = exe.map(str::to_string);
            let ico = d.path().join(format!("{product}.{patchline}.ico"));
            if ico.is_file() {
                g.icon = Some(ico);
            }
            out.push(g);
        }
    }
    report::not_understood(FILES, bad, all);
    out.sort_by(|a, b| a.native_id.cmp(&b.native_id));
    out
}

fn mtime_secs(p: &Path) -> Option<i64> {
    let t = std::fs::metadata(p).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64).filter(|t| *t > 0)
}

/// Newest write time of the `*.log` files in `dir` (None: no such folder / no logs).
fn newest_log(dir: &Path) -> Option<i64> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("log")))
        .filter_map(|e| mtime_secs(&e.path()))
        .max()
}

/// When a Riot game was last played, from what this PC keeps (no account, no network): the game's own log folder (VALORANT writes
/// `%LOCALAPPDATA%\VALORANT\Saved\Logs`, League `<install>\Logs\GameLogs`) and the Riot Client launcher logs that carry
/// `--launch-product=<product>` (one log per client run that started that product).
pub fn last_played(product: &str, install: Option<&Path>, local_app_data: Option<&Path>) -> Option<i64> {
    let mut best: Option<i64> = None;
    let mut take = |t: Option<i64>| best = best.max(t);
    if let Some(l) = local_app_data {
        if product == "valorant" {
            take(newest_log(&l.join("VALORANT").join("Saved").join("Logs")));
        }
        let launcher = l.join("Riot Games").join("Riot Client").join("Logs").join("Launcher");
        if let Ok(rd) = std::fs::read_dir(&launcher) {
            let needle = format!("--launch-product={product}");
            for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("log"))) {
                if crate::util::read_head_lossy(&e.path(), 512 * 1024).is_some_and(|t| t.contains(&needle)) {
                    take(mtime_secs(&e.path()));
                }
            }
        }
    }
    if let Some(i) = install {
        let d = i.join("Logs").join("GameLogs");
        take(newest_log(&d));
        if let Ok(rd) = std::fs::read_dir(&d) {
            // League keeps one folder per game
            for e in rd.flatten().filter(|e| e.path().is_dir()) {
                take(newest_log(&e.path()));
            }
        }
    }
    best
}

/// `%LOCALAPPDATA%\Riot Games\Riot Client\Config\lockfile`: `name:pid:port:password:protocol`, written by a running client.
fn client_lockfile() -> Option<PathBuf> {
    local_data().map(|l| l.join("Riot Games").join("Riot Client").join("Config").join("lockfile"))
}

/// Port and password of the running client's local API (the password is only ever sent back to 127.0.0.1, never logged).
pub fn parse_lockfile(text: &str) -> Option<(u16, String)> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.len() < 5 || parts[4] != "https" {
        return None;
    }
    let port = parts[2].parse::<u16>().ok().filter(|p| *p > 0)?;
    let pw = parts[3];
    (!pw.is_empty()).then(|| (port, pw.to_string()))
}

/// A Riot Client is running now (its lockfile exists; the client deletes it when it quits).
pub fn client_running() -> bool {
    client_lockfile().is_some_and(|l| l.is_file())
}

/// Asks the running Riot Client to start `<product>.<patchline>` (what its Play button does). Errors: no running
/// client, not signed in yet, or the client refused; the caller then falls back to the command line.
pub fn launch_via_client(native: &str) -> Result<(), String> {
    use base64::Engine as _;
    let (product, patchline) = native.rsplit_once('.').ok_or_else(|| format!("bad riot id: {native}"))?;
    if !is_id_part(product) || !is_id_part(patchline) {
        return Err(format!("bad riot id: {native}"));
    }
    let lock = client_lockfile().ok_or("no folder of the user's")?;
    let text = std::fs::read_to_string(&lock).map_err(|_| "Riot Client is not running".to_string())?;
    let (port, pw) = parse_lockfile(&text).ok_or("Riot Client lockfile not understood")?;
    // the client serves its API on loopback with a self-signed certificate: accepted for 127.0.0.1 only
    let tls = native_tls::TlsConnector::builder().danger_accept_invalid_certs(true).danger_accept_invalid_hostnames(true).build().map_err(|e| e.to_string())?;
    let agent = ureq::AgentBuilder::new().tls_connector(std::sync::Arc::new(tls)).timeout(std::time::Duration::from_secs(5)).redirects(0).build();
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("riot:{pw}"));
    let url = format!("https://127.0.0.1:{port}/product-launcher/v1/products/{product}/patchlines/{patchline}");
    match agent.post(&url).set("Authorization", &format!("Basic {auth}")).set("Content-Type", "application/json").send_string("{}") {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) => Err(format!("Riot Client answered {code}")),
        Err(e) => Err(format!("Riot Client not reachable: {}", e.kind())),
    }
}

/// The Riot Client removes the game, called as the game's entry in the Windows list calls it.
pub fn uninstall_cmd(native: &str) -> Option<LaunchCmd> {
    crate::removal::riot(native, &RiotSource::new().client_exe()?, &reg::uninstall_entries())
}

fn args_for(native: &str) -> Result<Vec<String>, SourceError> {
    let (product, patchline) = native.rsplit_once('.').ok_or_else(|| SourceError::Other(format!("bad riot id: {native}")))?;
    Ok(vec![format!("--launch-product={product}"), format!("--launch-patchline={patchline}")])
}

impl LibrarySource for RiotSource {
    fn id(&self) -> Source {
        Source::Riot
    }
    fn detect(&self) -> LauncherInfo {
        let exe = self.client_exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut games = self.dir().map(|d| scan_metadata(&d.join("Metadata"))).unwrap_or_default();
        report::read(games.len());
        // The metadata files can be missing or stale (moved game, other drive, cleaned ProgramData). The client's own list of
        // game folders and the "Apps & features" entries Riot writes per game fill in the gaps.
        let mut extra: Vec<(String, PathBuf)> = Vec::new();
        const INSTALLS: &str = "RiotClientInstalls.json";
        let installs = self.dir().filter(|d| d.is_dir()).map(|d| read_text(&d.join(INSTALLS)));
        if let Some(Err(e)) = &installs {
            report::unreadable(INSTALLS, e);
        }
        if let Some(Ok(json)) = installs {
            if parse_client_installs(&json).is_none() {
                report::problem(INSTALLS, "unknown format");
            }
            extra.extend(associated_folders(&json).into_iter().filter_map(|f| native_from_folder(&f).map(|n| (n, win_path(f.trim_end_matches(['/', '\\']))))));
        }
        let un = reg::uninstall_entries();
        for u in &un {
            if let (Some(native), Some(loc)) = (u.key.strip_prefix("Riot Game "), u.location.as_deref()) {
                if !native.starts_with("Riot_Client") && native.contains('.') {
                    extra.push((native.to_string(), win_path(loc.trim_matches('"').trim_end_matches(['/', '\\']))));
                }
            }
        }
        for (native, dir) in extra {
            if let Some(g) = games.iter_mut().find(|g| g.native_id == native) {
                // moved from a drive that is not connected now
                if !in_reach(g) && there(&dir) {
                    g.install_dir = Some(dir);
                }
                continue;
            }
            if !kept(&dir) {
                continue;
            }
            let product = native.rsplit_once('.').map_or(native.as_str(), |(p, _)| p);
            let (title, exe) = product_info(product);
            let mut g = ScannedGame::new(Source::Riot, native, title, true);
            g.install_dir = Some(dir);
            g.exe_hint = exe.map(str::to_string);
            games.push(g);
        }
        games.sort_by(|a, b| a.native_id.cmp(&b.native_id));
        let local = local_data();
        for g in &mut games {
            let product = g.native_id.split('.').next().unwrap_or("");
            g.last_played = last_played(product, g.install_dir.as_deref().filter(|d| !is_away(d)), local.as_deref());
            // no size: Riot's EstimatedSize in the uninstall entry is stale (seen: 72 MB for a 35 GB VALORANT), so the app measures the
            // folder when no game runs (`hex_store::diskuse`)
        }
        Ok(games)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let exe = self.client_exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), args_for(game.native_id())?))
    }
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        // The Riot Client installs a product when asked to launch one that is missing.
        self.launch_cmd(game)
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let exe = self.client_exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_metadata_folder_is_a_problem() {
        let d = std::env::temp_dir().join(format!("hex-riot-meta-{}", std::process::id()));
        assert!(report::problems_of(|| drop(scan_metadata(&d))).is_empty(), "no game was ever installed");
        std::fs::write(&d, "a file in its place").unwrap();
        let p = report::problems_of(|| drop(scan_metadata(&d)));
        std::fs::remove_file(&d).unwrap();
        assert!(p.len() == 1 && p[0].starts_with("Metadata/*/*.product_settings.yaml: cannot be read"), "{p:?}");
    }

    #[test]
    fn other_records_of_installed_games() {
        assert_eq!(native_from_folder("D:/Games/Other/Riot Games/VALORANT/live/").as_deref(), Some("valorant.live"));
        assert_eq!(native_from_folder(r"C:\Riot Games\League of Legends\live").as_deref(), Some("league_of_legends.live"));
        assert_eq!(native_from_folder("C:/Riot Games/LoR/pbe").as_deref(), Some("bacon.pbe"));
        assert_eq!(native_from_folder("C:/Riot Games/Riot Client"), None);
        assert_eq!(native_from_folder("live"), None);
        let j = r#"{"associated_client":{"D:/Games/Riot Games/VALORANT/live/":"C:/Riot Games/Riot Client/RiotClientServices.exe"},"rc_live":"x"}"#;
        assert_eq!(associated_folders(j), vec!["D:/Games/Riot Games/VALORANT/live/".to_string()]);
        assert!(associated_folders("{").is_empty());
        let y = "product_install_full_path: \"D:/\\u0418\\u0433\\u0440\\u044b/Riot Games/VALORANT/live\"\nx: 'a'\n";
        assert_eq!(yaml_top_level(y, "product_install_full_path").as_deref(), Some("D:/Игры/Riot Games/VALORANT/live"));
        assert_eq!(yaml_top_level(y, "x").as_deref(), Some("a"));
        assert_eq!(yaml_top_level("p: \"C:\\\\Riot\\\\x\"\n", "p").as_deref(), Some("C:\\Riot\\x"));
    }

    #[test]
    fn riot_titles_from_other_stores() {
        assert_eq!(product_for_title("VALORANT"), Some("valorant"));
        assert_eq!(product_for_title("League of Legends"), Some("league_of_legends"));
        assert_eq!(product_for_title("Legends of Runeterra"), Some("bacon"));
        assert_eq!(product_for_title("Valorant Soundtrack"), None);
        assert_eq!(product_for_title("Fortnite"), None);
    }

    #[test]
    fn lockfile() {
        assert_eq!(parse_lockfile("Riot Client:1234:51234:abcDEF_12:https\r\n"), Some((51234, "abcDEF_12".into())));
        assert_eq!(parse_lockfile("Riot Client:1234:0:x:https"), None);
        assert_eq!(parse_lockfile("Riot Client:1234:51234::https"), None);
        assert_eq!(parse_lockfile("Riot Client:1234:51234:x:http"), None);
        assert_eq!(parse_lockfile("garbage"), None);
        assert!(launch_via_client("valorant").is_err());
        assert!(launch_via_client("../x.live").is_err());
    }

    #[test]
    fn client_json() {
        let j = r#"{"patchlines":{"KeystoneFoundationLiveWin":"C:/Riot Games/Riot Client/RiotClientServices.exe"},"rc_default":"C:/Riot Games/Riot Client/RiotClientServices.exe","rc_live":"C:/Riot Games/Riot Client/RiotClientServices.exe"}"#;
        let (a, b) = if cfg!(windows) {
            (r"C:\Riot Games\Riot Client\RiotClientServices.exe", r"D:\r\c.exe")
        } else {
            ("C:/Riot Games/Riot Client/RiotClientServices.exe", "D:/r/c.exe")
        };
        assert_eq!(parse_client_installs(j), Some(PathBuf::from(a)));
        assert_eq!(parse_client_installs(r#"{"patchlines":{"x":"D:/r/c.exe"}}"#), Some(PathBuf::from(b)));
        assert_eq!(parse_client_installs("{"), None);
    }

    #[test]
    fn yaml_and_names() {
        let y = "dependencies:\n    vanguard: true\nproduct_install_full_path: \"D:/Games/Other/Riot Games/VALORANT/live\"\nproduct_install_root: \"D:/Games/Other/Riot Games\"\nsettings:\n    locale: \"ru_RU\"\n";
        assert_eq!(yaml_top_level(y, "product_install_full_path").as_deref(), Some("D:/Games/Other/Riot Games/VALORANT/live"));
        assert_eq!(yaml_top_level(y, "locale"), None); // nested
        assert_eq!(split_settings_name("valorant.live.product_settings.yaml"), Some(("valorant".into(), "live".into())));
        assert_eq!(split_settings_name("league_of_legends.live.product_settings.yaml").unwrap().0, "league_of_legends");
        assert_eq!(split_settings_name("valorant.live.ico"), None);
    }

    #[test]
    fn scan_fixture() {
        let base = std::env::temp_dir().join(format!("hex-riot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let install = base.join("Games").join("VALORANT").join("live");
        std::fs::create_dir_all(&install).unwrap();
        let meta = base.join("Meta").join("valorant.live");
        std::fs::create_dir_all(&meta).unwrap();
        let yaml = format!("product_install_full_path: \"{}\"\n", install.to_string_lossy().replace('\\', "/"));
        std::fs::write(meta.join("valorant.live.product_settings.yaml"), yaml).unwrap();
        std::fs::write(meta.join("valorant.live.ico"), b"i").unwrap();
        let gone = base.join("Meta").join("league_of_legends.live");
        std::fs::create_dir_all(&gone).unwrap();
        let nope = base.join("nope").to_string_lossy().replace('\\', "/");
        std::fs::write(gone.join("league_of_legends.live.product_settings.yaml"), format!("product_install_full_path: \"{nope}\"\n")).unwrap();
        let rc = base.join("Meta").join("Riot Client");
        std::fs::create_dir_all(&rc).unwrap();
        std::fs::write(rc.join("riot_client.live.product_settings.yaml"), format!("product_install_full_path: \"{}\"\n", install.to_string_lossy())).unwrap();

        let g = scan_metadata(&base.join("Meta"));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id(), "riot:valorant.live");
        assert_eq!(g[0].title, "VALORANT");
        assert!(g[0].installed && g[0].icon.is_some());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn league_on_a_mac() {
        let base = std::env::temp_dir().join(format!("hex-riot-mac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (riot, app) = (base.join("Riot Games"), base.join("League of Legends.app"));
        let meta = riot.join("Metadata/league_of_legends.live");
        for d in [&meta, &app, &riot.join("Riot Client.app/Contents/MacOS")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let src = RiotSource::with_program_data(&base);
        if src.detect().installed {
            return; // a real Riot Client, found through the registry of this PC
        }
        let exe = riot.join(MAC_CLIENT);
        std::fs::write(&exe, "").unwrap();
        std::fs::write(
            meta.join("league_of_legends.live.product_settings.yaml"),
            format!("product_install_full_path: \"{}\"\n", app.display().to_string().replace('\\', "/")),
        )
        .unwrap();
        assert_eq!(src.detect(), LauncherInfo { installed: true, exe: Some(exe.clone()) });
        let g = src.scan().unwrap();
        assert_eq!((g.len(), g[0].id().as_str(), g[0].install_dir.as_deref()), (1, "riot:league_of_legends.live", Some(app.as_path())));
        assert!(client_lockfile().unwrap().ends_with("Riot Games/Riot Client/Config/lockfile"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn last_played_from_game_and_launcher_logs() {
        let base = std::env::temp_dir().join(format!("hex-riot-lp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let local = base.join("Local");
        let launcher = local.join("Riot Games").join("Riot Client").join("Logs").join("Launcher");
        std::fs::create_dir_all(&launcher).unwrap();
        assert_eq!(last_played("valorant", None, Some(&local)), None, "nothing on disk: unknown, not a date");
        std::fs::write(launcher.join("a.log"), "args: --launch-product=league_of_legends").unwrap();
        assert_eq!(last_played("valorant", None, Some(&local)), None, "another product's launch does not count");
        std::fs::write(launcher.join("b.log"), "args:\n    --launch-product=valorant\n").unwrap();
        let t = last_played("valorant", None, Some(&local)).expect("launcher log of the product");
        assert!(t > 1_600_000_000);
        let logs = local.join("VALORANT").join("Saved").join("Logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("ShooterGame.log"), "x").unwrap();
        assert!(last_played("valorant", None, Some(&local)).unwrap() >= t);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn args() {
        assert_eq!(args_for("valorant.live").unwrap(), vec!["--launch-product=valorant", "--launch-patchline=live"]);
        assert_eq!(args_for("league_of_legends.pbe").unwrap()[0], "--launch-product=league_of_legends");
        assert!(args_for("nodot").is_err());
    }
}
