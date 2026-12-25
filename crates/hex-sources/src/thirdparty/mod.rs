//! Third-party launchers of one game family (Minecraft: the official launcher, TLauncher, Prism, ...), shown as ONE library game.
//!
//! Data-driven: `defs::GROUPS` is the table, this module is the engine. Detection only looks at what the user installed
//! (files, the Windows uninstall list and Store packages, `.desktop` files, Flatpak, app bundles): no network, nothing is run or
//! downloaded. Everything goes through [`Probe`], so each OS is tested with a fake PC.

pub mod defs;
pub mod probe;

use crate::util::split_args;
use defs::{GroupDef, LauncherDef, Plat, Rule, GROUPS};
use hex_core::{Game, GroupLauncher, LaunchCmd, LauncherGroup, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
pub use probe::{Os, Probe, RealProbe};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A launcher found on this PC and how to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: &'static str,
    pub name: &'static str,
    /// `None`: a `.jar` launcher and no Java runtime on this PC. It is listed ("requires Java") but cannot be started.
    pub cmd: Option<LaunchCmd>,
}

/// A family with at least one launcher found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub id: &'static str,
    pub name: &'static str,
    pub launchers: Vec<Found>,
}

// ---- path templates --------------------------------------------------------------------------------------------------------------

fn token(p: &dyn Probe, t: &str) -> Option<PathBuf> {
    match t {
        "home" => p.var("HOME"),
        "roaming" => p.var("APPDATA"),
        "local" => p.var("LOCALAPPDATA"),
        "pf" => p.var("ProgramFiles"),
        "pf86" => p.var("ProgramFiles(x86)"),
        "pd" => p.var("ProgramData"),
        _ => None,
    }
}

/// `{home}/Downloads/x` -> a native path; `None` when a token has no value here.
fn expand(p: &dyn Probe, tpl: &str) -> Option<PathBuf> {
    let mut out = String::new();
    let mut rest = tpl;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('}')? + i;
        out.push_str(&token(p, &rest[i + 1..j])?.to_string_lossy());
        rest = &rest[j + 1..];
    }
    out.push_str(rest);
    Some(native(p.os(), &out))
}

fn native(os: Os, s: &str) -> PathBuf {
    if os == Os::Windows {
        PathBuf::from(s.replace('/', "\\"))
    } else {
        PathBuf::from(s)
    }
}

/// `join` for a path of the OS being probed (the separator follows `os`, not the machine the code runs on: tests probe fake PCs).
trait J {
    fn j(&self, os: Os, rest: impl AsRef<Path>) -> PathBuf;
}

impl J for Path {
    fn j(&self, os: Os, rest: impl AsRef<Path>) -> PathBuf {
        native(os, &format!("{}/{}", self.to_string_lossy(), rest.as_ref().to_string_lossy()))
    }
}

