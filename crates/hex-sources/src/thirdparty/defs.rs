//! The table of launchers. Adding a launcher, or a whole game family, is adding rows here: nothing else changes (no engine, no UI code).
//!
//! Path templates use `/` and these tokens, expanded per OS (a rule whose token is unknown on this OS is skipped):
//! `{home}` `{roaming}` (%APPDATA%) `{local}` (%LOCALAPPDATA%) `{pf}` `{pf86}` (Program Files) `{pd}` (ProgramData).

/// One way to find a launcher.
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// A file (an `.exe`, a binary, or a `.jar` that needs Java).
    Exe(&'static str),
    /// The same, started with arguments.
    With(&'static str, &'static [&'static str]),
    /// Windows: the program registered for links of this scheme, when it has this file name. For a program whose folder changes with
    /// every version.
    Handler { scheme: &'static str, exe: &'static str },
    /// `<folder>/<pattern>` with one `*` in the file name; the newest name wins. Installers (`*install*`, `*setup*`) never match.
    Glob(&'static str),
    /// Windows: an Uninstall entry whose DisplayName contains `name`; `exe` is the file inside its folder (or the one named by DisplayIcon).
    Uninstall { name: &'static str, exe: &'static str },
    /// Windows: a Microsoft Store / Xbox app package (`family` as `Publisher.Name_<publisher id>`, `app` its application id).
    Appx { family: &'static str, app: &'static str },
    /// Linux: a Flatpak application id (system or user installation).
    Flatpak(&'static str),
    /// Linux: a `.desktop` entry id (`prismlauncher` for `prismlauncher.desktop`); started through its `Exec` line.
    Desktop(&'static str),
    /// macOS: an app bundle in `/Applications` or `~/Applications`.
    Bundle(&'static str),
}

/// The rules of one launcher on one OS.
#[derive(Debug, Clone, Copy)]
pub struct Plat {
    /// Proof by themselves: the launcher is there when one hits.
    pub rules: &'static [Rule],
    /// Loose files (a jar in Downloads): count only when one of `proof` exists (the launcher's own data folder) - or when `proof` is empty.
    pub loose: &'static [Rule],
    pub proof: &'static [&'static str],
}

pub const NONE: Plat = Plat { rules: &[], loose: &[], proof: &[] };

#[derive(Debug, Clone, Copy)]
pub struct LauncherDef {
    pub id: &'static str,
    pub name: &'static str,
    pub windows: Plat,
    pub linux: Plat,
    pub macos: Plat,
}

#[derive(Debug, Clone, Copy)]
pub struct GroupDef {
    pub id: &'static str,
    pub name: &'static str,
    /// In this order: the first found is the default.
    pub launchers: &'static [LauncherDef],
}

use Rule::{Appx, Bundle, Desktop, Exe, Flatpak, Glob, Handler, Uninstall, With};

/// Every game family with third-party launchers.
pub const GROUPS: &[GroupDef] =
    &[GroupDef { id: "minecraft", name: "Minecraft", launchers: MINECRAFT }, GroupDef { id: "roblox", name: "Roblox", launchers: ROBLOX }];

// Roblox itself and the bootstrappers people start it with. Whichever was used last owns the `roblox-player` scheme, and its own client lies in
// a folder named after its version (`%LOCALAPPDATA%\Roblox\Versions\version-<hash>`), so the scheme's program is the way to find it.
const ROBLOX: &[LauncherDef] = &[
    // https://github.com/bloxstraplabs/bloxstrap (MIT) Utility/WindowsRegistry.cs (scheme `roblox-player`), AppData/RobloxPlayerData.cs
    // (RobloxPlayerBeta.exe); Homebrew cask `roblox` (Roblox.app); Flathub org.vinegarhq.Sober, the way to play it on Linux
    LauncherDef {
        id: "roblox",
        name: "Roblox",
        windows: Plat { rules: &[Handler { scheme: "roblox-player", exe: "RobloxPlayerBeta.exe" }], ..NONE },
        linux: Plat { rules: &[Flatpak("org.vinegarhq.Sober")], ..NONE },
        macos: Plat { rules: &[Bundle("Roblox.app")], ..NONE },
    },
    // the same repository: Installer.cs (%LOCALAPPDATA%\Bloxstrap), LaunchSettings.cs (`-player`; without it a menu opens)
    LauncherDef {
        id: "bloxstrap",
        name: "Bloxstrap",
        windows: Plat { rules: &[With("{local}/Bloxstrap/Bloxstrap.exe", &["-player"])], ..NONE },
        linux: NONE,
        macos: NONE,
    },
    // https://github.com/fishstrap/fishstrap (MIT), a fork of Bloxstrap with the same installer and switches
    LauncherDef {
        id: "fishstrap",
        name: "Fishstrap",
        windows: Plat { rules: &[With("{local}/Fishstrap/Fishstrap.exe", &["-player"])], ..NONE },
        linux: NONE,
        macos: NONE,
    },
];

// Sources behind the paths (checked, not remembered): the microsoft/winget-pkgs manifests (installer type, scope, DefaultInstallLocation,
// DisplayName), the launchers' own repositories (installer scripts, electron-builder / Tauri configs), Flathub app ids, Homebrew cask app
// bundles and AUR packaging. The `Uninstall` rule is the safety net for installs in a folder of the user's choice.
const MINECRAFT: &[LauncherDef] = &[
    // microsoft/winget-pkgs Mojang.MinecraftLauncher (MSI, machine scope), Microsoft Store 9PGW18NPBZV5 (family
    // Microsoft.4297127D64EC6_8wekyb3d8bbwe), https://minecraft.wiki/w/Minecraft_Launcher, Flathub com.mojang.Minecraft (unofficial),
    // Snap mc-installer, Homebrew cask `minecraft` (Minecraft.app)
    LauncherDef {
        id: "minecraft-launcher",
        name: "Minecraft Launcher",
        windows: Plat {
            rules: &[
                Exe("{pf86}/Minecraft Launcher/MinecraftLauncher.exe"),
                Exe("{pf}/Minecraft Launcher/MinecraftLauncher.exe"),
                Uninstall { name: "Minecraft Launcher", exe: "MinecraftLauncher.exe" },
                Appx { family: "Microsoft.4297127D64EC6_8wekyb3d8bbwe", app: "Minecraft" },
            ],
            ..NONE
        },
        linux: Plat {
            rules: &[
                Exe("/opt/minecraft-launcher/minecraft-launcher"),
                Exe("/usr/bin/minecraft-launcher"),
                Desktop("minecraft-launcher"),
                Flatpak("com.mojang.Minecraft"),
                Exe("/snap/bin/mc-installer"),
            ],
            ..NONE
        },
        macos: Plat { rules: &[Bundle("Minecraft.app")], ..NONE },
    },
    // https://tlauncher.org; the installer puts TLauncher.exe / TLauncher.jar into %APPDATA%\.minecraft and keeps its data in .tlauncher;
    // Flathub ch.tlaun.TL, AUR `tlauncher` (org.tlauncher.desktop). No Homebrew cask.
    LauncherDef {
        id: "tlauncher",
        name: "TLauncher",
        windows: Plat {
            rules: &[
                Exe("{roaming}/.minecraft/TLauncher.exe"),
                Uninstall { name: "TLauncher", exe: "TLauncher.exe" },
                Exe("{roaming}/.minecraft/TLauncher.jar"),
            ],
            loose: &[
                Glob("{home}/Downloads/TLauncher*.exe"),
                Glob("{home}/Desktop/TLauncher*.exe"),
                Glob("{home}/Downloads/TLauncher*.jar"),
                Glob("{home}/Desktop/TLauncher*.jar"),
            ],
            proof: &["{roaming}/.tlauncher", "{roaming}/.minecraft/TlauncherProfiles.json", "{roaming}/.minecraft/tlauncher_profiles.json"],
        },
        linux: Plat {
            rules: &[Flatpak("ch.tlaun.TL"), Desktop("org.tlauncher"), Exe("{home}/.minecraft/TLauncher.jar")],
            loose: &[Glob("{home}/Downloads/TLauncher*.jar"), Glob("{home}/Desktop/TLauncher*.jar"), Glob("{home}/.minecraft/TLauncher*.jar")],
            proof: &["{home}/.tlauncher", "{home}/.minecraft/TlauncherProfiles.json", "{home}/.minecraft/tlauncher_profiles.json"],
        },
        macos: Plat {
            rules: &[Exe("{home}/Library/Application Support/minecraft/TLauncher.jar")],
            loose: &[Glob("{home}/Downloads/TLauncher*.jar"), Glob("{home}/Desktop/TLauncher*.jar")],
            proof: &["{home}/.tlauncher", "{home}/Library/Application Support/minecraft/TlauncherProfiles.json"],
        },
    },
    // https://github.com/PrismLauncher/PrismLauncher program_info/win_install.nsi.in (InstallDir $LOCALAPPDATA\Programs\PrismLauncher, user level),
    // winget PrismLauncher.PrismLauncher (nullsoft, user), Scoop `prismlauncher`, Flathub org.prismlauncher.PrismLauncher, Homebrew cask `prismlauncher`
    LauncherDef {
        id: "prism",
        name: "Prism Launcher",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/PrismLauncher/prismlauncher.exe"),
                Exe("{home}/scoop/apps/prismlauncher/current/prismlauncher.exe"),
                Uninstall { name: "Prism Launcher", exe: "prismlauncher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("org.prismlauncher.PrismLauncher"), Flatpak("org.prismlauncher.PrismLauncher"), Exe("/usr/bin/prismlauncher")], ..NONE },
        macos: Plat { rules: &[Bundle("Prism Launcher.app")], ..NONE },
    },
    // https://multimc.org: no installer, a zip you unpack anywhere (winget MultiMC.MultiMC unpacks it as a portable package); AUR multimc-git
    // (multimc.desktop); Homebrew cask `multimc` (MultiMC.app, disabled upstream but the bundle name is real)
    LauncherDef {
        id: "multimc",
        name: "MultiMC",
        windows: Plat {
            rules: &[
                Exe("{local}/Microsoft/WinGet/Packages/MultiMC.MultiMC_Microsoft.Winget.Source_8wekyb3d8bbwe/MultiMC/MultiMC.exe"),
                Exe("{home}/MultiMC/MultiMC.exe"),
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("multimc")], ..NONE },
        macos: Plat { rules: &[Bundle("MultiMC.app")], ..NONE },
    },
    // https://github.com/PolyMC/PolyMC (binary `polymc`), winget PolyMC.PolyMC (nullsoft, user, %LocalAppData%\Programs\PolyMC),
    // Flathub org.polymc.PolyMC
    LauncherDef {
        id: "polymc",
        name: "PolyMC",
        windows: Plat { rules: &[Exe("{local}/Programs/PolyMC/polymc.exe"), Uninstall { name: "PolyMC", exe: "polymc.exe" }], ..NONE },
        linux: Plat { rules: &[Desktop("org.polymc.PolyMC"), Flatpak("org.polymc.PolyMC"), Exe("/usr/bin/polymc")], ..NONE },
        macos: Plat { rules: &[Bundle("PolyMC.app")], ..NONE },
    },
    // https://github.com/ATLauncher/ATLauncher packaging/windows-setup/installer.iss (DefaultDirName {userappdata}\ATLauncher, ATLauncher.exe,
    // DisplayName "ATLauncher Setup"), packaging/linux/_common/atlauncher.desktop, Flathub com.atlauncher.ATLauncher, Homebrew cask `atlauncher`
    LauncherDef {
        id: "atlauncher",
        name: "ATLauncher",
        windows: Plat {
            rules: &[Exe("{roaming}/ATLauncher/ATLauncher.exe"), Uninstall { name: "ATLauncher", exe: "ATLauncher.exe" }],
            loose: &[
                Glob("{home}/Downloads/ATLauncher*.exe"),
                Glob("{home}/Desktop/ATLauncher*.exe"),
                Glob("{home}/Downloads/ATLauncher*.jar"),
                Glob("{home}/Desktop/ATLauncher*.jar"),
            ],
            proof: &["{roaming}/ATLauncher"],
        },
        linux: Plat {
            rules: &[Flatpak("com.atlauncher.ATLauncher"), Desktop("atlauncher")],
            loose: &[Glob("{home}/Downloads/ATLauncher*.jar")],
            proof: &["{home}/.local/share/ATLauncher", "{home}/.local/share/atlauncher", "{home}/.config/ATLauncher"],
        },
        macos: Plat {
            rules: &[Bundle("ATLauncher.app")],
            loose: &[Glob("{home}/Downloads/ATLauncher*.jar")],
            proof: &["{home}/Library/Application Support/ATLauncher"],
        },
    },
    // https://github.com/gorilla-devs/GDLauncher (v1.1.30: electron-builder, oneClick per-user, package name `gdlauncher`) and GDLauncher-Carbon
    // (apps/desktop/.electron-builder.config.cjs: package `@gd/desktop` -> folder / desktopName `@gddesktop`); winget GorillaDevs.GDLauncher
    // (DisplayName "GDLauncher <version>"); Homebrew cask `gdlauncher`. No Flathub app.
    LauncherDef {
        id: "gdlauncher",
        name: "GDLauncher",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/gdlauncher/GDLauncher.exe"),
                Exe("{local}/Programs/@gddesktop/GDLauncher.exe"),
                Uninstall { name: "GDLauncher", exe: "GDLauncher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("gdlauncher"), Desktop("@gddesktop")], ..NONE },
        macos: Plat { rules: &[Bundle("GDLauncher.app")], ..NONE },
    },
    // winget Overwolf.CurseForge (nullsoft, both machine and user installers), Flathub com.overwolf.curseforge, AUR `curseforge`,
    // Homebrew cask `curseforge` (CurseForge.app). The per-user folder is the one CurseForge's installer is reported to use; the Uninstall
    // entry covers a machine-wide install.
    LauncherDef {
        id: "curseforge",
        name: "CurseForge",
        windows: Plat { rules: &[Exe("{local}/Programs/CurseForge Windows/CurseForge.exe"), Uninstall { name: "CurseForge", exe: "CurseForge.exe" }], ..NONE },
        linux: Plat { rules: &[Flatpak("com.overwolf.curseforge"), Desktop("curseforge"), Exe("/usr/bin/curseforge")], ..NONE },
        macos: Plat { rules: &[Bundle("CurseForge.app")], ..NONE },
    },
    // https://github.com/modrinth/code apps/app/tauri.conf.json (Tauri 2, NSIS installMode currentUser, productName "Modrinth App"): the
    // Tauri NSIS template installs a per-user app into $LOCALAPPDATA\<productName> (NOT ...\Programs\); winget Modrinth.ModrinthApp
    // DefaultInstallLocation says the same. Linux: Tauri deb `<productName>.desktop`, AUR modrinth-app, Flathub com.modrinth.ModrinthApp;
    // Homebrew cask `modrinth` (Modrinth App.app).
    LauncherDef {
        id: "modrinth",
        name: "Modrinth App",
        windows: Plat { rules: &[Exe("{local}/Modrinth App/Modrinth App.exe"), Uninstall { name: "Modrinth App", exe: "Modrinth App.exe" }], ..NONE },
        linux: Plat { rules: &[Flatpak("com.modrinth.ModrinthApp"), Desktop("Modrinth App"), Desktop("modrinth-app")], ..NONE },
        macos: Plat { rules: &[Bundle("Modrinth App.app")], ..NONE },
    },
    // https://skmedix.pl (Windows .exe / .jar, macOS dmg, Linux .jar: no fixed install folder, so a download next to nothing else counts),
    // AUR sklauncher-bin (/usr/bin/sklauncher, sklauncher.desktop)
    LauncherDef {
        id: "sklauncher",
        name: "SKLauncher",
        windows: Plat {
            rules: &[],
            loose: &[
                Glob("{home}/Downloads/SKlauncher*.exe"),
                Glob("{home}/Desktop/SKlauncher*.exe"),
                Glob("{home}/Downloads/SKlauncher*.jar"),
                Glob("{home}/Desktop/SKlauncher*.jar"),
                Glob("{roaming}/.minecraft/SKlauncher*.jar"),
            ],
            proof: &[],
        },
        linux: Plat {
            rules: &[Desktop("sklauncher"), Exe("/usr/bin/sklauncher")],
            loose: &[Glob("{home}/Downloads/SKlauncher*.jar"), Glob("{home}/Desktop/SKlauncher*.jar")],
            proof: &[],
        },
        macos: Plat { rules: &[], loose: &[Glob("{home}/Downloads/SKlauncher*.jar"), Glob("{home}/Desktop/SKlauncher*.jar")], proof: &[] },
    },
    // winget Moonsworth.LunarClient (nullsoft; electron-builder per-user folder is the package name `lunarclient`), Flathub
    // com.lunarclient.LunarClient, AUR `lunarclient` (/usr/bin/lunarclient), Homebrew cask `lunar-client` (Lunar Client.app)
    LauncherDef {
        id: "lunar",
        name: "Lunar Client",
        windows: Plat { rules: &[Exe("{local}/Programs/lunarclient/Lunar Client.exe"), Uninstall { name: "Lunar Client", exe: "Lunar Client.exe" }], ..NONE },
        linux: Plat { rules: &[Flatpak("com.lunarclient.LunarClient"), Desktop("lunarclient"), Exe("/usr/bin/lunarclient")], ..NONE },
        macos: Plat { rules: &[Bundle("Lunar Client.app")], ..NONE },
    },
    // winget Badlion.BadlionClient (nullsoft, no fixed scope: Program Files or the per-user Programs folder), Homebrew cask `badlion-client`
    // (Badlion Client.app). The Linux build is an AppImage: no id to look for.
    LauncherDef {
        id: "badlion",
        name: "Badlion Client",
        windows: Plat {
            rules: &[
                Exe("{pf}/Badlion Client/Badlion Client.exe"),
                Exe("{local}/Programs/Badlion Client/Badlion Client.exe"),
                Uninstall { name: "Badlion Client", exe: "Badlion Client.exe" },
            ],
            ..NONE
        },
        linux: NONE,
        macos: Plat { rules: &[Bundle("Badlion Client.app")], ..NONE },
    },
    // "Feather Launcher" of Digital Ingot (electron-builder: updater folder %LOCALAPPDATA%\feather-launcher-updater, data in %APPDATA%\Feather
    // Launcher; per-user folder = package name `feather-launcher`, per-machine = Program Files\Feather Launcher). The Homebrew cask `feather`
    // is Feather Wallet, NOT this one; no Flathub app.
    LauncherDef {
        id: "feather",
        name: "Feather Client",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/feather-launcher/Feather Launcher.exe"),
                Exe("{pf}/Feather Launcher/Feather Launcher.exe"),
                Uninstall { name: "Feather Launcher", exe: "Feather Launcher.exe" },
            ],
            ..NONE
        },
        linux: NONE,
        macos: NONE,
    },
    // winget LabyMediaGmbH.LabyModLauncher (nullsoft, user scope, PackageName "LabyMod Launcher"), Flathub net.labymod.LabyMod ("Laby
    // Launcher"), Homebrew cask `labymod` (Laby Launcher.app). Launcher 2.x was a Squirrel app in %LOCALAPPDATA%\labymodlauncher.
    LauncherDef {
        id: "labymod",
        name: "LabyMod Launcher",
        windows: Plat {
            rules: &[
                Exe("{local}/labymodlauncher/LabyModLauncher.exe"),
                Uninstall { name: "LabyMod Launcher", exe: "LabyMod Launcher.exe" },
                Uninstall { name: "Laby Launcher", exe: "Laby Launcher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Flatpak("net.labymod.LabyMod")], ..NONE },
        macos: Plat { rules: &[Bundle("Laby Launcher.app")], ..NONE },
    },
    // https://www.technicpack.net/download: TechnicLauncher.exe / .jar is a download that runs from wherever it was saved and keeps its data
    // in %APPDATA%\.technic (~/.technic), so only a download beside that folder counts. No winget, Flathub, cask or AUR package.
    LauncherDef {
        id: "technic",
        name: "Technic Launcher",
        windows: Plat {
            rules: &[],
            loose: &[
                Glob("{home}/Downloads/TechnicLauncher*.exe"),
                Glob("{home}/Desktop/TechnicLauncher*.exe"),
                Glob("{home}/Downloads/TechnicLauncher*.jar"),
                Glob("{home}/Desktop/TechnicLauncher*.jar"),
            ],
            proof: &["{roaming}/.technic"],
        },
        linux: Plat {
            rules: &[],
            loose: &[Glob("{home}/Downloads/TechnicLauncher*.jar"), Glob("{home}/Desktop/TechnicLauncher*.jar")],
            proof: &["{home}/.technic"],
        },
        macos: Plat { rules: &[], loose: &[Glob("{home}/Downloads/TechnicLauncher*.jar")], proof: &["{home}/.technic"] },
    },
    // https://github.com/FTBTeam/FTB-App electron-builder.yml (productName "FTB Electron App", package `ftb-app`), winget FTB.App
    // (nullsoft, user, DefaultInstallLocation %LocalAppData%\Programs\ftb-app), Flathub dev.ftb.ftb-app
    LauncherDef {
        id: "ftb",
        name: "FTB App",
        windows: Plat {
            rules: &[Exe("{local}/Programs/ftb-app/FTB Electron App.exe"), Uninstall { name: "FTB Electron App", exe: "FTB Electron App.exe" }],
            ..NONE
        },
        linux: Plat { rules: &[Flatpak("dev.ftb.ftb-app"), Desktop("ftb-app")], ..NONE },
        macos: Plat { rules: &[Bundle("FTB Electron App.app")], ..NONE },
    },
];
