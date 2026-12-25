//! Folders on this computer that another program keeps the same on several: iCloud Drive, OneDrive, Dropbox, Google Drive, Nextcloud,
//! Syncthing, network storage. Library sync and backups offer them. Found in the settings of those programs, without network and
//! without any sign-in; nothing in the folders themselves is read.
//!
//! [`find`] is one pure rule for all systems: the adapters only fill [`Sources`] with what their OS knows (registry, mounts).

use crate::caps::Support;
use crate::drives::{path_key, unescape};
use crate::folders::KnownFolders;
use crate::platform::Os;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CloudKind {
    ICloud,
    OneDrive,
    Dropbox,
    GoogleDrive,
    Nextcloud,
    Syncthing,
    /// A cloud mounted as a folder (rclone).
    Mount,
    /// A share of another computer or a NAS, mounted on this one.
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudFolder {
    pub kind: CloudKind,
    /// What the user calls it: "iCloud Drive", "OneDrive (Contoso)", "Syncthing: Games". The same words in every language.
    pub name: String,
    pub path: PathBuf,
}

/// Where the content of a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    Here,
    /// Known, but its content still has to be downloaded.
    CloudOnly,
    Missing,
}

pub trait CloudFolders: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    /// The cloud that belongs to this OS, whether it is turned on or not. `None`: there is none (Linux).
    fn system_cloud(&self) -> Option<&'static str> {
        None
    }
    /// The best one for this OS first.
    fn find(&self) -> Vec<CloudFolder>;
    /// May Hex look into the found folders before the user chose one? macOS would ask the user for permission.
    fn may_look(&self) -> bool {
        true
    }
    /// Never downloads and never waits for one.
    fn state(&self, file: &Path) -> FileState {
        state_of(file)
    }
    /// Asks the cloud program for the content and returns at once. [`CloudFolders::state`] tells when it is there.
    fn request(&self, file: &Path) {
        read_in_background(file);
    }
}

/// A fixed list (tests).
#[derive(Debug, Clone, Default)]
pub struct FixedClouds(pub Vec<CloudFolder>);

impl CloudFolders for FixedClouds {
    fn find(&self) -> Vec<CloudFolder> {
        self.0.clone()
    }
}

// ---- files that are in the cloud only -------------------------------------------------------------------------------------------------

/// Before macOS 14 a file taken off the disk is replaced by a small `.<name>.icloud` beside its place.
pub fn stub_target(name: &str) -> Option<&str> {
    name.strip_prefix('.')?.strip_suffix(".icloud").filter(|n| !n.is_empty())
}

fn same(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

pub fn list_folders(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)?.flatten().filter(|e| e.file_type().is_ok_and(|t| !t.is_file())).map(|e| e.path()).collect();
    v.sort();
    Ok(v)
}

/// "Name 2", "Name (1)", "Name (conflicted copy...)": what clouds call the second of two new folders.
pub fn is_double(name: &str, of: &str) -> bool {
    let rest = name.get(..of.len()).filter(|h| h.eq_ignore_ascii_case(of)).map(|_| &name[of.len()..]);
    rest.is_some_and(|r| {
        r.starts_with(" (") || r.starts_with('-') || r.strip_prefix(' ').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    })
}

/// `<folder>/<home>` and its doubles.
pub fn own_homes(folder: &Path, home: &str) -> std::io::Result<Vec<PathBuf>> {
    let ours = |p: &PathBuf| same(p, home) || p.file_name().is_some_and(|n| is_double(&n.to_string_lossy(), home));
    Ok(list_folders(folder)?.into_iter().filter(ours).collect())
}

/// Every `<home>/<what>` in a shared folder, also in doubles of `home` the cloud made because two computers created it at the same moment.
/// Makes nothing.
pub fn own_folders(folder: &Path, home: &str, what: &str) -> std::io::Result<Vec<PathBuf>> {
    Ok(own_homes(folder, home)?.into_iter().flat_map(|h| list_folders(&h).unwrap_or_default()).filter(|p| same(p, what)).collect())
}

