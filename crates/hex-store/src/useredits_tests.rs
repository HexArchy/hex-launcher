use super::*;
use crate::Paths;
use hex_core::{LauncherInfo, ScannedGame};
use hex_sources::ScanReport;

struct Lib {
    st: Store,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn scan(st: &mut Store, src: Source, games: &[(&str, &str)]) {
    let games = games.iter().map(|(id, t)| ScannedGame::new(src, *id, *t, true)).collect();
    st.apply_scan(vec![ScanReport { source: src, info: LauncherInfo { installed: true, exe: None }, result: Ok(games) }]).unwrap();
}

/// Steam and Epic "Doom", Steam "Quake".
fn lib(name: &str) -> Lib {
    let dir = std::env::temp_dir().join(format!("hex-test-edits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut st = Store::open(Paths::new(&dir)).unwrap();
    scan(&mut st, Source::Steam, &[("1", "Doom"), ("2", "Quake")]);
    scan(&mut st, Source::Epic, &[("d", "DOOM")]);
    Lib { st, dir }
}

fn reopen(l: &mut Lib) {
    l.st.flush().unwrap();
    l.st = Store::open(Paths::new(&l.dir)).unwrap();
}

fn shown(st: &Store, id: &str) -> Game {
    st.library().games.into_iter().find(|g| g.id == id || g.copies.iter().any(|c| c.id == id)).unwrap()
}

/// "title/original" of the tile a copy is in.
fn name(st: &Store, id: &str) -> String {
    let g = shown(st, id);
    format!("{}/{}", g.title, g.original_title.unwrap_or_default())
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = Vec::new();
    image::RgbaImage::from_pixel(w, h, image::Rgba([200, 90, 30, 128])).write_to(&mut Cursor::new(&mut b), ImageFormat::Png).unwrap();
    b
}

fn set(st: &mut Store, id: &str, f: EditField) {
    st.set_user_picture(id, f, &prepare_picture(f, &png(40, 60)).unwrap()).unwrap();
}

fn files(l: &Lib) -> usize {
    l.st.sweep_user_art(&Default::default());
    std::fs::read_dir(l.dir.join("useart")).map_or(0, Iterator::count)
}

fn error(r: Result<impl std::fmt::Debug, StoreError>) -> String {
    r.unwrap_err().to_string()
}

#[test]
fn a_name_is_shown_everywhere_groups_nothing_and_survives_rescans_and_restarts() {
    let mut l = lib("name");
    l.st.set_user_title("epic:d", Some("  Quake ")).unwrap();
    assert_eq!(name(&l.st, "steam:1"), "Quake/Doom");
    assert_eq!(l.st.library().games.len(), 2, "the same name as another game does not merge the two");
    assert_eq!(l.st.title_of("steam:1").as_deref(), Some("Doom"));
    assert_eq!(l.st.game("steam:1").unwrap().title, "Doom", "lookups use the launcher's title");
    assert_eq!(l.st.shown_title("epic:d").as_deref(), Some("Quake"));
    l.st.record_session("epic:d", hex_core::Session { start: 5, secs: 60 }).unwrap();
    assert_eq!(l.st.all_sessions()[0].1, "Quake");
    // the store renames the game, and the launcher updates it
    scan(&mut l.st, Source::Steam, &[("1", "Doom"), ("2", "Quake")]);
    reopen(&mut l);
    assert_eq!(name(&l.st, "steam:1"), "Quake/Doom");
    for reset in [None, Some("  "), Some("Doom")] {
        l.st.set_user_title("steam:1", Some("Mine")).unwrap();
        l.st.set_user_title("steam:1", reset).unwrap();
        assert_eq!(name(&l.st, "steam:1"), "Doom/");
        assert!(l.st.lib.user_edits.is_empty());
    }
    assert!(l.st.set_user_title("steam:1", Some(&"x".repeat(121))).is_err());
    assert!(l.st.set_user_title("steam:99", Some("x")).is_err());
}

#[test]
fn an_edit_stays_when_another_copy_starts_or_the_edited_one_leaves() {
    let mut l = lib("copies");
    l.st.set_user_title("steam:1", Some("Mine")).unwrap();
    set(&mut l.st, "steam:1", EditField::Cover);
    l.st.set_preferred_copy("epic:d", true).unwrap();
    let g = shown(&l.st, "steam:1");
    assert_eq!((g.id.as_str(), g.title.as_str(), g.edited.len()), ("epic:d", "Mine", 2));
    // bought on GOG later, then everything else goes
    scan(&mut l.st, Source::Gog, &[("g", "Doom")]);
    scan(&mut l.st, Source::Epic, &[]);
    scan(&mut l.st, Source::Steam, &[("2", "Quake")]);
    assert_eq!(name(&l.st, "gog:g"), "Mine/Doom");
    // changed while the others are away: they do not bring the old name back
    l.st.set_user_title("gog:g", Some("Newer")).unwrap();
    scan(&mut l.st, Source::Steam, &[("1", "Doom")]);
    assert_eq!(name(&l.st, "steam:1"), "Newer/Doom");
    scan(&mut l.st, Source::Steam, &[]);
    l.st.reset_user_edit("gog:g", None).unwrap();
    scan(&mut l.st, Source::Steam, &[("1", "Doom")]);
    assert_eq!((name(&l.st, "steam:1"), files(&l)), ("Doom/".into(), 0));
}

#[test]
fn a_split_leaves_the_look_on_both_and_they_part_from_there() {
    let mut l = lib("split");
    l.st.set_user_title("steam:1", Some("Mine")).unwrap();
    set(&mut l.st, "steam:1", EditField::Cover);
    l.st.separate_copy("epic:d").unwrap();
    assert_eq!((name(&l.st, "steam:1"), name(&l.st, "epic:d")), ("Mine/Doom".into(), "Mine/DOOM".into()));
    l.st.set_user_title("epic:d", Some("Epic one")).unwrap();
    l.st.reset_user_edit("steam:1", Some(EditField::Cover)).unwrap();
    assert_eq!((name(&l.st, "steam:1"), name(&l.st, "epic:d")), ("Mine/Doom".into(), "Epic one/DOOM".into()));
    assert_eq!(
        (shown(&l.st, "steam:1").edited, shown(&l.st, "epic:d").edited.len(), files(&l)),
        (vec!["title".to_string()], 2, 1),
        "the other half still uses the file"
    );
    reopen(&mut l);
    // together again: the game it is joined to decides
    l.st.join_games("steam:1", "epic:d").unwrap();
    assert_eq!((name(&l.st, "epic:d"), shown(&l.st, "steam:1").edited.len()), ("Mine/Doom".into(), 2));
}

#[test]
fn a_join_shows_the_first_games_edits_and_undoing_it_gives_each_its_own() {
    let mut l = lib("join");
    l.st.set_user_title("steam:2", Some("Second")).unwrap();
    set(&mut l.st, "steam:2", EditField::Logo);
    l.st.join_games("steam:1", "steam:2").unwrap();
    assert_eq!(name(&l.st, "steam:1"), "Second/Doom", "what the first one lacks comes from the other");
    l.st.set_user_title("steam:2", Some("First")).unwrap();
    l.st.set_preferred_copy("steam:2", true).unwrap();
    let g = shown(&l.st, "steam:1");
    assert_eq!((g.id.as_str(), g.title.as_str(), g.edited), ("steam:2", "First", vec!["title".to_string(), "logo".into()]));
    l.st.separate_copy("steam:2").unwrap();
    assert_eq!((name(&l.st, "steam:1"), name(&l.st, "steam:2")), ("First/Doom".into(), "Second/Quake".into()));
    assert_eq!(shown(&l.st, "steam:1").edited, ["title"]);
    // a reset inside a join shows the original, not the other game's edit
    l.st.join_games("steam:1", "steam:2").unwrap();
    l.st.reset_user_edit("steam:1", None).unwrap();
    assert!(shown(&l.st, "steam:1").edited.is_empty());
    assert_eq!(files(&l), 0);
}

#[test]
fn pictures_replace_only_what_is_shown_and_every_one_has_its_own_reset() {
    let mut l = lib("pics");
    let own = l.dir.join("covers").join("own.jpg");
    l.st.set_art("steam:1", crate::ArtSet { cover: Some(own.clone()), square: Some(own.clone()), hero: Some(own.clone()), ..Default::default() });
    for f in &EditField::ALL[1..] {
        set(&mut l.st, "steam:1", *f);
    }
    set(&mut l.st, "steam:1", EditField::Cover);
    assert_eq!(files(&l), 4, "the replaced cover is gone");
    reopen(&mut l);
    let g = shown(&l.st, "steam:1");
    assert_eq!(g.edited, ["cover", "hero", "logo", "icon"]);
    assert_eq!((g.square, g.heroes.len(), g.heroes[0].kind.as_str()), (None, 1, "user"));
    let cover = g.cover.unwrap();
    assert!(cover.starts_with(l.dir.join("useart")) && l.st.is_image_allowed(&cover));
    assert_eq!(l.st.game("steam:1").unwrap().cover.as_ref(), Some(&own), "art passes keep working on the original");
    l.st.clear_art().unwrap();
    assert_eq!(files(&l), 4, "clearing downloaded pictures keeps chosen ones");
    std::fs::remove_file(&cover).unwrap();
    assert_eq!(shown(&l.st, "steam:1").edited, ["hero", "logo", "icon"], "a lost file shows the original");
    for f in &EditField::ALL[1..] {
        l.st.reset_user_edit("steam:1", Some(*f)).unwrap();
        assert!(!shown(&l.st, "steam:1").edited.iter().any(|e| e == f.as_str()));
    }
    assert_eq!((files(&l), l.st.lib.user_edits.len()), (0, 0));
}

#[test]
fn only_real_pictures_of_a_sane_size_pass() {
    let l = lib("bad");
    let f = l.dir.join("x.png");
    let read = |b: &[u8]| {
        std::fs::write(&f, b).unwrap();
        read_picture(&f).and_then(|b| prepare_picture(EditField::Cover, &b))
    };
    for bad in [
        &b""[..],
        b"hello, not a picture",
        b"\x89PNG\r\n\x1a\n broken",
        b"GIF89a\x01\x00\x01\x00",
        b"<svg xmlns='http://www.w3.org/2000/svg'/>",
        &png(40, 60)[..60],
    ] {
        assert_eq!(error(read(bad)), "not-image");
    }
    assert_eq!(error(read(&png(15, 60))), "too-small");
    assert_eq!(error(read(&png(16_385, 16))), "too-big");
    let fh = std::fs::File::create(&f).unwrap();
    fh.set_len(MAX_FILE + 1).unwrap();
    drop(fh);
    assert_eq!(error(read_picture(&f)), "too-big");
    assert_eq!(error(read_picture(&l.dir)), "not-image");
    assert_eq!(error(read_picture(&l.dir.join("gone.png"))), "io");
    for p in [r"\\srv\s\a.png", "//srv/s/a.png", r"\\?\UNC\srv\s\a.png"] {
        assert_eq!(error(read_picture(Path::new(p))), "network");
    }
    assert!(prepare_picture(EditField::Title, &png(40, 60)).is_err());
    let p = prepare_picture(EditField::Cover, &png(2400, 2400)).unwrap();
    assert_eq!((p.width, p.height, p.ext), (1200, 1200, "jpg"));
    let i = image::load_from_memory(&prepare_picture(EditField::Icon, &png(400, 200)).unwrap().bytes).unwrap();
    assert_eq!((i.width(), i.height(), i.color().has_alpha()), (256, 128, true));
}

#[test]
fn a_photo_is_turned_the_way_it_was_taken() {
    let mut jpg = Vec::new();
    image::RgbImage::from_pixel(60, 40, image::Rgb([9, 9, 9])).write_to(&mut Cursor::new(&mut jpg), ImageFormat::Jpeg).unwrap();
    // an Exif block with orientation 6 (turn right) after the start marker
    let mut exif = b"\xFF\xE1\x00\x22Exif\x00\x00MM\x00\x2A\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00".to_vec();
    exif.extend_from_slice(&jpg[2..]);
    let bytes = [&jpg[..2], &exif].concat();
    let p = prepare_picture(EditField::Cover, &bytes).unwrap();
    assert_eq!((p.width, p.height), (40, 60));
}

#[test]
fn a_full_folder_takes_no_more_and_a_failed_save_changes_nothing() {
    let mut l = lib("full");
    std::fs::create_dir_all(l.dir.join("useart")).unwrap();
    let big = l.dir.join("useart").join("big.bin");
    std::fs::File::create(&big).unwrap().set_len(MAX_TOTAL).unwrap();
    let pic = prepare_picture(EditField::Icon, &png(40, 40)).unwrap();
    assert_eq!(error(l.st.set_user_picture("steam:1", EditField::Icon, &pic)), "full");
    std::fs::remove_file(&big).unwrap();
    // the library file cannot be replaced
    std::fs::remove_file(l.dir.join("library.json")).unwrap();
    std::fs::create_dir_all(l.dir.join("library.json").join("x")).unwrap();
    assert!(l.st.set_user_picture("steam:1", EditField::Icon, &pic).is_err());
    assert_eq!((files(&l), shown(&l.st, "steam:1").edited.len()), (0, 0));
    std::fs::remove_dir_all(l.dir.join("library.json")).unwrap();
}

/// A file this system takes for a program: an `.exe`, on Linux one without that ending that may be executed.
fn program(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join(name);
        std::fs::write(&p, b"x").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }
    #[cfg(not(target_os = "linux"))]
    {
        let p = dir.join(format!("{name}.exe"));
        std::fs::write(&p, b"x").unwrap();
        p
    }
}

#[test]
fn a_custom_game_is_looked_up_by_its_new_name_and_takes_its_pictures_along_when_removed() {
    let mut l = lib("custom");
    let exe = program(&l.dir, "a");
    let r = crate::custom::resolve_file(&exe, |p| p.is_file()).unwrap();
    let (id, _) = l.st.add_custom(&r, "a_game").unwrap();
    l.st.set_user_title(&id, Some("Hades")).unwrap();
    set(&mut l.st, &id, EditField::Icon);
    assert_eq!(l.st.game(&id).unwrap().title, "Hades");
    assert!(l.st.needs_art_link().contains(&(id.clone(), "Hades".into())));
    assert_eq!(l.st.title_of(&id).as_deref(), Some("a_game"));
    l.st.remove_custom(&id).unwrap();
    assert_eq!((files(&l), l.st.lib.user_edits.len()), (0, 0));
}

#[test]
fn an_older_background_moves_in_once_and_damaged_entries_cost_only_themselves() {
    let mut l = lib("adopt");
    let f = l.dir.join("old.jpg");
    std::fs::write(&f, png(320, 180)).unwrap();
    l.st.adopt_background("epic:d", &f).unwrap();
    l.st.adopt_background("gone:1", &f).unwrap();
    let hero = shown(&l.st, "steam:1").heroes;
    assert_eq!((hero[0].width, hero[0].height, hero[0].path.extension().unwrap().to_str()), (320, 180, Some("png")));
    l.st.adopt_background("steam:1", &f).unwrap();
    assert_eq!((shown(&l.st, "steam:1").heroes, files(&l)), (hero, 2), "a chosen one is not replaced");
    l.st.flush().unwrap();
    let p = l.dir.join("library.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    v["userEdits"]["steam:2"] = serde_json::json!({ "cover": { "file": "../../secret.png" }, "n": 9 });
    v["userEdits"]["steam:3"] = serde_json::json!("junk");
    std::fs::write(&p, v.to_string()).unwrap();
    l.st = Store::open(Paths::new(&l.dir)).unwrap();
    assert!(shown(&l.st, "steam:2").edited.is_empty());
    assert_eq!(shown(&l.st, "steam:1").edited, ["hero"]);
    v["userEdits"] = serde_json::json!([1]);
    std::fs::write(&p, v.to_string()).unwrap();
    l.st = Store::open(Paths::new(&l.dir)).unwrap();
    assert_eq!(l.st.library().games.len(), 2);
}

#[test]
fn games_of_an_added_folder_take_the_look_of_their_tile_and_leave_it_whole_when_taken_back() {
    let mut l = lib("folder");
    l.st.set_user_title("steam:1", Some("Rip")).unwrap();
    set(&mut l.st, "steam:1", EditField::Cover);
    let exe = program(&l.dir, "doom");
    let r = crate::custom::resolve_file(&exe, |p| p.is_file()).unwrap();
    let added = l.st.add_custom_many(&[(r, "Doom".into())]).unwrap();
    let id = added[0].clone().unwrap().0;
    assert_eq!((name(&l.st, &id), l.st.lib.user_edits.contains_key(&id)), ("Rip/Doom".into(), true));
    assert_eq!(l.st.remove_custom_many(&[id]).unwrap(), 1);
    assert_eq!((name(&l.st, "steam:1"), files(&l)), ("Rip/Doom".into(), 1));
}

#[test]
fn a_backup_adds_what_is_missing_to_all_copies_and_its_pictures_once() {
    let mut a = lib("back-a");
    a.st.set_user_title("steam:1", Some("Old")).unwrap();
    set(&mut a.st, "steam:1", EditField::Cover);
    let (edits, from) = a.st.export_edits().unwrap();
    let data = |f: &str| std::fs::read(from.get(f)?).ok();
    let mut b = lib("back-b");
    b.st.set_user_title("epic:d", Some("New")).unwrap();
    b.st.restore_edits(&edits, false, &data).unwrap();
    assert_eq!((name(&b.st, "steam:1"), shown(&b.st, "steam:1").edited.len(), files(&b)), ("New/Doom".into(), 2, 1));
    assert_eq!(b.st.lib.user_edits["steam:1"], b.st.lib.user_edits["epic:d"]);
    b.st.restore_edits(&edits, true, &|_| None).unwrap();
    assert_eq!((name(&b.st, "epic:d"), shown(&b.st, "steam:1").edited.len()), ("Old/Doom".into(), 2), "a picture that cannot be had leaves the present one");
}

#[test]
fn icon_files_of_windows_and_macos_are_read_on_every_system() {
    let mut ico = Vec::new();
    image::RgbaImage::new(48, 48).write_to(&mut Cursor::new(&mut ico), ImageFormat::Ico).unwrap();
    let icns = |parts: &[&[u8]]| {
        let mut b = b"icns\0\0\0\0".to_vec();
        for p in parts {
            b.extend(b"ic07");
            b.extend((p.len() as u32 + 8).to_be_bytes());
            b.extend(*p);
        }
        b
    };
    let (small, big) = (png(32, 32), png(200, 200));
    let size = |b: &[u8]| prepare_picture(EditField::Icon, b).map(|p| (p.width, p.height, p.ext));
    assert_eq!(size(&ico).unwrap(), (48, 48, "png"));
    assert_eq!(size(&icns(&[b"old", &small, &big, &small])).unwrap(), (200, 200, "png"));
    for bad in [icns(&[]), icns(&[b"old"]), b"icns".to_vec(), b"icns\0\0\0\0ic07\0\0\0\0abc".to_vec(), b"icns\0\0\0\0ic07\xff\xff\xff\xff".to_vec()] {
        assert_eq!(error(size(&bad)), "not-image");
    }
}
