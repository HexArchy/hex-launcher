//! Battle.net adapter (best effort): games are found through their `Uninstall` registry entries (`Blizzard Uninstaller.exe ...
//! --uid=<product>`, whoever published the game), then through the Agent's `product.db`, because the client does not write an
//! entry for every game.
//!
//! Start: `Battle.net.exe --exec="launch <CODE>"` presses Play in the client (the link `battlenet://<CODE>` only opens the
//! game's page). A client that is still starting drops the request, so the app asks again (`commands.rs`). The client has no such
//! code for test realms and the WoW Classic versions: they start the way their own launcher does it, `--game= --gamepath=
//! --productcode=`, which opens the right version's page, where the user presses Play. Codes and commands: Playnite's Battle.net
//! plugin (BattleNetGames.cs, BattleNetGameController.cs) and bnetlauncher (gamesdb.ini, BnetClient2.cs).
//!
//! macOS: the same `product.db` below `/Users/Shared`, and the program inside `Battle.net.app` takes the same arguments (GOG Galaxy's
//! Battle.net plugin). Written from those sources, never tried on a Mac with Battle.net.

use crate::reg::{self, Uninstall};
use crate::report;
use crate::util::{exe_from_command, kept, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct BattleNetSource;

impl BattleNetSource {
    pub fn new() -> Self {
        Self
    }

    fn exe() -> Option<PathBuf> {
        if let Some(app) = crate::util::client_app(hex_platform::StoreId::BattleNet) {
            return Some(program_in(&app)).filter(|p| p.is_file());
        }
        let from_handler = reg::protocol_command("battlenet").and_then(|c| exe_from_command(&c));
        let from_un =
            reg::uninstall_entries().into_iter().find(|u| u.key == "Battle.net").and_then(|u| u.location).map(|l| win_path(&l).join("Battle.net.exe"));
        let default = crate::util::program_files_x86().map(|p| p.join("Battle.net").join("Battle.net.exe"));
        from_handler.into_iter().chain(from_un).chain(default).find(|p| p.is_file())
    }
}

/// The program inside the macOS bundle. `open -a` would drop the arguments when the client runs already.
fn program_in(app: &Path) -> PathBuf {
    app.join("Contents").join("MacOS").join("Battle.net")
}

/// The name the client's process has on this system.
pub fn client_process() -> &'static str {
    if hex_platform::Os::current() == hex_platform::Os::Macos {
        "Battle.net"
    } else {
        "Battle.net.exe"
    }
}

/// `--uid=wow --displayname=...` -> `wow`.
pub fn uid_from_uninstall(cmd: &str) -> Option<String> {
    let i = cmd.find("--uid=")? + 6;
    let rest = &cmd[i..];
    let end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
    let uid = &rest[..end];
    (!uid.is_empty()).then(|| uid.to_string())
}

/// `(uid, code of `--exec="launch <code>"`, title for a game known only from product.db)`.
const PRODUCTS: [(&str, &str, &str); 39] = [
    ("wow", "WoW", "World of Warcraft"),
    ("diablo3", "D3", "Diablo III"),
    ("d3", "D3", "Diablo III"),
    ("d3cn", "D3CN", "Diablo III"),
    ("fen", "Fen", "Diablo IV"),
    ("osi", "OSI", "Diablo II: Resurrected"),
    ("anbs", "ANBS", "Diablo Immortal"),
    ("d1", "D1", "Diablo"),
    ("s1", "S1", "StarCraft"),
    ("s2", "S2", "StarCraft II"),
    ("w1", "W1", "Warcraft: Orcs & Humans"),
    ("w1r", "W1R", "Warcraft: Remastered"),
    ("w2", "W2", "Warcraft II: Battle.net Edition"),
    ("w2r", "W2R", "Warcraft II: Remastered"),
    ("w3", "W3", "Warcraft III: Reforged"),
    ("gryphon", "GRY", "Warcraft Rumble"),
    ("hs_beta", "WTCG", "Hearthstone"),
    ("hearthstone", "WTCG", "Hearthstone"),
    ("heroes", "Hero", "Heroes of the Storm"),
    ("hero", "Hero", "Heroes of the Storm"),
    ("prometheus", "Pro", "Overwatch"),
    ("rtro", "RTRO", "Blizzard Arcade Collection"),
    ("viper", "VIPR", "Call of Duty: Black Ops 4"),
    ("odin", "ODIN", "Call of Duty: Modern Warfare"),
    ("lazarus", "LAZR", "Call of Duty: Modern Warfare 2 Campaign Remastered"),
    ("zeus", "ZEUS", "Call of Duty: Black Ops Cold War"),
    ("fore", "FORE", "Call of Duty: Vanguard"),
    ("auks", "AUKS", "Call of Duty"),
    ("pinta", "PNTA", "Call of Duty: Modern Warfare III"),
    ("wlby", "WLBY", "Crash Bandicoot 4: It's About Time"),
    ("aris", "ARIS", "DOOM: The Dark Ages"),
    ("scorpio", "SCOR", "Sea of Thieves"),
    ("arkansas", "ARK", "The Outer Worlds 2"),
    ("libra", "LBRA", "Tony Hawk's Pro Skater 3 + 4"),
    ("aqua", "AQUA", "Avowed"),
    // started by their page: no code
    ("wow_classic", "", "World of Warcraft Classic"),
    ("wow_classic_era", "", "World of Warcraft Classic Era"),
    ("wow_classic_anniversary", "", "World of Warcraft Classic Anniversary"),
    ("wow_classic_titan", "", "World of Warcraft Classic Titan Reforged"),
];

