//! Optional downloadable components (today: the Real-ESRGAN ncnn Vulkan upscaler), kept in `<data>/tools/<id>`.
//!
//! Opt-in: nothing is downloaded until [`Components::start_install`] is called. The archive comes from one pinned URL and its
//! SHA-256 is verified before anything is unpacked. Unpacking is path-checked (no `..`, absolute paths or links, bounded
//! size) into a scratch folder that replaces the component folder only when complete. `Ready` is derived from the files on
//! disk; `Downloading` and `Failed` live in memory.

use hex_core::{ComponentInfo, ComponentState};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const REALESRGAN_ID: &str = "realesrgan";

/// What a component is and how to verify it.
#[derive(Debug, Clone)]
pub struct Spec {
    pub id: &'static str,
    pub version: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    /// Executable, relative to the component folder.
    pub exe: &'static str,
    /// Files that must exist for the component to count as installed.
    pub required: &'static [&'static str],
    /// Largest download / unpacked size accepted.
    pub max_download: u64,
    pub max_unpacked: u64,
}

#[cfg(windows)]
pub const REALESRGAN: Spec = Spec {
    id: REALESRGAN_ID,
    version: "0.2.5.0",
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-windows.zip",
    sha256: "abc02804e17982a3be33675e4d471e91ea374e65b70167abc09e31acb412802d",
    exe: "realesrgan-ncnn-vulkan.exe",
    required: &["realesrgan-ncnn-vulkan.exe", "models/realesrgan-x4plus.param", "models/realesrgan-x4plus.bin"],
    max_download: 300 * 1024 * 1024,
    max_unpacked: 1024 * 1024 * 1024,
};

#[cfg(target_os = "macos")]
pub const REALESRGAN: Spec = Spec {
    id: REALESRGAN_ID,
    version: "0.2.5.0",
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-macos.zip",
    sha256: "e0ad05580abfeb25f8d8fb55aaf7bedf552c375b5b4d9bd3c8d59764d2cc333a",
    exe: "realesrgan-ncnn-vulkan",
    required: &["realesrgan-ncnn-vulkan", "models/realesrgan-x4plus.param", "models/realesrgan-x4plus.bin"],
    max_download: 300 * 1024 * 1024,
    max_unpacked: 1024 * 1024 * 1024,
};

#[cfg(not(any(windows, target_os = "macos")))]
pub const REALESRGAN: Spec = Spec {
    id: REALESRGAN_ID,
    version: "0.2.5.0",
    url: "https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0/realesrgan-ncnn-vulkan-20220424-ubuntu.zip",
    sha256: "e5aa6eb131234b87c0c51f82b89390f5e3e642b7b70f2b9bbe95b6a285a40c96",
    exe: "realesrgan-ncnn-vulkan",
    required: &["realesrgan-ncnn-vulkan", "models/realesrgan-x4plus.param", "models/realesrgan-x4plus.bin"],
    max_download: 300 * 1024 * 1024,
    max_unpacked: 1024 * 1024 * 1024,
};

/// Fetches `url` into `dest`, reporting `(bytes so far, total if known)`.
pub trait Downloader: Send + Sync {
    fn download(&self, url: &str, dest: &Path, max: u64, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String>;
}

/// Error text a [`Downloader`] returns when its progress callback asked to stop.
pub const CANCELLED: &str = "cancelled";

pub struct HttpDownloader;

impl Downloader for HttpDownloader {
    fn download(&self, url: &str, dest: &Path, max: u64, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
        let tls = hex_sources::tls::connector().map_err(|e| e.to_string())?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .redirects(5)
            .user_agent(hex_core::USER_AGENT)
            .build();
        let resp = as_it_is(&agent, url).call().map_err(|e| e.to_string())?;
        save(resp, dest, max, progress)
    }
}

/// The same for a file whose content is not known in advance (its signature is checked afterwards): the address and every redirect
/// must be https on one of these hosts.
pub struct PinnedDownloader(pub &'static [&'static str]);

