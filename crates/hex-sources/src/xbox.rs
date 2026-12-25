//! Xbox app / PC Game Pass / Microsoft Store adapter (Windows): installed games only, read without administrator rights.
//!
//! * the list of packages is the signed-in user's package registry (`hex_platform::packages`); a package that is not registered
//!   for this user cannot be started, so nothing else can add a game;
//! * the game folders are `<drive>\XboxGames\<title>\Content` (the folder name comes from `<drive>\.GamingRoot`), else the
//!   package's own folder under `WindowsApps`: that folder cannot be listed from above, but its own files usually can be read;
//! * **a package is a game** when it lies in an Xbox game folder, or ships a `MicrosoftGame.config` with a PC executable (every GDK game, so every current PC Game
//!   Pass title), or is listed by Gaming Services, or carries an Xbox Live game's `xboxservices.config` or `ms-xbl-<title id>`
//!   protocol (older UWP games). Nothing else counts: an ordinary Store app has none of these. A Store game without any Xbox
//!   service is therefore not listed;
//! * start: `shell:AppsFolder\<family>!<app id>` through Explorer, like a Start menu tile. The native id is the package family name,
//!   which stays the same across updates; the app id is looked up at launch.

use crate::reg::{self, Hive};
use crate::report;
use crate::util::{is_away, read_text};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use hex_platform::packages::{self, AppPackage};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::Instant;

const XBOX_APP: &str = "Microsoft.GamingApp_8wekyb3d8bbwe";
const GAMING_SERVICES: &str = r"SOFTWARE\Microsoft\GamingServices\PackageRepository\Package";
/// Packages that carry game marks but are not games: Xbox system parts, and the Minecraft Launcher, which has its own tile
/// (`thirdparty`).
const NOT_GAMES: [&str; 4] = ["Microsoft.GamingApp", "Microsoft.GamingServices", "Microsoft.Xbox", "Microsoft.4297127D64EC6"];

// ---- XML (attributes of flat, machine-written files) ------------------------------------------------------------------------------

pub(crate) struct Tag<'a> {
    /// Without the namespace prefix; `/Name` for a closing tag.
    pub name: &'a str,
    pub attrs: &'a str,
    /// Text up to the next tag.
    pub text: &'a str,
}

pub(crate) fn tags(xml: &str) -> Vec<Tag<'_>> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        if let Some(c) = rest.strip_prefix("!--") {
            let Some(e) = c.find("-->") else { break };
            rest = &c[e + 3..];
            continue;
        }
        let Some(end) = tag_end(rest) else { break };
        let body = &rest[..end];
        rest = &rest[end + 1..];
        let (name, attrs) = body.split_once(char::is_whitespace).unwrap_or((body.trim_end_matches('/'), ""));
        let local = match name.strip_prefix('/') {
            Some(n) if !n.contains(':') => name,
            Some(n) => &n[n.find(':').map_or(0, |i| i + 1)..],
            None => name.rsplit(':').next().unwrap_or(name),
        };
        out.push(Tag { name: local, attrs, text: &rest[..rest.find('<').unwrap_or(rest.len())] });
    }
    out
}

/// Position of the `>` that closes a tag (one inside a quoted value does not).
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None => {}
        }
    }
    None
}

pub(crate) fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let decoded = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let c = match &rest[1..e] {
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "amp" => '&',
                n => {
                    let n = n.strip_prefix('#')?;
                    let v = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    char::from_u32(v)?
                }
            };
            Some((c, e + 1))
        });
        let (c, used) = decoded.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = after[1..].find(q)?;
        if key.eq_ignore_ascii_case(name) {
            let v = unescape(after[1..1 + end].trim());
            return (!v.is_empty()).then_some(v);
        }
        rest = &after[end + 2..];
    }
    None
}

// ---- what the two files say ---------------------------------------------------------------------------------------------------------

/// `MicrosoftGame.config`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GameConfig {
    pub title: Option<String>,
    /// App ids of the executables meant for a PC, in file order.
    pub apps: Vec<String>,
    /// Logo files relative to the game folder, biggest first.
    pub logos: Vec<String>,
    /// Its number in the Microsoft Store.
    pub store_id: Option<String>,
}

/// The number of a game in the Microsoft Store (`9NZTKMP36L8J`): it goes into a link.
pub fn valid_product_id(id: &str) -> bool {
    id.len() == 12 && id.starts_with('9') && id.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn parse_config(xml: &str) -> Option<GameConfig> {
    let tags = tags(xml);
    tags.iter().find(|t| t.name == "Game")?;
    let mut c = GameConfig::default();
    for t in &tags {
        match t.name {
            "Executable" => {
                let pc = attr(t.attrs, "TargetDeviceFamily").is_none_or(|f| f.eq_ignore_ascii_case("PC") || f.eq_ignore_ascii_case("Windows.Desktop"));
                let dev = attr(t.attrs, "IsDevOnly").is_some_and(|v| v.eq_ignore_ascii_case("true"));
                if pc && !dev && attr(t.attrs, "Name").is_some() {
                    c.apps.push(attr(t.attrs, "Id").unwrap_or_else(|| "Game".into()));
                }
            }
            "StoreId" => c.store_id = Some(t.text.trim().to_ascii_uppercase()).filter(|s| valid_product_id(s)),
            "ShellVisuals" => {
                c.title = attr(t.attrs, "DefaultDisplayName");
                c.logos = ["Square480x480Logo", "Square150x150Logo", "StoreLogo"].iter().filter_map(|n| attr(t.attrs, n)).collect();
            }
            _ => {}
        }
    }
    Some(c)
}

/// `AppxManifest.xml`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub identity: String,
    pub title: Option<String>,
    /// Apps shown in the Start menu, in file order.
    pub apps: Vec<String>,
    pub protocols: Vec<String>,
    pub logos: Vec<String>,
}

