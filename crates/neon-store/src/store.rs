use crate::{persist, StoreError};
use neon_core::{
    summarize_launchers, Game, LauncherInfo, LibraryPayload, ScannedGame, Session, Settings, Source, UserState,
};
use neon_sources::ScanReport;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// File layout under the data root.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Paths { root: root.into() }
    }
    /// `%LOCALAPPDATA%\Neon` (falls back to `.\Neon-data`).
    pub fn default_root() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("Neon"))
            .unwrap_or_else(|| PathBuf::from("Neon-data"))
    }
    pub fn library(&self) -> PathBuf {
        self.root.join("library.json")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    /// Cache for downloaded/derived covers.
    pub fn covers(&self) -> PathBuf {
        self.root.join("covers")
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct LibraryFile {
    /// Last good scan per game id (lets the UI start instantly and survives a failing source).
    scanned: BTreeMap<String, ScannedGame>,
    user: BTreeMap<String, UserState>,
    /// Last known detection result per source.
    launchers: Vec<(Source, LauncherInfo)>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SettingsFile {
    settings: Settings,
}

/// In-memory library + user state with write-through persistence. Wrap in a `Mutex` in the app.
pub struct Store {
    paths: Paths,
    lib: LibraryFile,
    settings: Settings,
    /// Per-source error text of the last scan (not persisted).
    errors: HashMap<Source, String>,
}

impl Store {
    pub fn open(paths: Paths) -> Result<Store, StoreError> {
        let lib = persist::read_json::<LibraryFile>(&paths.library())?.unwrap_or_default();
        let settings = persist::read_json::<SettingsFile>(&paths.settings())?
            .map(|f| f.settings.clamped())
            .unwrap_or_default();
        Ok(Store { paths, lib, settings, errors: HashMap::new() })
    }

    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    // ---- settings ----
    pub fn settings(&self) -> Settings {
        self.settings.clone()
    }
    pub fn set_settings(&mut self, s: Settings) -> Result<Settings, StoreError> {
        self.settings = s.clamped();
        persist::write_json_atomic(&self.paths.settings(), &SettingsFile { settings: self.settings.clone() })?;
        Ok(self.settings.clone())
    }

    // ---- library ----
    pub fn games(&self) -> Vec<Game> {
        let empty = UserState::default();
        self.lib
            .scanned
            .iter()
            .map(|(id, s)| Game::merge(s.clone(), self.lib.user.get(id).unwrap_or(&empty)))
            .collect()
    }
    pub fn game(&self, id: &str) -> Option<Game> {
        let s = self.lib.scanned.get(id)?;
        Some(Game::merge(s.clone(), &self.lib.user.get(id).cloned().unwrap_or_default()))
    }
    pub fn library(&self) -> LibraryPayload {
        let games = self.games();
        let launchers = summarize_launchers(&games, &self.lib.launchers);
        LibraryPayload { games, launchers }
    }
    /// Errors of the last scan, per source (for diagnostics UI).
    pub fn scan_errors(&self) -> &HashMap<Source, String> {
        &self.errors
    }

    /// Apply scan results. A source that failed keeps its previous games. Persists.
    pub fn apply_scan(&mut self, reports: Vec<ScanReport>) -> Result<(), StoreError> {
        for r in reports {
            self.lib.launchers.retain(|(s, _)| *s != r.source);
            self.lib.launchers.push((r.source, r.info));
            match r.result {
                Ok(games) => {
                    self.errors.remove(&r.source);
                    let prefix = format!("{}:", r.source.as_str());
                    self.lib.scanned.retain(|id, _| !id.starts_with(&prefix));
                    for g in games {
                        self.lib.scanned.insert(g.id(), g);
                    }
                }
                Err(e) => {
                    self.errors.insert(r.source, e.to_string());
                }
            }
        }
        self.save_library()
    }

    fn user_mut(&mut self, id: &str) -> Result<&mut UserState, StoreError> {
        if !self.lib.scanned.contains_key(id) {
            return Err(StoreError::UnknownGame(id.to_string()));
        }
        Ok(self.lib.user.entry(id.to_string()).or_default())
    }

    pub fn set_favorite(&mut self, id: &str, favorite: bool) -> Result<(), StoreError> {
        self.user_mut(id)?.favorite = favorite;
        self.save_library()
    }
    pub fn set_hidden(&mut self, id: &str, hidden: bool) -> Result<(), StoreError> {
        self.user_mut(id)?.hidden = hidden;
        self.save_library()
    }
    /// Record a finished play session (called from the launch sink).
    pub fn record_session(&mut self, id: &str, session: Session) -> Result<(), StoreError> {
        let u = self.user_mut(id)?;
        u.playtime_secs += session.secs;
        u.last_played = Some(u.last_played.map_or(session.start, |p| p.max(session.start)));
        u.sessions.push(session);
        self.save_library()
    }
    /// Direct access to user state for importers.
    pub fn user_state_mut(&mut self, id: &str) -> Result<&mut UserState, StoreError> {
        self.user_mut(id)
    }
    pub fn save(&self) -> Result<(), StoreError> {
        self.save_library()
    }

    fn save_library(&self) -> Result<(), StoreError> {
        persist::write_json_atomic(&self.paths.library(), &self.lib)
    }

    // ---- images ----
    /// Whether the UI may be served this file through the image protocol: it must be an image file
    /// that is referenced by a known game, or lie inside the covers cache.
    pub fn is_image_allowed(&self, path: &Path) -> bool {
        let ok_ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| matches!(e.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp" | "ico" | "bmp" | "gif"))
            .unwrap_or(false);
        if !ok_ext || path.components().any(|c| c.as_os_str() == "..") {
            return false;
        }
        let known = self.lib.scanned.values().any(|g| {
            [&g.cover, &g.hero, &g.logo, &g.icon].iter().any(|p| p.as_deref() == Some(path))
        });
        known || path.starts_with(self.paths.covers())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use neon_core::SourceError;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neon-test-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn report(src: Source, games: Result<Vec<ScannedGame>, SourceError>) -> ScanReport {
        ScanReport { source: src, info: LauncherInfo { installed: true, exe: None }, result: games }
    }

    #[test]
    fn scan_merge_persist_and_isolation() {
        let d = tmp("store");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let mut a = ScannedGame::new(Source::Steam, "1", "A", true);
        a.cover = Some(PathBuf::from("C:\\x\\a.jpg"));
        st.apply_scan(vec![
            report(Source::Steam, Ok(vec![a, ScannedGame::new(Source::Steam, "2", "B", false)])),
            report(Source::Epic, Ok(vec![ScannedGame::new(Source::Epic, "e", "E", true)])),
        ])
        .unwrap();
        st.set_favorite("steam:1", true).unwrap();
        st.record_session("steam:1", Session { start: 100, secs: 60 }).unwrap();
        assert!(st.set_favorite("nope:1", true).is_err());

        // failing source keeps old games; other source updates
        st.apply_scan(vec![
            report(Source::Steam, Err(SourceError::Io("locked".into()))),
            report(Source::Epic, Ok(vec![])),
        ])
        .unwrap();
        assert!(st.game("steam:1").is_some());
        assert!(st.game("epic:e").is_none());
        assert!(st.scan_errors().contains_key(&Source::Steam));

        // reload from disk
        let st2 = Store::open(Paths::new(&d)).unwrap();
        let g = st2.game("steam:1").unwrap();
        assert!(g.favorite);
        assert_eq!((g.playtime_secs, g.last_played), (60, Some(100)));
        let lib = st2.library();
        assert_eq!(lib.games.len(), 2);
        assert_eq!(lib.launchers[0].source, Source::Steam);
        assert_eq!(lib.launchers[0].installed_count, 1);

        assert!(st2.is_image_allowed(Path::new("C:\\x\\a.jpg")));
        assert!(!st2.is_image_allowed(Path::new("C:\\x\\b.jpg")));
        assert!(!st2.is_image_allowed(Path::new("C:\\Windows\\win.ini")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_persist_clamped() {
        let d = tmp("settings");
        let mut st = Store::open(Paths::new(&d)).unwrap();
        let s = Settings { cover_size: 5000, ..Default::default() };
        assert_eq!(st.set_settings(s).unwrap().cover_size, 360);
        assert_eq!(Store::open(Paths::new(&d)).unwrap().settings().cover_size, 360);
        let _ = std::fs::remove_dir_all(&d);
    }
}