impl Downloader for PinnedDownloader {
    fn download(&self, url: &str, dest: &Path, max: u64, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
        let tls = hex_sources::tls::connector().map_err(|e| e.to_string())?;
        let agent = ureq::AgentBuilder::new()
            .tls_connector(Arc::new(tls))
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .redirects(0)
            .https_only(true)
            .user_agent(hex_core::USER_AGENT)
            .build();
        let mut at = pinned(url, self.0)?;
        for _ in 0..8 {
            let resp = as_it_is(&agent, &at).call().map_err(|e| e.to_string())?;
            if !(300..400).contains(&resp.status()) {
                return save(resp, dest, max, progress);
            }
            at = next_hop(&at, resp.header("Location").unwrap_or_default(), self.0)?;
            if !progress(0, None) {
                return Err(CANCELLED.into());
            }
        }
        Err("too many redirects".into())
    }
}

/// A request for the file itself, not packed for the way: only then does the answer say how much there is to load.
fn as_it_is(agent: &ureq::Agent, url: &str) -> ureq::Request {
    agent.get(url).set("Accept-Encoding", "identity")
}

/// The address when it is https, without a user name or a port, on one of these hosts.
fn pinned(url: &str, hosts: &[&str]) -> Result<String, String> {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
    if hosts.iter().any(|h| host.eq_ignore_ascii_case(h)) {
        Ok(url.to_string())
    } else {
        Err(format!("the download left its hosts ({host})"))
    }
}

fn next_hop(from: &str, to: &str, hosts: &[&str]) -> Result<String, String> {
    if to.starts_with('/') && !to.starts_with("//") {
        let origin = from.split('/').take(3).collect::<Vec<_>>().join("/");
        return pinned(&(origin + to), hosts);
    }
    pinned(to, hosts)
}