/// Products of the client itself.
pub(crate) const CLIENT_PARTS: [&str; 4] = ["battle.net", "agent", "bna", "agent_beta"];

/// `wow_enus` -> `wow`: some installs carry their language in the uid.
pub fn product_of(uid: &str) -> &str {
    const LANGUAGES: [&str; 18] =
        ["enus", "engb", "ensg", "eneu", "dede", "frfr", "eses", "esmx", "itit", "ruru", "plpl", "ptbr", "ptpt", "kokr", "jajp", "zhcn", "zhtw", "thth"];
    match uid.rsplit_once('_') {
        Some((p, l)) if !p.is_empty() && LANGUAGES.iter().any(|x| x.eq_ignore_ascii_case(l)) => p,
        _ => uid,
    }
}

fn product(uid: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let p = product_of(uid);
    PRODUCTS.iter().find(|(u, ..)| u.eq_ignore_ascii_case(p))
}

/// The code the client starts this product by; `None`: only its page can be opened.
pub fn launch_code(uid: &str) -> Option<&'static str> {
    product(uid).map(|p| p.1).filter(|c| !c.is_empty())
}

/// The client only opens this product's page: the user presses Play there.
pub fn page_only(uid: &str) -> bool {
    launch_code(uid).is_none()
}

/// The folder of one World of Warcraft version: they share one install folder, with `_retail_`, `_classic_`, `_ptr_`... inside.
/// `None` for other games.
fn wow_version_folder(uid: &str) -> Option<String> {
    Some(match product_of(uid).to_ascii_lowercase().strip_prefix("wow")? {
        "" => "_retail_".into(),
        "t" => "_ptr_".into(),
        "xptr" => "_xptr_".into(),
        "_classic_anniversary" => "_anniversary_".into(),
        rest => format!("_{}_", rest.trim_matches('_')),
    })
}

/// The version's own folder when it is there, so that one version running is not taken for another.
fn game_dir(uid: &str, root: PathBuf, dir_exists: &impl Fn(&PathBuf) -> bool) -> PathBuf {
    wow_version_folder(uid).map(|v| root.join(v)).filter(dir_exists).unwrap_or(root)
}

/// The folder the client knows (`game_dir` undone).
fn client_dir(uid: &str, dir: &Path) -> PathBuf {
    let own = wow_version_folder(uid).is_some_and(|v| dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(&*v)));
    if own { dir.parent().unwrap_or(dir) } else { dir }.to_path_buf()
}

