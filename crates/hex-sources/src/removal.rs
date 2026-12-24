//! Uninstalling a game of Riot, Battle.net or EA: what its own entry in the Windows list ("Installed apps") would run.
//!
//! The entry is only compared, never run as it stands: the program has to be the store's own one in the store's own folder, the
//! arguments have to be exactly the known ones, the id and the folder those of the game. One unexpected part, or two entries that fit,
//! and there is no command. The shapes are those of real entries (2026-12-24: VALORANT, Apex Legends, the Battle.net client).

use crate::reg::Uninstall;
use crate::util::split_args;
use hex_core::LaunchCmd;
use std::path::Path;

/// `"C:\folder\program.exe" args`: the program with single `\` and its arguments. A program without quotes is not one of theirs.
fn parts(cmd: &str) -> Option<(String, Vec<String>)> {
    if cmd.chars().any(char::is_control) {
        return None;
    }
    let (exe, args) = cmd.strip_prefix('"')?.split_once('"')?;
    (args.is_empty() || args.starts_with(' ')).then(|| (exe.replace('/', "\\"), split_args(args)))
}

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_string()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Letters, digits, `_` and `-`: nothing that ends an argument or starts another one.
fn word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && !s.starts_with('-') && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn only<T>(mut found: impl Iterator<Item = T>) -> Option<T> {
    let one = found.next()?;
    found.next().is_none().then_some(one)
}

/// `"...\RiotClientServices.exe" --uninstall-product=valorant --uninstall-patchline=live`, of the client that is in use.
pub fn riot(native: &str, client: &Path, entries: &[Uninstall]) -> Option<LaunchCmd> {
    let (product, line) = native.rsplit_once('.')?;
    if !word(product) || !word(line) || product.to_ascii_lowercase().starts_with("riot_client") {
        return None;
    }
    let exe = norm(client);
    let want = [format!("--uninstall-product={product}"), format!("--uninstall-patchline={line}")];
    let key = format!("Riot Game {native}");
    only(entries.iter().filter(|u| u.key == key))
        .and_then(|u| parts(u.uninstall.as_deref()?))
        .filter(|(p, args)| same(p, &exe) && p.to_ascii_lowercase().ends_with("\\riotclientservices.exe") && *args == want)?;
    Some(LaunchCmd::exe(exe, want.to_vec()))
}

/// `"%ProgramData%\Battle.net\Agent\Blizzard Uninstaller.exe" --lang=enUS --uid=fen --displayname="Diablo IV"`. `agent`: that folder.
pub fn battlenet(uid: &str, agent: &Path, entries: &[Uninstall]) -> Option<LaunchCmd> {
    let product = crate::battlenet::product_of(uid).to_ascii_lowercase();
    if !word(uid) || crate::battlenet::CLIENT_PARTS.contains(&product.as_str()) {
        return None;
    }
    let exe = format!("{}\\Blizzard Uninstaller.exe", norm(agent));
    let args = |u: &Uninstall| {
        let (p, args) = parts(u.uninstall.as_deref()?)?;
        let [lang, id, name] = args.as_slice() else { return None };
        let l = lang.strip_prefix("--lang=")?.as_bytes();
        let lang_ok = l.len() == 4 && l[..2].iter().all(u8::is_ascii_lowercase) && l[2..].iter().all(u8::is_ascii_uppercase);
        let title = name.strip_prefix("--displayname=")?.trim();
        (same(&p, &exe) && lang_ok && *id == format!("--uid={uid}") && !title.is_empty() && title.chars().count() <= 200).then_some(args)
    };
    only(entries.iter().filter_map(args)).map(|a| LaunchCmd::exe(exe.clone(), a))
}

