//! Read-only registry access (HKLM / HKCU / HKCR). On non-Windows everything returns "nothing".

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    Lm,
    Cu,
    Cr,
}

/// One entry of `...\CurrentVersion\Uninstall`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uninstall {
    pub key: String,
    pub name: String,
    pub location: Option<String>,
    pub publisher: Option<String>,
    pub uninstall: Option<String>,
    pub size_kb: Option<u64>,
    pub icon: Option<String>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;

    fn open(hive: Hive, path: &str) -> Option<RegKey> {
        let root = match hive {
            Hive::Lm => RegKey::predef(HKEY_LOCAL_MACHINE),
            Hive::Cu => RegKey::predef(HKEY_CURRENT_USER),
            Hive::Cr => RegKey::predef(HKEY_CLASSES_ROOT),
        };
        root.open_subkey_with_flags(path, KEY_READ).ok()
    }

    pub fn string(hive: Hive, path: &str, name: &str) -> Option<String> {
        let v: String = open(hive, path)?.get_value(name).ok()?;
        let v = v.trim_end_matches('\0');
        (!v.is_empty()).then(|| v.to_string())
    }

    pub fn dword(hive: Hive, path: &str, name: &str) -> Option<u32> {
        open(hive, path)?.get_value::<u32, _>(name).ok()
    }

    pub fn subkeys(hive: Hive, path: &str) -> Vec<String> {
        open(hive, path).map(|k| k.enum_keys().filter_map(Result::ok).collect()).unwrap_or_default()
    }

    pub fn value_names(hive: Hive, path: &str) -> Vec<String> {
        open(hive, path).map(|k| k.enum_values().filter_map(Result::ok).map(|(n, _)| n).collect()).unwrap_or_default()
    }

    pub fn uninstall_entries() -> Vec<Uninstall> {
        const PATHS: [(Hive, &str); 3] = [
            (Hive::Lm, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
            (Hive::Lm, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
            (Hive::Cu, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        ];
        let mut out: Vec<Uninstall> = Vec::new();
        for (hive, base) in PATHS {
            for key in subkeys(hive, base) {
                let p = format!(r"{base}\{key}");
                let Some(name) = string(hive, &p, "DisplayName") else { continue };
                if out.iter().any(|u| u.key == key && u.name == name) {
                    continue;
                }
                out.push(Uninstall {
                    key,
                    name,
                    location: string(hive, &p, "InstallLocation"),
                    publisher: string(hive, &p, "Publisher"),
                    uninstall: string(hive, &p, "UninstallString"),
                    size_kb: dword(hive, &p, "EstimatedSize").map(u64::from),
                    icon: string(hive, &p, "DisplayIcon"),
                });
            }
        }
        out
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn string(_: Hive, _: &str, _: &str) -> Option<String> {
        None
    }
    pub fn dword(_: Hive, _: &str, _: &str) -> Option<u32> {
        None
    }
    pub fn subkeys(_: Hive, _: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn value_names(_: Hive, _: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn uninstall_entries() -> Vec<Uninstall> {
        Vec::new()
    }
}

pub use imp::{dword, string, subkeys, uninstall_entries, value_names};

/// Default value of `HKCR\<scheme>\shell\open\command` (protocol handler command line).
pub fn protocol_command(scheme: &str) -> Option<String> {
    string(Hive::Cr, &format!(r"{scheme}\shell\open\command"), "")
}

/// Resolve an installer reference like `[HKEY_LOCAL_MACHINE\SOFTWARE\Respawn\Apex\Install Dir]file.exe`
/// into a path string (value + trailing part). Only HKLM and HKCU references are followed.
pub fn resolve_reference(s: &str) -> Option<String> {
    let s = s.trim();
    let rest = s.strip_prefix('[')?;
    let (inside, tail) = rest.split_once(']')?;
    let (hive_name, path) = inside.split_once('\\')?;
    let hive = match hive_name.to_ascii_uppercase().as_str() {
        "HKEY_LOCAL_MACHINE" | "HKLM" => Hive::Lm,
        "HKEY_CURRENT_USER" | "HKCU" => Hive::Cu,
        _ => return None,
    };
    let (key, value) = path.rsplit_once('\\')?;
    let base = string(hive, key, value).or_else(|| {
        // 32-bit registry view
        let alt = key.replacen(r"SOFTWARE\", r"SOFTWARE\WOW6432Node\", 1);
        string(hive, &alt, value)
    })?;
    Some(format!("{base}{tail}"))
}
