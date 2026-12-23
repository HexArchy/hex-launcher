//! An update from 0.4.9: `tests/fixtures/0.4.9` is a data folder written by the code of that release (every file it knows, two profiles,
//! two add-ons), opened here the way the app opens its data at start. The sign-ins are sealed with the stand-in below.
use super::{open_data, Opened};
use hex_core::{LauncherInfo, ScannedGame, Source};
use hex_sources::ScanReport;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Plain;
impl hex_platform::Sealer for Plain {
    fn seal(&self, plain: &[u8]) -> hex_platform::Result<Vec<u8>> {
        Ok([b"SEALED:", plain].concat())
    }
    fn open(&self, sealed: &[u8]) -> hex_platform::Result<Vec<u8>> {
        Ok(sealed.strip_prefix(b"SEALED:").unwrap_or_default().to_vec())
    }
}

struct Folder(PathBuf);
impl Folder {
    fn of_0_4_9(name: &str) -> Folder {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap().flatten() {
                let to = to.join(e.file_name());
                if e.path().is_dir() {
                    copy(&e.path(), &to);
                } else {
                    std::fs::copy(e.path(), to).unwrap();
                }
            }
        }
        let d = std::env::temp_dir().join(format!("hex-test-upgrade-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/0.4.9"), &d);
        Folder(d)
    }
    fn start(&self) -> Opened {
        open_data(&self.0, Arc::new(Plain)).unwrap()
    }
    /// Every file and what is in it, without the `.bak` copies.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        fn walk(d: &Path, base: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, base, out);
                } else if p.extension().is_none_or(|x| x != "bak") {
                    out.insert(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.0, &self.0, &mut out);
        out
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the launchers of that PC answer now: Steam lists more than it did, and there is an Xbox app with a game the user hid.
fn scan() -> Vec<ScanReport> {
    let of = |s: Source, games: &[(&str, &str, bool, u64)]| ScanReport {
        source: s,
        info: LauncherInfo { installed: true, exe: None },
        result: Ok(games.iter().map(|(id, t, on, secs)| ScannedGame { playtime_secs: *secs, ..ScannedGame::new(s, *id, *t, *on) }).collect()),
    };
    let steam = [
        ("10", "Counter-Strike", true, 36_000),
        ("20", "Hidden Path", true, 0),
        ("30", "Shared Game", false, 7200),
        ("40", "Bought Later", true, 0),
        ("50", "Never Listed", false, 0),
    ];
    vec![
        of(Source::Steam, &steam),
        of(Source::Epic, &[("Fennec", "Shared Game", true, 0), ("Moth", "Night Moth", true, 0)]),
        of(Source::Xbox, &[("hp", "Hidden Path", true, 0)]),
    ]
}

fn check(d: &Folder, o: &Opened) {
    let st = o.store.lock().unwrap();
    assert!(st.open_warnings().is_empty(), "{:?}", st.open_warnings());
    let tile = |id: &str| st.tile(id).unwrap_or_else(|| panic!("{id} is gone"));
    assert!(tile("steam:10").favorite && tile("steam:10").playtime_secs == 36_000);
    assert_eq!(tile("steam:10").cover.unwrap(), Path::new("D:\\Hex\\covers\\10.jpg"));
    assert!(tile("steam:20").hidden);
    let shared = tile("epic:Fennec");
    assert_eq!(
        (shared.id.as_str(), shared.copies.len(), shared.status.as_deref(), &shared.collections[..]),
        ("epic:Fennec", 2, Some("done"), &["Co-op".to_string()][..])
    );
    assert_eq!((tile("epic:Moth").playtime_secs, tile("epic:Moth").last_played), (5400, Some(1_785_180_000)));
    assert_eq!((tile("ubisoft:55").playtime_secs, tile("gog:777").owned), (90_000, true));
    let mine = tile("custom:db9f6267");
    assert_eq!((mine.title.as_str(), mine.favorite, mine.playtime_secs), ("Renamed By Hand", true, 600));
    assert_eq!((st.art_link("custom:db9f6267"), st.custom_def("custom:db9f6267").unwrap().args.len()), (Some(440), 1));
    assert_eq!(st.custom_def("custom:a8680601").unwrap().target, "steam://rungameid/12345");
    assert_eq!((st.all_sessions().len(), st.collections()), (4, &["Co-op".to_string(), "Пустая".to_string()][..]));
    assert!(tile("steam:40").added_at.is_some() && tile("steam:10").added_at.is_none());

    // every setting 0.4.9 wrote is what it was; what is new since asks and switches on nothing
    let now = serde_json::to_value(st.settings()).unwrap();
    let old: serde_json::Value =
        serde_json::from_slice(&std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/0.4.9/settings.json")).unwrap()).unwrap();
    for (k, v) in old["settings"].as_object().unwrap() {
        assert_eq!(&now[k], v, "{k}");
    }
    assert_eq!(now["setupOffer"], "");

    let o_ = o.launch_opts.get("steam:10").unwrap();
    assert_eq!((o_.args.as_str(), o_.exe.as_deref(), o_.skip_launcher), ("-novid", Some("bin/cs.exe"), true));
    let p = o.display_prefs.get("steam:10").unwrap();
    assert!(p.hdr && p.mode.is_some());
    let n = o.notes.list();
    assert_eq!((n.items.len(), n.unread), (2, 1));
    let s = o.shop.export_backup();
    assert_eq!((s.items.len(), s.items[0].target.is_some(), &s.ignored[..]), (1, true, &["steam:66".to_string()][..]));
    let s = s.settings.unwrap();
    assert_eq!((s.region.as_str(), s.currency.as_str(), s.notify_toast, s.sources.plati), ("KZ", "USD", true, Some(false)));
    assert!([Source::Epic, Source::Gog].iter().all(|x| o.accounts.credential(*x).is_some()) && o.accounts.named_credential("xbox").is_some());
    let e = o.extras.view();
    assert!(e.enabled && e.has_key && e.hltb && e.profile == "76561190000000000");
    let f = o.friends.view();
    assert!(o.friends.enabled() && !o.friends.platform_on("gog"));
    assert_eq!((f.people.len(), f.people[0].accounts.len()), (1, 2), "joined by hand");
    let a = o.addons.info("dev.hex.random-game").unwrap();
    assert!(a.enabled && a.error.is_none() && a.permissions.iter().all(|p| p.granted == (p.name != "games.read")));
    assert_eq!(a.settings["count"].as_f64(), Some(9.0));
    assert!(o.addons.active_theme().is_some());
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(d.0.join("addons/.data/dev.hex.random-game.json")).unwrap()).unwrap();
    assert_eq!(kept["k"]["a"], 1);
    assert_eq!(crate::profiles::view(&d.0).iter().map(|p| (p.name.as_str(), p.active)).last(), Some(("Second", false)));
}

#[test]
fn everything_of_0_4_9_is_there_and_starting_changes_no_file() {
    let d = Folder::of_0_4_9("start");
    let before = d.files();
    for _ in 0..2 {
        check(&d, &d.start());
        let after = d.files();
        let changed: Vec<_> = after.iter().filter(|(k, v)| before.get(*k) != Some(v)).map(|x| x.0).collect();
        assert!(changed.is_empty() && after.len() == before.len(), "{changed:?}");
    }
    // the other profile
    crate::profiles::set_active(&d.0, &crate::profiles::view(&d.0)[1].id).unwrap();
    let o = d.start();
    assert_eq!(o.store.lock().unwrap().tile("steam:10").unwrap().status.as_deref(), Some("playing"));
}

#[test]
fn the_first_scan_after_the_update_announces_and_shows_nothing_by_itself() {
    let d = Folder::of_0_4_9("scan");
    let mut seen = None;
    for _ in 0..2 {
        let o = d.start();
        {
            let mut st = o.store.lock().unwrap();
            let before = st.copy_ids().into_iter().collect();
            st.apply_scan(scan()).unwrap();
            let after: Vec<_> = st.library().games.iter().map(|g| (g.id.clone(), g.title.clone(), g.added_at.is_some())).collect();
            assert!(crate::notify::new_games(&before, &after).is_empty());
            assert!(st.tile("xbox:hp").unwrap().hidden && st.tile("steam:50").is_some());
        }
        check(&d, &o);
        drop(o);
        let files = d.files();
        assert!(seen.is_none_or(|s| s == files), "the second start changes nothing");
        seen = Some(files);
    }
}
