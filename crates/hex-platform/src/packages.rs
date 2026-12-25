//! Windows app packages (MSIX / Appx / Xbox app games) of the signed-in user, read without administrator rights.
//!
//! The list comes from the per-user package registry, which any program may read even though `WindowsApps` itself cannot be
//! listed. Nothing here runs or changes a package. Off Windows every call answers "nothing".

use hex_core::LaunchCmd;
use std::path::PathBuf;

/// One `Application` of a package, as Windows registered it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageApp {
    /// `App`, `Game`, `Microsoft.Xbox.App`: the part after `!` in an app user model id.
    pub id: String,
    /// Display name, often still an `@{...ms-resource:...}` reference.
    pub name: Option<String>,
    /// Protocol names it handles (lowercase).
    pub protocols: Vec<String>,
}

/// One package registered for this user.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppPackage {
    /// `Name_1.2.3.0_x64__8wekyb3d8bbwe`
    pub full_name: String,
    pub root: Option<PathBuf>,
    /// Display name, often still `ms-resource:...`.
    pub name: Option<String>,
    pub apps: Vec<PackageApp>,
}

/// The parts of a package full name: name, version, architecture, resource id, publisher id.
pub fn split_full_name(full: &str) -> Option<(&str, &str, &str, &str, &str)> {
    let mut p = full.split('_');
    let out = (p.next()?, p.next()?, p.next()?, p.next()?, p.next()?);
    (p.next().is_none() && !out.0.is_empty() && !out.4.is_empty()).then_some(out)
}

impl AppPackage {
    /// Package identity name (`Microsoft.WindowsCalculator`).
    pub fn identity(&self) -> &str {
        split_full_name(&self.full_name).map_or("", |p| p.0)
    }
    /// Package family name (`Microsoft.WindowsCalculator_8wekyb3d8bbwe`): the same for every version.
    pub fn family(&self) -> Option<String> {
        split_full_name(&self.full_name).map(|p| format!("{}_{}", p.0, p.4))
    }
    /// A language / scale part of another package.
    pub fn is_resource(&self) -> bool {
        split_full_name(&self.full_name).is_none_or(|p| p.3.starts_with("split."))
    }
}

/// `Name_publisherid` with nothing that could change the meaning of a shell command.
pub fn valid_family(family: &str) -> bool {
    let ok = |s: &str, extra: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
    family.len() <= 64 && family.split_once('_').is_some_and(|(n, p)| ok(n, ".-") && ok(p, ""))
}

/// Forms of an `ms-resource:` text to ask Windows for, most likely first. An `@{...}` reference is already complete.
pub fn resource_refs(full_name: &str, identity: &str, text: &str) -> Vec<String> {
    let t = text.trim();
    if t.starts_with("@{") {
        return vec![t.to_string()];
    }
    let Some(key) = t.strip_prefix("ms-resource:") else { return Vec::new() };
    let wrap = |path: String| format!("@{{{full_name}?ms-resource://{path}}}");
    if let Some(abs) = key.strip_prefix("//") {
        // `ms-resource:///Resources/X` leaves the package out
        return vec![wrap(abs.strip_prefix('/').map_or_else(|| abs.to_string(), |r| format!("{identity}/{r}")))];
    }
    if let Some(rooted) = key.strip_prefix('/') {
        return vec![wrap(format!("{identity}/{rooted}"))];
    }
    let plain = wrap(format!("{identity}/Resources/{key}"));
    if key.contains('/') {
        vec![wrap(format!("{identity}/{key}")), plain]
    } else {
        vec![plain]
    }
}

/// A display text with `ms-resource:` / `@{...}` looked up; `None` when Windows does not know it.
pub fn resolve_text(full_name: &str, identity: &str, text: &str) -> Option<String> {
    let t = text.trim();
    let refs = resource_refs(full_name, identity, t);
    if refs.is_empty() {
        return (!t.is_empty()).then(|| t.to_string());
    }
    refs.iter().filter_map(|r| imp::indirect_string(r)).map(|s| s.trim().to_string()).find(|s| !s.is_empty() && !s.contains("ms-resource:"))
}

