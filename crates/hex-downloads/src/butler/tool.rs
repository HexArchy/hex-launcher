//! Getting butler (itch.io's command-line tool, MIT) and starting it as a daemon.
//!
//! One version is pinned per Hex release. The archive's SHA-256 and that of every program file in it are written down here; they
//! were taken from itch.io's own distribution and checked with the signature itch.io publishes next to each build
//! (`.../signature/default`, `butler verify`) and, for Windows, the publisher's code signature ("itch corp."). itch.io publishes no
//! plain checksums. A file that differs is never started.

use super::rpc::Fault;
use hex_platform::{Os, Platform};
use hex_store::components::{sha256_hex, Components, HttpDownloader, Spec};
use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub const VERSION: &str = "15.32.0";
/// Shown before the first download, so the user knows what comes.
pub const DOWNLOAD_BYTES: u64 = 11_000_000;

macro_rules! butler {
    ($platform:literal, $zip:literal, $exe:literal, $files:expr) => {
        (
            Spec {
                id: "butler",
                version: VERSION,
                url: concat!("https://broth.itch.zone/butler/", $platform, "/15.32.0/archive/default"),
                sha256: $zip,
                exe: $exe,
                required: &[$exe],
                max_download: 40 * 1024 * 1024,
                max_unpacked: 120 * 1024 * 1024,
            },
            $files,
        )
    };
}

type Files = &'static [(&'static str, &'static str)];

/// `None`: itch.io has no butler for this kind of computer. `arch` as in `std::env::consts::ARCH`.
pub fn spec(os: Os, arch: &str) -> Option<(Spec, Files)> {
    let v: (Spec, Files) = match (os, arch) {
        // Windows on ARM runs the x86-64 build
        (Os::Windows, "x86_64" | "aarch64") => {
            butler!(
                "windows-amd64",
                "5902c488b86bb3518ca00bf4e706d7687f229e3f0f28653cd943348ea9ec8878",
                "butler.exe",
                &[
                    ("butler.exe", "c3358decbf3ac585833ce12b464c084d7049d51928fb57087a22a6fd2911bc98"),
                    ("7z.dll", "285725fd4998b59d4591121c2b9e0ff4d15bc584e20712b215317142b9c6f937"),
                    ("c7zip.dll", "73b7235bfa41907b8770e1fe0f8b4cb35d5b5a89a7cb72f0c5658a53fd5575ad"),
                ]
            )
        }
        (Os::Linux, "x86_64") => {
            butler!(
                "linux-amd64",
                "2335971394ef6596f95ded0833e85ee28755e13761716ef4c91d6b11f69162f5",
                "butler",
                &[
                    ("butler", "85ee65c71b59412a83d83bf332faab62c2c38f0ed569c9b13dadadf9823c7129"),
                    ("7z.so", "065a965d84b5ad753298062e5a5b1f44eab61974060208032a9c806c7ba1b41a"),
                    ("libc7zip.so", "e440d665638cb5294a2c3edbbbbe191ecbd4cf26f361b57abc6de5026c10d892"),
                ]
            )
        }
        (Os::Linux, "aarch64") => {
            butler!(
                "linux-arm64",
                "4f2da37785fd9cbc15052427490e4e4f5cd735a019f21554d6273fa9a3490152",
                "butler",
                &[
                    ("butler", "cfd6878db55b1e6cdca9610d13ca89c55bf78ae548d6ccda05b84aa005874778"),
                    ("7z.so", "9802528fd74b3510397079c91e7c796ffcf908afcaad9f8aea45cbe74ab511f7"),
                    ("libc7zip.so", "76d4a9e837819caeb6f57f2be31ce582fdff931727180710fd80c6a108d3ea63"),
                ]
            )
        }
        (Os::Macos, "x86_64") => {
            butler!(
                "darwin-amd64",
                "a92947c9556c9bfb0cc9bdc3814f342b30e0ee7269efc418658894a916ca9584",
                "butler",
                &[
                    ("butler", "4f3a99672090599bb207d85521bd3268481cf4b65c54fc81ef172c51ccaa952c"),
                    ("7z.so", "6ea6273eafc45fc3dc22114c5890b778faaa6604ce1922256ed95b11dffc5bf2"),
                    ("libc7zip.dylib", "a537308222cb3f55ad25637ef9f343850dd1a1ab393de9673a703436e26b5e60"),
                ]
            )
        }
        (Os::Macos, "aarch64") => {
            butler!(
                "darwin-arm64",
                "f1c460f08c02686b49f8da74344e5578ece9ea1a8bae1779445b5d98e0a794b3",
                "butler",
                &[
                    ("butler", "a38febba18ba80897b57596385348e019bbaf107889b4d5748bd35f64df2fffb"),
                    ("7z.so", "7c8def3afa4c0301be8f5e09dbe7948185ef85aba94c9d073f05ecffdbf77320"),
                    ("libc7zip.dylib", "7b55dd133d0db5ca0d01cb794c32ad328bcfd1a9cd065f657a7c356cd57e2a30"),
                ]
            )
        }
        _ => return None,
    };
    Some(v)
}

