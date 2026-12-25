//! The facade: one value holding one implementation per capability.

use crate::caps::*;
use crate::clientwin::ClientWindows;
use crate::clouds::CloudFolders;
use crate::couch::{AudioControl, PowerControl, SystemStatus};
use crate::desk::{Clipboard, Dialogs};
use crate::error::Capability;
use crate::folders::UserFolders;
use crate::padread::PadReader;
use crate::pictures::{HdrPictures, Trash};
use crate::pointer::PointerControl;
use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

impl Os {
    /// The OS this binary was built for.
    pub const fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// One row of the capability list; the UI hides what is not usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityStatus {
    pub capability: Capability,
    pub support: Support,
}

/// Every piece, public so tests and the app can assemble a platform from fakes.
pub struct Parts {
    pub os: Os,
    pub secrets: Arc<dyn SecretStore>,
    pub sealer: Arc<dyn Sealer>,
    pub paths: Arc<dyn Paths>,
    pub launcher: Arc<dyn ProcessLauncher>,
    pub display: Arc<dyn DisplayControl>,
    pub gamepad: Arc<dyn GamepadIo>,
    pub notifier: Arc<dyn Notifier>,
    pub autostart: Arc<dyn Autostart>,
    pub elevation: Arc<dyn Elevation>,
    pub system: Arc<dyn SystemInfo>,
    pub streaming: Arc<dyn StreamingHost>,
    pub moonlight: Arc<dyn crate::StreamClient>,
    pub cloud_play: Arc<dyn crate::CloudPlay>,
    pub bluetooth: Arc<dyn crate::BluetoothPage>,
    pub audio: Arc<dyn AudioControl>,
    pub power: Arc<dyn PowerControl>,
    pub status: Arc<dyn SystemStatus>,
    pub folders: Arc<dyn UserFolders>,
    pub clouds: Arc<dyn CloudFolders>,
    pub dialogs: Arc<dyn Dialogs>,
    pub clipboard: Arc<dyn Clipboard>,
    pub trash: Arc<dyn Trash>,
    pub hdr_pictures: Arc<dyn HdrPictures>,
    pub steam: Arc<dyn crate::steam::SteamClient>,
    pub windows: Arc<dyn ClientWindows>,
    pub pads: Arc<dyn PadReader>,
    pub pointer: Arc<dyn PointerControl>,
    pub lan: Arc<dyn crate::lan::LanInfo>,
    pub awake: Arc<dyn crate::awake::KeepAwake>,
    pub shortcuts: Arc<dyn crate::shortcut::Shortcuts>,
    pub setups: Arc<dyn crate::setups::VendorSetups>,
    pub frames: Arc<dyn crate::frames::FrameSource>,
    pub overlay: Arc<dyn crate::OverlaySurface>,
    pub stores: Vec<Arc<dyn StoreLocator>>,
    /// The tray itself is Tauri's (cross-platform); this only says how well it works here.
    pub tray: Support,
}

pub struct Platform {
    p: Parts,
}

impl Platform {
    /// The adapter of the OS this binary was built for.
    pub fn native() -> Platform {
        #[cfg(windows)]
        let parts = crate::windows::parts();
        #[cfg(target_os = "linux")]
        let parts = crate::linux::parts();
        #[cfg(target_os = "macos")]
        let parts = crate::macos::parts();
        Platform { p: parts }
    }