pub fn parse_manifest(xml: &str) -> Option<Manifest> {
    let mut m = Manifest::default();
    let mut app: Option<String> = None;
    for t in tags(xml) {
        match t.name {
            "Identity" if m.identity.is_empty() => m.identity = attr(t.attrs, "Name")?,
            // the first one is the package's own (`Properties`)
            "DisplayName" if m.title.is_none() => m.title = Some(unescape(t.text.trim())).filter(|s| !s.is_empty()),
            "Application" => app = attr(t.attrs, "Id"),
            "VisualElements" => {
                let hidden = attr(t.attrs, "AppListEntry").is_some_and(|v| v.eq_ignore_ascii_case("none"));
                m.apps.extend(app.take().filter(|_| !hidden));
                m.logos.extend(attr(t.attrs, "Square150x150Logo"));
            }
            "DefaultTile" => m.logos.extend(attr(t.attrs, "Square310x310Logo")),
            "Protocol" => m.protocols.extend(attr(t.attrs, "Name").map(|n| n.to_ascii_lowercase())),
            _ => {}
        }
    }
    m.logos.reverse();
    (!m.identity.is_empty()).then_some(m)
}

/// Folder names in a `.GamingRoot` file: `RGBX`, a count, then NUL-terminated UTF-16 paths relative to the drive.
pub fn parse_gaming_root(b: &[u8]) -> Vec<String> {
    let Some(rest) = b.strip_prefix(b"RGBX") else { return Vec::new() };
    let Some((n, rest)) = rest.split_first_chunk::<4>() else { return Vec::new() };
    let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    units
        .split(|c| *c == 0)
        .map(String::from_utf16_lossy)
        .filter(|s| !s.is_empty() && !s.contains("..") && !s.contains(':'))
        .take(u32::from_le_bytes(*n).min(64) as usize)
        .collect()
}

