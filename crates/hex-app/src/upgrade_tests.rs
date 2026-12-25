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
    fn of(fixture: &str, name: &str) -> Folder {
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
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(fixture), &d);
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
    assert_eq!(crate::profiles::view(&d.0).iter().map(|p| (p.name.as_str(), p.active)).next_back(), Some(("Second", false)));
}

#[test]
fn everything_of_0_4_9_is_there_and_starting_changes_no_file() {
    let d = Folder::of("0.4.9", "start");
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
    let d = Folder::of("0.4.9", "scan");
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

/// `0.4.9-after-newer`: this version filled the folder of the first fixture further (Xbox and itch games, a rating, a note, a name, a
/// smart collection, a split and a joined game, one sync), then 0.4.9 opened it, scanned, made Bought Later a favourite, changed the
/// theme and saved both files.
#[test]
fn a_visit_to_0_4_9_loses_nothing_and_does_not_look_like_deletions_to_sync() {
    use hex_store::libsync::run;
    let d = Folder::of("0.4.9-after-newer", "back");
    let o = d.start();
    let st = o.store.lock().unwrap();
    let tile = |id: &str| st.tile(id).unwrap_or_else(|| panic!("{id} is gone"));
    assert_eq!((tile("steam:10").rating, st.note("steam:10").unwrap().as_deref()), (Some(5), Some("a note")));
    assert_eq!(st.shown_title("epic:Moth").as_deref(), Some("My Moth"));
    assert!(tile("steam:20").hidden && tile("steam:20").copies.len() == 2 && tile("itch:7").favorite);
    assert_eq!((tile("steam:30").copies.len(), tile("epic:Moth").copies.len(), st.smart_collections().len()), (0, 2, 1));
    let s = st.settings();
    assert_eq!((s.disabled_sources, s.launcher), (vec![Source::Riot, Source::Rockstar], Some(Source::Itch)));
    assert_eq!((s.home_pins, s.text_size.as_str(), s.theme.as_str()), (vec!["itch:7".to_string()], "large", "graphite"));

    // sync: the library it knows is the one from before the visit
    let after = st.library_value().unwrap();
    let mut before = after.clone();
    before["user"]["steam:40"]["favorite"] = false.into();
    before.as_object_mut().unwrap().remove("syncRev");
    let (groups, now) = (st.copy_groups(), 1_800_000_000_000);
    let known = run(&before, None, &[], &groups, "this", now).replica;
    let next = run(&after, Some(&known), &[], &groups, "this", now + 1000);
    let empty = serde_json::json!({ "user": {}, "collections": [], "custom": {}, "artLinks": {}, "scanned": {} });
    let other = run(&empty, None, &[next.replica.doc], &[], "other", now + 2000).library.unwrap();
    // its joined copy gets the favourite too, as a click in this version would have done
    let mut user = after["user"].clone();
    user["epic:Moth"]["favorite"] = true.into();
    assert_eq!(next.library.unwrap()["user"], user);
    for (id, u) in user.as_object().unwrap() {
        for k in ["favorite", "hidden", "status", "rating", "note", "collections", "playtimeSecs"] {
            let set = |v: &serde_json::Value| Some(v.clone()).filter(|v| !matches!(v.to_string().as_str(), "null" | "false" | "0" | "[]"));
            assert_eq!(set(&other["user"][id][k]), set(&u[k]), "{id} {k}");
        }
    }
    assert_eq!((&other["collections"], other["smartCollections"]["items"].as_array().map(Vec::len)), (&after["collections"], Some(1)));
}

/// Whatever a power cut left half written: Hex starts, the rest is there, and the next save of that part does not destroy what was
/// in the file.
#[test]
fn a_damaged_file_costs_only_itself_and_is_kept() {
    let files = [
        "library.json",
        "settings.json",
        "accounts.dat",
        "addons/state.json",
        "display-prefs.json",
        "extras.json",
        "friends.json",
        "launch-options.json",
        "notifications.json",
        "profiles.json",
        "shop/wishlist.json",
        "mcp.json",
        "thirdparty-choice.json",
        "accounts-cache.json",
        "ea-offers.json",
        "window.json",
    ];
    // nothing of the user's is in these
    let small = ["mcp.json", "thirdparty-choice.json", "accounts-cache.json", "ea-offers.json", "window.json"];
    for f in files {
        let d = Folder::of("0.4.9", &format!("damage-{}", f.replace('/', "-")));
        let whole = std::fs::read(d.0.join(f)).unwrap();
        let half = &whole[..whole.len() / 2];
        std::fs::write(d.0.join(f), half).unwrap();
        {
            let o = d.start();
            let mut st = o.store.lock().unwrap();
            assert_eq!(st.tile("steam:10").is_some(), f != "library.json", "{f}");
            assert_eq!(st.settings().theme == "black", f != "settings.json", "{f}");
            assert_eq!(o.accounts.credential(Source::Gog).is_some(), f != "accounts.dat", "{f}");
            assert_eq!(o.addons.info("dev.hex.random-game").is_some_and(|a| a.enabled), f != "addons/state.json", "{f}");
            assert_eq!(o.shop.export_backup().items.len(), usize::from(f != "shop/wishlist.json"), "{f}");
            // every part is saved again
            st.create_collection("New").unwrap();
            st.save().unwrap();
            let s = st.settings();
            st.set_settings(s).unwrap();
            let c = hex_accounts::Credential { access_token: Some("t".into()), ..Default::default() };
            o.accounts.put_named("new", c).unwrap();
            let _ = o.addons.set_enabled("dev.hex.theme-dusk", false);
            let _ = o.display_prefs.set("steam:40", Some(crate::display::Pref { hdr: true, ..Default::default() }));
            let _ = o.launch_opts.set("steam:40", crate::launchopts::Opts { args: "-x".into(), ..Default::default() });
            let _ = o.extras.patch(None, None, None, Some(false));
            o.friends.set_social(|s| s.on = true);
            o.notes.push("found", "k", "t", "", 1_790_000_000);
            let _ = o.shop.import_backup(&hex_shop::ShopBackup { ignored: vec!["steam:7".into()], ..Default::default() }, false);
            let _ = crate::profiles::create(&d.0, "Third", 5);
        }
        assert!(small.contains(&f) || d.files().values().any(|b| b == half), "{f}: the damaged file is gone");
    }
}

#[test]
fn damaged_files_leave_a_note_each_and_only_once() {
    let d = Folder::of("0.4.9", "damaged");
    let told = |o: &Opened| o.notes.list().items.into_iter().filter(|n| n.kind == "data").map(|n| (n.key, n.title, n.read)).collect::<Vec<_>>();
    let break_it = || {
        for f in ["settings.json", "library.json"] {
            std::fs::write(d.0.join(f), b"{ broken").unwrap();
            let _ = std::fs::remove_file(d.0.join(format!("{f}.bak")));
        }
    };
    break_it();
    let two = [("library.json".to_string(), "reset".to_string(), false), ("settings.json".to_string(), "reset".to_string(), false)];
    let mut first = told(&d.start());
    first.sort();
    assert_eq!(first, two);
    assert_eq!(told(&d.start()).len(), 2, "nothing new at the next start");
    break_it();
    assert_eq!(told(&d.start()).len(), 4, "damaged again: told again");
}