    /// The one process-wide platform (built on first use). hex-store, hex-accounts, hex-sources and the app all talk to this value;
    /// tests that need fakes build their own with [`Platform::from_parts`].
    pub fn shared() -> &'static Platform {
        static SHARED: std::sync::OnceLock<Platform> = std::sync::OnceLock::new();
        SHARED.get_or_init(Platform::native)
    }

    pub fn from_parts(p: Parts) -> Platform {
        Platform { p }
    }

    pub fn os(&self) -> Os {
        self.p.os
    }
    pub fn secrets(&self) -> &dyn SecretStore {
        &*self.p.secrets
    }
    pub fn sealer(&self) -> &dyn Sealer {
        &*self.p.sealer
    }
    /// An owned handle for structs that outlive a borrow (the accounts vault).
    pub fn sealer_arc(&self) -> Arc<dyn Sealer> {
        self.p.sealer.clone()
    }
    pub fn setups(&self) -> &dyn crate::setups::VendorSetups {
        &*self.p.setups
    }
    pub fn paths(&self) -> &dyn Paths {
        &*self.p.paths
    }
    pub fn launcher(&self) -> &dyn ProcessLauncher {
        &*self.p.launcher
    }
    pub fn display(&self) -> &dyn DisplayControl {
        &*self.p.display
    }
    pub fn gamepad(&self) -> &dyn GamepadIo {
        &*self.p.gamepad
    }
    pub fn notifier(&self) -> &dyn Notifier {
        &*self.p.notifier
    }
    pub fn autostart(&self) -> &dyn Autostart {
        &*self.p.autostart
    }
    pub fn elevation(&self) -> &dyn Elevation {
        &*self.p.elevation
    }
    pub fn system(&self) -> &dyn SystemInfo {
        &*self.p.system
    }
    pub fn streaming(&self) -> &dyn StreamingHost {
        &*self.p.streaming
    }
    /// Moonlight: plays a game from another PC.
    pub fn moonlight(&self) -> &dyn crate::StreamClient {
        &*self.p.moonlight
    }
    /// The GeForce NOW app.
    pub fn cloud_play(&self) -> &dyn crate::CloudPlay {
        &*self.p.cloud_play
    }
    /// The system's page where a game pad is paired.
    pub fn bluetooth(&self) -> &dyn crate::BluetoothPage {
        &*self.p.bluetooth
    }
    pub fn audio(&self) -> &dyn AudioControl {
        &*self.p.audio
    }
    pub fn power(&self) -> &dyn PowerControl {
        &*self.p.power
    }
    pub fn status(&self) -> &dyn SystemStatus {
        &*self.p.status
    }
    /// Documents, Videos, settings of programs... and where captures are kept.
    pub fn folders(&self) -> &dyn UserFolders {
        &*self.p.folders
    }
    /// iCloud Drive, OneDrive, Syncthing...: folders another program keeps the same on several computers.
    pub fn clouds(&self) -> &dyn CloudFolders {
        &*self.p.clouds
    }
    pub fn dialogs(&self) -> &dyn Dialogs {
        &*self.p.dialogs
    }
    pub fn clipboard(&self) -> &dyn Clipboard {
        &*self.p.clipboard
    }
    /// The recycle bin.
    pub fn trash(&self) -> &dyn Trash {
        &*self.p.trash
    }
    /// Decoder of HDR screenshots.
    pub fn hdr_pictures(&self) -> &dyn HdrPictures {
        &*self.p.hdr_pictures
    }
    /// The Steam client as a program: running, what it runs, close, start.
    pub fn steam(&self) -> &dyn crate::steam::SteamClient {
        &*self.p.steam
    }
    /// Addresses in the home network and whether the system calls it public.
    pub fn lan(&self) -> &dyn crate::lan::LanInfo {
        &*self.p.lan
    }
    /// Asks the system not to fall asleep by itself.
    pub fn awake(&self) -> &dyn crate::awake::KeepAwake {
        &*self.p.awake
    }
    /// A shortcut on the desktop that starts one game through Hex.
    pub fn shortcuts(&self) -> &dyn crate::shortcut::Shortcuts {
        &*self.p.shortcuts
    }
    /// Windows of the store clients (questions a store asks the user).
    pub fn client_windows(&self) -> &dyn ClientWindows {
        &*self.p.windows
    }
    /// Game pads read while another program is in front.
    pub fn pads(&self) -> &dyn PadReader {
        &*self.p.pads
    }
    /// Pointer, mouse buttons and Escape for a pad that steers a store's window.
    pub fn pointer(&self) -> &dyn PointerControl {
        &*self.p.pointer
    }
    /// When a game shows its frames, told by the system.
    pub fn frames(&self) -> &dyn crate::frames::FrameSource {
        &*self.p.frames
    }
    /// A picture of Hex over a running game.
    pub fn overlay(&self) -> &dyn crate::OverlaySurface {
        &*self.p.overlay
    }
    pub fn stores(&self) -> &[Arc<dyn StoreLocator>] {
        &self.p.stores
    }
    pub fn store(&self, id: crate::StoreId) -> Option<&dyn StoreLocator> {
        self.p.stores.iter().find(|s| s.store() == id).map(|s| &**s)
    }

    // Plug points: hex-app hands in implementations that live in the binary.
    pub fn with_display(mut self, d: Arc<dyn DisplayControl>) -> Self {
        self.p.display = d;
        self
    }
    pub fn with_gamepad(mut self, g: Arc<dyn GamepadIo>) -> Self {
        self.p.gamepad = g;
        self
    }
    pub fn with_notifier(mut self, n: Arc<dyn Notifier>) -> Self {
        self.p.notifier = n;
        self
    }
    pub fn with_elevation(mut self, e: Arc<dyn Elevation>) -> Self {
        self.p.elevation = e;
        self
    }
    /// hex-app hands in the store locators it can build from hex-sources (hex-platform cannot depend on it).
    pub fn with_stores(mut self, s: Vec<Arc<dyn StoreLocator>>) -> Self {
        self.p.stores = s;
        self
    }
    pub fn with_streaming(mut self, s: Arc<dyn StreamingHost>) -> Self {
        self.p.streaming = s;
        self
    }

    /// Cheap answers (no IO beyond asking the desktop once): safe to call on every UI start.
    pub fn capabilities(&self) -> Vec<CapabilityStatus> {
        Capability::ALL
            .iter()
            .map(|&c| CapabilityStatus {
                capability: c,
                support: match c {
                    Capability::SecretStore => self.p.sealer.support(),
                    Capability::Paths => self.p.paths.support(),
                    Capability::ProcessLauncher => self.p.launcher.support(),
                    Capability::DisplayControl => self.p.display.support(),
                    Capability::Gamepad => self.p.gamepad.support(),
                    Capability::Notifier => self.p.notifier.support(),
                    Capability::Autostart => self.p.autostart.support(),
                    Capability::Tray => self.p.tray,
                    Capability::Elevation => self.p.elevation.support(),
                    Capability::SystemInfo => self.p.system.support(),
                    Capability::StoreLocator => {
                        if self.p.stores.iter().any(|s| s.support().is_usable()) {
                            Support::Full
                        } else {
                            Support::Unsupported(crate::Reason::NotImplemented)
                        }
                    }
                    Capability::StreamingHost => self.p.streaming.support(),
                    Capability::StreamClient => self.p.moonlight.support(),
                    Capability::Audio => self.p.audio.support(),
                    Capability::Power => self.p.power.support(),
                    Capability::SystemStatus => self.p.status.support(),
                    Capability::UserFolders => self.p.folders.support(),
                    Capability::CloudFolders => self.p.clouds.support(),
                    Capability::Dialogs => self.p.dialogs.support(),
                    Capability::Clipboard => self.p.clipboard.support(),
                    Capability::Trash => self.p.trash.support(),
                    Capability::HdrPictures => self.p.hdr_pictures.support(),
                    Capability::ClientWindows => self.p.windows.support(),
                    Capability::PadReader => self.p.pads.support(),
                    Capability::Pointer => self.p.pointer.support(),
                    Capability::Lan => self.p.lan.support(),
                    Capability::BluetoothPage => self.p.bluetooth.support(),
                    Capability::KeepAwake => self.p.awake.support(),
                    Capability::Shortcuts => self.p.shortcuts.support(),
                    Capability::VendorSetups => self.p.setups.support(),
                    Capability::Frames => self.p.frames.support(),
                    Capability::Overlay => self.p.overlay.support(),
                },
            })
            .collect()
    }

    pub fn supports(&self, c: Capability) -> bool {
        self.capabilities().iter().any(|s| s.capability == c && s.support.is_usable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{Reason, Result};
    use crate::paths::{AppPaths, FixedPaths};
    use crate::secret::{KeySealer, MemoryStore};
    use crate::unsupported::Unsupported;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    /// Records what the app asked for; starts nothing.
    #[derive(Default)]
    struct FakeLauncher {
        opened: Mutex<Vec<String>>,
    }
    impl ProcessLauncher for FakeLauncher {
        fn open_uri(&self, uri: &str) -> Result<()> {
            self.opened.lock().unwrap().push(uri.to_string());
            Ok(())
        }
        fn open_path(&self, _: &Path) -> Result<()> {
            Ok(())
        }
        fn reveal(&self, _: &Path) -> Result<()> {
            Ok(())
        }
        fn spawn(&self, _: &Path, _: &[String], _: Option<&Path>) -> Result<u32> {
            Ok(4242)
        }
        fn processes(&self) -> Result<Vec<ProcInfo>> {
            Ok(vec![ProcInfo { pid: 1, name: "game".into(), image: Some(PathBuf::from("/g/game")) }])
        }
        fn close_gracefully(&self, p: &[u32]) -> Result<usize> {
            Ok(p.len())
        }
        fn terminate(&self, p: &[u32]) -> Result<usize> {
            Ok(p.len())
        }
    }

    struct FakeSystem;
    impl SystemInfo for FakeSystem {
        fn language(&self) -> &'static str {
            "ru"
        }
        fn os_line(&self) -> String {
            "Test OS".into()
        }
        fn free_bytes(&self, _: &Path) -> Result<u64> {
            Ok(1)
        }
        fn total_ram_bytes(&self) -> Result<u64> {
            Ok(2)
        }
        fn utc_offset_min(&self) -> Result<i32> {
            Ok(180)
        }
    }

    struct NoStatus;
    impl SystemStatus for NoStatus {
        fn battery(&self) -> Option<crate::couch::Battery> {
            None
        }
        fn network(&self) -> Option<crate::couch::Network> {
            None
        }
        fn pads(&self) -> Vec<crate::couch::PadBattery> {
            Vec::new()
        }
    }

    struct Fake;
    impl Notifier for Fake {
        fn support(&self) -> Support {
            Support::Full
        }
        fn notify(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
    }

    fn fake() -> Platform {
        let store = Arc::new(MemoryStore::default());
        Platform::from_parts(Parts {
            os: Os::Linux,
            secrets: store.clone(),
            sealer: Arc::new(KeySealer::new(store)),
            paths: Arc::new(FixedPaths(AppPaths { home: None, data: "/d".into() })),
            launcher: Arc::new(FakeLauncher::default()),
            display: Arc::new(Unsupported(Reason::NotOnThisOs)),
            gamepad: Arc::new(Unsupported(Reason::NotImplemented)),
            notifier: Arc::new(Unsupported(Reason::MissingDependency)),
            autostart: Arc::new(Unsupported(Reason::NotImplemented)),
            elevation: Arc::new(Unsupported(Reason::NotOnThisOs)),
            system: Arc::new(FakeSystem),
            streaming: Arc::new(Unsupported(Reason::NotImplemented)),
            moonlight: Arc::new(crate::moonlight::FakeClient::default()),
            cloud_play: Arc::new(crate::geforcenow::FakeCloud::default()),
            bluetooth: Arc::new(Unsupported(Reason::NotImplemented)),
            audio: Arc::new(crate::couch::DryRun::default()),
            power: Arc::new(Unsupported(Reason::NotImplemented)),
            status: Arc::new(NoStatus),
            folders: Arc::new(crate::folders::FixedFolders::default()),
            clouds: Arc::new(crate::clouds::FixedClouds::default()),
            dialogs: Arc::new(crate::desk::FixedAnswer(Some("/games".into()))),
            clipboard: Arc::new(Unsupported(Reason::NotImplemented)),
            trash: Arc::new(crate::pictures::FolderTrash("/bin".into())),
            hdr_pictures: Arc::new(Unsupported(Reason::NotOnThisOs)),
            steam: Arc::new(crate::steam::FakeSteam::default()),
            windows: Arc::new(crate::clientwin::FakeWindows::default()),
            pads: Arc::new(Unsupported(Reason::NotImplemented)),
            pointer: Arc::new(crate::pointer::FakePointer::default()),
            lan: Arc::new(crate::lan::FakeLan::default()),
            awake: Arc::new(crate::awake::FakeAwake::default()),
            frames: Arc::new(crate::frames::FakeFrames::default()),
            overlay: Arc::new(crate::surface::FakeSurface::default()),
            shortcuts: Arc::new(Unsupported(Reason::NotImplemented)),
            setups: Arc::new(crate::setups::FakeSetups::default()),
            stores: Vec::new(),
            tray: Support::Partial("appindicator"),
        })
    }

    #[test]
    fn capabilities_report_what_the_ui_must_hide() {
        let p = fake();
        let caps = p.capabilities();
        assert_eq!(caps.len(), Capability::ALL.len());
        assert!(!p.supports(Capability::DisplayControl));
        assert!(!p.supports(Capability::StoreLocator));
        assert!(p.supports(Capability::SecretStore));
        assert!(p.supports(Capability::Tray));
        let json = serde_json::to_string(&caps).unwrap();
        assert!(json.contains(r#"{"capability":"displayControl","support":{"level":"unsupported","note":"notOnThisOs"}}"#), "{json}");
        assert!(json.contains(r#"{"capability":"tray","support":{"level":"partial","note":"appindicator"}}"#), "{json}");
    }

    #[test]
    fn app_can_plug_in_its_own_implementation() {
        let p = fake().with_notifier(Arc::new(Fake));
        assert!(p.supports(Capability::Notifier));
        p.notifier().notify("t", "b").unwrap();
        assert_eq!(p.launcher().spawn(Path::new("/x"), &[], None).unwrap(), 4242);
        assert_eq!(p.system().language(), "ru");
        assert_eq!(p.paths().data_dir(), Path::new("/d"));
        let w = crate::desk::Window { handle: 0, on_main: &|_| false };
        assert_eq!(p.dialogs().pick_folder(&w, "t").unwrap().unwrap(), Path::new("/games"));
        assert!(p.clipboard().copy_file(&w, Path::new("/x"), &|| None).unwrap_err().is_unsupported());
        let sealed = p.sealer().seal(b"x").unwrap();
        assert_eq!(p.sealer().open(&sealed).unwrap(), b"x");
    }

    #[test]
    fn native_platform_builds_and_answers_statically() {
        let p = Platform::native();
        assert_eq!(p.os(), Os::current());
        assert_eq!(p.capabilities().len(), Capability::ALL.len());
        assert!(p.supports(Capability::Paths));
        assert!(p.supports(Capability::ProcessLauncher));
        assert!(matches!(p.system().language(), "ru" | "en"));
        assert!(!p.paths().data_dir().as_os_str().is_empty());
    }
}
