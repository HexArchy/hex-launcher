//! Moonlight, the program that plays a game from another PC: where it is installed and which PCs it knows. Read only.
//!
//! It keeps its list with Qt's `QSettings`: the registry on Windows, an INI file on Linux, a property list on macOS. The three
//! adapters turn that into the same flat map (`hosts/1/hostname`), and [`hosts_from`] reads it. The settings also hold Moonlight's
//! private key: only the names in [`wanted`] are ever looked at, and of a host's certificate only whether there is one.
//!
//! Facts are from moonlight-qt (`app/backend/nvcomputer.cpp`, `computermanager.cpp`, `nvapp.cpp`, `app/cli/commandlineparser.cpp`).

use crate::caps::Support;
use crate::error::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const ORG: &str = "Moonlight Game Streaming Project";
pub const APP: &str = "Moonlight";
pub const FLATPAK_ID: &str = "com.moonlight_stream.Moonlight";
/// Port of a host's description, from which it derives the others.
pub const DEFAULT_PORT: u16 = 47989;

const MAX_HOSTS: usize = 32;
const MAX_APPS: usize = 500;
const MAX_TEXT: usize = 300;

/// The installed program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Client {
    pub exe: PathBuf,
    /// Its processes: images inside this folder...
    pub image_dir: PathBuf,
    /// ...with this file name.
    pub image_name: String,
}

/// A PC Moonlight knows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoteHost {
    /// The host's own id, which Moonlight takes as the name of the PC on its command line.
    pub uuid: String,
    pub name: String,
    pub mac: Option<[u8; 6]>,
    /// Where it was seen, the home network first.
    pub addrs: Vec<(String, u16)>,
    /// Titles it offered when Moonlight last asked.
    pub apps: Vec<String>,
    pub paired: bool,
}

pub trait StreamClient: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    /// `Ok(None)`: not installed.
    fn find(&self) -> Result<Option<Client>>;
    fn hosts(&self) -> Result<Vec<RemoteHost>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Bytes(Vec<u8>),
    Num(i64),
}

pub type Settings = BTreeMap<String, Value>;

/// Whether `path` (`hosts/1/apps/2/name`) is one of the few settings Hex reads.
pub fn wanted(path: &str) -> bool {
    let p: Vec<&str> = path.split('/').collect();
    let n = |s: &str| s.len() <= 4 && s.parse::<u32>().is_ok();
    match p[..] {
        [list, i, key] if matches!(list, "hosts" | "hostsbackup") && n(i) => matches!(
            key,
            "hostname" | "uuid" | "mac" | "srvcert" | "localaddress" | "localport" | "manualaddress" | "manualport" | "remoteaddress" | "remoteport"
        ),
        [list, i, "apps", j, "name"] => matches!(list, "hosts" | "hostsbackup") && n(i) && n(j),
        _ => false,
    }
}

/// Adds one setting. Anything that is not wanted is dropped, and a certificate becomes a mere "there is one".
pub fn put(s: &mut Settings, path: String, v: Value) {
    if !wanted(&path) {
        return;
    }
    let v = if path.ends_with("/srvcert") {
        let there = match &v {
            Value::Text(t) => !t.is_empty(),
            Value::Bytes(b) => !b.is_empty(),
            Value::Num(_) => false,
        };
        Value::Num(i64::from(there))
    } else {
        v
    };
    s.insert(path, v);
}

/// A string as Qt stores it where the format has no types: `@ByteArray(...)` holds bytes, `@@` stands for one `@`.
pub fn qt_text(s: &str) -> Option<Value> {
    if let Some(b) = s.strip_prefix("@ByteArray(").and_then(|r| r.strip_suffix(')')) {
        return Some(Value::Bytes(b.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()));
    }
    if s.starts_with("@@") {
        return Some(Value::Text(s[1..].to_string()));
    }
    // @Variant, @Rect, @Invalid(): nothing Hex reads
    (!s.starts_with('@')).then(|| Value::Text(s.to_string()))
}

/// The settings file of Linux.
pub fn parse_ini(text: &str) -> Settings {
    let mut out = Settings::new();
    let mut section = String::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(s) = l.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            section = s.to_string();
            continue;
        }
        let Some((k, v)) = l.split_once('=').filter(|_| !l.starts_with(';')) else { continue };
        let path = format!("{section}/{}", k.trim().replace('\\', "/"));
        if wanted(&path) {
            if let Some(v) = qt_text(&ini_value(v.trim())) {
                put(&mut out, path, v);
            }
        }
    }
    out
}

