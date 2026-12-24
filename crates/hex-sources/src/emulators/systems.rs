//! The consoles and computers Hex knows by name: what the quiet label says, and the names the front ends use for them.
//! No core, BIOS or game file is named here.

use super::find::Emu;

pub struct System {
    /// First part of a game's id (`ps2.shadow-of-the-colossus`). Never change one: favourites and play time hang on it.
    pub id: &'static str,
    pub name: &'static str,
    /// Folder names of ES-DE, EmulationStation, EmuDeck and RetroPie.
    pub folders: &'static [&'static str],
    /// RetroArch playlist names.
    pub playlists: &'static [&'static str],
    /// Emulators of its own that Hex can start.
    pub emus: &'static [Emu],
    /// File types of games in a folder of this system (lowercase). Empty: only games a list names (arcade sets have unreadable file names).
    pub files: &'static [&'static str],
}

const fn cart(
    id: &'static str,
    name: &'static str,
    folders: &'static [&'static str],
    playlists: &'static [&'static str],
    files: &'static [&'static str],
) -> System {
    System { id, name, folders, playlists, emus: &[], files }
}

/// Systems on discs, most with an emulator of their own.
const fn disc(
    id: &'static str,
    name: &'static str,
    folders: &'static [&'static str],
    playlists: &'static [&'static str],
    emus: &'static [Emu],
    files: &'static [&'static str],
) -> System {
    System { id, name, folders, playlists, emus, files }
}

const CD: &[&str] = &["cue", "chd", "iso", "m3u", "ccd", "mds", "img", "bin"];

