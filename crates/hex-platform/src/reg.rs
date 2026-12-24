//! Read-only registry access (HKLM / HKCU / HKCR). On non-Windows everything returns "nothing".

use std::cell::RefCell;
use std::sync::{Arc, OnceLock};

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

    fn text(key: &RegKey, name: &str) -> Option<String> {
        let v: String = key.get_value(name).ok()?;
        let v = v.trim_end_matches('\0');
        (!v.is_empty()).then(|| v.to_string())
    }

    pub fn string(hive: Hive, path: &str, name: &str) -> Option<String> {
        text(&open(hive, path)?, name)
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
                // opened once: opening costs more than reading, and there are hundreds of these keys
                let Some(k) = open(hive, &format!(r"{base}\{key}")) else { continue };
                let Some(name) = text(&k, "DisplayName") else { continue };
                if out.iter().any(|u| u.key == key && u.name == name) {
                    continue;
                }
                out.push(Uninstall {
                    key,
                    name,
                    location: text(&k, "InstallLocation"),
                    publisher: text(&k, "Publisher"),
                    uninstall: text(&k, "UninstallString"),
                    size_kb: k.get_value::<u32, _>("EstimatedSize").ok().map(u64::from),
                    icon: text(&k, "DisplayIcon"),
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

pub use imp::{dword, string, subkeys, value_names};

/// The uninstall list as one scan sees it: read by whoever asks first, then the same for every thread that shares it.
#[derive(Clone, Default)]
pub struct UninstallList(Arc<OnceLock<Vec<Uninstall>>>);

thread_local! {
    static SHARED: RefCell<Option<UninstallList>> = const { RefCell::new(None) };
}

impl UninstallList {
    /// The list this thread already shares, or a new one.
    pub fn current() -> Self {
        SHARED.with(|s| s.borrow().clone()).unwrap_or_default()
    }

    /// Runs `f` with [`uninstall_entries`] of this thread answered from this list.
    pub fn share<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<UninstallList>);
        impl Drop for Restore {
            fn drop(&mut self) {
                SHARED.with(|s| *s.borrow_mut() = self.0.take());
            }
        }
        let _restore = Restore(SHARED.with(|s| s.borrow_mut().replace(self.clone())));
        f()
    }
}

/// The installed programs Windows lists. Read anew on each call, except inside [`UninstallList::share`].
pub fn uninstall_entries() -> Vec<Uninstall> {
    match SHARED.with(|s| s.borrow().clone()) {
        Some(list) => list.0.get_or_init(imp::uninstall_entries).clone(),
        None => imp::uninstall_entries(),
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_uninstall_list_is_read_once_and_only_inside_the_scan() {
        let made_up = vec![Uninstall { key: "made up".into(), name: "Not on any computer".into(), ..Default::default() }];
        let list = UninstallList::default();
        list.0.set(made_up.clone()).unwrap();
        list.share(|| {
            assert_eq!(uninstall_entries(), made_up);
            let inner = UninstallList::current();
            std::thread::scope(|s| {
                s.spawn(|| inner.share(|| assert_eq!(uninstall_entries(), made_up)));
                s.spawn(|| assert_ne!(uninstall_entries(), made_up, "a thread that does not share reads for itself"));
            });
        });
        assert_ne!(uninstall_entries(), made_up, "the next scan is fresh");
        let _ = std::panic::catch_unwind(|| list.share(|| panic!("a source failed")));
        assert_ne!(uninstall_entries(), made_up, "a panic ends the sharing too");
    }
}