impl J for PathBuf {
    fn j(&self, os: Os, rest: impl AsRef<Path>) -> PathBuf {
        self.as_path().j(os, rest)
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// One `*` in the pattern; case-insensitive. Installers never match.
fn glob_match(name: &str, pat: &str) -> bool {
    let (n, pt) = (name.to_lowercase(), pat.to_lowercase());
    if n.contains("install") || n.contains("setup") {
        return false;
    }
    match pt.split_once('*') {
        Some((a, b)) => n.len() >= a.len() + b.len() && n.starts_with(a) && n.ends_with(b),
        None => n == pt,
    }
}

// ---- Java (TLauncher and friends are .jar files) ---------------------------------------------------------------------------------

fn java_name(os: Os) -> &'static str {
    if os == Os::Windows {
        "javaw.exe"
    } else {
        "java"
    }
}

/// A Java runtime: JAVA_HOME, the runtime Minecraft's own launcher unpacked, the system installs, PATH.
pub fn find_java(p: &dyn Probe) -> Option<PathBuf> {
    let os = p.os();
    let bin = java_name(os);
    let ok = |dir: PathBuf| Some(dir.j(os, "bin").j(os, bin)).filter(|f| p.is_file(f));
    if let Some(f) = p.var("JAVA_HOME").and_then(&ok) {
        return Some(f);
    }
    // <runtime>/<component>/<platform>/<component>/[jre.bundle/Contents/Home/]bin/java (the layout of Minecraft's bundled runtimes)
    let mc = match os {
        Os::Windows => p.var("APPDATA").map(|d| d.j(os, ".minecraft")),
        Os::Linux => p.var("HOME").map(|d| d.j(os, ".minecraft")),
        Os::MacOs => p.var("HOME").map(|d| d.j(os, "Library/Application Support/minecraft")),
    };
    if let Some(rt) = mc.map(|d| d.j(os, "runtime")) {
        for a in sorted(p, &rt).into_iter().rev() {
            for b in sorted(p, &rt.j(os, &a)) {
                for c in sorted(p, &rt.j(os, &a).j(os, &b)) {
                    let home = rt.j(os, &a).j(os, &b).j(os, &c);
                    if let Some(f) = ok(home.clone()).or_else(|| ok(home.j(os, "jre.bundle/Contents/Home"))) {
                        return Some(f);
                    }
                }
            }
        }
    }
    let roots: Vec<PathBuf> = match os {
        Os::Windows => {
            let pf: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(|v| p.var(v)).collect();
            pf.iter().flat_map(|d| ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft", "Semeru"].map(|v| d.j(os, v))).collect()
        }
        Os::Linux => vec![PathBuf::from("/usr/lib/jvm")],
        Os::MacOs => vec![PathBuf::from("/Library/Java/JavaVirtualMachines")],
    };
    for r in roots {
        for d in sorted(p, &r).into_iter().rev() {
            let home = r.j(os, d);
            if let Some(f) = ok(home.clone()).or_else(|| ok(home.j(os, "Contents/Home"))) {
                return Some(f);
            }
        }
    }
    let path = p.var("PATH")?;
    std::env::split_paths(&path).map(|d| d.j(os, bin)).find(|f| p.is_file(f))
}

fn sorted(p: &dyn Probe, dir: &Path) -> Vec<String> {
    let mut v = p.list(dir);
    v.sort();
    v
}

// ---- rules -----------------------------------------------------------------------------------------------------------------------

/// The launcher is there but a Java runtime is not (a `.jar`).
#[derive(Debug, Clone, Copy)]
struct NoJava;

type Hit = Result<LaunchCmd, NoJava>;

/// How to start a file: a `.jar` runs through Java (none found: `NoJava`), anything else is run from its folder.
fn file_cmd(p: &dyn Probe, f: &Path) -> Hit {
    let cwd = f.parent().map(s);
    if f.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar")) {
        let java = find_java(p).ok_or(NoJava)?;
        return Ok(LaunchCmd::Exe { exe: s(&java), args: vec!["-jar".into(), s(f)], cwd });
    }
    Ok(LaunchCmd::Exe { exe: s(f), args: Vec::new(), cwd })
}

fn desktop_dirs(p: &dyn Probe) -> Vec<PathBuf> {
    let os = p.os();
    let home = p.var("HOME");
    let mut v: Vec<PathBuf> =
        ["/usr/share/applications", "/usr/local/share/applications", "/var/lib/flatpak/exports/share/applications", "/var/lib/snapd/desktop/applications"]
            .iter()
            .map(PathBuf::from)
            .collect();
    if let Some(h) = home {
        v.insert(0, h.j(os, ".local/share/applications"));
        v.push(h.j(os, ".local/share/flatpak/exports/share/applications"));
    }
    v
}

/// The `Exec` line of `<id>.desktop` as a command (field codes `%u` `%F`... dropped, a leading `env VAR=x` skipped).
fn desktop_cmd(p: &dyn Probe, id: &str) -> Option<LaunchCmd> {
    let os = p.os();
    for d in desktop_dirs(p) {
        let f = d.j(os, format!("{id}.desktop"));
        let Some(text) = p.read_text(&f) else { continue };
        let mut in_entry = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
            } else if in_entry {
                if let Some(exec) = line.strip_prefix("Exec=") {
                    let mut parts: Vec<String> = split_args(exec).into_iter().filter(|a| !(a.starts_with('%') && a.len() == 2)).collect();
                    if parts.first().is_some_and(|a| a == "env") {
                        parts.remove(0);
                        while parts.first().is_some_and(|a| a.contains('=')) {
                            parts.remove(0);
                        }
                    }
                    if parts.is_empty() {
                        return None;
                    }
                    let exe = parts.remove(0);
                    return Some(LaunchCmd::Exe { exe, args: parts, cwd: None });
                }
            }
        }
    }
    None
}

