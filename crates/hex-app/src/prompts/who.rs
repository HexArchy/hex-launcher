//! Whose window is it? Only a store's own client, and an installer that this client started, may be brought forward. Both are known
//! by the program's name and folder and by who started it, never by a window title. Anti-cheat programs and games never count.

use hex_core::Source;
use hex_platform::clientwin::ClientProc;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Client,
    /// A redistributable or a setup the client runs (VC++, DirectX, .NET, a store's own installer).
    Installer,
}

/// Programs of each client, and the folder name one of the parents must have (`name_` = starts with). Lower case. The macOS and
/// Linux names are next to the Windows ones: a name of another system simply never appears.
fn programs(s: Source) -> (&'static [&'static str], &'static [&'static str]) {
    match s {
        Source::Steam => {
            (&["steam.exe", "steamwebhelper.exe", "steam_osx", "steam", "steamwebhelper", "steam helper"], &["steam", ".steam", "steam.app", "steam.appbundle"])
        }
        Source::Epic => {
            // Heroic asks for both stores where it stands in for their clients; its windows count for the one that was asked for
            (
                &["epicgameslauncher.exe", "epicwebhelper.exe", "epicgameslauncher", "epicgameslauncher-mac-shipping", "heroic"],
                &["epic games", "epic games launcher.app", "heroic.app", "heroic"],
            )
        }
        Source::Gog => (
            &["galaxyclient.exe", "galaxyclient helper.exe", "gog galaxy", "gog galaxy helper", "heroic"],
            &["gog galaxy", "gog galaxy.app", "heroic.app", "heroic"],
        ),
        Source::Ea => (&["eadesktop.exe", "ealauncher.exe", "ea app", "eadesktop"], &["ea desktop", "ea app.app"]),
        Source::Ubisoft => (&["upc.exe", "ubisoftconnect.exe", "ubisoftgamelauncher.exe", "uplaywebcore.exe"], &["ubisoft game launcher", "ubisoft connect"]),
        Source::BattleNet => (&["battle.net.exe", "battle.net launcher.exe", "agent.exe", "battle.net"], &["battle.net", "battle.net.app"]),
        Source::Riot => (
            &[
                "riotclientservices.exe",
                "riotclientux.exe",
                "riot client.exe",
                "riotclientuxrender.exe",
                "riotclientservices",
                "riotclientux",
                "riot client",
                "riot client helper",
            ],
            &["riot client", "riot client.app"],
        ),
        Source::Xbox => (&["xboxpcapp.exe", "xboxpcappft.exe", "winstore.app.exe"], &["microsoft.gamingapp_", "microsoft.windowsstore_"]),
        Source::Itch => (&["itch.exe", "itch"], &["itch", ".itch", "itch.app"]),
        Source::Amazon => (&["amazon games.exe", "amazon games ui.exe"], &["amazon games"]),
        Source::Rockstar => (&["launcher.exe", "launcherpatcher.exe", "socialclubhelper.exe"], &["rockstar games"]),
        Source::VkPlay => (&["gamecenter.exe"], &["gamecenter"]),
        Source::Wargaming => (&["wgc.exe", "wgc_api.exe"], &["wargaming.net"]),
        Source::Lesta => (&["lgc.exe", "lgc_api.exe"], &["lesta"]),
        Source::Hoyoplay => (&["launcher.exe"], &["hoyoplay"]),
        Source::Humble => (&["humble app.exe"], &["humble app"]),
        Source::Indiegala => (&["igclient.exe"], &["igclient"]),
        Source::Gamejolt => (&["gamejoltclient.exe"], &["gamejoltclient", "game-jolt-client"]),
        Source::Legacy => (&["legacy games launcher.exe"], &["legacy games launcher"]),
        // the launcher shows the start of the game in its own window, which is never in the way for long
        Source::Prism => (&[], &[]),
        // other launchers' libraries and the user's own files have no client that could ask
        Source::Hydra | Source::Heroic | Source::Lutris | Source::Crossover | Source::Thirdparty | Source::Emulators | Source::Custom => (&[], &[]),
    }
}

fn parts(p: &Path) -> Vec<String> {
    p.to_string_lossy().to_lowercase().split(['\\', '/']).map(str::to_string).collect()
}