/// A started daemon: where it listens and how to end it.
pub struct Started {
    pub addr: SocketAddr,
    pub secret: String,
    pub process: Box<dyn Process>,
}

pub trait Process: Send {
    /// Waits for it to leave by itself (it was asked to), then ends it. Only ever the process Hex started.
    fn end(&mut self, grace: Duration);
}

/// Tests bring their own.
pub trait Tool: Send + Sync {
    fn exe(&self) -> Option<PathBuf>;
    /// Downloads and checks it when it is not there yet.
    fn fetch(&self) -> Result<(), String>;
    /// Nobody needs it any more. The next sign-in fetches it again.
    fn remove(&self) {}
    fn start(&self, db: &Path) -> Result<Started, Fault>;
}

pub struct Butler {
    parts: Option<(Arc<Components>, Files)>,
    agent: String,
}

impl Butler {
    /// `tools`: the folder of the optional components, shared by all profiles.
    pub fn new(tools: PathBuf, hex_version: &str) -> Butler {
        let parts = spec(Platform::shared().os(), std::env::consts::ARCH).map(|(s, files)| (Components::with(tools, s, Arc::new(HttpDownloader)), files));
        Butler { parts, agent: format!("hex-launcher/{hex_version}") }
    }
    fn exe_path(&self) -> Option<PathBuf> {
        self.parts.as_ref().map(|(c, files)| c.dir().join(files[0].0))
    }
    fn intact(&self) -> bool {
        self.parts.as_ref().is_some_and(|(c, files)| files_match(&c.dir(), files))
    }
}

/// Nothing but these files, too: a library somebody puts beside the program would be loaded by it.
pub fn files_match(dir: &Path, files: &[(&str, &str)]) -> bool {
    let known = |n: std::ffi::OsString| files.iter().any(|(f, _)| n == *f) || n.to_string_lossy().starts_with('.');
    std::fs::read_dir(dir).is_ok_and(|mut d| d.all(|e| e.is_ok_and(|e| known(e.file_name()))))
        && files.iter().all(|(name, sum)| sha256_hex(&dir.join(name)).is_ok_and(|h| h == *sum))
}