/// `ms-xbl-<8 hex digits>`: the protocol Xbox Live gives a game for its invites.
fn is_title_protocol(p: &str) -> bool {
    p.strip_prefix("ms-xbl-").is_some_and(|h| h.len() == 8 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Store decorations that name the platform, not the game, dropped so the copy merges with the ones of other stores:
/// `DOOM Eternal (PC)`, `Hades - Windows 10`. "Minecraft for Windows" keeps its name: that is another game than Minecraft: Java Edition.
pub fn clean_title(title: &str) -> String {
    const PLATFORMS: [&str; 9] =
        ["pc", "windows", "windows 10", "windows 11", "win10", "windows version", "windows edition", "pc version", "microsoft store edition"];
    let mut t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    loop {
        let cut = if let Some((head, tail)) = t.strip_suffix(')').and_then(|s| s.rsplit_once('(')) {
            PLATFORMS.contains(&tail.trim().to_lowercase().as_str()).then(|| head.trim_end().len())
        } else {
            [" - ", " \u{2013} "]
                .iter()
                .find_map(|sep| t.rsplit_once(sep))
                .filter(|(_, tail)| PLATFORMS.contains(&tail.trim().to_lowercase().as_str()))
                .map(|(h, _)| h.trim_end().len())
        };
        match cut {
            Some(n) if n > 0 => t.truncate(n),
            _ => return t,
        }
    }
}

// ---- packages -> games ----------------------------------------------------------------------------------------------------------------

/// What the PC says, so the decisions can be tested with fixture files.
pub trait Pc {
    fn packages(&self) -> Vec<AppPackage>;
    /// One of them, by its full name.
    fn package(&self, full_name: &str) -> Option<AppPackage>;
    /// Full names of a family installed right now.
    fn registered(&self, family: &str) -> Vec<String>;
    fn drives(&self) -> Vec<PathBuf>;
    /// Package full names listed by Gaming Services.
    fn gaming_services(&self) -> Vec<String>;
    fn text(&self, p: &AppPackage, text: &str) -> Option<String>;
}

struct RealPc;

impl Pc for RealPc {
    fn packages(&self) -> Vec<AppPackage> {
        packages::installed()
    }
    fn package(&self, full_name: &str) -> Option<AppPackage> {
        packages::one(full_name)
    }
    fn registered(&self, family: &str) -> Vec<String> {
        packages::registered(family)
    }
    fn drives(&self) -> Vec<PathBuf> {
        packages::fixed_drives()
    }
    fn gaming_services(&self) -> Vec<String> {
        reg::value_names(Hive::Lm, GAMING_SERVICES)
    }
    fn text(&self, p: &AppPackage, text: &str) -> Option<String> {
        packages::resolve_text(&p.full_name, p.identity(), text)
    }
}

/// A game and the app id that starts it.
#[derive(Debug, Clone)]
pub struct Found {
    pub game: ScannedGame,
    pub app: String,
    /// Its number in the Microsoft Store, where its files say it.
    pub product: Option<String>,
}

fn read_in(dir: &Path, name: &str) -> Option<String> {
    read_text(&dir.join(name)).ok()
}

/// `(folder with the game's files, folder title)` by lowercase package identity, from the Xbox game folders of every drive.
fn game_folders(pc: &dyn Pc) -> BTreeMap<String, (PathBuf, String)> {
    let mut out = BTreeMap::new();
    for drive in pc.drives() {
        let marker = drive.join(".GamingRoot");
        let mut roots: Vec<PathBuf> = Vec::new();
        if report::path("drive marker", &marker) {
            let names = std::fs::read(&marker).map(|b| parse_gaming_root(&b)).unwrap_or_default();
            if names.is_empty() {
                report::problem(".GamingRoot (Xbox game folder of a drive)", "unreadable or in an unknown format");
            }
            roots = names.iter().map(|r| drive.join(r.trim_matches(['\\', '/']))).collect();
        }
        for extra in [drive.join("XboxGames"), drive.join("Program Files").join("ModifiableWindowsApps")] {
            if extra.is_dir() && !roots.contains(&extra) {
                roots.push(extra);
            }
        }
        for root in roots {
            report::path("game folder", &root);
            for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                let top = e.path();
                let dir =
                    [top.join("Content"), top.clone()].into_iter().find(|d| d.join("appxmanifest.xml").is_file() || d.join("MicrosoftGame.config").is_file());
                let Some(dir) = dir else { continue };
                // both files name the package in their `Identity`
                let id = ["appxmanifest.xml", "MicrosoftGame.config"]
                    .iter()
                    .filter_map(|n| read_in(&dir, n))
                    .find_map(|x| tags(&x).iter().find(|t| t.name == "Identity").and_then(|t| attr(t.attrs, "Name")));
                match id {
                    Some(id) => {
                        out.entry(id.to_lowercase()).or_insert((dir, e.file_name().to_string_lossy().into_owned()));
                    }
                    None => report::dropped(&top.display().to_string(), "no package name in its files"),
                }
            }
        }
    }
    out
}

/// First of the logo files (or its scaled variant) that exists.
fn logo_file(dir: &Path, logos: &[String]) -> Option<PathBuf> {
    logos.iter().filter(|l| !l.contains("..") && !l.contains(':')).find_map(|l| {
        let p = dir.join(l.replace('\\', std::path::MAIN_SEPARATOR_STR));
        let (stem, ext) = (p.file_stem()?.to_string_lossy().into_owned(), p.extension()?.to_string_lossy().into_owned());
        let scaled = ["200", "400", "150", "125", "100"].iter().map(|s| p.with_file_name(format!("{stem}.scale-{s}.{ext}")));
        std::iter::once(p.clone()).chain(scaled).find(|f| f.is_file())
    })
}

/// The app id that starts a game, out of the ids Windows knows; the config decides between several (a server or editor beside the game).
fn pick_app(config: Option<&GameConfig>, manifest: Option<&Manifest>, p: &AppPackage) -> Option<String> {
    let known: Vec<&String> = manifest.iter().flat_map(|m| &m.apps).chain(p.apps.iter().map(|a| &a.id)).collect();
    let wanted = config.iter().flat_map(|c| &c.apps);
    let app = wanted.clone().find(|a| known.contains(a)).or_else(|| known.first().copied()).or_else(|| wanted.clone().next())?;
    app.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)).then(|| app.clone())
}

fn manifest_in(dir: &Path) -> Option<String> {
    read_in(dir, "AppxManifest.xml").or_else(|| read_in(dir, "appxmanifest.xml"))
}

/// The app id of one installed game, from its own package alone. `None`: its folder does not say enough, [`discover`] has to look.
fn app_id(pc: &dyn Pc, family: &str) -> Option<String> {
    if !packages::valid_family(family) {
        return None;
    }
    let p = pc.registered(family).iter().filter_map(|full| pc.package(full)).find(|p| !p.is_resource())?;
    let root = p.root.as_deref()?;
    let config = read_in(root, "MicrosoftGame.config").and_then(|x| parse_config(&x));
    let manifest = manifest_in(root).and_then(|x| parse_manifest(&x))?;
    // several to choose from (or none shown), and the file that decides is not readable here: the game's other folder may have it
    if config.is_none() && manifest.apps.len() != 1 {
        return None;
    }
    pick_app(config.as_ref(), Some(&manifest), &p)
}

/// What starts an installed game: the quick way, else by reading everything.
fn start_app(pc: &dyn Pc, family: &str) -> Result<String, SourceError> {
    // a package that is not registered for this user is in no list either
    if pc.registered(family).is_empty() {
        return Err(gone(family));
    }
    app_id(pc, family).or_else(|| discover(pc).into_iter().find(|f| f.game.native_id == family && !f.app.is_empty()).map(|f| f.app)).ok_or_else(|| gone(family))
}