/// Undoes Qt's escapes. A hex or octal escape takes every digit that follows; Qt escapes a digit that must not belong to it.
fn ini_value(v: &str) -> String {
    let v = v.strip_prefix('"').and_then(|r| r.strip_suffix('"')).unwrap_or(v);
    let mut out = String::new();
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(e) = it.next() else { break };
        let (radix, mut n) = match e {
            'x' => (16, 0),
            '0'..='7' => (8, u32::from(e) - 48),
            _ => {
                out.push(match e {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'a' => '\x07',
                    'b' => '\x08',
                    'f' => '\x0c',
                    'v' => '\x0b',
                    other => other,
                });
                continue;
            }
        };
        while let Some(d) = it.peek().and_then(|c| c.to_digit(radix)) {
            n = n.saturating_mul(radix).saturating_add(d);
            it.next();
        }
        out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
    }
    out
}

/// The property list of macOS. Qt writes the separators of a name as dots there.
#[cfg(any(test, target_os = "macos"))]
pub fn parse_plist(bytes: &[u8]) -> Settings {
    let mut out = Settings::new();
    let Ok(plist::Value::Dictionary(d)) = plist::Value::from_reader(std::io::Cursor::new(bytes)) else { return out };
    for (k, v) in d {
        let path = k.replace('.', "/");
        if !wanted(&path) {
            continue;
        }
        let v = match v {
            plist::Value::String(s) => qt_text(&s),
            plist::Value::Data(b) => Some(Value::Bytes(b)),
            plist::Value::Integer(i) => i.as_signed().map(Value::Num),
            _ => None,
        };
        if let Some(v) = v {
            put(&mut out, path, v);
        }
    }
    out
}

fn text(s: &Settings, path: &str) -> Option<String> {
    let Value::Text(t) = s.get(path)? else { return None };
    let t = t.trim();
    (!t.is_empty() && t.chars().count() <= MAX_TEXT && !t.chars().any(char::is_control)).then(|| t.to_string())
}

fn port(s: &Settings, path: &str) -> u16 {
    let n = match s.get(path) {
        Some(Value::Num(n)) => Some(*n),
        Some(Value::Text(t)) => t.trim().parse().ok(),
        _ => None,
    };
    n.and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0).unwrap_or(DEFAULT_PORT)
}

fn mac(s: &Settings, path: &str) -> Option<[u8; 6]> {
    let Value::Bytes(b) = s.get(path)? else { return None };
    <[u8; 6]>::try_from(b.as_slice()).ok().filter(|m| good_mac(*m))
}

/// The address of one network card: not empty, and not one that stands for many.
pub fn good_mac(m: [u8; 6]) -> bool {
    m != [0; 6] && m[0] & 1 == 0
}

fn good_uuid(u: &str) -> bool {
    (8..=64).contains(&u.len()) && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !u.starts_with('-')
}

/// An app Hex may name on Moonlight's command line: one that cannot be read as an option.
pub fn good_app(a: &str) -> bool {
    !a.trim().is_empty() && !a.starts_with('-') && !a.starts_with('/') && a.chars().count() <= MAX_TEXT && !a.chars().any(char::is_control)
}

/// The PCs in a settings map. While Moonlight writes its list, the complete one is the backup.
pub fn hosts_from(s: &Settings) -> Vec<RemoteHost> {
    let read = |list: &str| -> Vec<RemoteHost> {
        let mut out: Vec<RemoteHost> = Vec::new();
        for i in 1..=MAX_HOSTS {
            let at = |k: &str| format!("{list}/{i}/{k}");
            let Some(uuid) = text(s, &at("uuid")).filter(|u| good_uuid(u)) else { continue };
            let Some(name) = text(s, &at("hostname")).filter(|_| !out.iter().any(|h| h.uuid == uuid)) else { continue };
            let mut addrs = Vec::new();
            for k in ["local", "manual", "remote"] {
                if let Some(a) = text(s, &at(&format!("{k}address"))) {
                    let a = (a, port(s, &at(&format!("{k}port"))));
                    if !addrs.contains(&a) {
                        addrs.push(a);
                    }
                }
            }
            let mut apps: Vec<String> = Vec::new();
            for j in 1..=MAX_APPS {
                if let Some(a) = text(s, &at(&format!("apps/{j}/name"))).filter(|a| good_app(a) && !apps.contains(a)) {
                    apps.push(a);
                }
            }
            let cert = s.get(&at("srvcert")) == Some(&Value::Num(1));
            out.push(RemoteHost { mac: mac(s, &at("mac")), paired: cert || !apps.is_empty(), uuid, name, addrs, apps });
        }
        out
    };
    let b = read("hostsbackup");
    if b.is_empty() {
        read("hosts")
    } else {
        b
    }
}

