//! Moonlight hosts. Windows: Vibepollo / Apollo / Sunshine found by hex-app/src/vibepollo.rs (registry + Program Files).
//! Linux and macOS: Sunshine, whose `apps.json` has the same format Vibepollo uses (Vibepollo and Apollo are Sunshine
//! forks), so hex-app's apps.json writer works unchanged once it gets the folder from here.
//!
//! Sunshine's config folder: `$XDG_CONFIG_HOME/sunshine` (`~/.config/sunshine`, native package and AppImage, also macOS),
//! Flatpak `~/.var/app/dev.lizardbyte.app.Sunshine/config/sunshine`.

use crate::caps::{StreamingHost, Support};
use crate::error::Result;
use crate::platform::Os;
use crate::stores::InstallVariant;
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SUNSHINE_WEB_UI: &str = "https://localhost:47990";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamingProduct {
    Vibepollo,
    Apollo,
    Sunshine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamingHostInfo {
    pub product: StreamingProduct,
    pub config_dir: PathBuf,
    /// The file Hex adds its "big screen" entry to.
    pub apps_json: PathBuf,
    pub web_ui: String,
    pub variant: InstallVariant,
    /// Writing `apps_json` needs administrator rights (Program Files on Windows; never on Linux/macOS).
    pub needs_elevation: bool,
}

pub fn sunshine_candidates(os: Os, home: &Path, xdg_config: Option<&Path>) -> Vec<(PathBuf, InstallVariant)> {
    let cfg = xdg_config.map(Path::to_path_buf).unwrap_or_else(|| home.join(".config"));
    match os {
        Os::Linux => vec![
            (cfg.join("sunshine"), InstallVariant::Native),
            (home.join(".var/app/dev.lizardbyte.app.Sunshine/config/sunshine"), InstallVariant::Flatpak),
        ],
        Os::Macos => vec![(cfg.join("sunshine"), InstallVariant::Native)],
        Os::Windows => Vec::new(),
    }
}

/// First candidate holding `sunshine.conf` or `apps.json`.
pub fn find_sunshine(os: Os, home: &Path, xdg_config: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<StreamingHostInfo> {
    sunshine_candidates(os, home, xdg_config)
        .into_iter()
        .find(|(d, _)| exists(&d.join("sunshine.conf")) || exists(&d.join("apps.json")))
        .map(|(d, variant)| StreamingHostInfo {
            product: StreamingProduct::Sunshine,
            apps_json: d.join("apps.json"),
            config_dir: d,
            web_ui: SUNSHINE_WEB_UI.to_string(),
            variant,
            needs_elevation: false,
        })
}

pub struct Sunshine {
    pub os: Os,
    pub home: PathBuf,
    pub xdg_config: Option<PathBuf>,
}

impl StreamingHost for Sunshine {
    fn support(&self) -> Support {
        Support::Full
    }
    fn find(&self) -> Result<Option<StreamingHostInfo>> {
        Ok(find_sunshine(self.os, &self.home, self.xdg_config.as_deref(), |p| p.exists()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_then_flatpak_and_needs_a_config_file() {
        let home = Path::new("/home/u");
        let only = |want: &'static str| move |p: &Path| p == Path::new(want);
        let h = find_sunshine(Os::Linux, home, None, only("/home/u/.config/sunshine/sunshine.conf")).unwrap();
        assert_eq!(h.apps_json, Path::new("/home/u/.config/sunshine/apps.json"));
        assert_eq!(h.variant, InstallVariant::Native);
        assert!(!h.needs_elevation);
        let h = find_sunshine(Os::Linux, home, None, only("/home/u/.var/app/dev.lizardbyte.app.Sunshine/config/sunshine/apps.json")).unwrap();
        assert_eq!(h.variant, InstallVariant::Flatpak);
        assert!(find_sunshine(Os::Linux, home, None, |_| false).is_none());
        assert!(find_sunshine(Os::Windows, home, None, |_| true).is_none());
        let h = find_sunshine(Os::Macos, Path::new("/Users/u"), None, |_| true).unwrap();
        assert_eq!(h.config_dir, Path::new("/Users/u/.config/sunshine"));
    }
}