pub static SYSTEMS: &[System] = &[
    disc(
        "psx",
        "PlayStation",
        &["psx", "ps1"],
        &["Sony - PlayStation"],
        &[Emu::DuckStation],
        &["cue", "chd", "iso", "m3u", "ccd", "mds", "pbp", "ecm", "img", "bin"],
    ),
    disc("ps2", "PlayStation 2", &["ps2"], &["Sony - PlayStation 2"], &[Emu::Pcsx2], &["iso", "chd", "cso", "zso", "gz", "m3u", "mdf", "img", "bin"]),
    disc("ps3", "PlayStation 3", &["ps3"], &["Sony - PlayStation 3"], &[Emu::Rpcs3], &[]),
    disc("psp", "PSP", &["psp"], &["Sony - PlayStation Portable"], &[Emu::Ppsspp], &["iso", "cso", "chd", "pbp"]),
    cart("psvita", "PS Vita", &["psvita", "vita"], &["Sony - PlayStation Vita"], &[]),
    disc("gc", "GameCube", &["gc", "gamecube", "ngc"], &["Nintendo - GameCube"], &[Emu::Dolphin], &["iso", "gcm", "rvz", "gcz", "ciso", "wia", "tgc", "m3u"]),
    disc("wii", "Wii", &["wii"], &["Nintendo - Wii"], &[Emu::Dolphin], &["iso", "wbfs", "rvz", "gcz", "ciso", "wia", "wad", "m3u"]),
    disc("wiiu", "Wii U", &["wiiu"], &["Nintendo - Wii U"], &[Emu::Cemu], &["wua", "wud", "wux"]),
    disc("switch", "Nintendo Switch", &["switch"], &["Nintendo - Nintendo Switch"], &[Emu::Ryujinx], &["nsp", "xci"]),
    cart("nes", "NES", &["nes", "famicom"], &["Nintendo - Nintendo Entertainment System"], &["nes", "unf", "unif", "zip", "7z"]),
    cart("fds", "Famicom Disk System", &["fds"], &["Nintendo - Family Computer Disk System"], &["fds", "zip", "7z"]),
    cart(
        "snes",
        "Super Nintendo",
        &["snes", "sfc", "snesna"],
        &["Nintendo - Super Nintendo Entertainment System", "Nintendo - Satellaview"],
        &["sfc", "smc", "fig", "swc", "bs", "zip", "7z"],
    ),
    cart("n64", "Nintendo 64", &["n64", "n64dd"], &["Nintendo - Nintendo 64", "Nintendo - Nintendo 64DD"], &["z64", "n64", "v64", "ndd", "zip", "7z"]),
    cart("gb", "Game Boy", &["gb"], &["Nintendo - Game Boy"], &["gb", "zip", "7z"]),
    cart("gbc", "Game Boy Color", &["gbc"], &["Nintendo - Game Boy Color"], &["gbc", "gb", "zip", "7z"]),
    cart("gba", "Game Boy Advance", &["gba"], &["Nintendo - Game Boy Advance"], &["gba", "zip", "7z"]),
    cart("nds", "Nintendo DS", &["nds", "ds"], &["Nintendo - Nintendo DS", "Nintendo - Nintendo DSi"], &["nds", "dsi", "zip", "7z"]),
    cart("3ds", "Nintendo 3DS", &["n3ds", "3ds"], &["Nintendo - Nintendo 3DS"], &["3ds", "cci", "cxi", "zcci"]),
    cart("vb", "Virtual Boy", &["virtualboy", "vb"], &["Nintendo - Virtual Boy"], &["vb", "zip", "7z"]),
    cart("pokemini", "Pokémon mini", &["pokemini"], &["Nintendo - Pokemon Mini"], &["min", "zip", "7z"]),
    cart("gameandwatch", "Game & Watch", &["gameandwatch"], &["Handheld Electronic Game"], &["mgw", "zip", "7z"]),
    cart("sms", "Master System", &["mastersystem", "sms", "mark3"], &["Sega - Master System - Mark III"], &["sms", "zip", "7z"]),
    cart("md", "Mega Drive", &["megadrive", "genesis", "megadrivejp"], &["Sega - Mega Drive - Genesis"], &["md", "gen", "smd", "bin", "zip", "7z"]),
    disc("mcd", "Mega-CD", &["megacd", "segacd", "megacdjp"], &["Sega - Mega-CD - Sega CD"], &[], CD),
    cart("32x", "Sega 32X", &["sega32x", "sega32xna", "sega32xjp"], &["Sega - 32X"], &["32x", "zip", "7z"]),
    cart("gg", "Game Gear", &["gamegear", "gg"], &["Sega - Game Gear"], &["gg", "zip", "7z"]),
    cart("sg1000", "SG-1000", &["sg-1000"], &["Sega - SG-1000"], &["sg", "zip", "7z"]),
    disc("saturn", "Sega Saturn", &["saturn", "saturnjp"], &["Sega - Saturn"], &[], CD),
    disc("dc", "Dreamcast", &["dreamcast"], &["Sega - Dreamcast"], &[], &["gdi", "cdi", "chd", "cue", "m3u"]),
    cart(
        "arcade",
        "Arcade",
        &["arcade", "mame", "fbneo", "fba", "cps", "cps1", "cps2", "cps3", "mame-libretro", "neogeo", "naomi", "atomiswave"],
        &[
            "MAME",
            "MAME 2000",
            "MAME 2003",
            "MAME 2003-Plus",
            "MAME 2010",
            "MAME 2015",
            "MAME 2016",
            "FBNeo - Arcade Games",
            "FB Alpha - Arcade Games",
            "SNK - Neo Geo",
            "Sega - Naomi",
            "Sega - Naomi 2",
            "Atomiswave",
        ],
        &[],
    ),
    disc("neogeocd", "Neo Geo CD", &["neogeocd", "neogeocdjp"], &["SNK - Neo Geo CD"], &[], CD),
    cart("ngp", "Neo Geo Pocket", &["ngp"], &["SNK - Neo Geo Pocket"], &["ngp", "zip", "7z"]),
    cart("ngpc", "Neo Geo Pocket Color", &["ngpc"], &["SNK - Neo Geo Pocket Color"], &["ngc", "ngpc", "zip", "7z"]),
    cart(
        "pce",
        "PC Engine",
        &["pcengine", "tg16", "supergrafx"],
        &["NEC - PC Engine - TurboGrafx 16", "NEC - PC Engine SuperGrafx"],
        &["pce", "sgx", "zip", "7z"],
    ),
    disc("pcecd", "PC Engine CD", &["pcenginecd", "tg-cd"], &["NEC - PC Engine CD - TurboGrafx-CD"], &[], CD),
    disc("pcfx", "PC-FX", &["pcfx"], &["NEC - PC-FX"], &[], CD),
    cart("pc98", "PC-98", &["pc98"], &["NEC - PC-98"], &[]),
    disc("3do", "3DO", &["3do"], &["The 3DO Company - 3DO"], &[], CD),
    cart("ws", "WonderSwan", &["wonderswan"], &["Bandai - WonderSwan"], &["ws", "zip", "7z"]),
    cart("wsc", "WonderSwan Color", &["wonderswancolor"], &["Bandai - WonderSwan Color"], &["wsc", "zip", "7z"]),
    cart("a2600", "Atari 2600", &["atari2600"], &["Atari - 2600"], &["a26", "zip", "7z"]),
    cart("a5200", "Atari 5200", &["atari5200"], &["Atari - 5200"], &["a52", "zip", "7z"]),
    cart("a7800", "Atari 7800", &["atari7800"], &["Atari - 7800"], &["a78", "zip", "7z"]),
    cart("lynx", "Atari Lynx", &["atarilynx"], &["Atari - Lynx"], &["lnx", "zip", "7z"]),
    cart("jaguar", "Atari Jaguar", &["atarijaguar"], &["Atari - Jaguar"], &["j64", "jag", "zip", "7z"]),
    cart("atarist", "Atari ST", &["atarist"], &["Atari - ST"], &["st", "stx", "msa", "m3u"]),
    cart("coleco", "ColecoVision", &["colecovision"], &["Coleco - ColecoVision"], &["col", "zip", "7z"]),
    cart("intv", "Intellivision", &["intellivision"], &["Mattel - Intellivision"], &["int", "zip", "7z"]),
    cart("vectrex", "Vectrex", &["vectrex"], &["GCE - Vectrex"], &["vec", "zip", "7z"]),
    cart("odyssey2", "Odyssey²", &["odyssey2"], &["Magnavox - Odyssey2"], &[]),
    cart("c64", "Commodore 64", &["c64"], &["Commodore - 64"], &["d64", "t64", "crt", "tap", "m3u"]),
    cart(
        "amiga",
        "Amiga",
        &["amiga", "amiga500", "amiga600", "amiga1200", "amigacd32"],
        &["Commodore - Amiga", "Commodore - CD32"],
        &["adf", "ipf", "lha", "hdf", "m3u"],
    ),
    cart("zx", "ZX Spectrum", &["zxspectrum"], &["Sinclair - ZX Spectrum", "Sinclair - ZX Spectrum +3"], &["tzx", "tap", "z80", "sna"]),
    cart("cpc", "Amstrad CPC", &["amstradcpc"], &["Amstrad - CPC"], &["dsk", "sna", "cdt"]),
    cart("msx", "MSX", &["msx", "msx1", "msx2"], &["Microsoft - MSX", "Microsoft - MSX2"], &["rom", "mx1", "mx2", "dsk"]),
    cart("x68000", "X68000", &["x68000"], &["Sharp - X68000"], &["dim", "hdf", "m3u"]),
    cart("dos", "DOS", &["dos"], &["DOS"], &[]),
    cart("scummvm", "ScummVM", &["scummvm"], &["ScummVM"], &[]),
    disc("cdi", "CD-i", &["cdimono1"], &["Philips - CD-i", "Philips - CDi"], &[], CD),
    disc("xbox", "Xbox", &["xbox"], &["Microsoft - Xbox"], &[], &[]),
];

pub fn by_id(id: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.id == id)
}

pub fn by_folder(name: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.folders.iter().any(|f| f.eq_ignore_ascii_case(name)))
}

pub fn by_playlist(name: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.playlists.iter().any(|f| f.eq_ignore_ascii_case(name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_belong_to_one_system() {
        let (mut ids, mut names, mut folders, mut lists) = (HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
        for s in SYSTEMS {
            assert!(ids.insert(s.id) && names.insert(s.name), "{}", s.id);
            assert!(s.id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()), "{}", s.id);
            assert!(s.folders.iter().all(|f| folders.insert(*f)), "{}", s.id);
            assert!(s.playlists.iter().all(|f| lists.insert(*f)), "{}", s.id);
            assert!(s.files.iter().all(|f| *f == f.to_lowercase() && !f.starts_with('.')), "{}", s.id);
        }
        assert_eq!(by_playlist("sony - playstation 2").map(|s| s.id), Some("ps2"));
        assert_eq!(by_folder("PSX").map(|s| s.name), Some("PlayStation"));
    }
}