fn is_client(s: Source, p: &ClientProc) -> bool {
    let (names, folders) = programs(s);
    // without a path there is no telling: not ours to touch
    let Some(image) = p.info.image.as_deref() else { return false };
    if !names.contains(&p.info.name.to_lowercase().as_str()) {
        return false;
    }
    let dirs = parts(image);
    let dirs = &dirs[..dirs.len().saturating_sub(1)];
    // a game's own folder inside a store's library (`steamapps\common\X\steam.exe`) is not the client
    !dirs.iter().any(|d| d == "steamapps") && dirs.iter().any(|d| folders.iter().any(|f| d == f || f.ends_with('_') && d.starts_with(f)))
}

/// Discord itself, not a program that only has its name.
pub fn is_discord(p: &ClientProc) -> bool {
    const NAMES: [&str; 8] =
        ["discord.exe", "discordptb.exe", "discordcanary.exe", "discord", "discord ptb", "discord canary", "discordcanary", "discord helper (renderer)"];
    let Some(image) = p.info.image.as_deref() else { return false };
    let dirs = parts(image);
    NAMES.contains(&p.info.name.to_lowercase().as_str()) && dirs[..dirs.len().saturating_sub(1)].iter().any(|d| d.starts_with("discord"))
}

/// The store whose client this program is. A Steam or Epic game may come through the client of its publisher, so the store of the game says
/// nothing here.
pub fn client_of(p: &ClientProc) -> Option<Source> {
    Source::ALL.iter().copied().find(|&s| is_client(s, p))
}

/// Anti-cheat programs and services, their installers too: Hex never touches their windows.
pub fn is_anticheat(name: &str) -> bool {
    let n = name.to_lowercase();
    const WORDS: [&str; 16] = [
        "anticheat",
        "anti-cheat",
        "battleye",
        "beservice",
        "_be.exe",
        "_eac",
        "vanguard",
        "faceit",
        "ricochet",
        "randgrid",
        "punkbuster",
        "pnkbstr",
        "gameguard",
        "gamemon",
        "xigncode",
        "nprotect",
    ];
    WORDS.iter().any(|w| n.contains(w)) || n.starts_with("eac") || matches!(n.as_str(), "vgc.exe" | "vgtray.exe" | "start_protected_game.exe")
}

pub fn is_installer(name: &str) -> bool {
    let n = name.to_lowercase();
    !is_anticheat(&n)
        && (["redist", "setup", "install", "unins", "touchup", "directx", "dotnet", "oalinst", "physx"].iter().any(|w| n.contains(w))
            || n == "msiexec.exe"
            || n.ends_with(".tmp"))
}

/// The processes whose windows count for this store.
pub fn roles(store: Source, procs: &[ClientProc]) -> HashMap<u32, Role> {
    let mut out: HashMap<u32, Role> = procs.iter().filter(|p| is_client(store, p)).map(|p| (p.info.pid, Role::Client)).collect();
    if out.is_empty() {
        return out;
    }
    let by: HashMap<u32, &ClientProc> = procs.iter().map(|p| (p.info.pid, p)).collect();
    for p in procs.iter().filter(|p| !out.contains_key(&p.info.pid) && is_installer(&p.info.name)).collect::<Vec<_>>() {
        // up the line of parents; an installer may start another one, but a game in between ends it
        let mut up = p.parent;
        for _ in 0..6 {
            if out.get(&up) == Some(&Role::Client) {
                out.insert(p.info.pid, Role::Installer);
                break;
            }
            match by.get(&up) {
                Some(q) if is_installer(&q.info.name) || q.info.name.eq_ignore_ascii_case("cmd.exe") => up = q.parent,
                _ => break,
            }
        }
    }
    out
}

