//! Per-game display settings (opt-in): turn Windows HDR on and / or switch the desktop mode (resolution and refresh rate) of the
//! primary display while one game runs.
//!
//! Safety rules: nothing is touched unless the user chose it for that game; the settings found before the change are written to
//! `<data>\display-restore.json` BEFORE anything changes and are put back when the game stops, when the launcher quits, and at the
//! next start if the launcher or the PC died in between. The file only ever holds what we changed. The desktop mode is set with
//! CDS_FULLSCREEN (temporary: not written to the registry, so a reboot also returns to the normal mode).

use hex_store::persist;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    pub hz: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pref {
    /// HDR on while the game runs.
    pub hdr: bool,
    /// Desktop mode while the game runs.
    pub mode: Option<Mode>,
}

impl Pref {
    pub fn is_empty(&self) -> bool {
        !self.hdr && self.mode.is_none()
    }
}

/// What the machine can do right now.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub hdr_supported: bool,
    pub hdr_on: bool,
    pub current: Option<Mode>,
    pub modes: Vec<Mode>,
    pub prefs: BTreeMap<String, Pref>,
}

/// The display side, so the logic can be tested without a monitor.
pub trait Backend: Send {
    fn hdr_supported(&mut self) -> bool;
    fn hdr_enabled(&mut self) -> Option<bool>;
    fn set_hdr(&mut self, on: bool) -> bool;
    fn current_mode(&mut self) -> Option<Mode>;
    fn modes(&mut self) -> Vec<Mode>;
    fn set_mode(&mut self, m: Mode) -> bool;
}

/// What we changed (and so must give back).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved {
    pub game: String,
    /// Original HDR state, only when we switched it.
    pub hdr: Option<bool>,
    /// Original mode, only when we switched it.
    pub mode: Option<Mode>,
}

pub struct Controller {
    backend: Box<dyn Backend>,
    restore_file: PathBuf,
}

impl Controller {
    pub fn new(backend: Box<dyn Backend>, base_root: &Path) -> Controller {
        Controller { backend, restore_file: base_root.join("display-restore.json") }
    }

    fn pending(&self) -> Option<Saved> {
        persist::read_json_lenient::<Saved>(&self.restore_file).ok().and_then(|(v, _)| v)
    }

    fn write(&self, s: &Saved) -> bool {
        persist::write_json_atomic(&self.restore_file, s).is_ok()
    }

    /// Apply the game's preference. Returns false when nothing was changed.
    pub fn apply(&mut self, game: &str, pref: &Pref) -> bool {
        if pref.is_empty() {
            return false;
        }
        // an earlier change that was never given back is given back first, so "the original" is always the user's own
        // if that fails the old record stays untouched (it holds the user's real state) and nothing new is changed
        if self.pending().is_some() && !self.restore() && self.pending().is_some() {
            return false;
        }
        let mut saved = Saved { game: game.to_string(), ..Default::default() };
        let mut plan_hdr = None;
        let mut plan_mode = None;
        if pref.hdr && self.backend.hdr_supported() && self.backend.hdr_enabled() == Some(false) {
            saved.hdr = Some(false);
            plan_hdr = Some(true);
        }
        if let Some(m) = pref.mode {
            let cur = self.backend.current_mode();
            if cur.is_some_and(|c| c != m) && self.backend.modes().contains(&m) {
                saved.mode = cur;
                plan_mode = Some(m);
            }
        }
        if plan_hdr.is_none() && plan_mode.is_none() {
            return false;
        }
        // the way back is on disk before anything changes; if it cannot be written, nothing changes
        if !self.write(&saved) {
            return false;
        }
        let mut changed = false;
        if let Some(on) = plan_hdr {
            if self.backend.set_hdr(on) {
                changed = true;
            } else {
                saved.hdr = None;
            }
        }
        if let Some(m) = plan_mode {
            if self.backend.set_mode(m) {
                changed = true;
            } else {
                saved.mode = None;
            }
        }
        if changed {
            self.write(&saved);
        } else {
            let _ = std::fs::remove_file(&self.restore_file);
        }
        changed
    }

    /// Give back what we changed. Returns true when something was restored. The record is removed only when it is done.
    pub fn restore(&mut self) -> bool {
        let Some(saved) = self.pending() else { return false };
        let mut ok = true;
        let mut restored = false;
        // A part that fails because its target is gone (monitor unplugged, no HDR any more) can never succeed: it is dropped,
        // otherwise the record would stay for ever and `apply` would refuse every later change.
        if let Some(on) = saved.hdr {
            if self.backend.set_hdr(on) {
                restored = true;
            } else if self.backend.hdr_supported() {
                ok = false;
            }
        }
        if let Some(m) = saved.mode {
            if self.backend.set_mode(m) {
                restored = true;
            } else if self.backend.modes().contains(&m) {
                ok = false;
            }
        }
        if ok {
            let _ = std::fs::remove_file(&self.restore_file);
        }
        ok && restored
    }

