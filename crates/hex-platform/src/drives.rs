//! Drives as the user knows them: name, kind, total and free space, and which one a folder is on.
//!
//! One physical space is one [`DriveInfo`], however many times it is mounted (btrfs subvolumes, the APFS system and data
//! volumes). The parsers and the path matching are pure and tested on every OS; only the calls behind `cfg` ask the OS.

use crate::platform::Os;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveInfo {
    /// Stable for the session: the first mount point (`C:\`, `/`, `/run/media/deck/SD`).
    pub id: String,
    /// Short name (`C:`, `/`, `SD`).
    pub name: String,
    /// The user's volume label, may be empty.
    pub label: String,
    pub kind: DriveKind,
    /// False: disconnected, empty card reader or a network drive that does not answer. The sizes are 0 then.
    pub ready: bool,
    pub total: u64,
    pub free: u64,
    /// Every place this space is mounted at.
    pub mounts: Vec<PathBuf>,
}

/// A drive that went away while asked (a dead network share, a sleeping USB disk) must not hold the caller.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);

/// Total and free bytes of every path, asked in parallel; `None` for those that fail or do not answer in time.
/// A thread stuck in the OS call is left behind, and its path is not asked again until that call returns. A call that is only
/// under way for somebody else is no reason to call the drive disconnected.
pub(crate) fn spaces(paths: &[PathBuf], ask: fn(&Path) -> Option<(u64, u64)>) -> Vec<Option<(u64, u64)>> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock, PoisonError};
    use std::time::Instant;
    static STUCK: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();
    let pending = || STUCK.get_or_init(Default::default).lock().unwrap_or_else(PoisonError::into_inner);
    let (tx, rx) = mpsc::channel();
    let mut waiting = 0;
    for (i, p) in paths.iter().enumerate() {
        let first = match pending().entry(p.clone()) {
            std::collections::hash_map::Entry::Occupied(e) if e.get().elapsed() >= ANSWER_TIMEOUT => continue,
            std::collections::hash_map::Entry::Occupied(_) => false,
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(Instant::now());
                true
            }
        };
        let (tx, p2) = (tx.clone(), p.clone());
        let started = std::thread::Builder::new().name("hex-drive-space".into()).spawn(move || {
            let r = ask(&p2);
            if first {
                pending().remove(&p2);
            }
            let _ = tx.send((i, r));
        });
        match started {
            Ok(_) => waiting += 1,
            Err(_) if first => drop(pending().remove(p)),
            Err(_) => {}
        }
    }
    let mut out = vec![None; paths.len()];
    let end = Instant::now() + ANSWER_TIMEOUT;
    while waiting > 0 {
        let Ok((i, r)) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break };
        out[i] = r;
        waiting -= 1;
    }
    out
}

/// What is known about the root of a drive: the answer of `ask`, or since when it is being asked.
struct Asked {
    at: std::time::Instant,
    answer: Option<bool>,
}

/// An answer serves everybody for this long: the sources of one scan ask for the same few drives at the same time.
const ANSWER_KEEPS: Duration = Duration::from_secs(5);