#[cfg(test)]
pub(super) fn proc(pid: u32, parent: u32, image: &str) -> ClientProc {
    let name = image.rsplit(['\\', '/']).next().unwrap_or("").to_string();
    ClientProc { info: hex_platform::ProcInfo { pid, name, image: Some(image.into()) }, parent }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clients_are_known_by_name_and_folder() {
        let ps = [
            proc(1, 0, r"C:\Program Files (x86)\Steam\steam.exe"),
            proc(2, 1, r"C:\Program Files (x86)\Steam\bin\cef\cef.win7x64\steamwebhelper.exe"),
            proc(3, 0, r"C:\Users\x\Downloads\steam.exe"),
            proc(4, 1, r"D:\Steam\steamapps\common\Fake\steam.exe"),
            proc(5, 0, r"C:\Windows\explorer.exe"),
            proc(6, 0, r"D:\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"),
        ];
        let r = roles(Source::Steam, &ps);
        assert_eq!((r.len(), r.get(&1), r.get(&2)), (2, Some(&Role::Client), Some(&Role::Client)));
        assert_eq!(roles(Source::Epic, &ps).into_keys().collect::<Vec<_>>(), [6]);
        assert!(roles(Source::Custom, &ps).is_empty());
        // Linux: the usual folder, Debian's package, Flatpak; and a game that Steam started
        let linux = [
            proc(1, 0, "/home/x/.local/share/Steam/ubuntu12_32/steam"),
            proc(2, 1, "/home/x/.steam/debian-installation/ubuntu12_64/steamwebhelper"),
            proc(3, 0, "/home/x/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamrt64/steam"),
            proc(4, 1, "/home/x/.local/share/Steam/steamapps/common/Fake/steam"),
            proc(5, 0, "/home/x/.itch/app-26.1.9/itch"),
        ];
        let mut pids: Vec<u32> = roles(Source::Steam, &linux).into_keys().collect();
        pids.sort_unstable();
        assert_eq!(pids, [1, 2, 3]);
        assert_eq!(roles(Source::Itch, &linux).into_keys().collect::<Vec<_>>(), [5]);
        let xbox = [proc(1, 0, r"C:\Program Files\WindowsApps\Microsoft.GamingApp_2612.1001_x64__8wekyb3d8bbwe\XboxPcApp.exe")];
        assert_eq!(roles(Source::Xbox, &xbox).len(), 1);
        let mac = [
            proc(1, 0, "/Users/x/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/steam_osx"),
            proc(
                2,
                1,
                "/Users/x/Library/Application Support/Steam/Steam.AppBundle/Steam/Contents/MacOS/Frameworks/Steam Helper.app/Contents/MacOS/Steam Helper",
            ),
            proc(3, 1, "/Users/x/Library/Application Support/Steam/steamapps/common/Hades/Hades.app/Contents/MacOS/Hades"),
            proc(4, 0, "/Users/x/Applications/CrossOver/Steam.app/Contents/MacOS/Menu Helper"),
        ];
        let r = roles(Source::Steam, &mac);
        assert!(r.len() == 2 && r.contains_key(&1) && r.contains_key(&2), "{r:?}");
        let mut unknown = ps[0].clone();
        unknown.info.image = None;
        assert!(roles(Source::Steam, &[unknown]).is_empty());
    }

    #[test]
    fn a_client_is_known_whichever_game_it_came_for() {
        let of = |image| client_of(&proc(1, 0, image));
        assert_eq!(of(r"C:\Program Files\Rockstar Games\Launcher\Launcher.exe"), Some(Source::Rockstar));
        assert_eq!(of(r"C:\Program Files\Rockstar Games\Launcher\LauncherPatcher.exe"), Some(Source::Rockstar));
        assert_eq!(of(r"C:\Program Files\HoYoPlay\launcher.exe"), Some(Source::Hoyoplay));
        assert_eq!(of(r"C:\Program Files\Electronic Arts\EA Desktop\EA Desktop\EADesktop.exe"), Some(Source::Ea));
        assert_eq!(of(r"C:\ProgramData\Wargaming.net\GameCenter\wgc.exe"), Some(Source::Wargaming));
        assert_eq!(of(r"D:\Steam\steamapps\common\Grand Theft Auto V\PlayGTAV.exe"), None, "the game itself");
        assert_eq!(of(r"D:\Games\Some Game\launcher.exe"), None);
    }

    #[test]
    fn installers_count_only_when_the_client_started_them() {
        let ps = [
            proc(1, 0, r"C:\Steam\steam.exe"),
            proc(10, 1, r"D:\Steam\steamapps\common\Steamworks Shared\_CommonRedist\vcredist\2022\VC_redist.x64.exe"),
            proc(11, 10, r"C:\Windows\Temp\{A}\.be\VC_redist.x64.exe"),
            proc(12, 5, r"C:\Users\x\Downloads\OtherSetup.exe"),
            proc(13, 1, r"D:\Steam\steamapps\common\Game\EasyAntiCheat\EasyAntiCheat_Setup.exe"),
            proc(14, 1, r"D:\Steam\steamapps\common\Game\Game.exe"),
            proc(15, 14, r"D:\Steam\steamapps\common\Game\updater_setup.exe"),
        ];
        let r = roles(Source::Steam, &ps);
        let mut got: Vec<_> = r.iter().filter(|x| *x.1 == Role::Installer).map(|x| *x.0).collect();
        got.sort_unstable();
        assert_eq!(got, [10, 11], "not a stranger's, not the anti-cheat's, not one a game started");
        assert!(roles(Source::Steam, &ps[1..]).is_empty(), "no client, nothing to follow");
    }
}
