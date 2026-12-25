//! What a running Steam says about itself where it has no registry. The Mac client keeps `AutoLoginUser` in `registry.vdf`, but neither
//! the signed-in account nor the running game: the first is read from its connection log, the second from the running programs.

use std::path::{Path, PathBuf};

/// The account id that is signed in, from the end of `logs/connection_log.txt`:
/// `[2026-12-21 23:39:44] [Logged On, 4, 19] [U:1:1039] RecvMsgClientLogOnResponse() : processing complete`. 0: nobody.
pub fn signed_in(log: &str) -> u32 {
    let state = |l: &str| {
        let (state, rest) = l.split_once("] [")?.1.split_once(", ")?;
        let id = rest.split_once("[U:1:")?.1.split_once(']')?.0.parse::<u32>().ok()?;
        Some(if state == "Logged On" { id } else { 0 })
    };
    log.lines().rev().find_map(state).unwrap_or(0)
}

/// The library folder and the game folder of a program that runs from `<library>/steamapps/common/<game>/`.
pub fn game_folder(image: &Path) -> Option<(PathBuf, String)> {
    let dir = image.ancestors().skip(1).find(|d| {
        let named = |p: Option<&Path>, n: &str| p.and_then(Path::file_name).is_some_and(|f| f.eq_ignore_ascii_case(n));
        named(d.parent(), "common") && named(d.parent().and_then(Path::parent), "steamapps")
    })?;
    Some((dir.parent()?.parent()?.parent()?.to_path_buf(), dir.file_name()?.to_str()?.to_string()))
}

/// The app that owns a game folder of a library, by its manifests.
pub fn app_of_folder(library: &Path, folder: &str) -> Option<u32> {
    std::fs::read_dir(library.join("steamapps")).ok()?.flatten().find_map(|e| {
        let n = e.file_name();
        let n = n.to_str()?;
        if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
            return None;
        }
        let m = crate::vdf::parse_text(&std::fs::read_to_string(e.path()).ok()?).ok()?;
        let s = m.get("AppState")?;
        s.get_str("installdir")?.eq_ignore_ascii_case(folder).then(|| s.get_u64("appid")?.try_into().ok())?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_with_a_state_decides() {
        let on = "[2026-12-21 23:39:44] [Logging On, 4, 19] [U:1:1039] RecvMsgClientLogOnResponse() : [U:1:1039] 'OK'\n\
                  [2026-12-21 23:39:44] [Logged On, 4, 19] [U:1:1039] RecvMsgClientLogOnResponse() : processing complete\n\
                  [2026-12-22 00:14:41] CClientJobGetClientUpdateHosts: cached version not expired\n";
        assert_eq!(signed_in(on), 1039);
        assert_eq!(signed_in(&format!("{on}[2026-12-22 00:24:13] [Logged Off, 0, 0] [U:1:1039] Log session ended\n")), 0);
        assert_eq!(signed_in(""), 0);
        assert_eq!(signed_in("half a line] [Logged On"), 0);
    }

    #[test]
    fn a_running_program_leads_to_its_app() {
        let d = std::env::temp_dir().join(format!("hex-steamclient-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let apps = d.join("SteamLibrary").join("steamapps");
        std::fs::create_dir_all(apps.join("common").join("Hades")).unwrap();
        std::fs::write(
            apps.join("appmanifest_1145360.acf"),
            "\"AppState\"\n{\n\"appid\" \"1145360\"\n\"name\" \"Hades\"\n\"StateFlags\" \"4\"\n\"installdir\" \"Hades\"\n}",
        )
        .unwrap();
        let (lib, folder) = game_folder(&apps.join("common/Hades/Hades.app/Contents/MacOS/Hades")).unwrap();
        assert_eq!((lib.clone(), folder.as_str()), (d.join("SteamLibrary"), "Hades"));
        assert_eq!(app_of_folder(&lib, &folder), Some(1145360));
        assert_eq!(app_of_folder(&lib, "Other"), None);
        assert_eq!(game_folder(Path::new("/Applications/Steam.app/Contents/MacOS/steam_osx")), None);
        let _ = std::fs::remove_dir_all(&d);
    }
}