/// `ask(root)` within `wait`, on a thread of its own; no answer in time means no. While a call hangs, everybody after it gets that
/// "no" at once, and the late answer counts as soon as it is there.
fn root_answers(root: PathBuf, wait: Duration, ask: fn(&Path) -> bool) -> bool {
    use std::collections::HashMap;
    use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
    use std::time::Instant;
    static ASKED: OnceLock<Mutex<HashMap<PathBuf, Asked>>> = OnceLock::new();
    static ANSWERED: Condvar = Condvar::new();
    let asked = ASKED.get_or_init(Default::default);
    let mut map = asked.lock().unwrap_or_else(PoisonError::into_inner);
    if map.get(&root).is_none_or(|a| a.answer.is_some() && a.at.elapsed() >= ANSWER_KEEPS) {
        map.insert(root.clone(), Asked { at: Instant::now(), answer: None });
        let r = root.clone();
        let started = std::thread::Builder::new().name("hex-drive-ask".into()).spawn(move || {
            let yes = ask(&r);
            let mut map = asked.lock().unwrap_or_else(PoisonError::into_inner);
            map.insert(r, Asked { at: Instant::now(), answer: Some(yes) });
            ANSWERED.notify_all();
        });
        if started.is_err() {
            map.remove(&root);
            drop(map);
            return ask(&root);
        }
    }
    loop {
        let Some(a) = map.get(&root) else { return false };
        if let Some(yes) = a.answer {
            return yes;
        }
        let left = wait.saturating_sub(a.at.elapsed());
        if left.is_zero() {
            return false;
        }
        map = ANSWERED.wait_timeout(map, left).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Is this place on a drive that is not connected, or on a share that does not answer? An ordinary folder of the system disk never is.
/// Bounded in time also for a dead server; ask this before touching a folder that may be on one.
pub fn is_away(p: &Path) -> bool {
    let Some(root) = detached_root(Os::current(), p) else { return false };
    #[cfg(windows)]
    let Some(wait) = win::patience(&root) else {
        return true;
    };
    // the mount point of a sleeping disk is in memory
    #[cfg(not(windows))]
    let wait = Duration::from_secs(5);
    !root_answers(root, wait, connected)
}

/// `p.exists()` that never waits for a drive that is away.
pub fn there(p: &Path) -> bool {
    !is_away(p) && p.exists()
}

#[cfg(windows)]
fn connected(root: &Path) -> bool {
    win::connected(root)
}

/// The folder of a mount in `/etc/fstab` stays, empty, when its disk is not there.
#[cfg(unix)]
fn connected(root: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::metadata(root) else { return false };
    let mounted = root.parent().and_then(|p| std::fs::metadata(p).ok()).is_some_and(|p| p.dev() != m.dev());
    m.is_dir() && (mounted || std::fs::read_dir(root).is_ok_and(|mut d| d.next().is_some()))
}

/// Lower-case on systems whose file names ignore case, `/` separators, no trailing separator: two spellings of one folder are equal.
pub fn path_key(os: Os, p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = match os {
        Os::Windows => s.strip_prefix(r"\\?\").filter(|r| !r.starts_with("UNC\\")).unwrap_or(&s).replace('\\', "/").to_lowercase(),
        Os::Macos => s.to_lowercase(),
        Os::Linux => s.into_owned(),
    };
    let t = s.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else {
        t.to_string()
    }
}

/// Is `inner` (a [`path_key`]) the folder `outer` or below it?
pub fn key_within(inner: &str, outer: &str) -> bool {
    outer == "/" || inner == outer || inner.strip_prefix(outer).is_some_and(|r| r.starts_with('/'))
}

/// May the user make this folder: its nearest folder that exists is theirs to write in? On Linux `/` or `/var` can be drives of their
/// own that belong to root. Windows answers yes: its rights are only known by trying.
pub fn may_make(dir: &Path) -> bool {
    let Some(there) = dir.ancestors().find(|a| a.exists()) else { return false };
    #[cfg(unix)]
    return crate::unix::writable(there);
    #[cfg(not(unix))]
    there.is_dir()
}

/// The drive a path is on: the longest mount point above it.
pub fn drive_for<'a>(os: Os, drives: &'a [DriveInfo], p: &Path) -> Option<&'a DriveInfo> {
    let key = path_key(os, p);
    // every absolute Unix path is under "/", but a Windows path never is
    drives
        .iter()
        .flat_map(|d| d.mounts.iter().map(move |m| (path_key(os, m), d)))
        .filter(|(m, _)| key_within(&key, m) && (os != Os::Windows || m != "/"))
        .max_by_key(|(m, _)| m.len())
        .map(|(_, d)| d)
}

/// Where a folder that is not reachable now would be mounted: `E:\`, `\\server\share`, `/run/media/deck/SD`, `/Volumes/Games`.
/// `None`: an ordinary place of the system disk, so the folder is simply gone.
pub fn detached_root(os: Os, p: &Path) -> Option<PathBuf> {
    let s = p.to_string_lossy();
    if os == Os::Windows {
        let s = s.replace('/', "\\");
        let s = s.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).unwrap_or(s);
        if let Some(rest) = s.strip_prefix(r"\\").filter(|r| !r.starts_with('?') && !r.starts_with('.')) {
            let parts: Vec<&str> = rest.split('\\').filter(|c| !c.is_empty()).take(2).collect();
            return (parts.len() == 2).then(|| PathBuf::from(format!(r"\\{}\{}", parts[0], parts[1])));
        }
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let b = s.as_bytes();
        return (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':').then(|| PathBuf::from(format!("{}:\\", s[..1].to_ascii_uppercase())));
    }
    // (folder where disks appear, how many names below it make one disk)
    const PLACES: [(&str, usize); 4] = [("/run/media/", 2), ("/media/", 2), ("/mnt/", 1), ("/Volumes/", 1)];
    PLACES.iter().find_map(|(place, depth)| {
        let parts: Vec<&str> = s.strip_prefix(place)?.split('/').filter(|c| !c.is_empty()).collect();
        // `/run/media/mmcblk0p1` (older SteamOS) has no user name in between
        let n = if parts.first().is_some_and(|f| f.starts_with("mmcblk") || f.starts_with("sd")) { 1 } else { *depth };
        (parts.len() >= n).then(|| PathBuf::from(format!("{place}{}", parts[..n].join("/"))))
    })
}