/// Installed games, without sizes.
pub fn discover(pc: &dyn Pc) -> Vec<Found> {
    let all = pc.packages();
    report::read(all.len());
    report::note(format!("packages registered for this user: {}", all.len()));
    let folders = game_folders(pc);
    let services = pc.gaming_services();
    report::note(format!("packages known to Gaming Services: {}", services.len()));
    let mut out: Vec<Found> = Vec::new();
    for p in all.iter().filter(|p| !p.is_resource()) {
        let folder = folders.get(&p.identity().to_lowercase());
        if let Some(f) = found(pc, p, folder, &services) {
            if !out.iter().any(|o| o.game.native_id == f.game.native_id) {
                out.push(f);
            }
        }
    }
    out.sort_by_key(|f| f.game.title.to_lowercase());
    out
}

/// The game that a package is, if it is one. `folder`: its Xbox game folder and what that is called.
fn found(pc: &dyn Pc, p: &AppPackage, folder: Option<&(PathBuf, String)>, services: &[String]) -> Option<Found> {
    let id = p.identity();
    let family = p.family().filter(|f| packages::valid_family(f))?;
    // Windows' own parts (publisher cw5n1h2txyewy) are never games
    if NOT_GAMES.iter().any(|n| id.starts_with(n)) || family.ends_with("_cw5n1h2txyewy") {
        return None;
    }
    let is_registered = || pc.registered(&family).iter().any(|f| f.eq_ignore_ascii_case(&p.full_name));
    // The package stays registered while its drive is away, but what tells a game from an app is on the drive. Without a title:
    // the library keeps it if it knew it as a game.
    if folder.is_none() && p.root.as_deref().is_some_and(is_away) {
        report::dropped(id, "its drive is not connected (kept if it is a known game)");
        if !is_registered() {
            return None;
        }
        let mut game = ScannedGame::new(Source::Xbox, family, "", true);
        game.install_dir = p.root.clone();
        return Some(Found { game, app: String::new(), product: None });
    }
    let dirs: Vec<&Path> = folder.map(|f| f.0.as_path()).into_iter().chain(p.root.as_deref()).collect();
    let config = dirs.iter().find_map(|d| read_in(d, "MicrosoftGame.config"));
    if config.as_ref().is_some_and(|x| parse_config(x).is_none()) {
        report::problem("MicrosoftGame.config", "unknown format");
    }
    let config = config.and_then(|x| parse_config(&x));
    let in_services = services.iter().any(|s| s.eq_ignore_ascii_case(&p.full_name));
    let title_protocol = p.apps.iter().flat_map(|a| &a.protocols).any(|x| is_title_protocol(x));
    let xbox_live = || dirs.iter().any(|d| d.join("xboxservices.config").is_file());
    if config.is_none() && !in_services && !title_protocol && folder.is_none() && !xbox_live() {
        return None; // an ordinary app
    }
    let name = folder.map_or(id, |f| f.1.as_str());
    let manifest = dirs.iter().find_map(|d| manifest_in(d)).and_then(|x| parse_manifest(&x));
    if manifest.is_none() && !dirs.is_empty() {
        report::problem("AppxManifest.xml of an Xbox game", "missing, unreadable or in an unknown format");
    }
    if !is_registered() {
        report::dropped(name, "not installed any more, or an older version");
        return None;
    }
    let Some(app) = pick_app(config.as_ref(), manifest.as_ref(), p) else {
        report::dropped(name, "add-on: nothing to start");
        return None;
    };
    let title = config
        .iter()
        .filter_map(|c| c.title.as_deref())
        .chain(manifest.iter().filter_map(|m| m.title.as_deref()))
        .chain(p.name.as_deref())
        .chain(p.apps.iter().filter_map(|a| a.name.as_deref()))
        .find_map(|t| pc.text(p, t))
        .or_else(|| folder.map(|f| f.1.clone()))
        // `Publisher.GameName` is all that is left of a package whose texts are gone
        .unwrap_or_else(|| id.rsplit('.').next().unwrap_or(id).to_string());
    let Some(dir) = dirs.first() else {
        report::dropped(name, "no install folder");
        return None;
    };
    let mut g = ScannedGame::new(Source::Xbox, family, clean_title(&title), true);
    g.install_dir = Some(dir.to_path_buf());
    let product = config.as_ref().and_then(|c| c.store_id.clone());
    let logos: Vec<String> = config.into_iter().flat_map(|c| c.logos).chain(manifest.into_iter().flat_map(|m| m.logos)).collect();
    g.icon = dirs.iter().find_map(|d| logo_file(d, &logos));
    Some(Found { game: g, app, product })
}

/// The sizes of its games are measured by the app when no game runs (`hex_store::diskuse`): Windows does not state them.
#[derive(Debug, Default)]
pub struct XboxSource;

impl XboxSource {
    pub fn new() -> Self {
        Self
    }
}