fn save(resp: ureq::Response, dest: &Path, max: u64, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
    let total = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
    if total.is_some_and(|t| t > max) {
        return Err("download is larger than allowed".into());
    }
    let mut r = resp.into_reader();
    let mut f = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut got = 0u64;
    loop {
        let n = r.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        got += n as u64;
        if got > max {
            return Err("download is larger than allowed".into());
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        if !progress(got, total) {
            drop(f);
            let _ = std::fs::remove_file(dest);
            return Err(CANCELLED.into());
        }
    }
    f.sync_all().map_err(|e| e.to_string())
}

#[derive(Default)]
struct Runtime {
    busy: bool,
    failed: Option<String>,
    progress: f32,
}

pub struct Components {
    tools: PathBuf,
    spec: Spec,
    downloader: Arc<dyn Downloader>,
    rt: Mutex<Runtime>,
    cancel: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn sha256_hex(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl Components {
    /// `tools` is `Paths::tools()`; downloads over HTTPS.
    pub fn new(tools: PathBuf) -> Arc<Components> {
        Self::with(tools, REALESRGAN, Arc::new(HttpDownloader))
    }

    pub fn with(tools: PathBuf, spec: Spec, downloader: Arc<dyn Downloader>) -> Arc<Components> {
        Arc::new(Components { tools, spec, downloader, rt: Mutex::new(Runtime::default()), cancel: AtomicBool::new(false) })
    }

    pub fn dir(&self) -> PathBuf {
        self.tools.join(self.spec.id)
    }

    fn files_present(&self) -> bool {
        let d = self.dir();
        self.spec.required.iter().all(|f| d.join(f).is_file())
    }

    pub fn is_ready(&self) -> bool {
        !lock(&self.rt).busy && self.files_present()
    }

    /// Executable and model folder when the component is ready.
    pub fn engine(&self) -> Option<(PathBuf, PathBuf)> {
        self.is_ready().then(|| (self.dir().join(self.spec.exe), self.dir().join("models")))
    }

    pub fn info(&self) -> ComponentInfo {
        let rt = lock(&self.rt);
        if rt.busy {
            self.make_info(ComponentState::Downloading, rt.progress, None)
        } else if self.files_present() {
            self.make_info(ComponentState::Ready, 1.0, None)
        } else if let Some(e) = &rt.failed {
            self.make_info(ComponentState::Failed, 0.0, Some(e.clone()))
        } else {
            self.make_info(ComponentState::Absent, 0.0, None)
        }
    }

    fn make_info(&self, state: ComponentState, progress: f32, error: Option<String>) -> ComponentInfo {
        ComponentInfo { id: self.spec.id.to_string(), version: self.spec.version.to_string(), state, progress, error, size_bytes: None }
    }

    /// Asks a running install to stop; checked on every downloaded chunk and before the move into place. Partial files are
    /// removed and the state goes back to `Absent`.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Installs on a background thread and returns at once with the state (`Downloading`). `on_progress` gets every change.
    pub fn start_install(self: &Arc<Self>, on_progress: impl Fn(ComponentInfo) + Send + Sync + 'static) -> Result<ComponentInfo, String> {
        {
            let mut rt = lock(&self.rt);
            if rt.busy {
                return Err("already installing".into());
            }
            if self.files_present() {
                return Ok(self.make_info(ComponentState::Ready, 1.0, None));
            }
            rt.busy = true;
            rt.failed = None;
            self.cancel.store(false, Ordering::Relaxed);
            rt.progress = 0.0;
        }
        let me = self.clone();
        let first = self.info();
        std::thread::spawn(move || {
            on_progress(me.info());
            let res = me.install_blocking(&|| on_progress(me.info()));
            {
                let mut rt = lock(&me.rt);
                rt.busy = false;
                rt.failed = res.err().filter(|e| e != CANCELLED);
            }
            on_progress(me.info());
        });
        Ok(first)
    }

    fn set_progress(&self, p: f32, notify: &dyn Fn()) {
        let changed = {
            let mut rt = lock(&self.rt);
            let c = (p - rt.progress).abs() >= 0.01 || p >= 1.0;
            if c {
                rt.progress = p.clamp(0.0, 1.0);
            }
            c
        };
        if changed {
            notify();
        }
    }

    /// Downloads, verifies, unpacks and replaces. The caller has set `busy`.
    fn install_blocking(&self, notify: &dyn Fn()) -> Result<(), String> {
        let scratch = self.tools.join(format!(".download-{}", self.spec.id));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).map_err(|e| format!("cannot create {}: {e}", scratch.display()))?;
        let result = (|| {
            let zip_path = scratch.join(format!("{}.zip", self.spec.id));
            self.downloader.download(self.spec.url, &zip_path, self.spec.max_download, &mut |got, total| {
                if let Some(t) = total.filter(|t| *t > 0) {
                    self.set_progress(0.85 * got as f32 / t as f32, notify);
                }
                !self.cancel.load(Ordering::Relaxed)
            })?;
            if self.cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            let digest = sha256_hex(&zip_path).map_err(|e| e.to_string())?;
            if !digest.eq_ignore_ascii_case(self.spec.sha256) {
                return Err(format!("checksum mismatch (got {digest})"));
            }
            self.set_progress(0.87, notify);
            let out = scratch.join("unpacked");
            safe_unzip(&zip_path, &out, self.spec.max_unpacked, &mut |f| self.set_progress(0.87 + 0.12 * f, notify))?;
            let root = find_root(&out, self.spec.exe).ok_or("archive has no executable")?;
            if !self.spec.required.iter().all(|f| root.join(f).is_file()) {
                return Err("archive is missing required files".into());
            }
            // zip entries made on other systems carry no execute bit
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let exe = root.join(self.spec.exe);
                std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("cannot make {} executable: {e}", exe.display()))?;
            }
            if self.cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            let dest = self.dir();
            move_into_place(&root, &dest, Duration::from_millis(500))
        })();
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }

    /// Deletes the component folder. Refuses while installing.
    pub fn remove(&self) -> Result<ComponentInfo, String> {
        {
            let mut rt = lock(&self.rt);
            if rt.busy {
                return Err("installation in progress".into());
            }
            rt.failed = None;
        }
        let d = self.dir();
        // never delete anything but <tools>/<id>
        if d.parent() != Some(self.tools.as_path()) {
            return Err("bad component path".into());
        }
        if d.exists() {
            std::fs::remove_dir_all(&d).map_err(|e| e.to_string())?;
        }
        Ok(self.info())
    }
}

