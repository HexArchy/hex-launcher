use super::*;
use crate::procs::ProcessSource;
use crate::{LaunchOptions, LaunchSink, Paths};
use hex_core::{GameStateEvent, ScannedGame, Session};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// A Windows path as this system writes it.
fn p(s: &str) -> String {
    if cfg!(windows) {
        s.to_string()
    } else {
        s.trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start_matches(':').replace('\\', "/")
    }
}

#[derive(Default)]
struct Rec {
    events: Mutex<Vec<String>>,
    sessions: Mutex<Vec<String>>,
}
impl LaunchSink for Rec {
    fn before_start(&self, id: &str, _: bool) {
        self.events.lock().unwrap().push(format!("before {id}"));
    }
    fn state(&self, e: GameStateEvent) {
        self.events.lock().unwrap().push(format!("{} {:?}{}", e.id, e.state, if e.outside { " outside" } else { "" }));
    }
    fn session(&self, id: &str, _: Session) {
        self.sessions.lock().unwrap().push(id.into());
    }
}

#[derive(Default)]
struct Programs(Mutex<(Vec<ProcInfo>, usize)>);
impl ProcessSource for Programs {
    fn snapshot(&self) -> Vec<ProcInfo> {
        let mut v = self.0.lock().unwrap();
        v.1 += 1;
        v.0.clone()
    }
}

struct Pc {
    store: Store,
    launch: LaunchService,
    rec: Arc<Rec>,
    programs: Arc<Programs>,
    watcher: Watcher,
}

fn game(source: Source, id: &str, title: &str, dir: &str, exe: Option<&str>) -> ScannedGame {
    ScannedGame { install_dir: Some(PathBuf::from(p(dir))), exe_hint: exe.map(str::to_string), ..ScannedGame::new(source, id, title, true) }
}