/// Path out of a `DisplayIcon` value (`"C:\x\a.exe",0`).
fn icon_file(v: &str) -> &str {
    let v = v.trim();
    v.split(',').next().unwrap_or(v).trim().trim_matches('"')
}

fn run_rule(p: &dyn Probe, r: &Rule) -> Option<Hit> {
    let os = p.os();
    match *r {
        Rule::Exe(t) => {
            let f = expand(p, t)?;
            p.is_file(&f).then(|| file_cmd(p, &f))
        }
        Rule::With(t, args) => {
            let f = expand(p, t).filter(|f| p.is_file(f))?;
            let cwd = f.parent().map(s);
            Some(Ok(LaunchCmd::Exe { exe: s(&f), args: args.iter().map(|a| a.to_string()).collect(), cwd }))
        }
        Rule::Handler { scheme, exe } => {
            let f = p.handler(scheme).filter(|f| p.os() == Os::Windows && p.is_file(f))?;
            s(&f).rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(exe)).then(|| file_cmd(p, &f))
        }
        Rule::Glob(t) => {
            let (dir, pat) = t.rsplit_once('/')?;
            let dir = expand(p, dir)?;
            let best = sorted(p, &dir).into_iter().rev().find(|n| glob_match(n, pat) && p.is_file(&dir.j(os, n)))?;
            Some(file_cmd(p, &dir.j(os, best)))
        }
        Rule::Uninstall { name, exe } => {
            if p.os() != Os::Windows {
                return None;
            }
            let want = name.to_lowercase();
            for u in p.uninstalls().iter().filter(|u| u.name.to_lowercase().contains(&want)) {
                let inside = u.location.as_deref().map(|l| native(Os::Windows, l.trim().trim_matches('"')).j(Os::Windows, exe)).filter(|f| p.is_file(f));
                let by_icon = u.icon.as_deref().map(|i| native(Os::Windows, icon_file(i))).filter(|f| s(f).to_lowercase().ends_with(".exe") && p.is_file(f));
                if let Some(f) = inside.or(by_icon) {
                    return Some(file_cmd(p, &f));
                }
            }
            None
        }
        Rule::Appx { family, app } => {
            if p.os() != Os::Windows {
                return None;
            }
            let (name, publisher) = family.split_once('_')?;
            let found = p.appx_packages().iter().any(|k| k.starts_with(&format!("{name}_")) && k.ends_with(&format!("__{publisher}")));
            found.then(|| Ok(LaunchCmd::Exe { exe: "explorer.exe".into(), args: vec![format!("shell:AppsFolder\\{family}!{app}")], cwd: None }))
        }
        Rule::Flatpak(id) => {
            if p.os() != Os::Linux {
                return None;
            }
            let mut dirs = vec![PathBuf::from("/var/lib/flatpak/app")];
            dirs.extend(p.var("HOME").map(|h| h.j(os, ".local/share/flatpak/app")));
            dirs.iter().any(|d| p.is_dir(&d.j(os, id))).then(|| Ok(LaunchCmd::Exe { exe: "flatpak".into(), args: vec!["run".into(), id.into()], cwd: None }))
        }
        Rule::Desktop(id) => (p.os() == Os::Linux).then(|| desktop_cmd(p, id)).flatten().map(Ok),
        Rule::Bundle(name) => {
            if p.os() != Os::MacOs {
                return None;
            }
            let mut dirs = vec![PathBuf::from("/Applications")];
            dirs.extend(p.var("HOME").map(|h| h.j(os, "Applications")));
            let app = dirs.iter().map(|d| d.j(os, name)).find(|b| p.is_dir(b))?;
            Some(Ok(LaunchCmd::Exe { exe: "open".into(), args: vec!["-a".into(), s(&app)], cwd: None }))
        }
    }
}

