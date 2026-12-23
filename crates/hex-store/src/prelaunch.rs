//! Pre-launchers: windows with a Play button that stand between a store and the game. They are not the game: no play time counts
//! while only they run, and a launch is not over while one of them waits for the user.

/// Bethesda (Fallout 3, New Vegas, 4, Skyrim, Skyrim Special / Anniversary Edition, Oblivion, Morrowind), CD Projekt RED
/// (REDprelauncher of Cyberpunk 2077 and The Witcher 3 4.0+, and the REDlauncher it opens), Larian (Baldur's Gate 3), Paradox
/// (launcher v2 "dowser").
const PRELAUNCHERS: &[&str] = &[
    "fallout4launcher.exe",
    "falloutlauncher.exe",
    "falloutlaunchersteam.exe",
    "falloutnvlauncher.exe",
    "skyrimlauncher.exe",
    "skyrimselauncher.exe",
    "oblivionlauncher.exe",
    "morrowind launcher.exe",
    "redprelauncher.exe",
    "redlauncher.exe",
    "larilauncher.exe",
    "dowser.exe",
    "paradox launcher.exe",
];

pub fn is_prelauncher_exe(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    PRELAUNCHERS.contains(&n.as_str()) || n.starts_with("launcher-installer")
}

/// Those that live in a folder of their own, outside the game: REDlauncher (`%LocalAppData%\Programs\CD Projekt Red\REDlauncher`)
/// and Paradox's launcher (`%LocalAppData%\Programs\Paradox Interactive\launcher`).
pub fn lives_outside(name: &str) -> bool {
    ["redlauncher.exe", "paradox launcher.exe"].iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// A crash reporter may stay open long after the game is gone: it is not the game.
pub fn is_crash_box(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["crashreport", "crashhandler", "crashpad", "bugsplat"].iter().any(|w| n.contains(w))
}