/// Opens a shell target (`shell:AppsFolder\<family>!<app>`, `ms-settings:...`) through Explorer, as the Start menu does. The app
/// is started by Windows, not as a child of this program.
pub fn shell_cmd(target: impl Into<String>) -> LaunchCmd {
    LaunchCmd::exe(imp::explorer(), vec![target.into()])
}

/// Every package registered for this user, resource parts included.
pub fn installed() -> Vec<AppPackage> {
    imp::installed()
}

/// One package of that list by its full name, without reading the others.
pub fn one(full_name: &str) -> Option<AppPackage> {
    split_full_name(full_name)?;
    imp::one(full_name)
}

/// Full names of a family that are installed for this user right now (the registry list can keep an old version for a while).
pub fn registered(family: &str) -> Vec<String> {
    imp::registered(family)
}

/// Changes whenever a package of this user comes, goes or gets another version; the names alone are read. 0: cannot tell.
pub fn key() -> u64 {
    key_of(imp::names())
}

fn key_of(mut names: Vec<String>) -> u64 {
    use std::hash::{Hash, Hasher};
    if names.is_empty() {
        return 0;
    }
    names.sort_unstable();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    names.hash(&mut h);
    h.finish().max(1)
}

/// Roots of the fixed drives (`C:\`). Empty off Windows.
pub fn fixed_drives() -> Vec<PathBuf> {
    imp::fixed_drives()
}

#[cfg(windows)]
#[allow(unsafe_code, reason = "Win32 package, resource string and drive calls")]
mod imp {
    use super::{AppPackage, PackageApp};
    use std::path::PathBuf;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
    use windows_sys::Win32::UI::Shell::SHLoadIndirectString;
    use winreg::{enums::*, RegKey};

    const PACKAGES: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    const DRIVE_FIXED: u32 = 3;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn text(k: &RegKey, name: &str) -> Option<String> {
        k.get_value::<String, _>(name).ok().map(|s| s.trim_end_matches('\0').to_string()).filter(|s| !s.is_empty())
    }

