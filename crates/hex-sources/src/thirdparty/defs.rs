//! The table of launchers. Adding a launcher, or a whole game family, is adding rows here: nothing else changes (no engine, no UI code).
//!
//! Path templates use `/` and these tokens, expanded per OS (a rule whose token is unknown on this OS is skipped):
//! `{home}` `{roaming}` (%APPDATA%) `{local}` (%LOCALAPPDATA%) `{pf}` `{pf86}` (Program Files) `{pd}` (ProgramData).

/// One way to find a launcher.
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    /// A file (an `.exe`, a binary, or a `.jar` that needs Java).
    Exe(&'static str),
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

use Rule::{Appx, Bundle, Desktop, Exe, Flatpak, Glob, Uninstall};

/// Every game family with third-party launchers. Today: Minecraft.
pub const GROUPS: &[GroupDef] = &[GroupDef { id: "minecraft", name: "Minecraft", launchers: MINECRAFT }];

const MINECRAFT: &[LauncherDef] = &[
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
        macos: Plat { rules: &[Bundle("Minecraft.app"), Bundle("Minecraft Launcher.app")], ..NONE },
    },
    LauncherDef {
        id: "tlauncher",
        name: "TLauncher",
        windows: Plat {
            rules: &[
                Exe("{roaming}/.minecraft/TLauncher.exe"),
                Exe("{roaming}/.tlauncher/TLauncher.exe"),
                Exe("{local}/Programs/TLauncher/TLauncher.exe"),
                Exe("{pf}/TLauncher/TLauncher.exe"),
                Uninstall { name: "TLauncher", exe: "TLauncher.exe" },
                Exe("{roaming}/.minecraft/TLauncher.jar"),
                Exe("{roaming}/.tlauncher/TLauncher.jar"),
            ],
            loose: &[
                Glob("{home}/Downloads/TLauncher*.exe"),
                Glob("{home}/Desktop/TLauncher*.exe"),
                Glob("{home}/Downloads/TLauncher*.jar"),
                Glob("{home}/Desktop/TLauncher*.jar"),
                Glob("{roaming}/.minecraft/TLauncher*.jar"),
            ],
            proof: &["{roaming}/.tlauncher", "{roaming}/.minecraft/TlauncherProfiles.json", "{roaming}/.minecraft/tlauncher_profiles.json"],
        },
        linux: Plat {
            rules: &[Desktop("tlauncher"), Exe("{home}/.minecraft/TLauncher.jar"), Exe("{home}/.tlauncher/TLauncher.jar")],
            loose: &[
                Glob("{home}/Downloads/TLauncher*.jar"),
                Glob("{home}/Desktop/TLauncher*.jar"),
                Glob("{home}/TLauncher/TLauncher*.jar"),
                Glob("{home}/.minecraft/TLauncher*.jar"),
            ],
            proof: &["{home}/.tlauncher", "{home}/.minecraft/TlauncherProfiles.json", "{home}/.minecraft/tlauncher_profiles.json"],
        },
        macos: Plat {
            rules: &[Bundle("TLauncher.app"), Exe("{home}/.minecraft/TLauncher.jar")],
            loose: &[Glob("{home}/Downloads/TLauncher*.jar"), Glob("{home}/Desktop/TLauncher*.jar"), Glob("{home}/Applications/TLauncher*.jar")],
            proof: &["{home}/.tlauncher", "{home}/Library/Application Support/minecraft/TlauncherProfiles.json"],
        },
    },
    LauncherDef {
        id: "prism",
        name: "Prism Launcher",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/PrismLauncher/prismlauncher.exe"),
                Exe("{pf}/PrismLauncher/prismlauncher.exe"),
                Exe("{home}/scoop/apps/prismlauncher/current/prismlauncher.exe"),
                Uninstall { name: "Prism Launcher", exe: "prismlauncher.exe" },
            ],
            ..NONE
        },
        linux: Plat {
            rules: &[
                Desktop("org.prismlauncher.PrismLauncher"),
                Flatpak("org.prismlauncher.PrismLauncher"),
                Exe("/usr/bin/prismlauncher"),
                Exe("/usr/local/bin/prismlauncher"),
                Desktop("prismlauncher"),
            ],
            ..NONE
        },
        macos: Plat { rules: &[Bundle("Prism Launcher.app"), Bundle("PrismLauncher.app")], ..NONE },
    },
    LauncherDef {
        id: "multimc",
        name: "MultiMC",
        windows: Plat {
            rules: &[
                Exe("{home}/MultiMC/MultiMC.exe"),
                Exe("{local}/MultiMC/MultiMC.exe"),
                Exe("{roaming}/MultiMC/MultiMC.exe"),
                Exe("{pf}/MultiMC/MultiMC.exe"),
                Uninstall { name: "MultiMC", exe: "MultiMC.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("multimc"), Exe("{home}/.local/share/multimc/MultiMC"), Exe("/opt/multimc/MultiMC"), Exe("/usr/bin/multimc")], ..NONE },
        macos: Plat { rules: &[Bundle("MultiMC.app")], ..NONE },
    },
    LauncherDef {
        id: "polymc",
        name: "PolyMC",
        windows: Plat {
            rules: &[Exe("{local}/Programs/PolyMC/polymc.exe"), Exe("{pf}/PolyMC/polymc.exe"), Uninstall { name: "PolyMC", exe: "polymc.exe" }],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("org.polymc.PolyMC"), Flatpak("org.polymc.PolyMC"), Exe("/usr/bin/polymc")], ..NONE },
        macos: Plat { rules: &[Bundle("PolyMC.app")], ..NONE },
    },
    LauncherDef {
        id: "atlauncher",
        name: "ATLauncher",
        windows: Plat {
            rules: &[
                Exe("{roaming}/ATLauncher/ATLauncher.exe"),
                Exe("{local}/Programs/ATLauncher/ATLauncher.exe"),
                Uninstall { name: "ATLauncher", exe: "ATLauncher.exe" },
            ],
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
            loose: &[Glob("{home}/Downloads/ATLauncher*.jar"), Glob("{home}/ATLauncher/ATLauncher*.jar")],
            proof: &["{home}/.local/share/ATLauncher", "{home}/.local/share/atlauncher", "{home}/.config/ATLauncher"],
        },
        macos: Plat {
            rules: &[Bundle("ATLauncher.app")],
            loose: &[Glob("{home}/Downloads/ATLauncher*.jar")],
            proof: &["{home}/Library/Application Support/ATLauncher"],
        },
    },
    LauncherDef {
        id: "gdlauncher",
        name: "GDLauncher",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/gdlauncher_next/GDLauncher.exe"),
                Exe("{local}/Programs/@gddesktop/GDLauncher.exe"),
                Exe("{local}/Programs/GDLauncher/GDLauncher.exe"),
                Exe("{local}/Programs/GDLauncher Carbon/GDLauncher Carbon.exe"),
                Uninstall { name: "GDLauncher", exe: "GDLauncher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("gdlauncher"), Desktop("gdlauncher_next"), Flatpak("org.gdlauncher.GDLauncher")], ..NONE },
        macos: Plat { rules: &[Bundle("GDLauncher.app"), Bundle("GDLauncher Carbon.app")], ..NONE },
    },
    LauncherDef {
        id: "curseforge",
        name: "CurseForge",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/CurseForge Windows/CurseForge.exe"),
                Exe("{pf}/CurseForge/CurseForge.exe"),
                Uninstall { name: "CurseForge", exe: "CurseForge.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("curseforge")], ..NONE },
        macos: Plat { rules: &[Bundle("CurseForge.app")], ..NONE },
    },
    LauncherDef {
        id: "modrinth",
        name: "Modrinth App",
        windows: Plat { rules: &[Exe("{local}/Modrinth App/Modrinth App.exe"), Uninstall { name: "Modrinth App", exe: "Modrinth App.exe" }], ..NONE },
        linux: Plat { rules: &[Desktop("modrinth-app"), Desktop("ModrinthApp"), Flatpak("com.modrinth.ModrinthApp")], ..NONE },
        macos: Plat { rules: &[Bundle("Modrinth App.app")], ..NONE },
    },
    LauncherDef {
        id: "sklauncher",
        name: "SKLauncher",
        windows: Plat {
            rules: &[Uninstall { name: "SKLauncher", exe: "SKlauncher.exe" }],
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
            rules: &[Desktop("sklauncher")],
            loose: &[Glob("{home}/Downloads/SKlauncher*.jar"), Glob("{home}/Desktop/SKlauncher*.jar"), Glob("{home}/SKlauncher/SKlauncher*.jar")],
            proof: &[],
        },
        macos: Plat {
            rules: &[Bundle("SKLauncher.app")],
            loose: &[Glob("{home}/Downloads/SKlauncher*.jar"), Glob("{home}/Desktop/SKlauncher*.jar")],
            proof: &[],
        },
    },
    LauncherDef {
        id: "lunar",
        name: "Lunar Client",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/lunarclient/Lunar Client.exe"),
                Exe("{pf}/Lunar Client/Lunar Client.exe"),
                Uninstall { name: "Lunar Client", exe: "Lunar Client.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("lunarclient"), Desktop("lunar-client"), Exe("/opt/lunarclient/lunarclient")], ..NONE },
        macos: Plat { rules: &[Bundle("Lunar Client.app")], ..NONE },
    },
    LauncherDef {
        id: "badlion",
        name: "Badlion Client",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/badlion-client/Badlion Client.exe"),
                Exe("{pf}/Badlion Client/Badlion Client.exe"),
                Uninstall { name: "Badlion", exe: "Badlion Client.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("badlion-client"), Desktop("badlion")], ..NONE },
        macos: Plat { rules: &[Bundle("Badlion Client.app")], ..NONE },
    },
    LauncherDef {
        id: "feather",
        name: "Feather Client",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/Feather Launcher/Feather Launcher.exe"),
                Exe("{local}/Programs/feather-launcher/Feather Launcher.exe"),
                Uninstall { name: "Feather", exe: "Feather Launcher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("feather-launcher"), Desktop("feather")], ..NONE },
        macos: Plat { rules: &[Bundle("Feather Launcher.app"), Bundle("Feather Client.app")], ..NONE },
    },
    LauncherDef {
        id: "labymod",
        name: "LabyMod Launcher",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/labymodlauncher/LabyMod Launcher.exe"),
                Exe("{local}/Programs/LabyMod Launcher/LabyMod Launcher.exe"),
                Uninstall { name: "LabyMod", exe: "LabyMod Launcher.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("labymodlauncher"), Desktop("labymod-launcher")], ..NONE },
        macos: Plat { rules: &[Bundle("LabyMod Launcher.app")], ..NONE },
    },
    LauncherDef {
        id: "technic",
        name: "Technic Launcher",
        windows: Plat {
            rules: &[Exe("{roaming}/.technic/TechnicLauncher.exe"), Uninstall { name: "Technic Launcher", exe: "TechnicLauncher.exe" }],
            loose: &[
                Glob("{home}/Downloads/TechnicLauncher*.exe"),
                Glob("{home}/Desktop/TechnicLauncher*.exe"),
                Glob("{home}/Downloads/TechnicLauncher*.jar"),
                Glob("{home}/Desktop/TechnicLauncher*.jar"),
            ],
            proof: &["{roaming}/.technic"],
        },
        linux: Plat {
            rules: &[Desktop("technic-launcher")],
            loose: &[Glob("{home}/Downloads/TechnicLauncher*.jar"), Glob("{home}/Desktop/TechnicLauncher*.jar")],
            proof: &["{home}/.technic"],
        },
        macos: Plat { rules: &[Bundle("TechnicLauncher.app")], loose: &[Glob("{home}/Downloads/TechnicLauncher*.jar")], proof: &["{home}/.technic"] },
    },
    LauncherDef {
        id: "ftb",
        name: "FTB App",
        windows: Plat {
            rules: &[
                Exe("{local}/Programs/FTB Electron App/FTB Electron App.exe"),
                Exe("{local}/Programs/ftb-app/FTB App.exe"),
                Uninstall { name: "FTB App", exe: "FTB App.exe" },
            ],
            ..NONE
        },
        linux: Plat { rules: &[Desktop("ftb-app"), Desktop("ftb-electron-app")], ..NONE },
        macos: Plat { rules: &[Bundle("FTB App.app"), Bundle("FTB Electron App.app")], ..NONE },
    },
];
