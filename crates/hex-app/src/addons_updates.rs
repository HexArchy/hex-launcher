//! Commands for updates of add-ons, the catalogue and the author's key (docs/addons.md). The rules live in `hex-addons` (`updates.rs`).

use crate::state::AppState;
use hex_addons::author;
use hex_addons::net::http_get;
use hex_addons::registry::BUILTIN_CATALOG;
use hex_addons::sign::{decode_key, fingerprint};
use hex_addons::updates::{CatalogItem, CatalogSource, Look, Preview, Ready};
use hex_addons::{AddonHost, InstallOutcome, Yes};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

async fn blocking<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&AddonHost) -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>().addons)).await.map_err(|e| e.to_string())?
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

/// The catalogue of this Hex: the one built in (there is none so far), or in debug and selftest builds the one of `HEX_ADDONS_REGISTRY`
/// (its address) and `HEX_ADDONS_REGISTRY_KEY` (its public key). An address without a key is no catalogue.
fn source() -> Option<CatalogSource> {
    let dev = crate::devenv::var("HEX_ADDONS_REGISTRY").zip(crate::devenv::var("HEX_ADDONS_REGISTRY_KEY"));
    let (url, key) = dev.or_else(|| BUILTIN_CATALOG.map(|(u, k)| (u.into(), k.into())))?;
    decode_key(&key).map(|_| CatalogSource { url, key })
}

fn need_source() -> Result<CatalogSource, String> {
    source().ok_or_else(|| "there is no catalogue".into())
}

#[derive(Serialize)]
pub struct UpdateState {
    /// Hex looks by itself, once a day.
    on: bool,
    catalog: bool,
    ready: Vec<Ready>,
    /// Updated add-ons that have not started yet: the first start decides.
    trials: Vec<String>,
}

#[tauri::command]
pub async fn addons_updates(app: AppHandle) -> Result<UpdateState, String> {
    blocking(app, |h| Ok(UpdateState { on: h.looks_for_updates(), catalog: source().is_some(), ready: h.updates_ready(), trials: h.trials() })).await
}

/// `pressed`: the user asked. Otherwise the backend decides whether anything is due (once a day for each add-on).
#[tauri::command]
pub async fn addons_look(app: AppHandle, pressed: bool) -> Result<Look, String> {
    if crate::devenv::is_set("HEX_NO_UPDATE") {
        return Ok(Look::default());
    }
    blocking(app, move |h| Ok(h.look(pressed, now(), source().as_ref(), &http_get))).await
}

#[tauri::command(async)]
pub fn addons_set_looks(state: State<'_, AppState>, on: bool) {
    state.addons.set_looks_for_updates(on);
}

/// `seen`: the new permissions the user was shown, `grant`: they allowed them.
#[tauri::command]
pub async fn addons_update(app: AppHandle, id: String, seen: Vec<String>, grant: bool) -> Result<InstallOutcome, String> {
    blocking(app, move |h| h.take_update(&id, &seen, grant)).await
}

/// Did the updated add-on start? True when it did not and the version before is back.
#[tauri::command]
pub async fn addons_update_result(app: AppHandle, id: String, started: bool) -> Result<bool, String> {
    blocking(app, move |h| {
        if started {
            h.update_started(&id);
        }
        Ok(!started && h.update_failed(&id))
    })
    .await
}

#[tauri::command]
pub async fn addons_catalog(app: AppHandle, pressed: bool) -> Result<Vec<CatalogItem>, String> {
    let s = need_source()?;
    blocking(app, move |h| h.catalog_list(&s, pressed, now(), &http_get)).await
}

#[tauri::command]
pub async fn addons_catalog_open(app: AppHandle, id: String) -> Result<Preview, String> {
    let s = need_source()?;
    blocking(app, move |h| h.catalog_open(&s, &id, now(), &http_get)).await
}

#[tauri::command]
pub async fn addons_catalog_install(app: AppHandle, id: String, older: bool, other_author: bool) -> Result<InstallOutcome, String> {
    let s = need_source()?;
    blocking(app, move |h| h.catalog_install(&s, &id, now(), Yes { older, other_author }, &http_get)).await
}

// ---- the author's own key (developer mode)

#[derive(Serialize)]
pub struct KeyInfo {
    fingerprint: String,
    file: String,
}

fn key_file() -> Result<PathBuf, String> {
    crate::platform::get().paths().home_dir().map(|h| author::key_file(&h)).ok_or_else(|| "no home folder".into())
}

/// The key `hex-addon` uses as well. An unreadable file is an error, not "no key": packing would quietly make an unsigned package.
pub(crate) fn author_key() -> Result<Option<hex_addons::sign::AuthorKey>, String> {
    let f = key_file()?;
    if f.exists() {
        author::load_key(&f).map(Some)
    } else {
        Ok(None)
    }
}

fn info(k: &hex_addons::sign::AuthorKey) -> Result<KeyInfo, String> {
    Ok(KeyInfo { fingerprint: fingerprint(&k.public()), file: key_file()?.display().to_string() })
}

#[tauri::command]
pub async fn addons_dev_key(app: AppHandle) -> Result<Option<KeyInfo>, String> {
    blocking(app, |_| author_key()?.as_ref().map(info).transpose()).await
}

#[tauri::command]
pub async fn addons_dev_key_create(app: AppHandle) -> Result<KeyInfo, String> {
    blocking(app, |h| {
        if !h.dev_mode() {
            return Err("developer mode is off".into());
        }
        let close = |d: &std::path::Path| crate::platform::get().paths().close_to_others(d).map_err(|e| e.to_string());
        info(&author::create_key(&key_file()?, close)?)
    })
    .await
}

#[cfg(test)]
mod tests {
    /// Which catalogue Hex trusts is a decision of the project's owner, made here in the open, and never half of one.
    #[test]
    fn a_built_in_catalogue_has_a_good_address_and_key() {
        if let Some((url, key)) = super::BUILTIN_CATALOG {
            assert!(hex_addons::registry::web_host(url).is_ok() && super::decode_key(key).is_some());
        }
    }
}