/// What Moonlight is started with to play `app` on `host`, in the documented form `stream <host> <app>`.
pub fn stream_args(host: &RemoteHost, app: &str) -> Option<Vec<String>> {
    (good_uuid(&host.uuid) && good_app(app)).then(|| vec!["stream".into(), host.uuid.clone(), app.into()])
}

/// Where Moonlight can be on Linux: a package, Flatpak, Snap.
pub fn linux_clients(home: &Path, on_path: Option<PathBuf>) -> Vec<Client> {
    let c = |exe: PathBuf, dir: &Path| Client { exe, image_dir: dir.to_path_buf(), image_name: "moonlight".into() };
    let mut v = Vec::new();
    if let Some(p) = on_path {
        // /snap/bin/moonlight is a link to snapd, the program itself lies elsewhere
        let dir = if p.starts_with("/snap") { PathBuf::from("/snap/moonlight") } else { p.parent().map(Path::to_path_buf).unwrap_or_default() };
        v.push(c(p, &dir));
    }
    for root in [home.join(".local/share/flatpak"), PathBuf::from("/var/lib/flatpak")] {
        v.push(c(root.join("exports/bin").join(FLATPAK_ID), Path::new("/app")));
    }
    v
}

/// Its settings files on Linux; the newest one counts.
pub fn linux_settings(home: &Path, xdg_config: Option<&Path>) -> Vec<PathBuf> {
    let file = Path::new(ORG).join(format!("{APP}.conf"));
    let own = xdg_config.map_or_else(|| home.join(".config"), Path::to_path_buf);
    vec![own.join(&file), home.join(".var/app").join(FLATPAK_ID).join("config").join(&file), home.join("snap/moonlight/current/.config").join(&file)]
}

pub fn mac_settings(home: &Path) -> PathBuf {
    home.join("Library/Preferences/com.moonlight-stream.Moonlight.plist")
}

/// Reads one of these files whole; they are small, a certificate per PC.
#[cfg(unix)]
pub(crate) fn read_small(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut b = Vec::new();
    std::fs::File::open(p).ok()?.take(8 << 20).read_to_end(&mut b).ok()?;
    Some(b)
}

/// For tests of the app.
#[derive(Default)]
pub struct FakeClient {
    pub client: Option<Client>,
    pub hosts: Vec<RemoteHost>,
}

impl StreamClient for FakeClient {
    fn find(&self) -> Result<Option<Client>> {
        Ok(self.client.clone())
    }
    fn hosts(&self) -> Result<Vec<RemoteHost>> {
        Ok(self.hosts.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = r#"[General]
certificate="@ByteArray(-----BEGIN CERTIFICATE-----\nAAA)"
key="@ByteArray(-----BEGIN PRIVATE KEY-----\nSECRET)"
hostname=not-a-host

[hosts]
1\hostname=GAMING-PC
1\uuid=0A1B2C3D-1111-2222-3333-444455556666
1\mac=@ByteArray(\x1c\x83\x41\0\xe\xff)
1\localaddress=192.168.1.20
1\localport=47989
1\remoteaddress=
1\remoteport=0
1\manualaddress=192.168.1.20
1\manualport=47989
1\srvcert="@ByteArray(-----BEGIN CERTIFICATE-----\nBBB)"
1\apps\1\name=Desktop
1\apps\2\name="Baldur's Gate 3, \"GOTY\""
1\apps\3\name=--quit-after
1\apps\4\name=\x412\x435\x434\x44c\x43c\x430\x43a
1\apps\size=4
2\hostname=Living room
2\uuid=99999999-1111-2222-3333-444455556666
2\mac=@ByteArray(\0\0\0\0\0\0)
2\localaddress=10.0.0.5
2\localport=50000
2\srvcert=@ByteArray()
3\hostname=Broken
3\uuid=../../x
size=3
"#;

    #[test]
    fn the_file_of_linux() {
        let s = parse_ini(INI);
        let h = hosts_from(&s);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].name, "GAMING-PC");
        assert_eq!(h[0].mac, Some([0x1c, 0x83, 0x41, 0, 0xe, 0xff]));
        assert_eq!(h[0].addrs, [("192.168.1.20".to_string(), 47989)]);
        assert_eq!(h[0].apps, ["Desktop", "Baldur's Gate 3, \"GOTY\"", "Ведьмак"]);
        assert!(h[0].paired);
        assert_eq!((h[1].mac, h[1].paired, h[1].addrs[0].1), (None, false, 50000));
    }