/// Only plain id characters reach a command line.
fn safe_uid(uid: &str) -> bool {
    !uid.is_empty() && uid.len() <= 64 && uid.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn launch_args(uid: &str, dir: Option<&Path>) -> Option<Vec<String>> {
    if !safe_uid(uid) {
        return None;
    }
    if let Some(code) = launch_code(uid) {
        return Some(vec![format!("--exec=launch {code}")]);
    }
    let mut args = vec![format!("--game={uid}")];
    args.extend(dir.map(|d| format!("--gamepath={}", client_dir(uid, d).to_string_lossy())));
    args.push(format!("--productcode={}", product_of(uid)));
    Some(args)
}

/// Blizzard's uninstaller, which asks the user itself. `None` for a game without an entry in the Windows list.
pub fn uninstall_cmd(uid: &str) -> Option<LaunchCmd> {
    let agent = crate::util::program_data()?.join("Battle.net").join("Agent");
    crate::removal::battlenet(uid, &agent, &reg::uninstall_entries())
}

pub fn games_from_uninstall(entries: &[Uninstall], dir_exists: impl Fn(&PathBuf) -> bool) -> Vec<ScannedGame> {
    let mut out: Vec<ScannedGame> = Vec::new();
    for u in entries {
        let Some(cmd) = u.uninstall.as_deref() else { continue };
        // Call of Duty and other partners' games name their own publisher, but Blizzard's uninstaller
        let low = cmd.to_ascii_lowercase();
        if !u.publisher.as_deref().is_some_and(|p| p.contains("Blizzard")) && !low.contains("blizzard uninstaller") && !low.contains("battle.net") {
            continue;
        }
        let Some(uid) = uid_from_uninstall(cmd) else { continue };
        if !safe_uid(&uid) || CLIENT_PARTS.contains(&uid.as_str()) || out.iter().any(|g| g.native_id == uid) {
            continue;
        }
        report::read(1);
        let Some(dir) = u.location.as_deref().filter(|l| !l.trim_matches([' ', '"']).is_empty()).map(win_path).filter(|d| dir_exists(d)) else {
            report::dropped(&u.name, "folder missing");
            continue;
        };
        let mut g = ScannedGame::new(Source::BattleNet, uid.clone(), u.name.clone(), true);
        g.install_dir = Some(game_dir(&uid, dir, &dir_exists));
        g.size_bytes = u.size_kb.map(|k| k * 1024);
        out.push(g);
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    out
}

/// Installed games of `product.db` that the uninstall list lacks. Only products with a known name: the file has no titles.
pub fn add_from_product_db(games: &mut Vec<ScannedGame>, db: &[Product], dir_exists: impl Fn(&PathBuf) -> bool) {
    for p in db.iter().filter(|p| p.installed && p.playable && safe_uid(&p.uid)) {
        let Some((base, _, title)) = product(&p.uid) else {
            if !CLIENT_PARTS.contains(&p.uid.as_str()) && !games.iter().any(|g| g.native_id == p.uid) {
                report::game_note(format!("unknown Battle.net product, not added: {}", p.uid));
            }
            continue;
        };
        if games.iter().any(|g| g.native_id == p.uid || product_of(&g.native_id).eq_ignore_ascii_case(base)) {
            continue;
        }
        let Some(dir) = p.dir.as_deref().filter(|d| !d.trim().is_empty()).map(win_path).filter(|d| dir_exists(d)) else { continue };
        report::game_note(format!("from product.db only: {title}"));
        let mut g = ScannedGame::new(Source::BattleNet, p.uid.clone(), *title, true);
        g.install_dir = Some(game_dir(&p.uid, dir, &dir_exists));
        games.push(g);
    }
    games.sort_by_key(|g| g.title.to_lowercase());
}

/// `%ProgramData%\Battle.net\Agent\product.db`; macOS: `/Users/Shared/Battle.net/Agent/product.db`.
pub fn product_db() -> Option<PathBuf> {
    let root = crate::util::program_data().map(|p| p.join("Battle.net")).or_else(|| crate::util::unix_store_root(hex_platform::StoreId::BattleNet))?;
    Some(root.join("Agent").join("product.db"))
}

impl LibrarySource for BattleNetSource {
    fn id(&self) -> Source {
        Source::BattleNet
    }
    fn detect(&self) -> LauncherInfo {
        let exe = Self::exe();
        LauncherInfo { installed: exe.is_some() || crate::util::client_app(hex_platform::StoreId::BattleNet).is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let mut games = games_from_uninstall(&reg::uninstall_entries(), |p| kept(p));
        if let Some(db) = product_db().filter(|p| report::path("Battle.net product list", p)) {
            match std::fs::read(&db).map(|b| parse_product_db(&b)) {
                // the client itself is always in it
                Ok(Some(products)) if !products.is_empty() => add_from_product_db(&mut games, &products, |p| kept(p)),
                Ok(_) => report::problem("product.db", "unknown format"),
                Err(e) => report::unreadable("product.db", &e),
            }
        } else if Self::exe().is_some() {
            report::problem("product.db", "missing");
        }
        Ok(games)
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let exe = Self::exe().ok_or(SourceError::NotInstalled)?;
        let args = launch_args(game.native_id(), game.install_dir.as_deref())
            .ok_or_else(|| SourceError::Unsupported(format!("bad Battle.net id: {}", game.native_id())))?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), args))
    }
    /// The game's page in the client, which has the Install button.
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let exe = Self::exe().ok_or(SourceError::NotInstalled)?;
        if !safe_uid(game.native_id()) {
            return Err(SourceError::Unsupported(format!("bad Battle.net id: {}", game.native_id())));
        }
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![format!("--game={}", game.native_id())]))
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        if let Some(app) = crate::util::client_app(hex_platform::StoreId::BattleNet) {
            return Ok(crate::util::open_app(&app));
        }
        let exe = Self::exe().ok_or(SourceError::NotInstalled)?;
        Ok(LaunchCmd::exe(exe.to_string_lossy(), vec![]))
    }
}