pub fn state_of(file: &Path) -> FileState {
    match std::fs::metadata(file) {
        Ok(m) if crate::files::is_offline(&m) => FileState::CloudOnly,
        Ok(_) => FileState::Here,
        Err(_) => {
            let stub = file.file_name().map(|n| file.with_file_name(format!(".{}.icloud", n.to_string_lossy())));
            if stub.is_some_and(|s| s.is_file()) {
                FileState::CloudOnly
            } else {
                FileState::Missing
            }
        }
    }
}

/// Reading a file makes every cloud program download it. That can take forever without a network, so it happens on a thread nobody
/// waits for, once per file.
fn read_in_background(file: &Path) {
    static BUSY: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    /// A cloud folder never has many files of ours: more than this at once means that nothing answers.
    const MOST: usize = 16;
    let lock = || BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    {
        let mut b = lock();
        let set = b.get_or_insert_with(HashSet::new);
        if set.len() >= MOST || !set.insert(file.to_path_buf()) {
            return;
        }
    }
    let path = file.to_path_buf();
    let started = std::thread::Builder::new().name("hex-cloud-file".into()).spawn(move || {
        if let Ok(mut f) = std::fs::File::open(&path) {
            let _ = std::io::copy(&mut f, &mut std::io::sink());
        }
        if let Some(s) = lock().as_mut() {
            s.remove(&path);
        }
    });
    if started.is_err() {
        if let Some(s) = lock().as_mut() {
            s.remove(file);
        }
    }
}

// ---- finding the folders --------------------------------------------------------------------------------------------------------------

/// What the adapter of the OS found out.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    pub folders: KnownFolders,
    /// Folders of OneDrive accounts; the name of the organisation for a work account.
    pub onedrive: Vec<(PathBuf, Option<String>)>,
    /// iCloud Drive, when its place is known better than by its usual name.
    pub icloud: Vec<PathBuf>,
    /// Where Google Drive shows itself: a drive of its own (`G:\`) or a folder.
    pub google: Vec<PathBuf>,
    /// Mounted clouds and shares. They are not looked at: one that does not answer would hold everything.
    pub mounts: Vec<(CloudKind, PathBuf)>,
}

