//! Where a store takes a game key. The page copies the key and asks for the place; the key itself never comes here, so it can be in no log,
//! no command line and no address.

use crate::commands::CmdResult;
use crate::prompts::watch::Why;
use crate::state::AppState;
use hex_core::{LaunchCmd, Source};
use tauri::{AppHandle, Manager};

const STEAM: &str = "steam://open/activateproduct";
const STEAM_WEB: &str = "https://store.steampowered.com/account/registerkey";

#[derive(Debug, PartialEq)]
enum Place {
    /// A window of the store's own client.
    Client(&'static str),
    Page(&'static str),
    /// The client has no link for it: its menu does.
    Open,
}

/// `steam`: its desktop client is here. In Game Mode Steam has no such window.
fn place(s: Source, steam: bool) -> Option<Place> {
    Some(match s {
        Source::Steam if steam => Place::Client(STEAM),
        Source::Steam => Place::Page(STEAM_WEB),
        Source::Gog => Place::Page("https://www.gog.com/redeem"),
        Source::Epic => Place::Page("https://store.epicgames.com/redeem"),
        Source::Ea => Place::Page("https://www.ea.com/redeem"),
        Source::Xbox => Place::Page("https://account.microsoft.com/billing/redeem"),
        Source::BattleNet => Place::Page("https://shop.battle.net/redeem"),
        Source::Rockstar => Place::Page("https://www.rockstargames.com/redeem"),
        Source::Riot => Place::Page("https://shop.riotgames.com/redeem"),
        Source::Ubisoft => Place::Open,
        _ => return None,
    })
}

#[tauri::command(async)]
pub fn redeem_open(app: AppHandle, source: Source) -> CmdResult<()> {
    let st = app.state::<AppState>();
    let steam = crate::steamswitch::env(&app).is_some() && !crate::steamswitch::client().is_our_host();
    match place(source, steam).ok_or("this store takes no keys")? {
        Place::Page(url) => st.launch.run_untracked(&LaunchCmd::uri(url)).map_err(|e| e.to_string()),
        Place::Client(link) => {
            // its window comes to the front, and Hex when it closes
            crate::prompts::expect(&app, source, None, Why::Chat);
            st.launch.run_untracked(&LaunchCmd::uri(link)).map_err(|e| e.to_string())
        }
        Place::Open => {
            crate::prompts::expect(&app, source, None, Why::Chat);
            crate::commands::open_client(&st, source)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_fixed_and_carries_nothing() {
        for s in Source::ALL.iter().copied() {
            for steam in [true, false] {
                let (Some(Place::Page(u)) | Some(Place::Client(u))) = place(s, steam) else { continue };
                assert!(u.starts_with("https://") || u == STEAM, "{u}");
                assert!(!u.contains(['?', '#', '=', '&']), "{u}");
            }
        }
        assert_eq!(place(Source::Steam, true), Some(Place::Client(STEAM)));
        assert_eq!(place(Source::Steam, false), Some(Place::Page(STEAM_WEB)), "Game Mode, or no Steam here");
        assert_eq!(place(Source::Ubisoft, true), Some(Place::Open));
        assert_eq!(place(Source::Custom, true), None);
    }
}