    fn list() -> Option<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(PACKAGES, KEY_READ).ok()
    }

    pub fn installed() -> Vec<AppPackage> {
        let Some(base) = list() else { return Vec::new() };
        base.enum_keys().flatten().filter_map(|full_name| read(&base, full_name)).collect()
    }

    pub fn names() -> Vec<String> {
        list().map(|base| base.enum_keys().flatten().collect()).unwrap_or_default()
    }

    pub fn one(full_name: &str) -> Option<AppPackage> {
        read(&list()?, full_name.to_string())
    }

    fn read(base: &RegKey, full_name: String) -> Option<AppPackage> {
        let k = base.open_subkey_with_flags(&full_name, KEY_READ).ok()?;
        let apps = k
            .enum_keys()
            .flatten()
            .map(|id| {
                let caps = k.open_subkey_with_flags(format!(r"{id}\Capabilities"), KEY_READ).ok();
                let urls = caps.as_ref().and_then(|c| c.open_subkey_with_flags("URLAssociations", KEY_READ).ok());
                PackageApp {
                    name: caps.as_ref().and_then(|c| text(c, "ApplicationName")),
                    protocols: urls.map(|u| u.enum_values().flatten().map(|(n, _)| n.to_ascii_lowercase()).collect()).unwrap_or_default(),
                    id,
                }
            })
            .collect();
        Some(AppPackage { root: text(&k, "PackageRootFolder").map(PathBuf::from), name: text(&k, "DisplayName"), apps, full_name })
    }

    pub fn registered(family: &str) -> Vec<String> {
        let fam = wide(family);
        let (mut count, mut len) = (0u32, 0u32);
        // SAFETY: a NUL-terminated name and two counters; null buffers ask for the needed sizes.
        unsafe { GetPackagesByPackageFamily(fam.as_ptr(), &mut count, std::ptr::null_mut(), &mut len, std::ptr::null_mut()) };
        if count == 0 || len == 0 {
            return Vec::new();
        }
        let mut names = vec![std::ptr::null_mut::<u16>(); count as usize];
        let mut buf = vec![0u16; len as usize];
        // SAFETY: both buffers have the sizes the first call asked for, and the counters say so.
        let rc = unsafe { GetPackagesByPackageFamily(fam.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, buf.as_mut_ptr()) };
        if rc != 0 {
            return Vec::new();
        }
        // the names lie one after another in `buf`, each NUL-terminated
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }

    pub fn indirect_string(reference: &str) -> Option<String> {
        let src = wide(reference);
        let mut out = [0u16; 512];
        // SAFETY: a NUL-terminated source, and an output buffer with its length.
        let hr = unsafe { SHLoadIndirectString(src.as_ptr(), out.as_mut_ptr(), out.len() as u32, std::ptr::null()) };
        let end = out.iter().position(|c| *c == 0)?;
        (hr >= 0).then(|| String::from_utf16_lossy(&out[..end]))
    }

    pub fn explorer() -> String {
        crate::windows::sysdir::explorer().to_string_lossy().into_owned()
    }

    pub fn fixed_drives() -> Vec<PathBuf> {
        // SAFETY: no arguments.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| format!("{}:\\", (b'A' + i) as char))
            // SAFETY: a NUL-terminated drive root.
            .filter(|r| unsafe { GetDriveTypeW(wide(r).as_ptr()) } == DRIVE_FIXED)
            .map(PathBuf::from)
            .collect()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::AppPackage;
    use std::path::PathBuf;
    pub fn installed() -> Vec<AppPackage> {
        Vec::new()
    }
    pub fn names() -> Vec<String> {
        Vec::new()
    }
    pub fn one(_: &str) -> Option<AppPackage> {
        None
    }
    pub fn registered(_: &str) -> Vec<String> {
        Vec::new()
    }
    pub fn indirect_string(_: &str) -> Option<String> {
        None
    }
    pub fn explorer() -> String {
        "explorer.exe".into()
    }
    pub fn fixed_drives() -> Vec<PathBuf> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let p = AppPackage { full_name: "Contoso.Racer_1.2.0.0_x64__8wekyb3d8bbwe".into(), ..Default::default() };
        assert_eq!((p.identity(), p.family().as_deref(), p.is_resource()), ("Contoso.Racer", Some("Contoso.Racer_8wekyb3d8bbwe"), false));
        let s = AppPackage { full_name: "Contoso.Racer_1.2.0.0_neutral_split.scale-150_8wekyb3d8bbwe".into(), ..Default::default() };
        assert!(s.is_resource());
        assert!(valid_family("Contoso.Racer_8wekyb3d8bbwe"));
        for bad in ["", "NoPublisher", "A_b c", "A&B_x", "A_x!App", "A_\"x"] {
            assert!(!valid_family(bad), "{bad}");
        }
    }

    #[test]
    fn the_key_is_about_the_names_not_their_order() {
        let key = |n: &[&str]| key_of(n.iter().map(|s| s.to_string()).collect());
        assert_eq!(key(&["A_1_x64__p", "B_1_x64__p"]), key(&["B_1_x64__p", "A_1_x64__p"]));
        assert_ne!(key(&["A_1_x64__p"]), key(&["A_2_x64__p"]));
        assert_ne!(key(&["A_1_x64__p"]), key(&["A_1_x64__p", "B_1_x64__p"]));
        assert_eq!(key(&[]), 0);
    }

    #[test]
    fn resource_forms() {
        let f = |t: &str| resource_refs("F_1_x64__p", "F", t);
        assert_eq!(f("ms-resource:AppName"), ["@{F_1_x64__p?ms-resource://F/Resources/AppName}"]);
        assert_eq!(f("ms-resource:Strings/AppName")[0], "@{F_1_x64__p?ms-resource://F/Strings/AppName}");
        assert_eq!(f("ms-resource:/Res/AppName"), ["@{F_1_x64__p?ms-resource://F/Res/AppName}"]);
        assert_eq!(f("ms-resource://F/Res/AppName"), ["@{F_1_x64__p?ms-resource://F/Res/AppName}"]);
        assert_eq!(f("ms-resource:///Res/AppName"), ["@{F_1_x64__p?ms-resource://F/Res/AppName}"]);
        assert_eq!(resolve_text("F_1_x64__p", "F", " Racer "), Some("Racer".into()));
    }
}