fn xbox_app() -> Option<String> {
    let full = packages::registered(XBOX_APP).into_iter().next()?;
    // the package has a second, hidden entry; `Microsoft.Xbox.App` is the one in the Start menu
    Some(
        packages::installed()
            .into_iter()
            .find(|p| p.full_name == full)
            .and_then(|p| p.apps.into_iter().next())
            .map_or_else(|| "Microsoft.Xbox.App".into(), |a| a.id),
    )
}

/// The game's page in Windows settings, which holds the Uninstall button (Windows asks and removes; Hex deletes nothing).
pub fn uninstall_cmd(family: &str) -> Option<LaunchCmd> {
    packages::valid_family(family).then(|| packages::shell_cmd(format!("ms-settings:appsfeatures-app?{family}")))
}

/// Where Windows shows what the Microsoft Store downloads and updates, the Xbox app's games among it. Microsoft documents the link.
pub fn downloads_cmd() -> Option<LaunchCmd> {
    (hex_platform::Os::current() == hex_platform::Os::Windows).then(|| packages::shell_cmd("ms-windows-store://downloadsandupdates"))
}

/// Removed since the last look. Not `NotInstalled`: that is about the launcher, and the Xbox app is not what is missing.
fn gone(family: &str) -> SourceError {
    SourceError::Other(format!("game not found: {family}"))
}

/// Store numbers by family, of every game that was ever seen here: a removed one can be installed again.
static PRODUCTS: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());
/// Counts the changes of [`PRODUCTS`].
static LEARNED: AtomicU64 = AtomicU64::new(0);
const MANY: usize = 2000;

/// True: something was new or different.
fn take_in(map: &mut BTreeMap<String, String>, pairs: impl IntoIterator<Item = (String, String)>) -> bool {
    let mut new = false;
    for (family, id) in pairs {
        let room = map.len() < MANY || map.contains_key(&family);
        if room && packages::valid_family(&family) && valid_product_id(&id) && map.get(&family) != Some(&id) {
            map.insert(family, id);
            new = true;
        }
    }
    new
}