fn plat(d: &LauncherDef, os: Os) -> &Plat {
    match os {
        Os::Windows => &d.windows,
        Os::Linux => &d.linux,
        Os::MacOs => &d.macos,
    }
}

/// Is one launcher here? The first rule that gives a command wins; a `.jar` found while no Java is installed is remembered
/// (`cmd: None`) unless a later rule finds a launchable copy.
fn find(p: &dyn Probe, d: &'static LauncherDef) -> Option<Found> {
    let pl = plat(d, p.os());
    let proven = pl.proof.is_empty() || pl.proof.iter().filter_map(|t| expand(p, t)).any(|f| p.is_file(&f) || p.is_dir(&f));
    let mut no_java = false;
    // loose files only count next to the launcher's own data folder (or when it has none to show)
    for r in pl.rules.iter().chain(pl.loose.iter().filter(|_| proven)) {
        match run_rule(p, r) {
            Some(Ok(cmd)) => return Some(Found { id: d.id, name: d.name, cmd: Some(cmd) }),
            Some(Err(NoJava)) => no_java = true,
            None => {}
        }
    }
    no_java.then_some(Found { id: d.id, name: d.name, cmd: None })
}

/// Every group of `groups` with the launchers found through `p`. A group nobody has is left out.
pub fn detect_in(p: &dyn Probe, groups: &'static [GroupDef]) -> Vec<Detected> {
    groups
        .iter()
        .filter_map(|g| {
            let launchers: Vec<Found> = g.launchers.iter().filter_map(|d| find(p, d)).collect();
            (!launchers.is_empty()).then_some(Detected { id: g.id, name: g.name, launchers })
        })
        .collect()
}

/// [`detect_in`] on this PC with the built-in table.
pub fn detect() -> Vec<Detected> {
    detect_in(&RealProbe, GROUPS)
}

/// How one launcher of a group starts, when it is here.
pub fn launcher_cmd(group: &str, launcher: &str) -> Option<LaunchCmd> {
    let d = GROUPS.iter().find(|g| g.id == group)?.launchers.iter().find(|l| l.id == launcher)?;
    find(&RealProbe, d)?.cmd
}

// ---- the user's choice -----------------------------------------------------------------------------------------------------------

/// Which launcher the user picked last per group (`thirdparty-choice.json`: `{ "minecraft": "prism" }`).
#[derive(Debug, Clone, Default)]
pub struct Choices {
    file: Option<PathBuf>,
}

impl Choices {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self { file }
    }

    fn read(&self) -> BTreeMap<String, String> {
        self.file.as_deref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn get(&self, group: &str) -> Option<String> {
        self.read().remove(group)
    }

    pub fn set(&self, group: &str, launcher: &str) -> Result<(), SourceError> {
        let Some(f) = &self.file else { return Ok(()) };
        // one that is held right now is not an empty one: the other choices would go
        let mut m: BTreeMap<String, String> = match std::fs::read(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            r => r.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
        };
        m.insert(group.to_string(), launcher.to_string());
        Ok(hex_platform::files::replace(f, &serde_json::to_vec_pretty(&m).map_err(|e| SourceError::Other(e.to_string()))?)?)
    }
}

