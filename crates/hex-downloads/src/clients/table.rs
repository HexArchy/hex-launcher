//! Where each launcher comes from. Everything a person can be sent to is written down here (docs/launchers.md has the same table with
//! how and when each line was checked); nothing is taken from the network.

use hex_core::Source;
use hex_platform::setups::Signer;
use hex_platform::Os;

/// A setup Hex may download, check and open.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Download {
    pub url: &'static str,
    /// The only hosts the address and its redirects may lead to.
    pub hosts: &'static [&'static str],
    pub signer: Signer,
    /// The name on the disk; the ending decides how the system opens it.
    pub file: &'static str,
    /// About how much it was when the table was written: shown before the download, and room is checked with it.
    pub bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Client {
    /// What the program is called by its maker.
    pub app: &'static str,
    /// The official page: opened when there is no `download`, or when that fails.
    pub page: &'static str,
    /// A program that brings the games of this store on a system without the store's own one.
    pub via: Option<Source>,
    pub download: Option<Download>,
}

const MB: u64 = 1024 * 1024;
/// No setup of today is half as large; an address that sends more is not a setup.
pub const MAX_BYTES: u64 = 700 * MB;

const fn page(app: &'static str, page: &'static str) -> Client {
    Client { app, page, via: None, download: None }
}
const fn through(s: Source, c: Client) -> Client {
    Client { via: Some(s), ..c }
}
const fn setup(app: &'static str, page: &'static str, download: Download) -> Client {
    Client { app, page, via: None, download: Some(download) }
}

const HEROIC: Client = page("Heroic Games Launcher", "https://flathub.org/apps/com.heroicgameslauncher.hgl");
const LUTRIS: Client = page("Lutris", "https://flathub.org/apps/net.lutris.Lutris");

const STEAM_HOST: &[&str] = &["cdn.akamai.steamstatic.com"];
const EPIC_HOSTS: &[&str] = &["launcher-public-service-prod06.ol.epicgames.com", "epicgames-download1.akamaized.net"];

/// `None`: nothing to get for this source on this system.
pub fn client(os: Os, s: Source) -> Option<Client> {
    match os {
        Os::Windows => windows(s),
        Os::Macos => macos(s),
        Os::Linux => linux(s),
    }
}