/// Antivirus scanners often hold a freshly unpacked executable for a moment, so the swap is retried (with `pause` between
/// tries) and finally falls back to copying, so a finished download is not lost to a locked file.
fn move_into_place(root: &Path, dest: &Path, pause: Duration) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..5 {
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        if dest.exists() {
            if let Err(e) = std::fs::remove_dir_all(dest) {
                last = format!("cannot clear old folder: {e}");
                continue;
            }
        }
        match std::fs::rename(root, dest) {
            Ok(()) => return Ok(()),
            Err(e) => last = format!("cannot move into place: {e}"),
        }
    }
    let _ = std::fs::remove_dir_all(dest);
    match copy_tree(root, dest) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_dir_all(dest);
            Err(format!("{last}; copy fallback failed: {e}"))
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// Folder inside `out` that holds `exe`: `out` itself or its only sub-folder.
fn find_root(out: &Path, exe: &str) -> Option<PathBuf> {
    if out.join(exe).is_file() {
        return Some(out.to_path_buf());
    }
    let subs: Vec<PathBuf> = std::fs::read_dir(out).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    (subs.len() == 1 && subs[0].join(exe).is_file()).then(|| subs[0].clone())
}

/// Unpacks a zip into `out` with every name checked: only plain relative components, no links, bounded size and count.
pub fn safe_unzip(zip_path: &Path, out: &Path, max_total: u64, progress: &mut dyn FnMut(f32)) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut ar = zip::ZipArchive::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
    if ar.len() > 2000 {
        return Err("archive has too many entries".into());
    }
    let declared: u64 = (0..ar.len()).filter_map(|i| ar.by_index_raw(i).ok().map(|e| e.size())).sum();
    if declared > max_total {
        return Err("archive unpacks to more than allowed".into());
    }
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut written = 0u64;
    let n = ar.len();
    for i in 0..n {
        let mut e = ar.by_index(i).map_err(|e| e.to_string())?;
        let name = e.name().map_err(|e| e.to_string())?.into_owned();
        let rel = e.enclosed_name().ok_or_else(|| format!("unsafe path in archive: {name}"))?;
        if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!("unsafe path in archive: {name}"));
        }
        if e.is_symlink() {
            return Err(format!("link in archive: {name}"));
        }
        let dest = out.join(&rel);
        if !dest.starts_with(out) {
            return Err("path escapes the target folder".into());
        }
        if e.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(p) = dest.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut w = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        // count what is really written, not what the header claims
        let mut limited = (&mut e).take(max_total.saturating_sub(written) + 1);
        let c = std::io::copy(&mut limited, &mut w).map_err(|e| e.to_string())?;
        written += c;
        if written > max_total {
            return Err("archive unpacks to more than allowed".into());
        }
        progress((i + 1) as f32 / n as f32);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers of a server that packs what it sends for everybody who takes it packed, and then cannot say how long it is unpacked.
    #[test]
    fn a_download_knows_its_size_and_shows_how_far_it_is() {
        use std::io::{BufRead, BufReader};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/x.zip", server.local_addr().unwrap());
        let file: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let sent = file.clone();
        let serve = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = server.accept().unwrap();
                let head: Vec<String> = BufReader::new(s.try_clone().unwrap()).lines().map(Result::unwrap).take_while(|l| !l.is_empty()).collect();
                assert!(!head.iter().any(|l| l.to_lowercase().contains("gzip")), "{head:?}");
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", sent.len()).and_then(|()| s.write_all(&sent));
            }
        });
        let d = std::env::temp_dir().join(format!("hex-test-size-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let dest = d.join("x.zip");
        let mut steps = Vec::new();
        let mut note = |got, total| {
            steps.push((got, total));
            true
        };
        HttpDownloader.download(&url, &dest, 1 << 20, &mut note).unwrap();
        assert!(steps.len() > 2 && steps.iter().all(|s| s.1 == Some(300_000)) && steps.last().unwrap().0 == 300_000, "{steps:?}");
        assert_eq!(std::fs::read(&dest).unwrap(), file);
        // too large: known from the first line of the answer, nothing is loaded
        let mut calls = 0;
        let r = HttpDownloader.download(&url, &dest, 1000, &mut |_, _| {
            calls += 1;
            true
        });
        assert!(r.is_err() && calls == 0);
        serve.join().unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_pinned_download_never_leaves_its_hosts() {
        let hosts = &["a.example", "cdn.example"];
        assert!(pinned("https://a.example/x.exe", hosts).is_ok() && pinned("https://CDN.example?x", hosts).is_ok());
        for bad in [
            "http://a.example/x",
            "https://a.example.evil/x",
            "https://a.example@evil/x",
            "https://evil/a.example",
            "https://a.example:8443/x",
            "https://a.example\\@evil/x",
            "ftp://a.example/x",
            "",
        ] {
            assert!(pinned(bad, hosts).is_err(), "{bad}");
        }
        let from = "https://a.example/get?x=/y";
        assert_eq!(next_hop(from, "/files/1.exe", hosts).unwrap(), "https://a.example/files/1.exe");
        assert_eq!(next_hop(from, "https://cdn.example/1.exe", hosts).unwrap(), "https://cdn.example/1.exe");
        for bad in ["//evil/1.exe", "http://cdn.example/1.exe", "https://evil/1.exe", "1.exe", ""] {
            assert!(next_hop(from, bad, hosts).is_err(), "{bad}");
        }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hex-test-comp-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (n, b) in entries {
            z.start_file(*n, o).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }

    struct Copy(PathBuf);
    impl Downloader for Copy {
        fn download(&self, _: &str, dest: &Path, _: u64, p: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
            let n = std::fs::copy(&self.0, dest).map_err(|e| e.to_string())?;
            p(n / 2, Some(n));
            p(n, Some(n));
            Ok(())
        }
    }

    fn spec(sha: &'static str) -> Spec {
        Spec {
            id: "tool",
            version: "1",
            url: "https://example.invalid/t.zip",
            sha256: sha,
            exe: "t.exe",
            required: &["t.exe", "models/m.bin"],
            max_download: 1 << 20,
            max_unpacked: 1 << 20,
        }
    }

    fn wait_idle(c: &Arc<Components>) -> ComponentInfo {
        for _ in 0..400 {
            let i = c.info();
            if i.state != ComponentState::Downloading {
                return i;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("install did not finish");
    }

    #[test]
    fn pinned_hash_matches_the_known_file_digest_algorithm() {
        let d = tmp("sha");
        std::fs::write(d.join("a"), b"abc").unwrap();
        assert_eq!(sha256_hex(&d.join("a")).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(REALESRGAN.sha256.len(), 64);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn install_remove_and_failure_states() {
        let d = tmp("flow");
        let z = d.join("src.zip");
        // a top-level folder in the archive must be stripped
        make_zip(&z, &[("pkg/t.exe", b"MZ"), ("pkg/models/m.bin", b"1234")]);
        let sha: &'static str = Box::leak(sha256_hex(&z).unwrap().into_boxed_str());
        let tools = d.join("tools");
        let c = Components::with(tools.clone(), spec(sha), Arc::new(Copy(z.clone())));
        assert_eq!(c.info().state, ComponentState::Absent);
        let seen = Arc::new(Mutex::new(Vec::<ComponentInfo>::new()));
        let s2 = seen.clone();
        let first = c.start_install(move |i| s2.lock().unwrap().push(i)).unwrap();
        assert_eq!(first.state, ComponentState::Downloading);
        let done = wait_idle(&c);
        assert_eq!(done.state, ComponentState::Ready, "{done:?}");
        assert!(tools.join("tool/t.exe").is_file() && tools.join("tool/models/m.bin").is_file());
        assert!(!tools.join(".download-tool").exists(), "scratch removed");
        assert!(c.engine().is_some());
        {
            // the final event arrives from the install thread
            for _ in 0..100 {
                if seen.lock().unwrap().last().is_some_and(|i| i.state == ComponentState::Ready) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let s = seen.lock().unwrap();
            assert!(s.iter().any(|i| i.state == ComponentState::Downloading));
            assert_eq!(s.last().unwrap().state, ComponentState::Ready);
        }
        // already installed: no new download
        assert_eq!(c.start_install(|_| {}).unwrap().state, ComponentState::Ready);
        assert_eq!(c.remove().unwrap().state, ComponentState::Absent);
        assert!(!tools.join("tool").exists());

        // wrong checksum: nothing is unpacked, state Failed with a message, retry possible
        let bad = Components::with(d.join("tools2"), spec("00"), Arc::new(Copy(z)));
        bad.start_install(|_| {}).unwrap();
        let i = wait_idle(&bad);
        assert_eq!(i.state, ComponentState::Failed);
        assert!(i.error.unwrap().contains("checksum"));
        assert!(!d.join("tools2/tool").exists() && !d.join("tools2/.download-tool").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn unsafe_archives_are_refused() {
        let d = tmp("unsafe");
        let z = d.join("evil.zip");
        make_zip(&z, &[("../escape.txt", b"x")]);
        assert!(safe_unzip(&z, &d.join("o1"), 1 << 20, &mut |_| {}).is_err());
        assert!(!d.join("escape.txt").exists());
        let z2 = d.join("abs.zip");
        make_zip(&z2, &[("/abs.txt", b"x")]);
        let r = safe_unzip(&z2, &d.join("o2"), 1 << 20, &mut |_| {});
        assert!(r.is_err() || !Path::new("/abs.txt").exists());
        let z3 = d.join("big.zip");
        make_zip(&z3, &[("a.bin", &vec![0u8; 100_000])]);
        assert!(safe_unzip(&z3, &d.join("o3"), 1000, &mut |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    struct Slow;
    impl Downloader for Slow {
        fn download(&self, _: &str, dest: &Path, _: u64, p: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
            std::fs::write(dest, b"x").map_err(|e| e.to_string())?;
            for i in 0..2000u64 {
                if !p(i, Some(2000)) {
                    return Err(CANCELLED.into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(())
        }
    }

    #[test]
    fn cancel_ends_absent_and_retry_possible() {
        let d = std::env::temp_dir().join(format!("hex-test-cancel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let spec = Spec { id: "x", version: "1", url: "", sha256: "", exe: "x.exe", required: &["x.exe"], max_download: 10, max_unpacked: 10 };
        let c = Components::with(d.clone(), spec, Arc::new(Slow));
        c.start_install(|_| {}).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        c.cancel();
        for _ in 0..200 {
            if c.info().state != ComponentState::Downloading {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let i = c.info();
        assert_eq!(i.state, ComponentState::Absent);
        assert!(i.error.is_none());
        assert!(!d.join(".download-x").exists());
        assert!(c.start_install(|_| {}).is_ok());
        c.cancel();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn move_into_place_replaces_an_old_folder_and_the_copy_fallback_works() {
        let d = std::env::temp_dir().join(format!("hex-test-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (src, dest) = (d.join("src"), d.join("dest"));
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("a.exe"), b"new").unwrap();
        std::fs::write(src.join("sub").join("b.bin"), b"b").unwrap();
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("old.txt"), b"old").unwrap();
        move_into_place(&src, &dest, Duration::from_millis(1)).unwrap();
        assert_eq!(std::fs::read(dest.join("a.exe")).unwrap(), b"new");
        assert!(!dest.join("old.txt").exists());
        let copy = d.join("copy");
        copy_tree(&dest, &copy).unwrap();
        assert_eq!(std::fs::read(copy.join("sub").join("b.bin")).unwrap(), b"b");
        let _ = std::fs::remove_dir_all(&d);
    }
}