/// The launcher that starts for `d` given the remembered `choice`: that one when it is still installed and can start, else the
/// first one that can (the first found when none can: they all need Java).
fn pick<'a>(d: &'a Detected, choice: Option<&str>) -> (&'a Found, bool) {
    match choice.and_then(|c| d.launchers.iter().find(|l| l.id == c && l.cmd.is_some())) {
        Some(l) => (l, true),
        None => (d.launchers.iter().find(|l| l.cmd.is_some()).unwrap_or(&d.launchers[0]), false),
    }
}

fn has_launchable(d: &Detected) -> bool {
    d.launchers.iter().any(|l| l.cmd.is_some())
}

/// The wire form of a detection.
pub fn to_group(d: &Detected, choice: Option<&str>) -> LauncherGroup {
    let (cur, chosen) = pick(d, choice);
    LauncherGroup {
        id: d.id.into(),
        name: d.name.into(),
        launchers: d.launchers.iter().map(|l| GroupLauncher { id: l.id.into(), name: l.name.into(), needs_java: l.cmd.is_none() }).collect(),
        current: cur.id.into(),
        chosen,
    }
}

/// Detected groups with the remembered choices applied.
pub fn groups(choices: &Choices) -> Vec<LauncherGroup> {
    detect().iter().map(|d| to_group(d, choices.get(d.id).as_deref())).collect()
}

/// How to start `launcher` of `group` (`None`: the remembered / first one).
pub fn launch_cmd_for(found: &[Detected], group: &str, launcher: Option<&str>, choices: &Choices) -> Result<LaunchCmd, SourceError> {
    let d = found.iter().find(|d| d.id == group).ok_or(SourceError::NotInstalled)?;
    if let Some(w) = launcher {
        let l = d.launchers.iter().find(|l| l.id == w).ok_or_else(|| SourceError::Other("that launcher is not installed".into()))?;
        return l.cmd.clone().ok_or_else(|| SourceError::Other("that launcher needs Java, which is not installed".into()));
    }
    let (l, _) = pick(d, choices.get(group).as_deref());
    l.cmd.clone().ok_or_else(|| SourceError::Other("the launchers found need Java, which is not installed".into()))
}

/// `cmd` with more arguments for the launcher itself. An app of macOS gets them only in a new process; a launcher that is open already
/// takes them over from there.
pub fn with_args(cmd: LaunchCmd, more: Vec<String>) -> LaunchCmd {
    match cmd {
        LaunchCmd::Exe { exe, mut args, cwd } => {
            if exe == "open" {
                args.insert(0, "-n".into());
                args.push("--args".into());
            }
            args.extend(more);
            LaunchCmd::Exe { exe, args, cwd }
        }
        uri => uri,
    }
}

// ---- the library source ----------------------------------------------------------------------------------------------------------

/// One game per detected group: `thirdparty:minecraft`, titled "Minecraft".
#[derive(Debug, Clone, Default)]
pub struct ThirdPartySource {
    choices: Choices,
}

impl ThirdPartySource {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_choice_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.choices = Choices::new(Some(file.into()));
        self
    }

    pub fn choices(&self) -> &Choices {
        &self.choices
    }
}

impl LibrarySource for ThirdPartySource {
    fn id(&self) -> Source {
        Source::Thirdparty
    }

    fn detect(&self) -> LauncherInfo {
        LauncherInfo { installed: detect().iter().any(has_launchable), exe: None }
    }

    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        // a family whose launchers all wait for Java is shown in Settings only, not as a library tile that cannot start
        Ok(detect().iter().filter(|d| has_launchable(d)).map(|d| ScannedGame::new(Source::Thirdparty, d.id, d.name, true)).collect())
    }

    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        launch_cmd_for(&detect(), game.native_id(), None, &self.choices)
    }

    fn install_cmd(&self, _: &Game) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("Hex does not install third-party launchers".into()))
    }

    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Err(SourceError::Unsupported("pick a launcher of a group".into()))
    }
}

#[cfg(test)]
mod tests;