    #[test]
    fn keys_and_certificates_are_never_kept() {
        let s = parse_ini(INI);
        let all = format!("{s:?}");
        assert!(!all.contains("SECRET") && !all.contains("BEGIN") && !all.contains("not-a-host"), "{all}");
        for p in ["key", "certificate", "General/key", "hosts/1/customname", "hosts/x/uuid", "hosts/1/apps/1/id", "hosts/99999/uuid"] {
            assert!(!wanted(p), "{p}");
        }
    }

    #[test]
    fn the_file_of_macos() {
        let mut d = plist::Dictionary::new();
        d.insert("key".into(), plist::Value::Data(b"SECRET".to_vec()));
        d.insert("hosts.size".into(), 1.into());
        d.insert("hosts.1.hostname".into(), "Studio".into());
        d.insert("hosts.1.uuid".into(), "0A1B2C3D-1111-2222-3333-444455556666".into());
        d.insert("hosts.1.mac".into(), plist::Value::Data(vec![2, 1, 2, 3, 4, 5]));
        d.insert("hosts.1.srvcert".into(), plist::Value::Data(vec![1]));
        d.insert("hosts.1.localaddress".into(), "studio.local".into());
        d.insert("hosts.1.localport".into(), 47989.into());
        d.insert("hosts.1.apps.1.name".into(), "Desktop".into());
        let mut b = Vec::new();
        plist::Value::Dictionary(d).to_writer_binary(&mut b).unwrap();
        let s = parse_plist(&b);
        assert!(!format!("{s:?}").contains("83, 69"), "no private key");
        let h = hosts_from(&s);
        assert_eq!((h[0].name.as_str(), h[0].mac, h[0].paired), ("Studio", Some([2, 1, 2, 3, 4, 5]), true));
        assert_eq!(h[0].apps, ["Desktop"]);
        assert!(parse_plist(b"bplist00garbage").is_empty());
    }

    #[test]
    fn a_list_being_written_is_read_from_its_backup() {
        let mut s = Settings::new();
        let t = |v: &str| Value::Text(v.into());
        put(&mut s, "hosts/1/uuid".into(), t("11111111-a"));
        put(&mut s, "hostsbackup/1/uuid".into(), t("22222222-b"));
        put(&mut s, "hostsbackup/1/hostname".into(), t("PC"));
        assert_eq!(hosts_from(&s)[0].uuid, "22222222-b");
    }

    #[test]
    fn a_name_from_the_other_pc_is_never_an_option() {
        let h = RemoteHost { uuid: "0A1B2C3D-1111".into(), ..Default::default() };
        assert_eq!(stream_args(&h, "Desktop").unwrap(), ["stream", "0A1B2C3D-1111", "Desktop"]);
        for bad in ["--quit-after", "-h", "/?", "", " ", "a\nb"] {
            assert!(stream_args(&h, bad).is_none(), "{bad:?}");
        }
        assert!(stream_args(&RemoteHost { uuid: "--version".into(), ..Default::default() }, "Desktop").is_none());
        assert!(!good_mac([0xff; 6]) && !good_mac([0; 6]) && good_mac([2, 0, 0, 0, 0, 1]));
    }

    #[test]
    fn places_on_linux() {
        let c = linux_clients(Path::new("/home/u"), Some("/usr/bin/moonlight".into()));
        assert_eq!((c[0].image_dir.as_path(), c.len()), (Path::new("/usr/bin"), 3));
        assert_eq!(c[2].exe, Path::new("/var/lib/flatpak/exports/bin/com.moonlight_stream.Moonlight"));
        assert_eq!(linux_clients(Path::new("/home/u"), Some("/snap/bin/moonlight".into()))[0].image_dir, Path::new("/snap/moonlight"));
        let s = linux_settings(Path::new("/home/u"), None);
        assert_eq!(s[0], Path::new("/home/u/.config/Moonlight Game Streaming Project/Moonlight.conf"));
        assert_eq!(s[1], Path::new("/home/u/.var/app/com.moonlight_stream.Moonlight/config/Moonlight Game Streaming Project/Moonlight.conf"));
        assert_eq!(qt_text("@@home"), Some(Value::Text("@home".into())));
        assert_eq!(qt_text("@Invalid()"), None);
    }
}
