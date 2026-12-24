//! "Install the launcher of this store": the real network, system and library for `hex_downloads::clients`, and the commands.
//! Nothing is downloaded or opened under `HEX_DRY_RUN` or tests.

use hex_core::Source;
use hex_downloads::clients::table::MAX_BYTES;
use hex_downloads::clients::{Clients, Download, Hands, View};
use hex_platform::setups::{Setup, Signer};
use hex_store::components::{Downloader, PinnedDownloader};
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

type CmdResult<T> = Result<T, String>;
pub const EVENT_CHANGED: &str = "launcher-setup-changed";
static CLIENTS: OnceLock<Arc<Clients>> = OnceLock::new();

struct RealHands(AppHandle);

impl Hands for RealHands {
    fn fetch(&self, d: &Download, dest: &Path, progress: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<(), String> {
        let r = PinnedDownloader(d.hosts).download(d.url, dest, MAX_BYTES, progress);
        if let Err(e) = &r {
            crate::diag::note(&format!("launcher setup {}: {e}", d.file));
        }
        r
    }
    fn check(&self, file: &Path, signer: Signer) -> hex_platform::Result<Box<dyn Setup>> {
        let r = crate::platform::get().setups().check(file, signer);
        if let Err(e) = &r {
            crate::diag::note(&format!("launcher setup refused: {e}"));
        }
        r
    }
    fn tidy(&self, dir: &Path) {
        crate::platform::get().setups().tidy(dir);
    }
    fn free_bytes(&self, dir: &Path) -> Option<u64> {
        crate::platform::get().system().free_bytes(dir).ok().filter(|b| *b > 0)
    }
    fn installed(&self, s: Source) -> bool {
        crate::accounts::launcher_installed(&self.0, s)
    }
    fn wait(&self, d: Duration) {
        std::thread::sleep(d);
    }
    fn now(&self) -> i64 {
        hex_store::now_unix()
    }
    fn changed(&self, view: Option<&View>) {
        crate::awake::setup(&self.0, view);
        let _ = self.0.emit(EVENT_CHANGED, view);
    }
    fn arrived(&self, s: Source) {
        crate::downloads::launcher_came(&self.0, s);
        crate::accounts::emit_card(&self.0, s);
        let app = self.0.clone();
        tauri::async_runtime::spawn(async move {
            if crate::commands::refresh(app.clone()).await.is_ok() {
                // the list of launchers has changed even when no game has
                let _ = crate::commands::emit_library_changed(&app);
            }
        });
    }
}

fn clients(app: &AppHandle) -> &'static Arc<Clients> {
    CLIENTS.get_or_init(|| {
        let root = hex_store::Paths::default_root().join("launcher-setups");
        Clients::new(root, crate::platform::get().os(), Arc::new(RealHands(app.clone())))
    })
}

/// The program of a store's page, for "open the official page".
pub fn page(app: &AppHandle, s: Source) -> Option<&'static str> {
    clients(app).client(s).map(|c| c.page)
}

/// Removes what a Hex that was closed in the middle left on the disk. Off the UI thread.
pub fn tidy_leftovers(app: &AppHandle) {
    clients(app).tidy_leftovers();
}

fn hands_off() -> CmdResult<()> {
    if cfg!(test) || crate::devenv::is_set("HEX_DRY_RUN") {
        return Err("dry run".into());
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    app: &'static str,
    /// The program is another one that brings this store's games (Heroic, Lutris).
    via: Option<Source>,
    /// It is on this computer already.
    here: bool,
    /// Size of the setup; `null`: Hex can only open the official page.
    bytes: Option<u64>,
}

/// What Hex can do to bring the launcher of this store; `null`: nothing.
#[tauri::command(async)]
pub fn launcher_setup_info(app: AppHandle, source: Source) -> Option<Offer> {
    let can = crate::platform::get().setups().support().is_usable();
    clients(&app).client(source).map(|c| Offer {
        app: c.app,
        via: c.via,
        here: crate::accounts::launcher_installed(&app, source),
        bytes: c.download.filter(|_| can).map(|d| d.bytes),
    })
}

#[tauri::command(async)]
pub fn launcher_setup_view(app: AppHandle) -> Option<View> {
    clients(&app).view()
}

#[tauri::command(async)]
pub fn launcher_setup_start(app: AppHandle, source: Source) -> CmdResult<View> {
    hands_off()?;
    clients(&app).start(source).map_err(Into::into)
}

/// Opens the company's window for the setup that is ready. Answers once the system's question is answered.
#[tauri::command(async)]
pub fn launcher_setup_open(app: AppHandle) -> CmdResult<View> {
    hands_off()?;
    clients(&app).open().map_err(Into::into)
}

#[tauri::command(async)]
pub fn launcher_setup_cancel(app: AppHandle) {
    clients(&app).cancel();
}