/// Everything this computer has, the best first. Only folders that exist.
pub fn find(os: Os, s: &Sources) -> Vec<CloudFolder> {
    use CloudKind::*;
    let mut all = Vec::new();
    let mut add = |kind: CloudKind, name: String, path: PathBuf| all.push(CloudFolder { kind, name, path });
    let f = &s.folders;
    let home = f.home.clone().unwrap_or_default();

    for p in &s.icloud {
        add(ICloud, "iCloud Drive".into(), p.clone());
    }
    match os {
        Os::Macos => add(ICloud, "iCloud Drive".into(), home.join("Library/Mobile Documents/com~apple~CloudDocs")),
        Os::Windows => ["iCloudDrive", "iCloud Drive"].iter().for_each(|n| add(ICloud, "iCloud Drive".into(), home.join(n))),
        Os::Linux => {}
    }

    for (p, org) in &s.onedrive {
        let name = org.as_deref().map(str::trim).filter(|o| !o.is_empty()).map_or_else(|| "OneDrive".into(), |o| format!("OneDrive ({o})"));
        add(OneDrive, name, p.clone());
    }
    // Windows makes this folder for everybody, also without an account: there only the accounts count
    if os != Os::Windows {
        let own = small_text(&home.join(".config/onedrive/config")).and_then(|t| onedrive_client(&t, &home));
        add(OneDrive, "OneDrive".into(), own.unwrap_or_else(|| home.join("OneDrive")));
    }

    for dir in match os {
        Os::Windows => vec![f.config.clone(), f.local.clone()],
        _ => vec![Some(home.clone()), Some(home.join(".var/app/com.dropbox.Client"))],
    }
    .into_iter()
    .flatten()
    {
        let info = dir.join(if os == Os::Windows { "Dropbox" } else { ".dropbox" }).join("info.json");
        for (work, p) in small_text(&info).map(|t| dropbox_folders(&t)).unwrap_or_default() {
            add(Dropbox, if work { "Dropbox (Business)" } else { "Dropbox" }.into(), p);
        }
    }

    if os == Os::Macos {
        // where current macOS versions put every cloud but Apple's
        for p in subfolders(&home.join("Library/CloudStorage")) {
            let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            match n.split(['-', ' ']).next().unwrap_or_default() {
                "OneDrive" => {
                    let org = n.split_once('-').map(|(_, o)| o).filter(|o| *o != "Personal");
                    add(OneDrive, org.map_or_else(|| "OneDrive".into(), |o| format!("OneDrive ({o})")), p);
                }
                "Dropbox" => add(Dropbox, "Dropbox".into(), p),
                "GoogleDrive" => my_drive(&p).into_iter().for_each(|p| add(GoogleDrive, "Google Drive".into(), p)),
                "Nextcloud" => add(Nextcloud, "Nextcloud".into(), p),
                _ => {}
            }
        }
    }
    for p in s.google.iter().filter_map(|p| my_drive(p)).chain(my_drive(&home)) {
        add(GoogleDrive, "Google Drive".into(), p);
    }

    for file in nextcloud_configs(os, f) {
        let name = if file.ends_with("owncloud.cfg") { "ownCloud" } else { "Nextcloud" };
        for p in small_text(&file).map(|t| nextcloud_folders(&t)).unwrap_or_default() {
            add(Nextcloud, name.into(), p);
        }
    }
    for file in syncthing_configs(os, f) {
        for (label, p) in small_text(&file).map(|t| syncthing_folders(&t, &home)).unwrap_or_default() {
            add(Syncthing, if label.is_empty() { "Syncthing".into() } else { format!("Syncthing: {label}") }, p);
        }
    }
    // when the home folder itself lives on a server, that server is nothing special to offer
    for (kind, p) in s.mounts.iter().filter(|(_, p)| !home.starts_with(p)) {
        let n = p.file_name().map_or_else(|| p.to_string_lossy(), |n| n.to_string_lossy()).into_owned();
        add(*kind, n, p.clone());
    }

    let order: &[CloudKind] = match os {
        Os::Windows => &[OneDrive, ICloud, Dropbox, GoogleDrive, Nextcloud, Syncthing, Mount, Network],
        Os::Macos => &[ICloud, OneDrive, Dropbox, GoogleDrive, Nextcloud, Syncthing, Mount, Network],
        // no cloud of its own: first what costs nothing and needs no company
        Os::Linux => &[Syncthing, Nextcloud, Dropbox, OneDrive, GoogleDrive, ICloud, Mount, Network],
    };
    all.sort_by_key(|c| order.iter().position(|k| *k == c.kind));
    let mounted = |c: &CloudFolder| matches!(c.kind, Mount | Network);
    let mounts: HashSet<String> = all.iter().filter(|c| mounted(c)).map(|c| path_key(os, &c.path)).collect();
    let mut seen = HashSet::new();
    all.retain(|c| {
        let key = path_key(os, &c.path);
        // `~/OneDrive` may be such a mount itself: then it is not looked at either
        c.path.is_absolute() && (mounts.contains(&key) || c.path.is_dir()) && seen.insert(key)
    });
    all
}

/// Settings files are small; anything else is not what it says.
fn small_text(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    (m.is_file() && m.len() < 4 << 20).then(|| std::fs::read(p).ok()).flatten().map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}

