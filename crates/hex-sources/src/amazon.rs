//! Amazon Games adapter (Windows): installed games from the app's `%LocalAppData%\Amazon Games\Data\Games\Sql\GameInstallInfo.sqlite`
//! (table `DbSet`: `Id`, `ProductTitle`, `InstallDirectory`, `Installed`). Launch by `amazon-games://play/<id>`, so the app does its
//! own ownership check. Other tables of that folder are not read. On Linux and macOS Amazon games come through Heroic.

use crate::reg::{self, Uninstall};
use crate::report;
use crate::sqlite::Db;
use crate::util::{exe_from_command, win_path};
use hex_core::{Game, LaunchCmd, LauncherInfo, LibrarySource, ScannedGame, Source, SourceError};
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone)]
pub struct AmazonSource;

fn root() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Amazon Games"))
}

fn exe() -> Option<PathBuf> {
    const EXE: &str = "Amazon Games.exe";
    let from_un = reg::uninstall_entries().into_iter().find(|u| u.name == "Amazon Games").and_then(|u| u.location).map(|l| win_path(&l).join(EXE));
    let from_handler = reg::protocol_command("amazon-games").and_then(|c| exe_from_command(&c));
    let default = root().map(|r| r.join("App").join(EXE));
    from_un.into_iter().chain(from_handler).chain(default).find(|p| p.is_file())
}

/// Installed rows of `DbSet` whose folder exists.
pub fn games(db: &Db, uninstall: &[Uninstall], dir_exists: impl Fn(&Path) -> bool) -> Result<Vec<ScannedGame>, SourceError> {
    let mut out: Vec<ScannedGame> = Vec::new();
    for r in db.table("DbSet", &["Id", "ProductTitle", "InstallDirectory", "Installed"])? {
        report::read(1);
        let Some(id) = r[0].text() else { continue };
        let dir = r[2].text().map(|d| win_path(&d));
        let title = r[1].text().or_else(|| Some(dir.as_ref()?.file_name()?.to_string_lossy().into_owned())).unwrap_or_else(|| id.clone());
        if r[3].int() != Some(1) {
            report::dropped(&title, "not installed");
            continue;
        }
        let Some(dir) = dir.filter(|d| dir_exists(d)) else {
            report::dropped(&title, "folder missing");
            continue;
        };
        let same = |l: &String| win_path(l).to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy());
        let mut g = ScannedGame::new(Source::Amazon, id, title.replace(['\u{2122}', '\u{00AE}'], ""), true);
        g.size_bytes = uninstall.iter().find(|u| u.location.as_ref().is_some_and(same)).and_then(|u| u.size_kb).filter(|k| *k > 0).map(|k| k * 1024);
        g.install_dir = Some(dir);
        out.push(g);
    }
    out.sort_by_key(|g| g.title.to_lowercase());
    Ok(out)
}

fn play_uri(id: &str) -> Option<String> {
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))).then(|| format!("amazon-games://play/{id}"))
}

impl LibrarySource for AmazonSource {
    fn id(&self) -> Source {
        Source::Amazon
    }
    fn detect(&self) -> LauncherInfo {
        let exe = exe();
        LauncherInfo { installed: exe.is_some(), exe }
    }
    fn scan(&self) -> Result<Vec<ScannedGame>, SourceError> {
        let Some(file) = root().map(|r| r.join(r"Data\Games\Sql\GameInstallInfo.sqlite")) else { return Ok(Vec::new()) };
        if !report::path("database", &file) {
            if exe().is_some() {
                report::problem("GameInstallInfo.sqlite", "missing");
            }
            return Ok(Vec::new());
        }
        if exe().is_none() {
            report::note("the Amazon Games app is not installed any more: its games are left out");
            return Ok(Vec::new());
        }
        // a game without a size is measured by the app when no game runs (`hex_store::diskuse`)
        games(&Db::open(&file)?, &reg::uninstall_entries(), |p| p.is_dir())
    }
    fn launch_cmd(&self, game: &Game) -> Result<LaunchCmd, SourceError> {
        play_uri(game.native_id()).map(LaunchCmd::uri).ok_or_else(|| SourceError::Unsupported(format!("bad Amazon id: {}", game.id)))
    }
    fn install_cmd(&self, _game: &Game) -> Result<LaunchCmd, SourceError> {
        // the app has no known install link: open it so the user can install there
        self.open_launcher_cmd()
    }
    fn open_launcher_cmd(&self) -> Result<LaunchCmd, SourceError> {
        Ok(LaunchCmd::exe(exe().ok_or(SourceError::NotInstalled)?.to_string_lossy(), vec![]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_rows_only() {
        let db = Db::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/amazon-GameInstallInfo.sqlite")).unwrap();
        let loc = r"D:\Amazon Games\Library\Stone Keep";
        let un = [Uninstall { name: "Stone Keep".into(), location: Some(loc.to_lowercase()), size_kb: Some(2048), ..Default::default() }];
        let g = games(&db, &un, |p| !p.to_string_lossy().contains("gone")).unwrap();
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!((g[0].title.as_str(), g[0].size_bytes), ("Stone Keep", Some(2 << 20)));
        assert_eq!(g[0].install_dir, Some(win_path(loc)));
        assert_eq!(play_uri(&g[0].native_id).unwrap(), "amazon-games://play/amzn1.adg.product.11111111-aaaa-4000-8000-000000000001");
        assert_eq!(play_uri("a b&c"), None);
    }
}