    /// The game whose changes are active right now (None = nothing is changed).
    pub fn active_game(&self) -> Option<String> {
        self.pending().map(|s| s.game)
    }

    pub fn info(&mut self, prefs: BTreeMap<String, Pref>) -> Info {
        Info {
            hdr_supported: self.backend.hdr_supported(),
            hdr_on: self.backend.hdr_enabled().unwrap_or(false),
            current: self.backend.current_mode(),
            modes: pick_modes(self.backend.modes(), self.backend.current_mode()),
            prefs,
        }
    }
}

/// A short, sensible list for a menu: the current resolution and the ones below it, each at its highest refresh rate plus the current
/// resolution at the other refresh rates. At most 8 entries, best first.
pub fn pick_modes(mut all: Vec<Mode>, current: Option<Mode>) -> Vec<Mode> {
    all.retain(|m| m.w >= 800 && m.h >= 600 && m.hz >= 24);
    all.sort_by_key(|m| std::cmp::Reverse((m.w * m.h, m.hz)));
    all.dedup();
    let mut out: Vec<Mode> = Vec::new();
    let max_area = current.map(|c| c.w * c.h).unwrap_or(u32::MAX);
    for m in &all {
        let same_res_as_current = current.is_some_and(|c| c.w == m.w && c.h == m.h);
        let first_of_res = !out.iter().any(|o| o.w == m.w && o.h == m.h);
        if m.w * m.h > max_area {
            continue;
        }
        if first_of_res || same_res_as_current {
            out.push(*m);
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

// ---- preferences file (per profile) -------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PrefFile {
    games: BTreeMap<String, Pref>,
}

pub struct Prefs {
    path: PathBuf,
    inner: Mutex<PrefFile>,
}

impl Prefs {
    pub fn open(root: &Path) -> Prefs {
        let path = root.join("display-prefs.json");
        let f = persist::read_json_lenient::<PrefFile>(&path).ok().and_then(|(v, _)| v).unwrap_or_default();
        Prefs { path, inner: Mutex::new(f) }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, PrefFile> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn all(&self) -> BTreeMap<String, Pref> {
        self.lock().games.clone()
    }
    pub fn get(&self, game: &str) -> Option<Pref> {
        self.lock().games.get(game).copied()
    }
    pub fn set(&self, game: &str, pref: Option<Pref>) -> Result<(), String> {
        if game.is_empty() || game.len() > 200 {
            return Err("bad game id".into());
        }
        let mut f = self.lock();
        match pref.filter(|p| !p.is_empty()) {
            Some(p) => {
                if let Some(m) = p.mode {
                    if m.w < 640 || m.h < 480 || m.w > 16384 || m.h > 16384 || m.hz < 24 || m.hz > 1000 {
                        return Err("bad display mode".into());
                    }
                }
                f.games.insert(game.to_string(), p);
            }
            None => {
                f.games.remove(game);
            }
        }
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
    /// For backups: replace everything.
    pub fn replace(&self, games: BTreeMap<String, Pref>) -> Result<(), String> {
        let mut f = self.lock();
        f.games = games.into_iter().filter(|(k, p)| !k.is_empty() && k.len() <= 200 && !p.is_empty()).take(2000).collect();
        persist::write_json_atomic(&self.path, &*f).map_err(|e| e.to_string())
    }
}

// ---- Windows ------------------------------------------------------------------------------------------------------------------

#[cfg(windows)]
pub mod win {
    #![allow(unsafe_code, reason = "Win32 display configuration / mode calls")]
    use super::{Backend, Mode};
    use windows_sys::Win32::Devices::Display::*;
    use windows_sys::Win32::Graphics::Gdi::*;

    pub struct WinDisplay;

    struct Target {
        adapter: windows_sys::Win32::Foundation::LUID,
        id: u32,
    }

    /// The target of the primary display (the active path whose desktop position is 0,0), else the first active one.
    fn primary_target() -> Option<Target> {
        // SAFETY: the counts and buffers are sized by GetDisplayConfigBufferSizes; the union fields are read only for the matching info type.
        unsafe {
            let (mut np, mut nm) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != 0 || np == 0 {
                return None;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut()) != 0 {
                return None;
            }
            paths.truncate(np as usize);
            let at_origin = |p: &DISPLAYCONFIG_PATH_INFO| {
                let idx = p.sourceInfo.Anonymous.modeInfoIdx as usize;
                modes.get(idx).is_some_and(|m| {
                    m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE && m.Anonymous.sourceMode.position.x == 0 && m.Anonymous.sourceMode.position.y == 0
                })
            };
            let p = paths.iter().find(|p| at_origin(p)).or(paths.first())?;
            Some(Target { adapter: p.targetInfo.adapterId, id: p.targetInfo.id })
        }
    }

    /// (supported, enabled)
    fn color_info(t: &Target) -> Option<(bool, bool)> {
        // SAFETY: `info` is zero-initialised plain data with its header type and size set, as the API requires.
        unsafe {
            let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
            info.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
            info.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
            info.header.adapterId = t.adapter;
            info.header.id = t.id;
            if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
                return None;
            }
            let v = info.Anonymous.value;
            // bit 0 advancedColorSupported, bit 1 advancedColorEnabled, bit 3 advancedColorForceDisabled
            Some((v & 1 != 0 && v & 8 == 0, v & 2 != 0))
        }
    }

    fn devmode() -> DEVMODEW {
        // SAFETY: DEVMODEW is plain data; all-zero is a valid initial value.
        let mut d: DEVMODEW = unsafe { std::mem::zeroed() };
        d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        d
    }

    impl Backend for WinDisplay {
        fn hdr_supported(&mut self) -> bool {
            primary_target().and_then(|t| color_info(&t)).is_some_and(|(s, _)| s)
        }
        fn hdr_enabled(&mut self) -> Option<bool> {
            primary_target().and_then(|t| color_info(&t)).map(|(_, e)| e)
        }
        fn set_hdr(&mut self, on: bool) -> bool {
            let Some(t) = primary_target() else { return false };
            // SAFETY: `s` is plain data with its header type and size set, as the API requires.
            unsafe {
                let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
                s.header.r#type = DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE;
                s.header.size = std::mem::size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() as u32;
                s.header.adapterId = t.adapter;
                s.header.id = t.id;
                s.Anonymous.value = on as u32;
                DisplayConfigSetDeviceInfo(&s.header) == 0
            }
        }
        fn current_mode(&mut self) -> Option<Mode> {
            let mut d = devmode();
            // SAFETY: `d` is a valid DEVMODEW with dmSize set; a null device name means the primary display.
            let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut d) };
            (ok != 0).then_some(Mode { w: d.dmPelsWidth, h: d.dmPelsHeight, hz: d.dmDisplayFrequency })
        }
        fn modes(&mut self) -> Vec<Mode> {
            let mut out = Vec::new();
            let mut i = 0;
            loop {
                let mut d = devmode();
                // SAFETY: as above.
                if unsafe { EnumDisplaySettingsW(std::ptr::null(), i, &mut d) } == 0 || i > 4000 {
                    break;
                }
                if d.dmBitsPerPel >= 32 {
                    out.push(Mode { w: d.dmPelsWidth, h: d.dmPelsHeight, hz: d.dmDisplayFrequency });
                }
                i += 1;
            }
            out.sort();
            out.dedup();
            out
        }
        fn set_mode(&mut self, m: Mode) -> bool {
            let mut d = devmode();
            d.dmPelsWidth = m.w;
            d.dmPelsHeight = m.h;
            d.dmDisplayFrequency = m.hz;
            d.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
            // temporary (not stored in the registry); the test pass first, so an unsupported mode never blanks the screen
            // SAFETY: `d` is a valid DEVMODEW with dmSize and dmFields set; null device name, window and parameter are allowed.
            unsafe {
                ChangeDisplaySettingsExW(std::ptr::null(), &d, std::ptr::null_mut(), CDS_TEST, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
                    && ChangeDisplaySettingsExW(std::ptr::null(), &d, std::ptr::null_mut(), CDS_FULLSCREEN, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL
            }
        }
    }
}

/// The controller for this PC, behind one lock (a change and its restore never run at the same time).
pub fn global(base_root: &Path) -> &'static Mutex<Controller> {
    static C: std::sync::OnceLock<Mutex<Controller>> = std::sync::OnceLock::new();
    C.get_or_init(|| {
        #[cfg(windows)]
        let b: Box<dyn Backend> = Box::new(win::WinDisplay);
        #[cfg(not(windows))]
        let b: Box<dyn Backend> = Box::new(NoDisplay);
        Mutex::new(Controller::new(b, base_root))
    })
}

#[cfg(not(windows))]
struct NoDisplay;
#[cfg(not(windows))]
impl Backend for NoDisplay {
    fn hdr_supported(&mut self) -> bool {
        false
    }
    fn hdr_enabled(&mut self) -> Option<bool> {
        None
    }
    fn set_hdr(&mut self, _: bool) -> bool {
        false
    }
    fn current_mode(&mut self) -> Option<Mode> {
        None
    }
    fn modes(&mut self) -> Vec<Mode> {
        Vec::new()
    }
    fn set_mode(&mut self, _: Mode) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    struct Screen {
        supported: bool,
        hdr: bool,
        mode: Option<Mode>,
        modes: Vec<Mode>,
        fail_mode: bool,
        log: Vec<String>,
    }
    #[derive(Clone)]
    struct Fake(Arc<Mutex<Screen>>);
    impl Backend for Fake {
        fn hdr_supported(&mut self) -> bool {
            self.0.lock().unwrap().supported
        }
        fn hdr_enabled(&mut self) -> Option<bool> {
            Some(self.0.lock().unwrap().hdr)
        }
        fn set_hdr(&mut self, on: bool) -> bool {
            let mut s = self.0.lock().unwrap();
            s.hdr = on;
            s.log.push(format!("hdr {on}"));
            true
        }
        fn current_mode(&mut self) -> Option<Mode> {
            self.0.lock().unwrap().mode
        }
        fn modes(&mut self) -> Vec<Mode> {
            self.0.lock().unwrap().modes.clone()
        }
        fn set_mode(&mut self, m: Mode) -> bool {
            let mut s = self.0.lock().unwrap();
            if s.fail_mode {
                return false;
            }
            s.mode = Some(m);
            s.log.push(format!("mode {}x{}@{}", m.w, m.h, m.hz));
            true
        }
    }

    const M4K: Mode = Mode { w: 3840, h: 2160, hz: 120 };
    const M1440: Mode = Mode { w: 2560, h: 1440, hz: 165 };
    const M1080: Mode = Mode { w: 1920, h: 1080, hz: 60 };

    fn setup(name: &str) -> (Controller, Arc<Mutex<Screen>>, PathBuf) {
        let d = std::env::temp_dir().join(format!("hex-test-display-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let screen = Arc::new(Mutex::new(Screen { supported: true, hdr: false, mode: Some(M1440), modes: vec![M1080, M1440, M4K], ..Default::default() }));
        (Controller::new(Box::new(Fake(screen.clone())), &d), screen, d)
    }

    #[test]
    fn apply_and_restore_both() {
        let (mut c, screen, d) = setup("both");
        assert!(c.apply("steam:1", &Pref { hdr: true, mode: Some(M4K) }));
        {
            let s = screen.lock().unwrap();
            assert!(s.hdr);
            assert_eq!(s.mode, Some(M4K));
        }
        assert_eq!(c.active_game().as_deref(), Some("steam:1"));
        assert!(d.join("display-restore.json").is_file(), "the way back is on disk while changed");
        assert!(c.restore());
        let s = screen.lock().unwrap();
        assert!(!s.hdr);
        assert_eq!(s.mode, Some(M1440));
        drop(s);
        assert!(!d.join("display-restore.json").exists());
        assert!(!c.restore(), "second restore does nothing");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_changes_without_a_reason() {
        let (mut c, screen, d) = setup("noop");
        assert!(!c.apply("g", &Pref::default()), "empty preference");
        // HDR already on, same mode: nothing to do and nothing to give back
        {
            let mut s = screen.lock().unwrap();
            s.hdr = true;
        }
        assert!(!c.apply("g", &Pref { hdr: true, mode: Some(M1440) }));
        assert!(!d.join("display-restore.json").exists());
        assert!(screen.lock().unwrap().log.is_empty());
        // a mode the display does not list is never requested
        assert!(!c.apply("g", &Pref { hdr: false, mode: Some(Mode { w: 1234, h: 567, hz: 61 }) }));
        // HDR unsupported
        screen.lock().unwrap().hdr = false;
        screen.lock().unwrap().supported = false;
        assert!(!c.apply("g", &Pref { hdr: true, mode: None }));
        assert!(screen.lock().unwrap().log.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn crash_recovery_on_next_start() {
        let (mut c, screen, d) = setup("crash");
        assert!(c.apply("epic:x", &Pref { hdr: true, mode: Some(M1080) }));
        // the launcher dies here: a new controller (next start) reads the record and gives everything back
        let mut next = Controller::new(Box::new(Fake(screen.clone())), &d);
        assert_eq!(next.active_game().as_deref(), Some("epic:x"));
        assert!(next.restore());
        let s = screen.lock().unwrap();
        assert!(!s.hdr);
        assert_eq!(s.mode, Some(M1440));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_game_never_overwrites_the_original() {
        let (mut c, screen, d) = setup("second");
        assert!(c.apply("a", &Pref { hdr: true, mode: Some(M4K) }));
        // another game starts while the first change is still there: back to the user's own state first, then the new change
        assert!(c.apply("b", &Pref { hdr: false, mode: Some(M1080) }));
        assert!(!screen.lock().unwrap().hdr);
        assert!(c.restore());
        let s = screen.lock().unwrap();
        assert_eq!(s.mode, Some(M1440), "the user's original mode, not game a's");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_restore_keeps_the_original_record() {
        let (mut c, screen, d) = setup("failrestore");
        assert!(c.apply("a", &Pref { hdr: false, mode: Some(M4K) }));
        screen.lock().unwrap().fail_mode = true;
        assert!(!c.apply("b", &Pref { hdr: false, mode: Some(M1080) }), "no new change while the old one cannot be given back");
        assert_eq!(c.active_game().as_deref(), Some("a"));
        screen.lock().unwrap().fail_mode = false;
        assert!(c.restore());
        assert_eq!(screen.lock().unwrap().mode, Some(M1440), "the user's own mode survived");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn record_is_dropped_when_the_target_is_gone() {
        let (mut c, screen, d) = setup("gone");
        assert!(c.apply("a", &Pref { hdr: false, mode: Some(M4K) }));
        {
            // the monitor was unplugged: no modes, mode switch fails
            let mut s = screen.lock().unwrap();
            s.fail_mode = true;
            s.modes.clear();
            s.mode = None;
        }
        assert!(!c.restore());
        assert!(c.active_game().is_none(), "the dead record is gone");
        assert!(!d.join("display-restore.json").exists());
        // later changes work again
        {
            let mut s = screen.lock().unwrap();
            s.fail_mode = false;
            s.mode = Some(M1440);
            s.modes = vec![M1080, M1440, M4K];
        }
        assert!(c.apply("b", &Pref { hdr: false, mode: Some(M4K) }));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failed_change_leaves_no_record_and_partial_change_is_still_recorded() {
        let (mut c, screen, d) = setup("fail");
        screen.lock().unwrap().fail_mode = true;
        assert!(!c.apply("g", &Pref { hdr: false, mode: Some(M4K) }));
        assert!(!d.join("display-restore.json").exists());
        // HDR works, the mode fails: HDR is changed and recorded, the mode is not
        assert!(c.apply("g", &Pref { hdr: true, mode: Some(M4K) }));
        let rec = c.pending().unwrap();
        assert_eq!(rec.hdr, Some(false));
        assert_eq!(rec.mode, None);
        assert!(c.restore());
        assert!(!screen.lock().unwrap().hdr);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mode_list_is_short_and_sane() {
        let all = vec![
            M4K,
            Mode { w: 3840, h: 2160, hz: 60 },
            M1440,
            Mode { w: 2560, h: 1440, hz: 60 },
            Mode { w: 2560, h: 1440, hz: 144 },
            M1080,
            Mode { w: 1920, h: 1080, hz: 144 },
            Mode { w: 640, h: 480, hz: 60 },
        ];
        let list = pick_modes(all, Some(M1440));
        assert_eq!(list[0], M1440, "current resolution first (highest rate)");
        assert!(list.contains(&Mode { w: 2560, h: 1440, hz: 144 }) && list.contains(&Mode { w: 2560, h: 1440, hz: 60 }));
        assert!(!list.iter().any(|m| m.w > 2560), "nothing above the current resolution");
        assert!(!list.iter().any(|m| m.w < 800));
        assert!(list.contains(&Mode { w: 1920, h: 1080, hz: 144 }) && !list.contains(&M1080), "one entry per lower resolution: its best rate");
    }

    #[test]
    fn prefs_persist_validate_and_clear() {
        let d = std::env::temp_dir().join(format!("hex-test-display-prefs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = Prefs::open(&d);
        p.set("steam:1", Some(Pref { hdr: true, mode: None })).unwrap();
        assert!(p.set("steam:2", Some(Pref { hdr: false, mode: Some(Mode { w: 10, h: 10, hz: 60 }) })).is_err());
        assert!(p.set("", Some(Pref { hdr: true, mode: None })).is_err());
        assert_eq!(Prefs::open(&d).get("steam:1"), Some(Pref { hdr: true, mode: None }));
        p.set("steam:1", Some(Pref::default())).unwrap();
        assert!(Prefs::open(&d).get("steam:1").is_none(), "an empty preference is removed");
        let _ = std::fs::remove_dir_all(&d);
    }
}