/// The root of a drive this PC does not have now. For tests.
#[doc(hidden)]
pub fn unused_root() -> Option<PathBuf> {
    match Os::current() {
        Os::Windows => (b'G'..=b'Z').rev().map(|c| PathBuf::from(format!("{}:\\", c as char))).find(|r| is_away(r)),
        Os::Macos => Some("/Volumes/hex-test-no-such-disk".into()),
        Os::Linux => Some("/media/hex-test/no-such-disk".into()),
    }
}

/// Short name of a mount point.
pub fn short_name(os: Os, mount: &Path) -> String {
    let s = mount.to_string_lossy();
    if os == Os::Windows {
        return s.trim_end_matches('\\').to_string();
    }
    mount.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| s.into_owned())
}

/// One line of `/proc/self/mountinfo` that can hold games.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub point: PathBuf,
    pub fs: String,
    pub source: String,
    pub network: bool,
}

/// `\040` style escapes of mountinfo.
pub(crate) fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let oct = b.get(i + 1..i + 4).filter(|o| b[i] == b'\\' && o.iter().all(|c| (b'0'..=b'7').contains(c)));
        if let Some(o) = oct {
            out.push(o.iter().fold(0u32, |n, c| n * 8 + u32::from(c - b'0')) as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A name in `/dev/disk/by-label`: udev writes every ASCII character that is not a letter, a digit or one of `#+-.:=@_` as `\x28`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn udev_text(s: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut b = s.as_bytes();
    while let Some((&c, rest)) = b.split_first() {
        let code = rest.strip_prefix(b"x").and_then(|h| h.get(..2)).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        let (byte, after) = match code.filter(|_| c == b'\\') {
            Some(code) => (code, &rest[3..]),
            None => (c, rest),
        };
        out.push(byte);
        b = after;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Real disks and network shares; memory, container, boot and snap mounts are left out.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    const DISK: [&str; 15] = ["ext4", "ext3", "ext2", "btrfs", "xfs", "f2fs", "zfs", "bcachefs", "jfs", "ntfs", "ntfs3", "fuseblk", "exfat", "vfat", "hfsplus"];
    const NET: [&str; 9] = ["nfs", "nfs4", "cifs", "smb3", "smbfs", "fuse.sshfs", "fuse.rclone", "fuse.davfs2", "9p"];
    const SKIP: [&str; 6] = ["/boot", "/efi", "/snap", "/var/lib/docker", "/var/lib/containers", "/var/snap"];
    text.lines()
        .filter_map(|l| {
            let (left, right) = l.split_once(" - ")?;
            let point = unescape(left.split(' ').nth(4)?);
            // the system of SteamOS and other image-based distributions, disc images: nothing can be installed there
            let read_only = left.split(' ').nth(5)?.split(',').any(|o| o == "ro");
            let mut r = right.split(' ');
            let (fs, source) = (r.next()?.to_string(), unescape(r.next()?));
            let network = NET.contains(&fs.as_str());
            let keep = !read_only && (network || DISK.contains(&fs.as_str())) && !SKIP.iter().any(|s| key_within(&point, s));
            keep.then_some(Mount { point: point.into(), fs, source, network })
        })
        .collect()
}

/// Which places are mounted, as one number. Mounts nobody installs games on (an AppImage that starts) do not count.
pub fn mounts_key(mountinfo: &str) -> u64 {
    let mut at: Vec<PathBuf> = parse_mountinfo(mountinfo).into_iter().map(|m| m.point).collect();
    at.sort();
    key_of(&at)
}

fn key_of(what: &impl std::hash::Hash) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    what.hash(&mut h);
    // 0 means "cannot tell"
    h.finish().max(1)
}

/// Mounts of one space together: the same device (btrfs subvolumes, bind mounts), the same ZFS pool. The shortest mount point is first.
pub fn group_mounts(mounts: Vec<Mount>) -> Vec<Vec<Mount>> {
    let key = |m: &Mount| if m.fs == "zfs" { m.source.split('/').next().unwrap_or_default().to_string() } else { m.source.clone() };
    let mut out: Vec<Vec<Mount>> = Vec::new();
    for m in mounts {
        match out.iter_mut().find(|g| key(&g[0]) == key(&m)) {
            Some(g) => g.push(m),
            None => out.push(vec![m]),
        }
    }
    for g in &mut out {
        g.sort_by_key(|m| m.point.as_os_str().len());
        g.dedup_by(|a, b| a.point == b.point);
    }
    out.sort_by(|a, b| a[0].point.cmp(&b[0].point));
    out
}

#[cfg(target_os = "linux")]
pub(crate) mod linux {
    use super::*;

    /// The kernel's "removable" flag is set for card readers and sticks, not for USB disks: those are known by where the desktop mounts them.
    fn removable(m: &Mount) -> bool {
        let p = m.point.to_string_lossy();
        if p.starts_with("/run/media/") || p.starts_with("/media/") {
            return true;
        }
        let Some(dev) = Path::new(&m.source).file_name() else { return false };
        // /sys/class/block/sdb1 is a link into .../block/sdb/sdb1; the flag belongs to the whole disk
        let Ok(dir) = std::fs::canonicalize(Path::new("/sys/class/block").join(dev)) else { return false };
        let flag = |d: &Path| std::fs::read_to_string(d.join("removable")).is_ok_and(|v| v.trim() == "1");
        flag(&dir) || dir.parent().is_some_and(flag)
    }

    fn label(source: &str) -> String {
        let Ok(dev) = std::fs::canonicalize(source) else { return String::new() };
        std::fs::read_dir("/dev/disk/by-label")
            .into_iter()
            .flatten()
            .flatten()
            .find(|e| std::fs::canonicalize(e.path()).is_ok_and(|p| p == dev))
            .map(|e| udev_text(&e.file_name().to_string_lossy()))
            .unwrap_or_default()
    }

    pub fn list() -> crate::Result<Vec<DriveInfo>> {
        let groups = group_mounts(parse_mountinfo(&std::fs::read_to_string("/proc/self/mountinfo")?));
        let roots: Vec<PathBuf> = groups.iter().map(|g| g[0].point.clone()).collect();
        let space = spaces(&roots, |p| crate::unix::space(p).ok());
        // small partitions beside the real ones (/var of SteamOS, 256 MB) are no place for games
        let tiny = |g: &[Mount], s: &Option<(u64, u64)>| {
            g[0].point != Path::new("/") && !g[0].network && !removable(&g[0]) && s.is_some_and(|(total, _)| total < 2 << 30)
        };
        Ok(groups
            .into_iter()
            .zip(space)
            .filter(|(g, s)| !tiny(g, s))
            .map(|(g, s)| {
                let first = &g[0];
                DriveInfo {
                    id: first.point.to_string_lossy().into_owned(),
                    name: short_name(Os::Linux, &first.point),
                    label: if first.network { String::new() } else { label(&first.source) },
                    kind: if first.network {
                        DriveKind::Network
                    } else if removable(first) {
                        DriveKind::Removable
                    } else {
                        DriveKind::Fixed
                    },
                    ready: s.is_some(),
                    total: s.map_or(0, |s| s.0),
                    free: s.map_or(0, |s| s.1),
                    mounts: g.into_iter().map(|m| m.point).collect(),
                }
            })
            .collect())
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod macos {
    #![allow(unsafe_code, reason = "getfsstat")]
    use super::*;

    fn text(c: &[libc::c_char]) -> String {
        let b: Vec<u8> = c.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        String::from_utf8_lossy(&b).into_owned()
    }

    fn mounted() -> Vec<libc::statfs> {
        // SAFETY: a null buffer asks only for the number of mounted file systems.
        let n = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        if n <= 0 {
            return Vec::new();
        }
        let cap = n as usize + 4;
        let mut v: Vec<libc::statfs> = Vec::with_capacity(cap);
        // SAFETY: the buffer holds `cap` entries and its size in bytes is passed; the call fills the returned number of them.
        unsafe {
            let got = libc::getfsstat(v.as_mut_ptr(), (cap * std::mem::size_of::<libc::statfs>()) as libc::c_int, libc::MNT_NOWAIT);
            v.set_len(got.max(0) as usize);
        }
        v
    }

    /// `/` and `/System/Volumes/Data` are one disk to the user; so are all volumes of an APFS container (`/dev/disk3s1s1` -> `disk3`).
    fn space_key(fs: &str, source: &str) -> String {
        let dev = source.strip_prefix("/dev/").unwrap_or(source);
        match dev.strip_prefix("disk").filter(|_| fs == "apfs") {
            Some(rest) => format!("disk{}", rest.chars().take_while(char::is_ascii_digit).collect::<String>()),
            None => source.to_string(),
        }
    }

    /// See `SystemInfo::drives_key`.
    pub fn key() -> u64 {
        let mut at: Vec<String> = mounted().iter().map(|m| text(&m.f_mntonname)).filter(|p| p.starts_with("/Volumes/")).collect();
        at.sort();
        key_of(&at)
    }

    pub fn list() -> crate::Result<Vec<DriveInfo>> {
        // the system volume's name is the link in /Volumes that points to "/"
        let system = std::fs::read_dir("/Volumes").into_iter().flatten().flatten().find(|e| std::fs::read_link(e.path()).is_ok_and(|t| t == Path::new("/")));
        let mut out: Vec<(String, DriveInfo)> = Vec::new();
        for m in mounted() {
            let (point, fs, source) = (text(&m.f_mntonname), text(&m.f_fstypename), text(&m.f_mntfromname));
            let main = point == "/" || point == "/System/Volumes/Data";
            // disk images are read-only volumes: nothing is installed there
            if !(main || point.starts_with("/Volumes/") && m.f_flags & libc::MNT_RDONLY as u32 == 0) {
                continue;
            }
            let key = space_key(&fs, &source);
            if let Some((_, d)) = out.iter_mut().find(|(k, _)| *k == key) {
                d.mounts.push(point.into());
                continue;
            }
            let network = m.f_flags & libc::MNT_LOCAL as u32 == 0;
            out.push((
                key,
                DriveInfo {
                    name: short_name(Os::Macos, Path::new(&point)),
                    label: if point == "/" { system.as_ref().map(|e| e.file_name().to_string_lossy().into_owned()).unwrap_or_default() } else { String::new() },
                    id: point.clone(),
                    kind: if network {
                        DriveKind::Network
                    } else if main {
                        DriveKind::Fixed
                    } else {
                        DriveKind::Removable
                    },
                    ready: false,
                    total: 0,
                    free: 0,
                    mounts: vec![point.into()],
                },
            ));
        }
        let mut out: Vec<DriveInfo> = out.into_iter().map(|(_, d)| d).collect();
        let roots: Vec<PathBuf> = out.iter().map(|d| d.mounts[0].clone()).collect();
        for (d, s) in out.iter_mut().zip(spaces(&roots, |p| crate::unix::space(p).ok())) {
            if let Some((total, free)) = s {
                (d.ready, d.total, d.free) = (true, total, free);
            }
        }
        Ok(out)
    }
}

#[cfg(windows)]
pub(crate) mod win {
    #![allow(unsafe_code, reason = "Win32 volume queries")]
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    /// How long the root of a drive or share may take to answer; `None`: there is no such drive now. A disk may have to spin up.
    pub fn patience(root: &Path) -> Option<Duration> {
        let w = wide(root);
        if root.to_string_lossy().starts_with(r"\\") {
            return Some(ANSWER_TIMEOUT);
        }
        // SAFETY: `w` is NUL-terminated. The answer comes from the drive table, the drive itself is not asked.
        match unsafe { GetDriveTypeW(w.as_ptr()) } {
            1 => None,
            4 => Some(ANSWER_TIMEOUT),
            _ => Some(Duration::from_secs(12)),
        }
    }

    pub fn connected(root: &Path) -> bool {
        // SAFETY: no memory; per thread, and it keeps an empty card reader from opening the "insert a disk" box.
        unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut()) };
        root.is_dir()
    }

    fn space(p: &Path) -> Option<(u64, u64)> {
        let w = wide(p);
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: `w` is NUL-terminated and the out-pointers are valid; the error mode is per thread and keeps an empty card
        // reader from opening the "insert a disk" box.
        unsafe {
            SetThreadErrorMode(SEM_FAILCRITICALERRORS, std::ptr::null_mut());
            (GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) != 0 && total > 0).then_some((total, free))
        }
    }

    fn label(p: &Path) -> String {
        let w = wide(p);
        let mut buf = [0u16; 261];
        let null = std::ptr::null_mut();
        // SAFETY: `w` is NUL-terminated, the buffer's length is passed, the other out-parameters are optional.
        let ok = unsafe { GetVolumeInformationW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, null, null.cast(), null.cast(), null.cast(), 0) };
        let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
        if ok != 0 {
            String::from_utf16_lossy(&buf[..n])
        } else {
            String::new()
        }
    }

    /// `subst X: D:\Games` makes a second letter for the same disk: not a drive of its own.
    fn is_subst(root: &Path) -> bool {
        std::fs::canonicalize(root).is_ok_and(|c| {
            let s = c.to_string_lossy().into_owned();
            s.strip_prefix(r"\\?\").is_some_and(|r| r.as_bytes().get(1) == Some(&b':') && path_key(Os::Windows, Path::new(r)) != path_key(Os::Windows, root))
        })
    }

    /// See `SystemInfo::drives_key`.
    pub fn key() -> u64 {
        // SAFETY: no arguments, no memory.
        key_of(&unsafe { GetLogicalDrives() })
    }

    pub fn list() -> crate::Result<Vec<DriveInfo>> {
        // SAFETY: no arguments, no memory.
        let mask = unsafe { GetLogicalDrives() };
        if mask == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let found: Vec<(PathBuf, DriveKind)> = (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .filter_map(|i| {
                let root = PathBuf::from(format!("{}:\\", (b'A' + i) as char));
                let w = wide(&root);
                // SAFETY: `w` is NUL-terminated. The answer comes from the drive table, the drive itself is not asked.
                let kind = match unsafe { GetDriveTypeW(w.as_ptr()) } {
                    2 => DriveKind::Removable,
                    3 | 6 => DriveKind::Fixed,
                    4 => DriveKind::Network,
                    _ => return None, // unknown, no root, optical
                };
                Some((root, kind))
            })
            .collect();
        let roots: Vec<PathBuf> = found.iter().map(|f| f.0.clone()).collect();
        let space = spaces(&roots, space);
        Ok(found
            .into_iter()
            .zip(space)
            .filter(|((root, kind), s)| !(*kind == DriveKind::Fixed && s.is_some() && is_subst(root)))
            .map(|((root, kind), s)| DriveInfo {
                id: root.to_string_lossy().into_owned(),
                name: short_name(Os::Windows, &root),
                // a network drive's label would be one more question to a server that may be gone
                label: if s.is_some() && kind != DriveKind::Network { label(&root) } else { String::new() },
                kind,
                ready: s.is_some(),
                total: s.map_or(0, |s| s.0),
                free: s.map_or(0, |s| s.1),
                mounts: vec![root],
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_as_udev_writes_them() {
        assert_eq!(udev_text(r"Games\x20\x28SSD\x29\x20\x26\x20Co"), "Games (SSD) & Co");
        assert_eq!(udev_text(r"Игры\x20\x5cx20"), r"Игры \x20");
        assert_eq!(udev_text(r"a\x2"), r"a\x2");
        assert_eq!(udev_text(r"a\xя1"), r"a\xя1");
    }

    fn drive(id: &str, mounts: &[&str]) -> DriveInfo {
        DriveInfo {
            id: id.into(),
            name: id.into(),
            label: String::new(),
            kind: DriveKind::Fixed,
            ready: true,
            total: 10,
            free: 5,
            mounts: mounts.iter().map(PathBuf::from).collect(),
        }
    }

    #[test]
    fn a_new_folder_needs_a_parent_that_may_be_written() {
        assert!(may_make(&std::env::temp_dir().join("hex-new").join("Games")));
        // root may write anywhere
        if cfg!(target_os = "linux") && !may_make(Path::new("/root/x")) {
            assert!(!may_make(Path::new("/usr/Games/itch.io")));
        }
    }

    #[test]
    fn a_folder_belongs_to_the_longest_mount() {
        let win = [drive("C:\\", &["C:\\"]), drive("D:\\", &["D:\\"])];
        let on = |p: &str| drive_for(Os::Windows, &win, Path::new(p)).map(|d| d.id.clone());
        assert_eq!(on(r"d:/Games\X").as_deref(), Some("D:\\"));
        assert_eq!(on(r"\\?\C:\Games").as_deref(), Some("C:\\"));
        assert_eq!(on(r"E:\Games"), None);
        assert_eq!(on(r"\\srv\share\x"), None);
        let nix = [drive("/", &["/", "/home"]), drive("/mnt/ssd", &["/mnt/ssd"])];
        let on = |p: &str| drive_for(Os::Linux, &nix, Path::new(p)).map(|d| d.id.clone());
        assert_eq!(on("/mnt/ssd/Steam").as_deref(), Some("/mnt/ssd"));
        assert_eq!(on("/mnt/ssd2/Steam").as_deref(), Some("/"));
        assert_eq!(on("/home/u/x").as_deref(), Some("/"));
    }

    #[test]
    fn two_askers_at_once_both_get_an_answer() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        // no answer before both have asked
        fn slow(_: &Path) -> Option<(u64, u64)> {
            ASKED.fetch_add(1, Ordering::SeqCst);
            while ASKED.load(Ordering::SeqCst) < 2 {
                std::thread::sleep(Duration::from_millis(1));
            }
            Some((10, 5))
        }
        let ask = || spaces(&["/hex-test-two-askers".into()], slow);
        let other = std::thread::spawn(ask);
        assert_eq!((ask(), other.join().unwrap()), (vec![Some((10, 5))], vec![Some((10, 5))]));
    }

    #[test]
    fn a_dead_share_holds_a_scan_once_and_only_for_a_moment() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        static BACK: AtomicBool = AtomicBool::new(false);
        fn dead(_: &Path) -> bool {
            CALLS.fetch_add(1, Ordering::SeqCst);
            while !BACK.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            true
        }
        let ask = || root_answers("/hex-test-dead-share".into(), Duration::from_millis(300), dead);
        let start = std::time::Instant::now();
        let all: Vec<bool> = std::thread::scope(|s| (0..8).map(|_| s.spawn(ask)).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        assert!(!all.contains(&true));
        assert!(!(0..1000).any(|_| ask()), "known to hang: no further wait");
        // a thousand waits would take five minutes
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", start.elapsed());
        assert_eq!(CALLS.load(Ordering::SeqCst), 1, "one thread for one dead share");
        BACK.store(true, Ordering::SeqCst);
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while !ask() {
            assert!(std::time::Instant::now() < end, "the late answer counts");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn only_a_missing_drive_is_away() {
        let here = std::env::temp_dir();
        assert!(!is_away(&here) && there(&here));
        let gone = here.join("hex-no-such-folder");
        assert!(!is_away(&gone) && !there(&gone), "its drive is there: the folder is gone");
        if let Some(root) = unused_root() {
            assert!(is_away(&root.join("Games")) && !there(&root));
        }
    }

    #[test]
    fn unreachable_folders_name_their_disk() {
        let r = |os, p: &str| detached_root(os, Path::new(p)).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(r(Os::Windows, r"e:\Steam\x").as_deref(), Some("E:\\"));
        assert_eq!(r(Os::Windows, r"\\nas\games\x\y").as_deref(), Some(r"\\nas\games"));
        assert_eq!(r(Os::Linux, "/run/media/deck/SD/steamapps").as_deref(), Some("/run/media/deck/SD"));
        assert_eq!(r(Os::Linux, "/run/media/mmcblk0p1/steamapps").as_deref(), Some("/run/media/mmcblk0p1"));
        assert_eq!(r(Os::Macos, "/Volumes/Games/x").as_deref(), Some("/Volumes/Games"));
        assert_eq!(r(Os::Linux, "/home/u/x"), None);
    }

    #[test]
    fn mountinfo_keeps_disks_and_joins_subvolumes() {
        let t = "22 1 0:20 / /proc rw - proc proc rw\n\
                 29 1 0:26 /@ / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw,subvol=/@\n\
                 30 29 0:26 /@home /home rw shared:2 - btrfs /dev/nvme0n1p2 rw,subvol=/@home\n\
                 31 29 259:1 / /boot/efi rw - vfat /dev/nvme0n1p1 rw\n\
                 32 29 8:17 / /run/media/deck/My\\040Card rw - ext4 /dev/sdb1 rw\n\
                 33 29 0:50 / /mnt/nas rw - nfs4 nas:/games rw\n\
                 34 29 7:1 / /snap/core/1 ro - squashfs /dev/loop1 ro\n\
                 35 29 259:9 / /mnt/image ro,relatime - ext4 /dev/loop3 ro\n";
        let g = group_mounts(parse_mountinfo(t));
        let points: Vec<Vec<String>> = g.iter().map(|g| g.iter().map(|m| m.point.to_string_lossy().into_owned()).collect()).collect();
        assert_eq!(points, vec![vec!["/", "/home"], vec!["/mnt/nas"], vec!["/run/media/deck/My Card"]]);
        assert!(g[1][0].network && !g[0][0].network);
        let without = |s: &str| t.lines().filter(|l| !l.contains(s)).collect::<Vec<_>>().join("\n");
        assert_eq!(mounts_key(t), mounts_key(&without("/snap/")), "no place for games");
        assert_ne!(mounts_key(t), mounts_key(&without("Card")), "the card was taken out");
    }

    #[test]
    fn this_computer_has_a_drive_with_room() {
        let p = crate::Platform::native();
        let drives = p.system().drives().unwrap();
        let d = drive_for(Os::current(), &drives, &std::fs::canonicalize(std::env::temp_dir()).unwrap()).expect("the temp folder's drive");
        assert!(d.ready && d.total >= d.free && d.total > 0, "{d:?}");
    }
}