fn pc(name: &str, games: Vec<ScannedGame>) -> Pc {
    let d = std::env::temp_dir().join(format!("hex-test-outside-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let mut store = Store::open(Paths::new(&d)).unwrap();
    let mut by: HashMap<Source, Vec<ScannedGame>> = HashMap::new();
    games.into_iter().for_each(|g| by.entry(g.source).or_default().push(g));
    store.apply_scan(by.into_iter().map(|(source, g)| hex_sources::ScanReport { source, info: Default::default(), result: Ok(g) }).collect()).unwrap();
    let (rec, programs) = (Arc::new(Rec::default()), Arc::new(Programs::default()));
    let opts = LaunchOptions {
        dry_run: true,
        poll: Duration::from_millis(4),
        start_timeout: Duration::from_millis(300),
        after_prelauncher: Duration::from_millis(50),
        exit_grace: Duration::from_millis(20),
        min_session_secs: 0,
        untracked_stop_after: Duration::from_millis(20),
        checkpoint: Duration::from_secs(1),
    };
    let launch = LaunchService::with_options(rec.clone(), opts, programs.clone());
    Pc { store, launch, rec, programs, watcher: Watcher::default() }
}

impl Pc {
    fn run(&self, pid: u32, path: &str) {
        let image = PathBuf::from(p(path));
        let name = image.file_name().unwrap().to_string_lossy().into_owned();
        self.programs.0.lock().unwrap().0.push(ProcInfo { pid, name, image: Some(image) });
    }
    fn end(&self, pid: u32) {
        self.programs.0.lock().unwrap().0.retain(|p| p.pid != pid);
    }
    fn look(&mut self) -> Look {
        if self.watcher.is_old(&self.store) {
            self.watcher.learn(&self.store);
        }
        self.watcher.look(&self.launch)
    }
    /// Two looks, as many as any program needs.
    fn found(&mut self) -> Vec<String> {
        self.look();
        self.look();
        let mut v = self.launch.active();
        v.sort();
        v
    }
    fn wait(&self, what: &str) {
        let end = Instant::now() + Duration::from_secs(5);
        while !self.rec.events.lock().unwrap().iter().any(|e| e == what) {
            assert!(Instant::now() < end, "no `{what}` in {:?}", self.rec.events.lock().unwrap());
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

#[test]
fn a_game_started_from_its_store_counts_and_is_never_closed_from_here() {
    let mut pc = pc("counts", vec![game(Source::Steam, "1", "Hades", "D:\\Lib\\common\\Hades", None)]);
    pc.run(7, "C:\\Windows\\System32\\svchost.exe");
    assert_eq!(pc.look(), Look::Nothing);
    pc.run(8, "D:\\Lib\\common\\Hades\\x64\\Hades.exe");
    assert_eq!(pc.look(), Look::Maybe, "the store names no program: it has to stay");
    assert!(pc.launch.active().is_empty());
    assert_eq!(pc.look(), Look::Nothing);
    pc.wait("steam:1 Running outside");
    assert!(pc.launch.is_outside("steam:1") && pc.launch.any_active());
    assert_eq!((pc.launch.quit_game("steam:1", false), pc.launch.quit_game("steam:1", true)), (0, 0));
    pc.look();
    pc.end(8);
    pc.wait("steam:1 Stopped outside");
    assert_eq!(*pc.rec.events.lock().unwrap(), ["steam:1 Running outside", "steam:1 Stopped outside"], "nothing was set before a start");
    assert_eq!(*pc.rec.sessions.lock().unwrap(), ["steam:1"]);
}

#[test]
fn the_program_a_store_names_counts_at_once() {
    let mut pc = pc("named", vec![game(Source::Epic, "e", "Racer", "D:\\Epic\\Racer", Some("bin/Racer.exe"))]);
    pc.run(8, "D:\\Epic\\Racer\\bin\\Racer.exe");
    assert_eq!(pc.look(), Look::Nothing);
    assert_eq!(pc.launch.active(), ["epic:e"]);
}

#[test]
fn helpers_launchers_updaters_and_strangers_are_no_game() {
    let mut pc = pc("helpers", vec![game(Source::Steam, "1", "Hades", "D:\\Lib\\common\\Hades", None)]);
    let names = [
        "HadesLauncher.exe",
        "UnityCrashHandler64.exe",
        "CrashReportClient.exe",
        "EasyAntiCheat_EOS_Setup.exe",
        "Hades_BE.exe",
        "vc_redist.x64.exe",
        "unins000.exe",
        "Updater.exe",
        "HadesServer.exe",
        "Settings.exe",
        "steam.exe",
        "REDprelauncher.exe",
        "QtWebEngineProcess.exe",
        "cmd.exe",
    ];
    for (n, name) in names.iter().enumerate() {
        pc.run(20 + n as u32, &format!("D:\\Lib\\common\\Hades\\{name}"));
    }
    pc.run(50, "D:\\Lib\\common\\Hades II\\Hades2.exe");
    pc.run(51, "D:\\Lib\\common\\notes.exe");
    assert_eq!((pc.look(), pc.found().len()), (Look::Nothing, 0));
    // the game ends and its launcher stays: the time ends with the game
    pc.run(60, "D:\\Lib\\common\\Hades\\Hades.exe");
    assert_eq!(pc.found(), ["steam:1"]);
    pc.wait("steam:1 Running outside");
    pc.end(60);
    pc.wait("steam:1 Stopped outside");
    assert!(pc.found().is_empty());
}

#[test]
fn a_folder_two_games_claim_belongs_to_none_and_two_copies_are_one() {
    let shared = "D:\\Games\\Collection";
    let mut both = pc("claimed", vec![game(Source::Steam, "1", "One", shared, None), game(Source::Steam, "2", "Two", shared, None)]);
    both.run(8, "D:\\Games\\Collection\\one.exe");
    assert!(both.found().is_empty());
    let mut same = pc("copies", vec![game(Source::Steam, "1", "One", shared, None), game(Source::Ea, "x", "ONE", shared, None)]);
    same.run(8, "D:\\Games\\Collection\\one.exe");
    assert_eq!(same.found().len(), 1);
    // an add-on game inside another one's folder: the inner folder decides
    let mut inner = pc("inner", vec![game(Source::Steam, "1", "One", shared, None), game(Source::Steam, "2", "Two", "D:\\Games\\Collection\\two", None)]);
    inner.run(8, "D:\\Games\\Collection\\two\\two.exe");
    assert_eq!(inner.found(), ["steam:2"]);
}

#[test]
fn shared_folders_and_general_programs_never_mean_a_game() {
    let mut pc = pc(
        "shared",
        vec![
            game(Source::Steam, "1", "Loose", "D:\\Downloads", None),
            game(Source::Steam, "2", "Root", "D:\\", None),
            game(Source::Emulators, "3", "Rom", "D:\\Emu\\Roms", None),
        ],
    );
    pc.run(8, "D:\\Downloads\\loose.exe");
    pc.run(9, "D:\\Emu\\Roms\\emu.exe");
    assert_eq!(pc.look(), Look::Rested, "nothing to look for: the programs are not listed");
    assert_eq!(pc.programs.0.lock().unwrap().1, 0);
}

#[test]
fn a_game_added_by_hand_is_its_own_program_only() {
    let d = std::env::temp_dir().join(format!("hex-test-outside-byhand-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let mut pc = pc("byhand", vec![]);
    let mut add = |file: &str, args: &[&str]| {
        let path = d.join(file);
        std::fs::write(&path, b"MZ").unwrap();
        let r = crate::custom::Resolved {
            name_hint: file.into(),
            def: crate::custom::CustomDef {
                kind: "exe".into(),
                target: path.to_string_lossy().into_owned(),
                args: args.iter().map(|a| a.to_string()).collect(),
                ..Default::default()
            },
        };
        pc.store.add_custom(&r, file).unwrap().0
    };
    let mine = add("mine.exe", &[]);
    add("chrome.exe", &[]);
    add("engine.exe", &["--game", "x"]);
    for (n, f) in ["other.exe", "chrome.exe", "engine.exe"].iter().enumerate() {
        let image = d.join(f);
        pc.programs.0.lock().unwrap().0.push(ProcInfo { pid: 30 + n as u32, name: f.to_string(), image: Some(image) });
    }
    assert!(pc.found().is_empty());
    pc.programs.0.lock().unwrap().0.push(ProcInfo { pid: 40, name: "mine.exe".into(), image: Some(d.join("mine.exe")) });
    assert_eq!(pc.found(), [mine]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn what_hex_started_itself_is_not_found_a_second_time_nor_what_it_left_behind() {
    let mut pc = pc("own", vec![game(Source::Ea, "1", "Hades", "D:\\Lib\\common\\Hades", Some("Hades.exe"))]);
    pc.look();
    pc.launch.play(&pc.store.game("ea:1").unwrap(), &LaunchCmd::Uri { uri: "steam://rungameid/1".into() }).unwrap();
    pc.run(8, "D:\\Lib\\common\\Hades\\Hades.exe");
    pc.run(9, "D:\\Lib\\common\\Hades\\tray.exe");
    pc.wait("ea:1 Running");
    assert_eq!(pc.found(), ["ea:1"]);
    assert!(!pc.launch.is_outside("ea:1"));
    pc.launch.release_outside();
    std::thread::sleep(Duration::from_millis(20));
    assert!(pc.launch.is_active("ea:1"), "the switch is not about games Hex started");
    pc.end(8);
    pc.wait("ea:1 Stopped");
    assert!(pc.found().is_empty(), "a program that stays is no new run");
    // the same number again, for the game: the old program had ended before
    pc.end(9);
    pc.look();
    pc.run(9, "D:\\Lib\\common\\Hades\\Hades.exe");
    assert_eq!(pc.found(), ["ea:1"]);
}

#[test]
fn hex_that_stays_open_after_all_finds_the_game_again() {
    let mut pc = pc("resume", vec![game(Source::Steam, "1", "Hades", "D:\\Lib\\common\\Hades", None)]);
    pc.run(8, "D:\\Lib\\common\\Hades\\Hades.exe");
    assert_eq!(pc.found(), ["steam:1"]);
    assert!(pc.launch.shutdown_and_wait(Duration::from_secs(5)));
    assert!(pc.found().is_empty());
    pc.launch.resume();
    assert_eq!(pc.found(), ["steam:1"]);
}

#[test]
fn switched_off_the_time_so_far_is_kept_and_the_game_is_left_alone() {
    let mut pc = pc("off", vec![game(Source::Steam, "1", "Hades", "D:\\Lib\\common\\Hades", None)]);
    pc.run(8, "D:\\Lib\\common\\Hades\\Hades.exe");
    pc.found();
    pc.wait("steam:1 Running outside");
    pc.launch.release_outside();
    pc.wait("steam:1 Stopped outside");
    assert_eq!(*pc.rec.sessions.lock().unwrap(), ["steam:1"]);
    assert!(!pc.launch.is_outside("steam:1"));
}

#[test]
fn a_new_game_in_the_library_is_known_at_the_next_look() {
    let mut pc = pc("later", vec![]);
    pc.run(8, "D:\\Lib\\common\\Hades\\Hades.exe");
    assert_eq!(pc.look(), Look::Rested);
    let g = game(Source::Steam, "1", "Hades", "D:\\Lib\\common\\Hades", None);
    pc.store.apply_scan(vec![hex_sources::ScanReport { source: Source::Steam, info: Default::default(), result: Ok(vec![g]) }]).unwrap();
    assert_eq!(pc.found(), ["steam:1"]);
}

#[cfg(windows)]
#[test]
fn a_microsoft_store_game_is_known_by_its_package() {
    let places = ["C:\\Program Files\\WindowsApps\\Studio.Racer_1.0.0.0_x64__abc\\Racer.exe", "D:\\XboxGames\\Racer\\Content\\Racer.exe"];
    for (n, path) in places.iter().enumerate() {
        let mut pc = pc(&format!("package{n}"), vec![game(Source::Xbox, "Studio.Racer_abc", "Racer", "D:\\XboxGames\\Racer\\Content", None)]);
        pc.run(9, "C:\\Program Files\\WindowsApps\\Studio.Other_1.0.0.0_x64__abc\\Other.exe");
        assert!(pc.found().is_empty());
        pc.run(8, path);
        assert_eq!(pc.found(), ["xbox:Studio.Racer_abc"], "{path}");
    }
}

#[test]
fn a_dear_look_is_taken_less_often() {
    let ms = Duration::from_millis;
    assert_eq!(rest(ms(6), Look::Nothing), Duration::from_secs(30));
    assert_eq!(rest(ms(25), Look::Nothing), Duration::from_secs(75));
    assert_eq!(rest(ms(900), Look::Nothing), Duration::from_secs(120));
    assert_eq!(rest(ms(900), Look::Maybe), Duration::from_secs(10));
}
