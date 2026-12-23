//! Moonlight on Windows: Program Files or the uninstall list, and its settings in the registry of the user.

use crate::error::Result;
use crate::moonlight::{self, hosts_from, put, qt_text, wanted, Client, RemoteHost, Settings, StreamClient, Value};
use std::path::PathBuf;
use winreg::enums::*;
use winreg::RegKey;

pub struct WinMoonlight;

const EXE: &str = "Moonlight.exe";
const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> =
        ["ProgramFiles", "ProgramW6432"].iter().filter_map(std::env::var_os).map(|p| PathBuf::from(p).join("Moonlight Game Streaming")).collect();
    for (root, view) in [(HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY), (HKEY_CURRENT_USER, KEY_WOW64_64KEY)] {
        let Ok(un) = RegKey::predef(root).open_subkey_with_flags(UNINSTALL, KEY_READ | view) else { continue };
        for k in un.enum_keys().flatten() {
            let Ok(sub) = un.open_subkey_with_flags(&k, KEY_READ) else { continue };
            let name: String = sub.get_value("DisplayName").unwrap_or_default();
            if name.starts_with("Moonlight Game Streaming") {
                let dir: String = sub.get_value("InstallLocation").unwrap_or_default();
                v.push(PathBuf::from(dir.trim().trim_matches('"')));
            }
        }
    }
    v
}

fn value(v: &winreg::RegValue) -> Option<Value> {
    use winreg::types::FromRegValue;
    match v.vtype {
        REG_SZ => String::from_reg_value(v).ok().and_then(|s| qt_text(&s)),
        REG_DWORD => u32::from_reg_value(v).ok().map(|n| Value::Num(i64::from(n))),
        // Qt keeps a text with a zero in it (bytes of a network address) as its raw UTF-16
        REG_BINARY => {
            let u: Vec<u16> = v.bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
            qt_text(&String::from_utf16_lossy(&u))
        }
        _ => None,
    }
}

fn collect(key: &RegKey, path: &str, depth: u8, out: &mut Settings) {
    for (name, v) in key.enum_values().flatten() {
        let p = format!("{path}/{name}");
        if wanted(&p) {
            if let Some(v) = value(&v) {
                put(out, p, v);
            }
        }
    }
    if depth > 0 {
        for k in key.enum_keys().flatten().take(1000) {
            if let Ok(sub) = key.open_subkey_with_flags(&k, KEY_READ) {
                collect(&sub, &format!("{path}/{k}"), depth - 1, out);
            }
        }
    }
}

fn settings(root: &RegKey) -> Settings {
    let mut out = Settings::new();
    for list in ["hosts", "hostsbackup"] {
        if let Ok(k) = root.open_subkey_with_flags(list, KEY_READ) {
            collect(&k, list, 3, &mut out); // <n>\apps\<m>
        }
    }
    out
}

impl StreamClient for WinMoonlight {
    fn find(&self) -> Result<Option<Client>> {
        let dir = folders().into_iter().find(|d| d.is_absolute() && d.join(EXE).is_file());
        Ok(dir.map(|d| Client { exe: d.join(EXE), image_dir: d, image_name: EXE.into() }))
    }

    fn hosts(&self) -> Result<Vec<RemoteHost>> {
        let key = format!(r"Software\{}\{}", moonlight::ORG, moonlight::APP);
        Ok(RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(key, KEY_READ).map(|k| hosts_from(&settings(&k))).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_qt_writes() {
        // a private hive in a file, so the registry of the user stays out of it
        let file = std::env::temp_dir().join(format!("hex-test-moonlight-{}.dat", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let root = RegKey::load_app_key(&file, false).unwrap();
        root.set_value("key", &"@ByteArray(SECRET)").unwrap();
        let (h, _) = root.create_subkey(r"hosts\1").unwrap();
        h.set_value("hostname", &"GAMING-PC").unwrap();
        h.set_value("uuid", &"0A1B2C3D-1111-2222-3333-444455556666").unwrap();
        h.set_value("localaddress", &"192.168.1.20").unwrap();
        h.set_value("localport", &47989u32).unwrap();
        h.set_value("srvcert", &"@ByteArray(-----BEGIN)").unwrap();
        let raw: Vec<u8> = "@ByteArray(\u{2}\u{0}\u{41}\u{ff}\u{1}\u{9})".encode_utf16().flat_map(u16::to_le_bytes).collect();
        h.set_raw_value("mac", &winreg::RegValue { bytes: raw.into(), vtype: REG_BINARY }).unwrap();
        let (a, _) = root.create_subkey(r"hosts\1\apps\1").unwrap();
        a.set_value("name", &"Hex Launcher").unwrap();
        let s = settings(&root);
        drop((a, h, root));
        for ext in ["dat", "dat.LOG1", "dat.LOG2"] {
            let _ = std::fs::remove_file(file.with_extension(ext));
        }
        assert!(!format!("{s:?}").contains("SECRET"));
        let h = hosts_from(&s);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].mac, Some([2, 0, 0x41, 0xff, 1, 9]));
        assert_eq!((h[0].apps[0].as_str(), h[0].paired), ("Hex Launcher", true));
    }
}