fn windows(s: Source) -> Option<Client> {
    let exe = |url, hosts, company, file, bytes| Download { url, hosts, signer: Signer::Company(company), file, bytes };
    Some(match s {
        Source::Steam => setup(
            "Steam",
            "https://store.steampowered.com/about",
            exe("https://cdn.akamai.steamstatic.com/client/installer/SteamSetup.exe", STEAM_HOST, "Valve Corp.", "SteamSetup.exe", 3 * MB),
        ),
        Source::Epic => setup(
            "Epic Games Launcher",
            "https://store.epicgames.com/download",
            exe(
                "https://launcher-public-service-prod06.ol.epicgames.com/launcher/api/installer/download/EpicGamesLauncherInstaller.msi",
                EPIC_HOSTS,
                "Epic Games Inc.",
                "EpicGamesLauncherInstaller.msi",
                252 * MB,
            ),
        ),
        Source::Gog => setup(
            "GOG GALAXY",
            "https://www.gog.com/galaxy",
            exe(
                "https://webinstallers.gog-statics.com/download/GOG_Galaxy_2.0.exe",
                &["webinstallers.gog-statics.com"],
                "GOG sp. z o.o",
                "GOG_Galaxy_2.0.exe",
                MB,
            ),
        ),
        Source::Ea => setup(
            "EA app",
            "https://www.ea.com/ea-app",
            exe(
                "https://origin-a.akamaihd.net/EA-Desktop-Client-Download/installer-releases/EAappInstaller.exe",
                &["origin-a.akamaihd.net"],
                "Electronic Arts, Inc.",
                "EAappInstaller.exe",
                3 * MB,
            ),
        ),
        Source::Ubisoft => setup(
            "Ubisoft Connect",
            "https://www.ubisoft.com/en-us/ubisoft-connect",
            exe(
                "https://static3.cdn.ubi.com/orbit/launcher_installer/UbisoftConnectInstaller.exe",
                &["static3.cdn.ubi.com"],
                "UBISOFT ENTERTAINMENT INC.",
                "UbisoftConnectInstaller.exe",
                251 * MB,
            ),
        ),
        Source::BattleNet => setup(
            "Battle.net",
            "https://download.battle.net",
            exe(
                "https://downloader.battle.net/download/getInstaller?os=win&installer=Battle.net-Setup.exe",
                &["downloader.battle.net"],
                "Blizzard Entertainment, Inc.",
                "Battle.net-Setup.exe",
                5 * MB,
            ),
        ),
        Source::Rockstar => setup(
            "Rockstar Games Launcher",
            "https://www.rockstargames.com/downloads",
            exe(
                "https://gamedownloads.rockstargames.com/public/installer/Rockstar-Games-Launcher.exe",
                &["gamedownloads.rockstargames.com"],
                "Rockstar Games, Inc.",
                "Rockstar-Games-Launcher.exe",
                106 * MB,
            ),
        ),
        Source::Amazon => setup(
            "Amazon Games",
            "https://gaming.amazon.com/amazon-games-app",
            exe(
                "https://download.amazongames.com/AmazonGamesSetup.exe",
                &["download.amazongames.com"],
                "Amazon.com Services LLC",
                "AmazonGamesSetup.exe",
                2 * MB,
            ),
        ),
        Source::Itch => setup(
            "itch",
            "https://itch.io/app",
            exe(
                "https://itch.io/app/download?platform=windows",
                // the last one is itch.io's own storage; when it moves, the page opens instead
                &["itch.io", "broth.itch.zone", "itchio-mirror.cb031a832f44726753d6267436f3b414.r2.cloudflarestorage.com"],
                "itch corp.",
                "itch-setup.exe",
                18 * MB,
            ),
        ),
        Source::Wargaming => setup(
            "Wargaming.net Game Center",
            "https://wargaming.net/en/wgc",
            exe(
                "https://redirect.wargaming.net/WGC/Wargaming_Game_Center_Install_EU.exe",
                &["redirect.wargaming.net", "redir.wargaming.net", "wds.wargaming.net"],
                "Wargaming Group Limited",
                "Wargaming_Game_Center_Install_EU.exe",
                5 * MB,
            ),
        ),
        Source::Lesta => setup(
            "Lesta Game Center",
            "https://lesta.ru/lgc",
            exe(
                "https://redirect.lesta.ru/LGC/lesta_game_center_install_ru.exe",
                &["redirect.lesta.ru", "redir.lesta.ru", "lds.lesta.ru"],
                "LESTA LLC",
                "lesta_game_center_install_ru.exe",
                5 * MB,
            ),
        ),
        // a program of the Microsoft Store: its page there has the button
        Source::Xbox => page("Xbox", "ms-windows-store://pdp/?ProductId=9MV0B5HZVK9Z"),
        // one setup per game and region, the client comes with the game
        Source::Riot => page("Riot Client", "https://playvalorant.com"),
        // signed by a company that nothing public ties to VK
        Source::VkPlay => page("VK Play", "https://vkplay.ru/launcher/"),
        // the address changes with every version
        Source::Hoyoplay => page("HoYoPlay", "https://hoyoplay.hoyoverse.com/"),
        Source::Legacy => page("Legacy Games Launcher", "https://legacygames.com/gameslauncher/"),
        // signed with a certificate of its own making
        Source::Indiegala => page("IndieGala Client", "https://www.indiegala.com/"),
        Source::Gamejolt => page("Game Jolt", "https://gamejolt.com/app"),
        Source::Humble => page("Humble App", "https://www.humblebundle.com/"),
        Source::Prism => page("Prism Launcher", "https://prismlauncher.org/download/"),
        Source::Hydra | Source::Heroic | Source::Lutris | Source::Crossover | Source::Thirdparty | Source::Emulators | Source::Custom => return None,
    })
}

