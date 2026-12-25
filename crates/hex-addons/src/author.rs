//! What an author does with an add-on: start one, pack it, sign it. Used by developer mode and by the command line `hex-addon`.

use crate::package::{self, Package};
use crate::registry::{Release, UpdateFile, FORMAT};
use crate::sign::{sha256_hex, AuthorKey, Handover, HANDOVER_FILE, SIGNATURE_FILE};
use std::path::{Path, PathBuf};

/// What `hex-addon new --template` starts with. Each of them passes the check and the test as it is.
pub struct Template {
    pub name: &'static str,
    pub about: &'static str,
    manifest: &'static str,
    /// `None`: colours only, so there is no script and no types.
    main: Option<&'static str>,
    /// The made-up web of `hex-addon test`.
    test: Option<&'static str>,
}

macro_rules! template {
    ($name:literal, $about:literal, $main:expr, $test:expr) => {
        Template { name: $name, about: $about, manifest: include_str!(concat!("../../../sdk/templates/", $name, "/hexaddon.json")), main: $main, test: $test }
    };
}

pub const TEMPLATES: [Template; 8] = [
    template!("row", "a row on Home", Some(include_str!("../../../sdk/templates/row/main.js")), None),
    template!(
        "web",
        "a row on Home with data from the web, asked again every hour",
        Some(include_str!("../../../sdk/templates/web/main.js")),
        Some(include_str!("../../../sdk/templates/web/hexaddon.test.json"))
    ),
    template!("panel", "a block with buttons in Manage game", Some(include_str!("../../../sdk/templates/panel/main.js")), None),
    template!("action", "an item in Manage game, and a button in Settings", Some(include_str!("../../../sdk/templates/action/main.js")), None),
    template!(
        "store",
        "a store with downloads, on a web service",
        Some(include_str!("../../../sdk/templates/store/main.js")),
        Some(include_str!("../../../sdk/templates/store/hexaddon.test.json"))
    ),
    template!(
        "task",
        "looks something up every hour and tells what is new",
        Some(include_str!("../../../sdk/templates/task/main.js")),
        Some(include_str!("../../../sdk/templates/task/hexaddon.test.json"))
    ),
    template!("event", "does something when a game ends", Some(include_str!("../../../sdk/templates/event/main.js")), None),
    template!("theme", "a colour theme, without a script", None, None),
];

const JSCONFIG: &str = include_str!("../../../sdk/jsconfig.json");
const TYPES: &str = include_str!("../../../sdk/hexaddon.d.ts");
pub(crate) const SCHEMA: &str = include_str!("../../../sdk/hexaddon.schema.json");

/// Where the key of this computer's author lies: one place for Hex and for `hex-addon`.
pub fn key_file(home: &Path) -> PathBuf {
    home.join(".hex-addon").join("author.key")
}

pub fn load_key(file: &Path) -> Result<AuthorKey, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    AuthorKey::parse(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Makes a key and its file. An existing file is never written over: the key in it may be the only copy.
/// `close` shuts the folder to other users of the computer before the key gets there.
pub fn create_key(file: &Path, close: impl FnOnce(&Path) -> Result<(), String>) -> Result<AuthorKey, String> {
    use std::io::Write;
    let dir = file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if dir.join(crate::manifest::MANIFEST_FILE).exists() {
        return Err("do not keep the key in the folder of an add-on: it would end up where others can read it".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    close(dir)?;
    let (key, text) = AuthorKey::generate()?;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(file).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => format!("{} exists already. Hex never writes over a key.", file.display()),
        _ => format!("{}: {e}", file.display()),
    })?;
    f.write_all(text.as_bytes()).and_then(|()| f.sync_all()).map_err(|e| e.to_string())?;
    Ok(key)
}

/// `My Row 1` -> `my-row-1`.
fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
    let s = s.get(..s.len().min(32)).unwrap_or("").trim_end_matches('-');
    if s.is_empty() { "my-addon" } else { s }.to_string()
}

/// The id a new add-on gets when its author names none.
pub fn id_for(name: &str) -> String {
    format!("dev.example.{}", slug(name))
}