impl Tool for Butler {
    /// Only when every file is the one written down here.
    fn exe(&self) -> Option<PathBuf> {
        self.exe_path().filter(|_| self.intact())
    }
    fn fetch(&self) -> Result<(), String> {
        let (c, _) = self.parts.as_ref().ok_or("no butler for this system")?;
        if self.intact() {
            return Ok(());
        }
        // an older version, or something is wrong with the files
        c.remove()?;
        let (tx, rx) = mpsc::channel();
        c.start_install(move |i| {
            let _ = tx.send(i);
        })?;
        let mut last = None;
        while let Ok(i) = rx.recv_timeout(Duration::from_secs(120)) {
            last = i.error;
        }
        if self.intact() {
            Ok(())
        } else {
            Err(last.unwrap_or_else(|| "the download did not finish".into()))
        }
    }
    fn remove(&self) {
        if let Some((c, _)) = &self.parts {
            let _ = c.remove();
        }
    }
    fn start(&self, db: &Path) -> Result<Started, Fault> {
        // first closed to others, then checked: nobody else can change it in between
        if let Some((c, _)) = &self.parts {
            let _ = Platform::shared().paths().close_to_others(&c.dir());
        }
        let exe = self.exe().ok_or(Fault::Tool)?;
        let pid = std::process::id().to_string();
        let db = db.to_string_lossy();
        let args = [
            "daemon",
            "--json",
            "--transport",
            "tcp",
            "--keep-alive",
            "--address",
            "https://itch.io",
            "--user-agent",
            &self.agent,
            "--dbpath",
            &db,
            "--destiny-pid",
            &pid,
        ];
        let mut child = Platform::shared().launcher().spawn_tool(&exe, &args.map(String::from), exe.parent()).map_err(|_| Fault::Tool)?;
        let (tx, rx) = mpsc::channel();
        if let Some(out) = child.stdout.take() {
            // read to the end: a full pipe would stop butler. Nothing of it is logged: the first line holds the secret.
            let _ = std::thread::Builder::new().name("hex-butler-out".into()).spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if let Some(x) = listening(&line) {
                        let _ = tx.send(x);
                    }
                }
            });
        }
        let mut process = Box::new(Running(child));
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok((addr, secret)) => Ok(Started { addr, secret, process }),
            Err(_) => {
                process.end(Duration::ZERO);
                Err(Fault::Tool)
            }
        }
    }
}

/// The line butler prints when it is ready. Only an address on this PC is accepted.
pub fn listening(line: &str) -> Option<(SocketAddr, String)> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v["type"] != "butlerd/listen-notification" {
        return None;
    }
    let addr: SocketAddr = v["tcp"]["address"].as_str()?.parse().ok()?;
    Some((addr, v["secret"].as_str()?.to_string())).filter(|(a, _)| a.ip().is_loopback())
}

struct Running(Child);

impl Process for Running {
    fn end(&mut self, grace: Duration) {
        let until = Instant::now() + grace;
        while Instant::now() < until {
            if !matches!(self.0.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end(Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::Dir;

    #[test]
    fn a_changed_file_is_not_butler() {
        let d = Dir::new("butler");
        d.put("butler.exe", "abc");
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(files_match(&d.0, &[("butler.exe", sum)]));
        d.put("version.dll", "x");
        assert!(!files_match(&d.0, &[("butler.exe", sum)]), "a stranger beside it");
        std::fs::remove_file(d.0.join("version.dll")).unwrap();
        d.put("butler.exe", "abd");
        assert!(!files_match(&d.0, &[("butler.exe", sum)]));
        assert!(!files_match(&d.0, &[("butler.exe", sum), ("7z.dll", sum)]));
        assert!(Butler::new(d.0.join("tools"), "0").exe().is_none());
    }

    #[test]
    fn every_system_gets_its_own_build() {
        let part = |os, arch| spec(os, arch).map(|(s, f)| (s.url.split('/').nth(4).unwrap(), s.exe, f.len()));
        assert_eq!(part(Os::Windows, "x86_64"), Some(("windows-amd64", "butler.exe", 3)));
        assert_eq!(part(Os::Linux, "x86_64"), Some(("linux-amd64", "butler", 3)));
        assert_eq!(part(Os::Linux, "aarch64"), Some(("linux-arm64", "butler", 3)));
        assert_eq!(part(Os::Macos, "x86_64"), Some(("darwin-amd64", "butler", 3)));
        assert_eq!(part(Os::Macos, "aarch64"), Some(("darwin-arm64", "butler", 3)));
        assert_eq!(part(Os::Linux, "riscv64"), None);
    }

    #[test]
    fn only_a_local_address_is_accepted() {
        let l = |a: &str| format!(r#"{{"secret":"s","tcp":{{"address":"{a}"}},"time":1,"type":"butlerd/listen-notification"}}"#);
        assert_eq!(listening(&l("127.0.0.1:56839")), Some(("127.0.0.1:56839".parse().unwrap(), "s".into())));
        assert_eq!(listening(&l("10.0.0.1:1")), None);
        assert_eq!(listening("Downloads drive context is done"), None);
        assert_eq!(listening(r#"{"level":"info","message":"butlerd: creating new DB","type":"log"}"#), None);
    }
}