fn subfolders(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.retain(|p| p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.')));
    v.sort();
    v
}

/// The user's own part of Google Drive; nothing can be created beside it. Its name is translated.
fn my_drive(root: &Path) -> Option<PathBuf> {
    [
        "My Drive",
        "Мой диск",
        "Meine Ablage",
        "Mon Drive",
        "Mi unidad",
        "Meu Drive",
        "Mój dysk",
        "Drive'ım",
        "Мій диск",
        "我的云端硬盘",
        "マイドライブ",
        "내 드라이브",
        "Il mio Drive",
        "Mijn Drive",
    ]
    .iter()
    .map(|n| root.join(n))
    .find(|p| p.is_dir())
}

/// Dropbox's `info.json`: `{ "personal": { "path": ... }, "business": { "path": ... } }`. `true`: the work account.
pub fn dropbox_folders(text: &str) -> Vec<(bool, PathBuf)> {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    ["personal", "business"].iter().filter_map(|k| Some((*k == "business", PathBuf::from(v[k]["path"].as_str()?)))).collect()
}

/// `mount_point_path` anywhere in the settings of Google Drive for desktop: a letter, `G:` or a folder.
pub fn google_mounts(json: &str) -> Vec<PathBuf> {
    fn walk(v: &serde_json::Value, out: &mut Vec<PathBuf>) {
        match v {
            serde_json::Value::Object(o) => {
                for (k, v) in o {
                    match v.as_str().filter(|_| k == "mount_point_path").map(|s| s.trim_end_matches([':', '\\'])) {
                        Some(s) if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() => out.push(format!("{}:\\", s.to_ascii_uppercase()).into()),
                        Some(s) if !s.is_empty() => out.push(s.into()),
                        _ => walk(v, out),
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&serde_json::from_str(json).unwrap_or_default(), &mut out);
    out
}

/// `sync_dir = "~/OneDrive"` in the settings of the free OneDrive client for Linux.
fn onedrive_client(text: &str, home: &Path) -> Option<PathBuf> {
    let v = text.lines().find_map(|l| l.trim().strip_prefix("sync_dir")?.trim_start().strip_prefix('='))?.trim().trim_matches('"');
    let p = v.strip_prefix("~/").map_or_else(|| PathBuf::from(v), |r| home.join(r));
    p.has_root().then_some(p)
}

fn nextcloud_configs(os: Os, f: &KnownFolders) -> Vec<PathBuf> {
    const FILE: &str = "Nextcloud/nextcloud.cfg";
    let home = f.home.clone().unwrap_or_default();
    match os {
        Os::Macos => {
            vec![home.join("Library/Containers/com.nextcloud.desktopclient/Data/Library/Preferences").join(FILE), home.join("Library/Preferences").join(FILE)]
        }
        _ => {
            let flatpak = home.join(".var/app/com.nextcloud.desktopclient.nextcloud/config").join(FILE);
            f.config.iter().flat_map(|c| [c.join(FILE), c.join("ownCloud/owncloud.cfg")]).chain([flatpak]).collect()
        }
    }
}

/// `0\Folders\1\localPath=/home/u/Nextcloud/` (also `FoldersWithPlaceholders`), a Qt settings file.
pub fn nextcloud_folders(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for l in text.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        if k.trim().rsplit('\\').next() != Some("localPath") {
            continue;
        }
        let v = qt_text(v.trim());
        let v = if v.len() > 3 { v.trim_end_matches('/') } else { &v };
        if !v.is_empty() && !out.iter().any(|p| p == Path::new(v)) {
            out.push(v.into());
        }
    }
    out
}

/// A value of a Qt settings file: quotes, `\\`, and `\x43d` for letters that are not ASCII.
fn qt_text(v: &str) -> String {
    let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
    let mut out = String::new();
    let mut rest = v;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        if let Some(hex) = rest.strip_prefix('x') {
            let n = hex.bytes().take(6).take_while(u8::is_ascii_hexdigit).count();
            out.extend(u32::from_str_radix(&hex[..n], 16).ok().and_then(char::from_u32));
            rest = &hex[n..];
        } else if let Some(c) = rest.chars().next() {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out + rest
}

fn syncthing_configs(os: Os, f: &KnownFolders) -> Vec<PathBuf> {
    let at = |d: &Option<PathBuf>, n: &str| d.as_ref().map(|d| d.join(n).join("config.xml"));
    match os {
        Os::Windows | Os::Macos => at(&f.local, "Syncthing").into_iter().collect(),
        Os::Linux => {
            let app = |id: &str, dir: &str| f.home.as_ref().map(|h| h.join(".var/app").join(id).join(dir).join("syncthing/config.xml"));
            [
                // version 1.27 moved it; older installations stay where they were
                at(&f.state, "syncthing"),
                at(&f.config, "syncthing"),
                // the usual way on a Steam Deck
                app("com.github.zocker_160.SyncThingy", "config"),
                app("com.github.zocker_160.SyncThingy", ".local/state"),
                app("me.kozec.syncthingtk", "config"),
            ]
            .into_iter()
            .flatten()
            .collect()
        }
    }
}

/// Folders of Syncthing's `config.xml` that work both ways and are not paused: label and place.
pub fn syncthing_folders(xml: &str, home: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for part in xml.split("<folder ").skip(1) {
        let Some((head, body)) = part.split_once('>') else { continue };
        let body = body.split("</folder>").next().unwrap_or_default();
        let get = |k: &str| attribute(head, k).unwrap_or_default();
        let (kind, path) = (get("type"), get("path"));
        // `<defaults>` has a folder without an id
        if get("id").is_empty() || path.is_empty() || !matches!(kind.as_str(), "" | "sendreceive" | "readwrite") || body.contains("<paused>true") {
            continue;
        }
        let path = match path.strip_prefix('~') {
            Some(rest) if rest.starts_with(['/', '\\']) => home.join(rest.trim_start_matches(['/', '\\'])),
            _ => PathBuf::from(path.as_str()),
        };
        out.push((get("label").trim().to_string(), path));
    }
    out
}

fn attribute(head: &str, name: &str) -> Option<String> {
    let v = head.split(&format!("{name}=\"")).collect::<Vec<_>>();
    // `id="` must not be found inside `xid="`
    let i = (1..v.len()).find(|i| v[i - 1].is_empty() || v[i - 1].ends_with(char::is_whitespace))?;
    let s = v[i].split('"').next()?;
    Some(
        s.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#34;", "\"")
            .replace("&#39;", "'")
            .replace("&apos;", "'")
            .replace("&amp;", "&"),
    )
}

/// Mounted clouds and network shares in `/proc/self/mountinfo`.
pub fn mounts(mountinfo: &str) -> Vec<(CloudKind, PathBuf)> {
    let mut out: Vec<(CloudKind, PathBuf)> = Vec::new();
    for l in mountinfo.lines() {
        let Some((left, right)) = l.split_once(" - ") else { continue };
        let mut f = left.split(' ').skip(4);
        let (Some(point), Some(options)) = (f.next(), f.next()) else { continue };
        let kind = match right.split(' ').next().unwrap_or_default() {
            "fuse.rclone" | "fuse.onedriver" => CloudKind::Mount,
            "nfs" | "nfs4" | "cifs" | "smb3" | "smbfs" | "fuse.sshfs" => CloudKind::Network,
            _ => continue,
        };
        let point = PathBuf::from(unescape(point));
        if !options.split(',').any(|o| o == "ro") && !out.iter().any(|(_, p)| *p == point) {
            out.push((kind, point));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders;

    struct Pc(PathBuf);
    impl Pc {
        fn new(name: &str) -> Pc {
            let d = std::env::temp_dir().join(format!("hexplat-clouds-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Pc(d)
        }
        fn dir(&self, p: &str) -> PathBuf {
            let d = p.split('/').fold(self.0.clone(), |d, n| d.join(n));
            std::fs::create_dir_all(&d).unwrap();
            d
        }
        fn file(&self, p: &str, text: &str) {
            let f = p.split('/').fold(self.0.clone(), |d, n| d.join(n));
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        }
        fn sources(&self, os: Os) -> Sources {
            Sources { folders: folders::usual(os, &self.0), ..Default::default() }
        }
        fn names(&self, os: Os, s: &Sources) -> Vec<String> {
            find(os, s).into_iter().map(|c| c.name).collect()
        }
    }
    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn json_path(p: &Path) -> String {
        serde_json::to_string(p.to_str().unwrap()).unwrap()
    }

    #[test]
    fn a_mac_offers_icloud_first() {
        let pc = Pc::new("mac");
        pc.dir("Library/CloudStorage/OneDrive-Contoso");
        pc.dir("Library/CloudStorage/GoogleDrive-a@example.org/My Drive");
        pc.dir("Library/CloudStorage/GoogleDrive-b@example.org"); // signed out: nothing to write to
        pc.dir("Library/CloudStorage/Dropbox");
        pc.dir("Library/CloudStorage/.hidden");
        assert_eq!(pc.names(Os::Macos, &pc.sources(Os::Macos)), ["OneDrive (Contoso)", "Dropbox", "Google Drive"], "iCloud Drive is off");
        pc.dir("Library/Mobile Documents/com~apple~CloudDocs");
        let sync = pc.dir("Sync");
        let xml = format!(r#"<configuration><folder id="x" label="" path="{}" type="sendreceive"></folder></configuration>"#, sync.display());
        pc.file("Library/Application Support/Syncthing/config.xml", &xml);
        let c = find(Os::Macos, &pc.sources(Os::Macos));
        assert_eq!((c[0].kind, c[0].name.as_str()), (CloudKind::ICloud, "iCloud Drive"));
        assert_eq!(c.last().unwrap().path, sync);
    }

    #[test]
    fn windows_offers_accounts_not_leftover_folders() {
        let pc = Pc::new("win");
        pc.dir("OneDrive"); // Windows makes it without an account
        let mut s = pc.sources(Os::Windows);
        assert!(find(Os::Windows, &s).is_empty());
        let (work, drop, next) = (pc.dir("OneDrive - Contoso"), pc.dir("Мой Dropbox"), pc.dir("Nextcloud"));
        s.onedrive = vec![(pc.0.join("OneDrive"), None), (work, Some("Contoso".into())), (pc.0.join("gone"), None)];
        pc.dir("iCloudDrive");
        pc.file("AppData\\Local/Dropbox/info.json".replace('\\', "/").as_str(), &format!(r#"{{"personal":{{"path":{},"host":1}}}}"#, json_path(&drop)));
        pc.file(
            "AppData/Roaming/Nextcloud/nextcloud.cfg",
            &format!("[Accounts]\n0\\Folders\\1\\localPath={}/\n", next.display().to_string().replace('\\', "/")),
        );
        s.google = vec![pc.dir("G"), pc.dir("H")];
        pc.dir("H/Мой диск");
        if cfg!(windows) {
            assert_eq!(pc.names(Os::Windows, &s), ["OneDrive", "OneDrive (Contoso)", "iCloud Drive", "Dropbox", "Google Drive", "Nextcloud"]);
        }
    }

    #[test]
    fn linux_offers_syncthing_and_nextcloud_first_and_never_opens_a_mount() {
        let pc = Pc::new("linux");
        let deck = pc.dir("Deck");
        let next = pc.dir("Облако");
        pc.file(
            ".var/app/com.github.zocker_160.SyncThingy/config/syncthing/config.xml",
            &format!(r#"<folder id="a" label="Deck" path="{}" type="sendreceive"><paused>false</paused></folder>"#, deck.display()),
        );
        let qt: String =
            next.to_str().unwrap().replace('\\', "/").chars().map(|c| if c.is_ascii() { c.to_string() } else { format!("\\x{:x}", c as u32) }).collect();
        pc.file(".config/Nextcloud/nextcloud.cfg", &format!("0\\FoldersWithPlaceholders\\1\\localPath=\"{qt}/\"\n"));
        pc.dir("OneDrive");
        let mut s = pc.sources(Os::Linux);
        let nas = pc.0.join("nas-that-sleeps");
        s.mounts = vec![(CloudKind::Network, nas.clone())];
        let c = find(Os::Linux, &s);
        let names: Vec<&str> = c.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Syncthing: Deck", "Nextcloud", "OneDrive", "nas-that-sleeps"]);
        assert_eq!(std::fs::canonicalize(&c[1].path).unwrap(), std::fs::canonicalize(&next).unwrap());
    }

    #[test]
    fn syncthing_settings() {
        let xml = r#"<configuration version="37">
          <folder id="default" label="A &amp; B" path="~/Sync" type="sendreceive" rescanIntervalS="3600"><device id="X"></device><paused>false</paused></folder>
          <folder id="p" label="Phone" path="/home/u/Phone" type="receiveonly"></folder>
          <folder id="q" label="Old" path="/home/u/Old" type="sendreceive"><paused>true</paused></folder>
          <defaults><folder id="" label="" path="~" type="sendreceive"></folder></defaults></configuration>"#;
        assert_eq!(syncthing_folders(xml, Path::new("/home/u")), [("A & B".to_string(), Path::new("/home/u").join("Sync"))]);
        assert!(syncthing_folders("<folder ", Path::new("/")).is_empty());
    }

    #[test]
    fn google_nextcloud_dropbox_and_mounts() {
        let j = r#"{"per_account_preferences":[{"key":"1","value":{"mount_point_path":"G"}},{"key":"2","value":{"mount_point_path":"D:\\Drive"}}]}"#;
        assert_eq!(google_mounts(j), [Path::new("G:\\"), Path::new("D:\\Drive")]);
        assert!(google_mounts("no json").is_empty());
        assert_eq!(nextcloud_folders("[A]\n0\\Folders\\1\\localPath=C:/Users/u/Nextcloud/\nlocalPathX=1\n"), [Path::new("C:/Users/u/Nextcloud")]);
        assert_eq!(qt_text(r#""C:\\\x41e\x431""#), "C:\\Об");
        assert!(dropbox_folders("{}").is_empty());
        assert_eq!(onedrive_client("# sync_dir = \"x\"\nsync_dir = \"~/Cloud\"\n", Path::new("/home/u")), Some(Path::new("/home/u").join("Cloud")));
        assert_eq!(onedrive_client("sync_dir_permissions = \"700\"", Path::new("/home/u")), None);
        let m = "40 1 0:50 / /home/u/Google\\040Drive rw,nosuid - fuse.rclone gdrive: rw\n41 1 0:51 / /mnt/nas rw - nfs4 nas:/x rw\n42 1 0:52 / /mnt/ro ro - cifs //s/x ro\n43 1 8:1 / / rw - ext4 /dev/sda1 rw\n";
        assert_eq!(mounts(m), [(CloudKind::Mount, "/home/u/Google Drive".into()), (CloudKind::Network, "/mnt/nas".into())]);
    }

    #[test]
    fn a_file_that_is_only_in_the_cloud_is_not_missing() {
        let pc = Pc::new("stub");
        let f = pc.0.join("a.json");
        assert_eq!(state_of(&f), FileState::Missing);
        pc.file(".a.json.icloud", "bplist00");
        assert_eq!(state_of(&f), FileState::CloudOnly);
        pc.file("a.json", "{}");
        assert_eq!(state_of(&f), FileState::Here);
        assert_eq!((stub_target(".a.json.icloud"), stub_target("a.json"), stub_target("..icloud")), (Some("a.json"), None, None));
        read_in_background(&f);
        read_in_background(&f);
    }
}