pub fn learn(pairs: impl IntoIterator<Item = (String, String)>) {
    if take_in(&mut PRODUCTS.write().unwrap_or_else(PoisonError::into_inner), pairs) {
        LEARNED.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn product_of(family: &str) -> Option<String> {
    PRODUCTS.read().unwrap_or_else(PoisonError::into_inner).get(family).cloned()
}

/// All of them, and a number that is another one after every change.
pub fn products() -> (u64, BTreeMap<String, String>) {
    let map = PRODUCTS.read().unwrap_or_else(PoisonError::into_inner);
    (LEARNED.load(Ordering::SeqCst), map.clone())
}

/// How often something was learned.
pub fn learned() -> u64 {
    LEARNED.load(Ordering::SeqCst)
}

/// The game's page in the Store. Microsoft recommends the link with the number; the one with the family is deprecated and still works.
fn store_page(family: &str, product: Option<&str>) -> String {
    match product.filter(|id| valid_product_id(id)) {
        Some(id) => format!("ms-windows-store://pdp/?ProductId={id}"),
        None => format!("ms-windows-store://pdp/?PFN={family}"),
    }
}

/// Games whose install page was asked for through Hex, by family, and when.
static ASKED: Mutex<BTreeMap<String, Instant>> = Mutex::new(BTreeMap::new());

fn asked_lock() -> std::sync::MutexGuard<'static, BTreeMap<String, Instant>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The installs somebody asked for in Hex. The Store says nothing about how far they are.
pub fn asked() -> Vec<(String, Instant)> {
    asked_lock().iter().map(|(f, t)| (f.clone(), *t)).collect()
}

pub fn forget(family: &str) {
    asked_lock().remove(family);
}

impl LibrarySource for XboxSource {
    fn id(&self) -> Source {
        Source::Xbox
    }
    fn detect(&self) -> LauncherInfo {
        let app = packages::registered(XBOX_APP);
        report::key("Xbox app", XBOX_APP, !app.is_empty());
        LauncherInfo { installed: !app.is_empty(), exe: None }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let all = discover(&RealPc);
        learn(all.iter().filter_map(|f| Some((f.game.native_id.clone(), f.product.clone()?))));
        Ok(all.into_iter().map(|f| f.game).collect())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let family = game.native_id();
        let app = start_app(&RealPc, family)?;
        Ok(packages::shell_cmd(format!(r"shell:AppsFolder\{family}!{app}")))
    }
    /// The game's Microsoft Store page, which offers the install.
    fn install_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        let family = game.native_id();
        if !cfg!(windows) || !packages::valid_family(family) {
            return Err(SourceError::Unsupported("no Microsoft Store page".into()));
        }
        if !game.installed {
            asked_lock().insert(family.to_string(), Instant::now());
        }
        Ok(packages::shell_cmd(store_page(family, product_of(family).as_deref())))
    }
    /// The Xbox app; without it the Microsoft Store, which its games came from.
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        let Some(app) = xbox_app() else {
            return if hex_platform::Os::current() == hex_platform::Os::Windows {
                Ok(packages::shell_cmd("ms-windows-store://home"))
            } else {
                Err(SourceError::NotInstalled)
            };
        };
        Ok(packages::shell_cmd(format!(r"shell:AppsFolder\{XBOX_APP}!{app}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_opens_on_its_downloads_where_there_is_one() {
        match downloads_cmd() {
            Some(LaunchCmd::Exe { args, .. }) => assert!(cfg!(windows) && args == ["ms-windows-store://downloadsandupdates"]),
            other => assert!(other.is_none() && !cfg!(windows)),
        }
    }

    use hex_platform::packages::PackageApp;

    const CONFIG: &str = include_str!("../fixtures/xbox/MicrosoftGame.config");
    const MANIFEST: &str = include_str!("../fixtures/xbox/appxmanifest.xml");
    const UWP: &str = include_str!("../fixtures/xbox/uwp-AppxManifest.xml");

    #[test]
    fn config_and_manifest() {
        let c = parse_config(CONFIG).unwrap();
        assert_eq!(c.title.as_deref(), Some("Contoso Racer & Friends (PC)"));
        assert_eq!(c.apps, ["Game"], "console and developer executables are left out");
        assert_eq!(c.logos[0], r"Images\Logo480.png");
        assert_eq!(parse_config("<Other/>"), None);
        let m = parse_manifest(MANIFEST).unwrap();
        assert_eq!((m.identity.as_str(), m.title.as_deref()), ("Contoso.Racer", Some("ms-resource:PackageName")));
        assert_eq!(m.apps, ["Editor", "Game"]);
        let u = parse_manifest(UWP).unwrap();
        assert!(u.protocols.iter().any(|p| is_title_protocol(p)));
        assert_eq!(u.apps, ["App"], "an entry hidden from the Start menu does not count");
        assert!(!is_title_protocol("ms-xbl-multiplayer"));
    }

    #[test]
    fn the_store_number_makes_the_link_and_nothing_else_gets_into_it() {
        let with = |id: &str| parse_config(&CONFIG.replace("9NCONTOSO000", id)).unwrap().store_id;
        assert_eq!(parse_config(CONFIG).unwrap().store_id.as_deref(), Some("9NCONTOSO000"));
        assert_eq!(parse_config("<Game/>").unwrap().store_id, None);
        assert_eq!(with(" 9nztkmp36l8j "), Some("9NZTKMP36L8J".into()));
        for bad in ["9NZTKMP36L8", "BNZTKMP36L8J", "9NZTKMP36L&amp;", "9NZTKMP36L 8", "9NZTKMP36L8JX", ""] {
            assert_eq!(with(bad), None, "{bad}");
        }
        assert!(valid_product_id("9NZTKMP36L8J") && !valid_product_id("9NZTKMP36L8&"));
        let family = "Contoso.Racer_8wekyb3d8bbwe";
        assert_eq!(store_page(family, Some("9NZTKMP36L8J")), "ms-windows-store://pdp/?ProductId=9NZTKMP36L8J");
        assert_eq!(store_page(family, None), "ms-windows-store://pdp/?PFN=Contoso.Racer_8wekyb3d8bbwe");
        assert_eq!(store_page(family, Some("9&x")), store_page(family, None));
    }

    #[test]
    fn store_numbers_are_kept_and_bounded() {
        let pair = |f: &str, id: &str| [(f.to_string(), id.to_string())];
        let mut m = BTreeMap::new();
        assert!(take_in(&mut m, pair("Contoso.Racer_x", "9NZTKMP36L8J")));
        assert!(!take_in(&mut m, pair("Contoso.Racer_x", "9NZTKMP36L8J")), "known");
        assert!(!take_in(&mut m, pair("Contoso Racer", "9NZTKMP36L8J")) && !take_in(&mut m, pair("Contoso.Cards_x", "short")));
        take_in(&mut m, (0..MANY).map(|n| (format!("Contoso.G{n}_x"), "9NZTKMP36L8J".to_string())));
        assert_eq!(m.len(), MANY);
        assert!(take_in(&mut m, pair("Contoso.Racer_x", "9NZTKMP36L8K")), "a known one can still change");
    }

    #[test]
    fn gaming_root() {
        let file = |n: u32, names: &str| [b"RGBX".to_vec(), n.to_le_bytes().to_vec(), names.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat();
        assert_eq!(parse_gaming_root(&file(1, "XboxGames\0")), ["XboxGames"]);
        assert_eq!(parse_gaming_root(&file(2, "Games\\Xbox\0More\0")), ["Games\\Xbox", "More"]);
        assert!(parse_gaming_root(&file(1, "..\\Windows\0")).is_empty());
        assert!(parse_gaming_root(b"junk").is_empty() && parse_gaming_root(b"RGBX").is_empty());
    }

    #[test]
    fn platform_words_leave_the_title() {
        for (a, b) in [
            ("DOOM Eternal (PC)", "DOOM Eternal"),
            ("Hades - Windows 10", "Hades"),
            ("Skyrim Special Edition (PC) - Windows", "Skyrim Special Edition"),
            ("Minecraft for Windows", "Minecraft for Windows"),
            ("Halo (Game Preview)", "Halo (Game Preview)"),
            ("(PC)", "(PC)"),
        ] {
            assert_eq!(clean_title(a), b);
        }
    }

    struct Fake {
        dir: PathBuf,
        packages: Vec<AppPackage>,
        services: Vec<String>,
        gone: Vec<String>,
        /// How often everything was read.
        whole: std::cell::Cell<u32>,
    }
    impl Pc for Fake {
        fn packages(&self) -> Vec<AppPackage> {
            self.whole.set(self.whole.get() + 1);
            self.packages.clone()
        }
        fn package(&self, full_name: &str) -> Option<AppPackage> {
            self.packages.iter().find(|p| p.full_name == full_name).cloned()
        }
        fn registered(&self, family: &str) -> Vec<String> {
            let of = |p: &&AppPackage| p.family().as_deref() == Some(family) && !self.gone.contains(&p.full_name);
            self.packages.iter().filter(of).map(|p| p.full_name.clone()).collect()
        }
        fn drives(&self) -> Vec<PathBuf> {
            self.whole.set(self.whole.get() + 1);
            vec![self.dir.join("d")]
        }
        fn gaming_services(&self) -> Vec<String> {
            self.services.clone()
        }
        fn text(&self, _: &AppPackage, t: &str) -> Option<String> {
            match t {
                "ms-resource:AppName" => Some("Contoso Cards".into()),
                t if t.starts_with("ms-resource:") => None,
                t => Some(t.into()),
            }
        }
    }

    fn put(p: PathBuf, text: impl AsRef<[u8]>) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn only_games_are_listed() {
        let dir = std::env::temp_dir().join(format!("hex-xbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let apps = dir.join("WindowsApps");
        let pkg = |full: &str, name: &str, protocols: &[&str]| AppPackage {
            root: Some(apps.join(full)),
            name: Some(name.into()),
            apps: vec![PackageApp { id: "App".into(), name: None, protocols: protocols.iter().map(|s| s.to_string()).collect() }],
            full_name: full.into(),
        };
        // a GDK game in a renamed Xbox folder; its WindowsApps folder cannot be read
        put(dir.join("d").join(".GamingRoot"), [b"RGBX\x01\0\0\0".to_vec(), "MyGames\0".encode_utf16().flat_map(u16::to_le_bytes).collect()].concat());
        let content = dir.join("d").join("MyGames").join("Contoso Racer").join("Content");
        put(content.join("MicrosoftGame.config"), CONFIG);
        put(content.join("appxmanifest.xml"), MANIFEST);
        put(content.join("Images").join("Logo480.png"), "x");
        // a UWP game known by its files, one known by its protocol only (nothing readable), one known to Gaming Services only
        put(apps.join("Contoso.Cards_1.0.0.0_x64__abcdefgh12345").join("AppxManifest.xml"), UWP);
        put(apps.join("Contoso.Cards_1.0.0.0_x64__abcdefgh12345").join("xboxservices.config"), "{}");
        let pc = Fake {
            packages: vec![
                pkg("Contoso.Racer_1.0.0.0_x64__8wekyb3d8bbwe", "ms-resource:PackageName", &[]),
                pkg("Contoso.Racer_2.0.0.0_x64__8wekyb3d8bbwe", "ms-resource:PackageName", &[]),
                pkg("Contoso.Racer_2.0.0.0_neutral_split.scale-150_8wekyb3d8bbwe", "x", &[]),
                pkg("Contoso.Cards_1.0.0.0_x64__abcdefgh12345", "ms-resource:AppName", &[]),
                pkg("Contoso.Hidden_1.0.0.0_x64__abcdefgh12345", "Hidden Files", &["ms-xbl-0abc1234"]),
                pkg("Contoso.Listed_1.0.0.0_x64__abcdefgh12345", "ms-resource:Gone", &[]),
                pkg("Contoso.Calculator_1.0.0.0_x64__abcdefgh12345", "Calculator", &["calculator"]),
                pkg("Microsoft.XboxGamingOverlay_1.0.0.0_x64__8wekyb3d8bbwe", "Game Bar", &["ms-xbl-0abc1234"]),
            ],
            services: vec!["Contoso.Listed_1.0.0.0_x64__abcdefgh12345".into()],
            gone: vec!["Contoso.Racer_1.0.0.0_x64__8wekyb3d8bbwe".into()],
            dir: dir.clone(),
            whole: Default::default(),
        };
        let found = discover(&pc);
        let got: Vec<(&str, &str, &str)> = found.iter().map(|f| (f.game.title.as_str(), f.game.native_id.as_str(), f.app.as_str())).collect();
        assert_eq!(
            got,
            [
                ("Contoso Cards", "Contoso.Cards_abcdefgh12345", "App"),
                ("Contoso Racer & Friends", "Contoso.Racer_8wekyb3d8bbwe", "Game"),
                ("Hidden Files", "Contoso.Hidden_abcdefgh12345", "App"),
                ("Listed", "Contoso.Listed_abcdefgh12345", "App"),
            ]
        );
        assert_eq!(found[1].game.install_dir.as_deref(), Some(content.as_path()));
        assert_eq!(found[1].game.icon.as_deref(), Some(content.join("Images").join("Logo480.png").as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_start_reads_one_package_and_says_the_same_as_the_whole_list() {
        let dir = std::env::temp_dir().join(format!("hex-xbox-start-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = |full: &str| dir.join("WindowsApps").join(full);
        let pkg = |full: &str, apps: &[&str]| AppPackage {
            root: Some(folder(full)),
            name: Some("x".into()),
            apps: apps.iter().map(|a| PackageApp { id: a.to_string(), ..Default::default() }).collect(),
            full_name: full.into(),
        };
        // a GDK game with an editor beside it, a UWP game, one whose folder cannot be read, one with two entries and no word on which
        let (racer, cards) = ("Contoso.Racer_2.0.0.0_x64__8wekyb3d8bbwe", "Contoso.Cards_1.0.0.0_x64__abcdefgh12345");
        let (listed, two) = ("Contoso.Listed_1.0.0.0_x64__abcdefgh12345", "Contoso.Two_1.0.0.0_x64__abcdefgh12345");
        put(folder(racer).join("MicrosoftGame.config"), CONFIG);
        put(folder(racer).join("appxmanifest.xml"), MANIFEST);
        put(folder(cards).join("AppxManifest.xml"), UWP);
        put(folder(cards).join("xboxservices.config"), "{}");
        put(folder(two).join("AppxManifest.xml"), MANIFEST);
        let pc = Fake {
            packages: vec![
                pkg("Contoso.Racer_2.0.0.0_neutral_split.scale-150_8wekyb3d8bbwe", &[]),
                pkg(racer, &["Editor", "Game"]),
                pkg(cards, &["App"]),
                pkg(listed, &["App"]),
                pkg(two, &["Editor", "Game"]),
            ],
            services: vec![listed.into(), two.into()],
            gone: vec![],
            dir: dir.clone(),
            whole: Default::default(),
        };
        let all = discover(&pc);
        let of = |family: &str| all.iter().find(|f| f.game.native_id == family).unwrap().app.clone();
        for (family, app, quick) in [
            ("Contoso.Racer_8wekyb3d8bbwe", "Game", true),
            ("Contoso.Cards_abcdefgh12345", "App", true),
            ("Contoso.Listed_abcdefgh12345", "App", false),
            ("Contoso.Two_abcdefgh12345", "Editor", false),
        ] {
            pc.whole.set(0);
            assert_eq!((start_app(&pc, family).unwrap().as_str(), of(family).as_str()), (app, app));
            assert_eq!(pc.whole.get() == 0, quick, "{family}");
        }
        pc.whole.set(0);
        for family in ["Contoso.Removed_abcdefgh12345", "a b\" /x_y"] {
            assert_eq!(start_app(&pc, family).unwrap_err().to_string(), gone(family).to_string());
        }
        assert_eq!(pc.whole.get(), 0, "nothing to look for");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_package_on_a_missing_drive_is_left_to_the_library() {
        let Some(root) = hex_platform::drives::unused_root() else { return };
        let pkg = |full: &str| AppPackage { root: Some(root.join("WindowsApps").join(full)), name: Some("x".into()), apps: vec![], full_name: full.into() };
        let (racer, removed) = ("Contoso.Racer_2.0.0.0_x64__8wekyb3d8bbwe", "Contoso.Cards_1.0.0.0_x64__abcdefgh12345");
        let dir = std::env::temp_dir().join("hex-xbox-no-such-folder");
        let pc = Fake { dir, packages: vec![pkg(racer), pkg(removed)], services: vec![], gone: vec![removed.into()], whole: Default::default() };
        let found = discover(&pc);
        assert_eq!(found.iter().map(|f| (f.game.native_id.as_str(), f.game.title.as_str())).collect::<Vec<_>>(), [("Contoso.Racer_8wekyb3d8bbwe", "")]);
    }

    #[cfg(windows)]
    #[test]
    fn an_install_asked_for_here_is_remembered_until_it_is_told() {
        let game = |family: &str, installed| Game::merge(ScannedGame::new(Source::Xbox, family, "Racer", installed), &Default::default());
        let is_asked = |family: &str| asked().iter().any(|(f, _)| f == family);
        let (new, here) = ("Contoso.Asked_8wekyb3d8bbwe", "Contoso.Here_8wekyb3d8bbwe");
        XboxSource.install_cmd(&game(new, false)).unwrap();
        XboxSource.install_cmd(&game(here, true)).unwrap();
        assert!(XboxSource.install_cmd(&game("a b\" /x_y", false)).is_err() && !is_asked("a b\" /x_y"));
        assert!(is_asked(new) && !is_asked(here), "one that is there already will not come");
        forget(new);
        assert!(!is_asked(new));
    }

    #[test]
    fn uninstall_opens_windows_settings_for_a_real_family_only() {
        let Some(LaunchCmd::Exe { args, .. }) = uninstall_cmd("Contoso.Racer_8wekyb3d8bbwe") else { panic!() };
        assert_eq!(args, ["ms-settings:appsfeatures-app?Contoso.Racer_8wekyb3d8bbwe"]);
        assert!(uninstall_cmd("a b\" /x_y").is_none());
    }
}
