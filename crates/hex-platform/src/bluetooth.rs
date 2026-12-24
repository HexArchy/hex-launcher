//! The system's own Bluetooth page, where a new game pad is paired. Hex opens it and does nothing else: no scan, no pairing.

use crate::caps::Support;
use crate::error::Result;

pub trait BluetoothPage: Send + Sync {
    fn support(&self) -> Support {
        Support::Full
    }
    fn open(&self) -> Result<()>;
}

/// `ms-settings:` links are documented by Microsoft ("Launch Windows Settings").
pub const WINDOWS: &str = "ms-settings:bluetooth";
/// System Settings since macOS 13; an older macOS opens its preferences without the page.
pub const MACOS: &str = "x-apple.systempreferences:com.apple.BluetoothSettings";

/// The command that shows the page on this Linux desktop. `desktop` is `XDG_CURRENT_DESKTOP` (`ubuntu:GNOME`), `has` says whether a
/// program is installed. Settings of a desktop open only in it: GNOME's refuse to run elsewhere.
pub fn linux_page(desktop: &str, has: impl Fn(&str) -> bool) -> Option<Vec<&'static str>> {
    let is = |n: &str| desktop.split(':').any(|d| d.eq_ignore_ascii_case(n));
    let own: &[&[&str]] = if is("KDE") {
        &[&["systemsettings", "kcm_bluetooth"], &["systemsettings5", "kcm_bluetooth"], &["kcmshell6", "kcm_bluetooth"], &["kcmshell5", "kcm_bluetooth"]]
    } else if is("COSMIC") {
        &[&["cosmic-settings", "bluetooth"]]
    } else if is("Budgie") {
        &[&["budgie-control-center", "bluetooth"], &["gnome-control-center", "bluetooth"]]
    } else if is("GNOME") || is("Unity") {
        &[&["gnome-control-center", "bluetooth"]]
    } else {
        &[]
    };
    // Cinnamon, Xfce, MATE and the window managers use one of these
    let any: &[&[&str]] = &[&["blueman-manager"], &["blueberry"]];
    own.iter().chain(any).find(|c| has(c[0])).map(|c| c.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_desktop_opens_its_own_page() {
        let all = |_: &str| true;
        let only = |n: &'static str| move |p: &str| p == n;
        assert_eq!(linux_page("KDE", all).unwrap(), ["systemsettings", "kcm_bluetooth"]);
        assert_eq!(linux_page("KDE", only("kcmshell6")).unwrap(), ["kcmshell6", "kcm_bluetooth"]);
        assert_eq!(linux_page("ubuntu:GNOME", all).unwrap(), ["gnome-control-center", "bluetooth"]);
        assert_eq!(linux_page("Budgie:GNOME", all).unwrap(), ["budgie-control-center", "bluetooth"]);
        assert_eq!(linux_page("COSMIC", all).unwrap(), ["cosmic-settings", "bluetooth"]);
        assert_eq!(linux_page("X-Cinnamon", all).unwrap(), ["blueman-manager"]);
        assert_eq!(linux_page("XFCE", only("blueberry")).unwrap(), ["blueberry"]);
        assert_eq!(linux_page("sway", only("gnome-control-center")), None, "it would not start there");
        assert_eq!(linux_page("", |_| false), None);
    }

    #[test]
    fn the_links_are_links() {
        assert!(crate::caps::check_uri(WINDOWS).is_ok() && crate::caps::check_uri(MACOS).is_ok());
    }
}