// ---- product.db (protobuf) ----

/// What the client does with a product.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Update,
    Backfill,
    Repair,
    /// Nothing: whatever is left to load stands still.
    Idle,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Product {
    pub uid: String,
    pub dir: Option<String>,
    pub installed: bool,
    pub playable: bool,
    pub complete: bool,
    pub total: u64,
    pub remaining: u64,
    /// `None`: the file does not say, or says something new.
    pub operation: Option<Operation>,
}

enum Field<'a> {
    Num(u64),
    Bytes(&'a [u8]),
}

fn varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let (c, rest) = b.split_first()?;
        *b = rest;
        v |= u64::from(c & 0x7f) << (7 * i);
        if c & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Numbers and nested parts of one protobuf message; `None` when the bytes are not one.
fn fields(mut b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let tag = varint(&mut b)?;
        match tag & 7 {
            0 => out.push((tag >> 3, Field::Num(varint(&mut b)?))),
            1 => b = b.get(8..)?,
            5 => b = b.get(4..)?,
            2 => {
                let n = usize::try_from(varint(&mut b)?).ok()?;
                out.push((tag >> 3, Field::Bytes(b.get(..n)?)));
                b = &b[n..];
            }
            _ => return None,
        }
    }
    Some(out)
}

fn sub<'a>(f: &[(u64, Field<'a>)], n: u64) -> Option<&'a [u8]> {
    f.iter().find_map(|(k, v)| match v {
        Field::Bytes(b) if *k == n => Some(*b),
        _ => None,
    })
}
fn maybe_num(f: &[(u64, Field<'_>)], n: u64) -> Option<u64> {
    f.iter().find_map(|(k, v)| match v {
        Field::Num(x) if *k == n => Some(*x),
        _ => None,
    })
}
fn num(f: &[(u64, Field<'_>)], n: u64) -> u64 {
    maybe_num(f, n).unwrap_or(0)
}

pub fn parse_product_db(data: &[u8]) -> Option<Vec<Product>> {
    let mut out = Vec::new();
    for (k, v) in fields(data)? {
        let (1, Field::Bytes(b)) = (k, v) else { continue };
        let p = fields(b)?;
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
        let uid = sub(&p, 1).and_then(text)?;
        let dir = sub(&p, 3).and_then(fields).and_then(|s| sub(&s, 1).and_then(text));
        let Some(cached) = sub(&p, 4).and_then(fields) else { continue };
        let base = sub(&cached, 1).and_then(fields).unwrap_or_default();
        let up = sub(&cached, 4).and_then(fields).unwrap_or_default();
        let operation = sub(&p, 5).and_then(fields).and_then(|o| maybe_num(&o, 1)).and_then(|n| match n {
            0 => Some(Operation::Update),
            1 => Some(Operation::Backfill),
            2 => Some(Operation::Repair),
            // -1
            u64::MAX => Some(Operation::Idle),
            _ => None,
        });
        out.push(Product {
            uid,
            dir,
            installed: num(&base, 1) != 0,
            playable: num(&base, 2) != 0,
            complete: num(&base, 3) != 0,
            total: num(&up, 4),
            remaining: num(&up, 5),
            operation,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(key: &str, name: &str, cmd: &str, loc: &str) -> Uninstall {
        Uninstall {
            key: key.into(),
            name: name.into(),
            publisher: Some("Blizzard Entertainment".into()),
            uninstall: Some(cmd.into()),
            location: Some(loc.into()),
            ..Default::default()
        }
    }

    #[test]
    fn uid_and_codes() {
        let c = r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=battle.net --displayname="Battle.net""#;
        assert_eq!(uid_from_uninstall(c).as_deref(), Some("battle.net"));
        assert_eq!(uid_from_uninstall("x --uid=wow"), Some("wow".into()));
        assert_eq!(uid_from_uninstall("nothing"), None);
        for (uid, code) in [("prometheus", "Pro"), ("diablo3_engb", "D3"), ("heroes", "Hero"), ("s2_ruru", "S2"), ("Fen", "Fen"), ("wow_enus", "WoW")] {
            assert_eq!(launch_code(uid), Some(code), "{uid}");
        }
        for uid in ["wow_classic", "wow_classic_era", "wowt", "prometheus_ptr", "newgame"] {
            assert_eq!(launch_code(uid), None, "{uid}: another version must not start the main game");
            assert!(page_only(uid), "{uid}");
        }
        assert!(!page_only("wow") && !page_only("fen"));
    }

    #[test]
    fn games() {
        let v = vec![
            u("Battle.net", "Battle.net", "x --uid=battle.net", r"C:\bn"),
            u("Overwatch", "Overwatch", "x --uid=prometheus --lang=enUS", r"D:\Games\Overwatch"),
            u("Dup", "Overwatch dup", "x --uid=prometheus", r"D:\Games\Overwatch"),
            u("Gone", "Gone", "x --uid=d3", r"D:\nope"),
            Uninstall { key: "k".into(), name: "Other".into(), publisher: Some("Valve".into()), ..Default::default() },
        ];
        let g = games_from_uninstall(&v, |p| p.to_string_lossy().contains("Overwatch"));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].id(), "battlenet:prometheus");
    }

    #[test]
    fn start_commands() {
        assert_eq!(launch_args("s2_ruru", None).unwrap(), ["--exec=launch S2"]);
        let root = win_path(if cfg!(windows) { r"D:\Games\World of Warcraft" } else { "/games/World of Warcraft" });
        let page = |uid: &str, dir: &Path| launch_args(uid, Some(dir)).unwrap();
        let want = ["--game=wow_classic_era".to_string(), format!("--gamepath={}", root.display()), "--productcode=wow_classic_era".into()];
        assert_eq!(page("wow_classic_era", &root.join("_classic_era_")), want, "the client gets the shared folder");
        assert_eq!(page("wow_classic_era", &root), want);
        assert!(launch_args("a b\" --x", None).is_none());
    }

    #[test]
    fn versions_of_one_game_partners_and_quoted_folders() {
        let un = |uid: &str| format!(r#""C:\ProgramData\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid={uid} --displayname="X""#);
        let wow = r"D:\World of Warcraft";
        let mut cod = u("Call of Duty", "Call of Duty", &un("auks"), "\"E:\\Call of Duty\"");
        cod.publisher = Some("Activision".into());
        let mut alien = u("Alien", "Alien", "C:\\x\\setup.exe --uid=alien", r"E:\Alien");
        alien.publisher = Some("Somebody".into());
        let v = [u("w", "World of Warcraft", &un("wow"), wow), u("c", "World of Warcraft Classic", &un("wow_classic"), wow), cod, alien];
        let g = games_from_uninstall(&v, |_| true);
        let got: Vec<(&str, PathBuf)> = g.iter().map(|g| (g.native_id.as_str(), g.install_dir.clone().unwrap())).collect();
        let w = win_path(wow);
        assert_eq!(got, [("auks", win_path(r"E:\Call of Duty")), ("wow", w.join("_retail_")), ("wow_classic", w.join("_classic_"))]);
        // an old install without the version folders
        let g = games_from_uninstall(&v[..1], |p| *p == w);
        assert_eq!(g[0].install_dir, Some(w));
    }

    #[test]
    fn a_mac_client_is_started_from_inside_its_bundle_and_lists_its_games() {
        let exe = program_in(Path::new("/Applications/Battle.net.app"));
        assert_eq!(exe.to_string_lossy().replace('\\', "/"), "/Applications/Battle.net.app/Contents/MacOS/Battle.net");
        // no uninstall entries there: everything comes from product.db
        let p = Product { uid: "hs_beta".into(), dir: Some("/Applications/Hearthstone".into()), installed: true, playable: true, ..Default::default() };
        let mut games = vec![];
        add_from_product_db(&mut games, &[p], |_| true);
        assert_eq!((games.len(), games[0].title.as_str(), games[0].installed), (1, "Hearthstone", true));
    }

    #[test]
    fn product_db_fills_the_gaps_only() {
        let p = |uid: &str, dir: &str, playable| Product { uid: uid.into(), dir: Some(dir.into()), installed: playable, playable, ..Default::default() };
        let db = [
            p("agent", "C:/a", true),
            p("s2", "D:/StarCraft II", true),
            p("diablo3_engb", "D:/D3", true),
            p("fen", "D:/D4", false),
            p("osi", "Z:/gone", true),
            p("unheard_of", "D:/new", true),
        ];
        let mut games = vec![ScannedGame::new(Source::BattleNet, "s2_ruru", "StarCraft II", true)];
        add_from_product_db(&mut games, &db, |d| !d.to_string_lossy().contains("gone"));
        let got: Vec<(String, &str)> = games.iter().map(|g| (g.id(), g.title.as_str())).collect();
        assert_eq!(got, [("battlenet:diablo3_engb".to_string(), "Diablo III"), ("battlenet:s2_ruru".to_string(), "StarCraft II")]);
    }

    #[test]
    fn new_versions_of_wow_and_a_product_nobody_knows() {
        let p = |uid: &str, dir: &str| Product { uid: uid.into(), dir: Some(dir.into()), installed: true, playable: true, ..Default::default() };
        let wow = "D:/World of Warcraft";
        let db = [p("agent", "C:/a"), p("wow_classic_anniversary", wow), p("wow_classic_titan", wow), p("moss", "D:/Moss"), p("listed", "D:/Listed")];
        let mut games = vec![ScannedGame::new(Source::BattleNet, "listed", "By the list of Windows", true)];
        let notes = report::lines_of(|| add_from_product_db(&mut games, &db, |_| true));
        let dir = |uid: &str| games.iter().find(|g| g.native_id == uid).and_then(|g| g.install_dir.clone());
        assert_eq!(dir("wow_classic_anniversary"), Some(win_path(wow).join("_anniversary_")));
        assert_eq!(dir("wow_classic_titan"), Some(win_path(wow).join("_classic_titan_")));
        assert!(page_only("wow_classic_anniversary") && page_only("wow_classic_titan"));
        assert_eq!(games.len(), 3);
        let unknown: Vec<&String> = notes.iter().filter(|l| l.contains("unknown")).collect();
        assert_eq!(unknown, ["  unknown Battle.net product, not added: moss"]);
    }

    fn b(n: u8, v: &[u8]) -> Vec<u8> {
        [&[n << 3 | 2, v.len() as u8], v].concat()
    }
    fn n(k: u8, mut v: u64) -> Vec<u8> {
        let mut o = vec![k << 3];
        while v >= 0x80 {
            o.push(v as u8 | 0x80);
            v >>= 7;
        }
        o.push(v as u8);
        o
    }

    #[test]
    fn reads_progress_and_refuses_junk() {
        let base = [n(1, 0), n(2, 0), n(3, 0)].concat();
        let up = [vec![2 << 3 | 1, 0, 0, 0, 0, 0, 0, 0, 0], n(4, 5_000_000_000), n(5, 1_000_000_000)].concat();
        let cached = [b(1, &base), b(4, &up)].concat();
        let p = [b(1, b"prometheus"), b(2, b"pro"), b(3, &b(1, b"D:/OW")), b(4, &cached)].concat();
        let v = parse_product_db(&b(1, &p)).unwrap();
        let want = Product { uid: "prometheus".into(), dir: Some("D:/OW".into()), total: 5_000_000_000, remaining: 1_000_000_000, ..Default::default() };
        assert_eq!(v, vec![want]);
        let with = |field5: &[u8]| parse_product_db(&b(1, &[&p[..], field5].concat())).unwrap()[0].operation;
        for (n1, want) in
            [(0, Some(Operation::Update)), (1, Some(Operation::Backfill)), (2, Some(Operation::Repair)), (u64::MAX, Some(Operation::Idle)), (9, None)]
        {
            assert_eq!(with(&b(5, &n(1, n1))), want, "{n1}");
        }
        assert_eq!((with(&b(5, &n(2, 1))), with(&b(5, b"\xff"))), (None, None));
        assert!(parse_product_db(b"\x0a\xff\xff").is_none());
        assert!(parse_product_db(b"").unwrap().is_empty());
    }
}