/// Writes a new add-on into a folder that is new or empty.
pub fn create_project(dir: &Path, name: &str, id: &str, author: Option<&str>, template: &str) -> Result<(), String> {
    let t = TEMPLATES.iter().find(|t| t.name == template).ok_or_else(|| {
        let names = TEMPLATES.map(|t| t.name);
        format!("there is no template \"{template}\". {}", crate::lint::near(template, names).unwrap_or_else(|| format!("There is {}.", names.join(", "))))
    })?;
    if dir.exists() && std::fs::read_dir(dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err("the folder is not empty".into());
    }
    let quoted = |s: &str| serde_json::to_string(s).map_err(|e| e.to_string());
    let mut manifest = t.manifest.replace("dev.example.my-addon", id).replace("\"My add-on\"", &quoted(name)?);
    // the name of a store is shorter than that of an add-on
    if name.chars().count() <= 32 {
        manifest = manifest.replace("\"My store\"", &quoted(name)?);
    }
    if let Some(a) = author {
        manifest = manifest.replace("\"Your name\"", &quoted(a)?);
    }
    crate::Manifest::parse(&manifest).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let script = t.main.map(|_| [("jsconfig.json", JSCONFIG), ("hexaddon.d.ts", TYPES)]);
    let files = [("hexaddon.json", manifest.as_str()), ("hexaddon.schema.json", SCHEMA)].into_iter().chain(t.main.map(|m| ("main.js", m)));
    for (file, text) in files.chain(t.test.map(|x| (package::TEST_FILE, x))).chain(script.into_iter().flatten()) {
        std::fs::write(dir.join(file), text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The handovers kept next to the source.
pub fn read_handovers(dir: &Path) -> Result<Vec<Handover>, String> {
    let file = dir.join(HANDOVER_FILE);
    if !file.exists() {
        return Ok(Vec::new());
    }
    let list: Vec<Handover> = std::fs::read(&file)
        .map_err(|e| e.to_string())
        .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
        .map_err(|e| format!("{HANDOVER_FILE}: {e}"))?;
    match list.iter().find(|h| !h.valid()) {
        Some(h) => Err(format!("{HANDOVER_FILE}: the handover of {} is not valid", h.id)),
        None => Ok(list),
    }
}

/// A finished package and what goes next to it.
pub struct Packed {
    pub id: String,
    pub version: String,
    /// `<id>-<version>.hexaddon`
    pub file: String,
    pub archive: Vec<u8>,
    /// The public key it is signed with.
    pub key: Option<String>,
    /// Name and text of the update file, when the manifest has an `updateUrl` and the package is signed.
    pub update: Option<(String, String)>,
}

/// The words every private key file begins with. One in a package would be published with it.
pub(crate) fn holds_private_key(files: &[(String, Vec<u8>)]) -> Option<&str> {
    const HEAD: &[u8] = b"PRIVATE KEY-----";
    files.iter().find(|(_, b)| b.windows(HEAD.len()).any(|w| w == HEAD)).map(|(p, _)| p.as_str())
}

/// Signs a package (again) and packs it. The result has passed the checks everybody's Hex makes.
pub fn pack(mut pkg: Package, key: Option<&AuthorKey>, handovers: Vec<Handover>) -> Result<Packed, String> {
    if let Some(p) = holds_private_key(&pkg.files) {
        return Err(format!("{p} holds a private key: take it out, it would be published"));
    }
    let (id, version) = (pkg.manifest.id.clone(), pkg.manifest.version.clone());
    pkg.files.retain(|(p, _)| p != SIGNATURE_FILE);
    pkg.files.sort();
    if let Some(k) = key {
        let own: Vec<Handover> = handovers.into_iter().filter(|h| h.id == id).collect();
        // the chain has to end at this key, or it is the wrong key (the old one, most likely)
        if own.last().is_some_and(|h| h.to != k.public()) {
            return Err(format!("{HANDOVER_FILE} hands {id} over to another key than the one you sign with"));
        }
        let sig = k.sign_files(&pkg.files, &id, &version, own);
        pkg.files.push((SIGNATURE_FILE.into(), sig));
    }
    let archive = package::write_zip(&pkg).map_err(|e| e.to_string())?;
    if archive.len() as u64 > crate::registry::MAX_ARCHIVE {
        return Err("the package is larger than 8 MB".into());
    }
    let back = package::read_zip(&archive).map_err(|e| e.to_string())?;
    let file = format!("{id}-{version}.hexaddon");
    let update = match (&back.signer, &back.manifest.update_url) {
        (Some(_), Some(at)) => {
            let (folder, name) = at.rsplit_once('/').ok_or("updateUrl has no file name")?;
            let release = Release {
                version: version.clone(),
                api_version: back.manifest.api_version,
                url: format!("{folder}/{file}"),
                sha256: sha256_hex(&archive),
                size: archive.len() as u64,
            };
            let f = UpdateFile { format: FORMAT, id: id.clone(), versions: vec![release] };
            Some((name.to_string(), serde_json::to_string_pretty(&f).map_err(|e| e.to_string())? + "\n"))
        }
        _ => None,
    };
    Ok(Packed { id, version, file, archive, key: back.signer.map(|s| s.key), update })
}

/// `<folder>-release` next to the folder of an add-on.
pub fn release_folder(dir: &Path) -> Result<PathBuf, String> {
    let dir = std::fs::canonicalize(dir).map_err(|e| e.to_string())?;
    let name = dir.file_name().ok_or("the folder has no name")?.to_string_lossy().into_owned();
    Ok(dir.with_file_name(format!("{name}-release")))
}

impl Packed {
    /// Writes the archive, its `.sha256` and the update file into `out`. Returns the paths, the archive first.
    pub fn write(&self, out: &Path) -> Result<Vec<PathBuf>, String> {
        std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
        let archive = out.join(&self.file);
        let mut files = vec![(archive.clone(), self.archive.clone())];
        files.push((out.join(format!("{}.sha256", self.file)), format!("{}  {}\n", sha256_hex(&self.archive), self.file).into_bytes()));
        if let Some((name, text)) = &self.update {
            files.push((out.join(name), text.clone().into_bytes()));
        }
        for (p, b) in &files {
            std::fs::write(p, b).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        Ok(files.into_iter().map(|(p, _)| p).collect())
    }
}

/// Reads the folder of an add-on, signs it when there is a key, and packs it.
pub fn pack_folder(dir: &Path, key: Option<&AuthorKey>) -> Result<Packed, String> {
    pack(package::read_source(dir).map_err(|e| e.to_string())?, key, read_handovers(dir)?)
}