fn macos(s: Source) -> Option<Client> {
    Some(match s {
        Source::Steam => setup(
            "Steam",
            "https://store.steampowered.com/about",
            Download {
                url: "https://cdn.akamai.steamstatic.com/client/installer/steam.dmg",
                hosts: STEAM_HOST,
                signer: Signer::Team("MXGJJ98X76"),
                file: "steam.dmg",
                bytes: 4 * MB,
            },
        ),
        Source::Epic => setup(
            "Epic Games Launcher",
            "https://store.epicgames.com/download",
            Download {
                url: "https://launcher-public-service-prod06.ol.epicgames.com/launcher/api/installer/download/EpicGamesLauncher.dmg",
                hosts: EPIC_HOSTS,
                signer: Signer::Team("96DBZ92D3Y"),
                file: "EpicGamesLauncher.dmg",
                bytes: 110 * MB,
            },
        ),
        Source::Gog => page("GOG GALAXY", "https://www.gog.com/galaxy"),
        Source::Ea => page("EA app", "https://www.ea.com/ea-app"),
        Source::BattleNet => page("Battle.net", "https://download.battle.net"),
        Source::Riot => page("Riot Client", "https://www.leagueoflegends.com"),
        Source::Itch => page("itch", "https://itch.io/app"),
        Source::Gamejolt => page("Game Jolt", "https://gamejolt.com/app"),
        Source::Prism => page("Prism Launcher", "https://prismlauncher.org/download/"),
        Source::Heroic => page("Heroic Games Launcher", "https://heroicgameslauncher.com/downloads"),
        Source::Crossover => page("CrossOver", "https://www.codeweavers.com/crossover"),
        Source::Amazon => through(Source::Heroic, page("Heroic Games Launcher", "https://heroicgameslauncher.com/downloads")),
        _ => return None,
    })
}

fn linux(s: Source) -> Option<Client> {
    Some(match s {
        Source::Steam => page("Steam", "https://flathub.org/apps/com.valvesoftware.Steam"),
        Source::Heroic => HEROIC,
        Source::Lutris => LUTRIS,
        Source::Prism => page("Prism Launcher", "https://flathub.org/apps/org.prismlauncher.PrismLauncher"),
        Source::Itch => page("itch", "https://itch.io/app"),
        Source::Gamejolt => page("Game Jolt", "https://gamejolt.com/app"),
        Source::Epic | Source::Gog | Source::Amazon => through(Source::Heroic, HEROIC),
        Source::Ea | Source::Ubisoft | Source::BattleNet | Source::Rockstar => through(Source::Lutris, LUTRIS),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_can_be_trusted() {
        for os in [Os::Windows, Os::Macos, Os::Linux] {
            for s in Source::ALL {
                let Some(c) = client(os, s) else { continue };
                assert!((c.page.starts_with("https://") || c.page.starts_with("ms-windows-store://pdp/")) && !c.app.is_empty(), "{os:?} {s:?}");
                let Some(d) = c.download else { continue };
                let host = d.url.strip_prefix("https://").unwrap().split('/').next().unwrap();
                assert_eq!(host, d.hosts[0], "{s:?}: the address is on the first host");
                assert!(d.hosts.iter().all(|h| !h.contains('*') && h.contains('.')) && d.bytes < MAX_BYTES / 2);
                let (exe, image) = (d.file.ends_with(".exe") || d.file.ends_with(".msi"), d.file.ends_with(".dmg"));
                match d.signer {
                    Signer::Company(n) => assert!(os == Os::Windows && exe && !n.is_empty()),
                    Signer::Team(t) => assert!(os == Os::Macos && image && t.len() == 10),
                }
            }
        }
    }

    /// Whoever can be signed in to, or have games in the library, can be helped to the program.
    #[test]
    fn the_large_stores_have_a_way_on_every_system_they_exist_on() {
        for s in [Source::Steam, Source::Epic, Source::Gog, Source::Itch, Source::Amazon, Source::Ea, Source::BattleNet] {
            assert!(client(Os::Windows, s).is_some_and(|c| c.download.is_some()), "{s:?}");
            assert!(client(Os::Macos, s).is_some() && client(Os::Linux, s).is_some_and(|c| c.download.is_none()), "{s:?}");
        }
        assert!(client(Os::Windows, Source::Custom).is_none());
    }
}