/// `"C:\Program Files\Common Files\EAInstaller\<game>\Cleanup.exe" uninstall_game -autologging`, of the entry that names the game's
/// folder. `common`: the `Common Files` folders of this PC.
pub fn ea(dir: &Path, common: &[std::path::PathBuf], entries: &[Uninstall]) -> Option<LaunchCmd> {
    let dir = norm(dir);
    let mine = |u: &&Uninstall| u.location.as_deref().is_some_and(|l| same(&norm(Path::new(l.trim().trim_matches('"'))), &dir));
    let (exe, args) = parts(only(entries.iter().filter(mine))?.uninstall.as_deref()?)?;
    let low = exe.to_lowercase();
    let own = common.iter().any(|c| {
        let root = format!("{}\\eainstaller\\", norm(c).to_lowercase());
        low.strip_prefix(&root).and_then(|r| r.strip_suffix("\\cleanup.exe")).is_some_and(|f| !f.is_empty() && !f.contains('\\') && !f.starts_with('.'))
    });
    (own && args == ["uninstall_game", "-autologging"]).then(|| LaunchCmd::exe(exe, args))
}

/// Epic's launcher asks and removes the game itself.
pub fn epic(app: &str) -> Option<LaunchCmd> {
    word(app).then(|| LaunchCmd::uri(format!("com.epicgames.launcher://apps/{app}?action=uninstall")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const CLIENT: &str = r"C:\Riot Games\Riot Client\RiotClientServices.exe";
    const AGENT: &str = r"C:\ProgramData\Battle.net\Agent";
    const CLEANUP: &str = r"C:\Program Files\Common Files\EAInstaller\Apex\Cleanup.exe";

    fn entry(key: &str, location: &str, cmd: &str) -> Uninstall {
        Uninstall { key: key.into(), name: "Game".into(), location: Some(location.into()), uninstall: Some(cmd.into()), ..Default::default() }
    }

    #[test]
    fn riot_games_leave_through_the_client() {
        let good = format!(r#""{CLIENT}" --uninstall-product=valorant --uninstall-patchline=live"#);
        let one = |cmd: &str| riot("valorant.live", Path::new(CLIENT), &[entry("Riot Game valorant.live", "D:/VALORANT/live", cmd)]);
        let want = LaunchCmd::exe(CLIENT, vec!["--uninstall-product=valorant".into(), "--uninstall-patchline=live".into()]);
        assert_eq!(one(&good), Some(want.clone()));
        assert_eq!(
            riot("valorant.live", Path::new("C:/Riot Games/Riot Client/RiotClientServices.exe"), &[entry("Riot Game valorant.live", "", &good)]),
            Some(want)
        );
        for bad in [
            format!(r#""{CLIENT}" --uninstall-product=valorant --uninstall-patchline=live --quiet"#),
            format!(r#""{CLIENT}" --uninstall-product=bacon --uninstall-patchline=live"#),
            format!(r#""{CLIENT}" --uninstall-patchline=live --uninstall-product=valorant"#),
            r#""C:\Temp\RiotClientServices.exe" --uninstall-product=valorant --uninstall-patchline=live"#.into(),
            format!("{CLIENT} --uninstall-product=valorant --uninstall-patchline=live"),
            format!(r#""{CLIENT}"--uninstall-product=valorant --uninstall-patchline=live"#),
            format!(r#"cmd /c "{CLIENT}" --uninstall-product=valorant --uninstall-patchline=live"#),
            String::new(),
        ] {
            assert_eq!(one(&bad), None, "{bad}");
        }
        // the client itself is never a game
        let client = format!(r#""{CLIENT}" --uninstall-product=Riot_Client --uninstall-patchline="#);
        for id in ["Riot_Client.", "Riot_Client.live", "riot_client_beta.live", "valorant", "", ".live", "a b.live", "--x.live"] {
            assert_eq!(riot(id, Path::new(CLIENT), &[entry(&format!("Riot Game {id}"), "", &client)]), None, "{id}");
        }
        let twice = [entry("Riot Game valorant.live", "", &good), entry("Riot Game valorant.live", "", &good)];
        assert_eq!(riot("valorant.live", Path::new(CLIENT), &twice), None);
        assert_eq!(riot("valorant.live", Path::new(CLIENT), &[]), None);
    }

    #[test]
    fn battle_net_games_leave_through_blizzards_uninstaller() {
        let cmd = |uid: &str, name: &str| format!(r#""{AGENT}\Blizzard Uninstaller.exe" --lang=enUS --uid={uid} --displayname="{name}""#);
        let one = |uid: &str, cmd: &str| battlenet(uid, Path::new(AGENT), &[entry("Battle.net", "", &self::client()), entry("Diablo IV", "D:/D4", cmd)]);
        assert_eq!(
            one("fen", &cmd("fen", "Diablo IV")),
            Some(LaunchCmd::exe(
                format!(r"{AGENT}\Blizzard Uninstaller.exe"),
                vec!["--lang=enUS".into(), "--uid=fen".into(), "--displayname=Diablo IV".into()]
            ))
        );
        assert!(one("wow_enus", &cmd("wow_enus", "World of Warcraft")).is_some());
        for bad in [
            cmd("s2", "StarCraft II"),
            cmd("fen", "Diablo IV") + " --silent",
            cmd("fen", ""),
            cmd("fen", r#"x" --uid=s2 ""#),
            cmd("fen", "Diablo IV").replace("enUS", "../x"),
            cmd("fen", "Diablo IV").replace("Agent", "Other"),
            cmd("fen", "Diablo IV").replace("Blizzard Uninstaller", "Agent"),
        ] {
            assert_eq!(one("fen", &bad), None, "{bad}");
        }
        for id in ["battle.net", "Battle.net", "agent", "bna", "agent_beta", "agent_enus", "", "fen --x"] {
            assert_eq!(one(id, &cmd(id, "Battle.net")), None, "{id}");
        }
    }

    fn client() -> String {
        format!(r#""{AGENT}\Blizzard Uninstaller.exe" --lang=enUS --uid=battle.net --displayname="Battle.net""#)
    }

    #[test]
    fn ea_games_leave_through_eas_installer() {
        let common = [PathBuf::from(r"C:\Program Files\Common Files"), PathBuf::from(r"C:\Program Files (x86)\Common Files")];
        let one = |dir: &str, cmd: &str| ea(Path::new(dir), &common, &[entry("{D7F}", r"D:\Games\Apex\", cmd), entry("{A}", r"D:\Games\Other", "x")]);
        let good = format!(r#""{CLEANUP}" uninstall_game -autologging"#);
        let want = Some(LaunchCmd::exe(CLEANUP, vec!["uninstall_game".into(), "-autologging".into()]));
        assert_eq!(one(r"D:\Games\Apex", &good), want);
        assert_eq!(one("d:/games/apex/", &good), want);
        assert_eq!(one(r"D:\Games\Apex2", &good), None, "another game's folder");
        for bad in [
            format!(r#""{CLEANUP}" uninstall_game"#),
            format!(r#""{CLEANUP}" uninstall_all -autologging"#),
            format!(r#""{CLEANUP}" uninstall_game -autologging & calc"#),
            r#""D:\Games\Apex\__Installer\Cleanup.exe" uninstall_game -autologging"#.into(),
            r#""C:\Program Files\Common Files\EAInstaller\..\Cleanup.exe" uninstall_game -autologging"#.into(),
            r#""C:\Program Files\Common Files\EAInstaller\a\..\..\x\Cleanup.exe" uninstall_game -autologging"#.into(),
            r#""C:\Program Files\Common Files\EAInstaller\Cleanup.exe" uninstall_game -autologging"#.into(),
            r#""C:\Program Files\Common Files\EAInstaller\Apex\Setup.exe" uninstall_game -autologging"#.into(),
        ] {
            assert_eq!(one(r"D:\Games\Apex", &bad), None, "{bad}");
        }
        let twice = [entry("{A}", r"D:\Games\Apex", &good), entry("{B}", r"D:\Games\Apex\", &good)];
        assert_eq!(ea(Path::new(r"D:\Games\Apex"), &common, &twice), None);
    }

    #[test]
    fn epic_takes_an_app_name_only() {
        assert_eq!(epic("Sugar"), Some(LaunchCmd::uri("com.epicgames.launcher://apps/Sugar?action=uninstall")));
        for bad in ["", "a b", "Sugar?action=launch", "a/b", "a%3Ab", "a&b"] {
            assert_eq!(epic(bad), None, "{bad}");
        }
    }
}
