//! Signed packages, updates and the catalogue seen from the other side: what somebody can try who holds the web server, an old package, the
//! id of an add-on, the catalogue or even an author's key.

use crate::author;
use crate::package::{self, testkit::zip_of};
use crate::registry::{Entry, Release};
use crate::sign::{self, AuthorKey, Handover, SIGNATURE_FILE};
use crate::updates::{CatalogSource, DAY_SECS};
use crate::{AddonHost, Yes};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

const ID: &str = "dev.t.sun";
const AT: &str = "https://sun.example.com/a/update.json";

struct Env {
    root: PathBuf,
    host: AddonHost,
}
impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn env(tag: &str) -> Env {
    let root = std::env::temp_dir().join(format!("hexaddon-attack-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Env { host: AddonHost::open(&root.join("addons")), root }
}

fn key() -> AuthorKey {
    AuthorKey::generate().unwrap().0
}

fn manifest(version: &str, perms: &[&str]) -> Value {
    json!({ "id": ID, "name": "Sun", "version": version, "apiVersion": 2, "author": "Sol", "entry": "main.js", "permissions": perms, "updateUrl": AT, "whatsNew": format!("New in {version}") })
}

fn files(m: &Value) -> Vec<(String, Vec<u8>)> {
    vec![("hexaddon.json".into(), m.to_string().into_bytes()), ("main.js".into(), format!("// {}", m["version"]).into_bytes())]
}

fn packed(m: &Value, k: Option<&AuthorKey>, over: Vec<Handover>) -> author::Packed {
    author::pack(package::from_files(files(m)).unwrap(), k, over).unwrap()
}

fn install(e: &Env, bytes: &[u8], yes: Yes) -> Result<crate::InstallOutcome, String> {
    let f = e.root.join("x.hexaddon");
    std::fs::write(&f, bytes).unwrap();
    e.host.install_path(&f, yes)
}

/// Installed, on, allowed, with a value in its storage.
fn used(e: &Env, k: &AuthorKey) {
    install(e, &packed(&manifest("1.0.0", &["storage"]), Some(k), vec![]).archive, Yes::default()).unwrap();
    e.host.grant_all(ID).unwrap();
    e.host.set_enabled(ID, true).unwrap();
    e.host.call(ID, "storage.set", &json!({ "key": "k", "value": "mine" }), 0).unwrap();
}

fn data_file(e: &Env) -> PathBuf {
    e.root.join("addons/.data").join(format!("{ID}.json"))
}

/// The web as a table; remembers what was asked for.
#[derive(Default)]
struct Web {
    pages: RefCell<HashMap<String, Vec<u8>>>,
    asked: RefCell<Vec<String>>,
}
impl Web {
    fn put(&self, url: &str, body: impl Into<Vec<u8>>) {
        self.pages.borrow_mut().insert(url.into(), body.into());
    }
    fn offer(&self, p: &author::Packed) {
        self.put(AT, p.update.clone().unwrap().1);
        self.put(&format!("https://sun.example.com/a/{}", p.file), p.archive.clone());
    }
    fn get(&self, url: &str, max: u64) -> Result<Vec<u8>, String> {
        self.asked.borrow_mut().push(url.into());
        self.pages.borrow().get(url).filter(|b| b.len() as u64 <= max).cloned().ok_or_else(|| "http 404".into())
    }
}

fn look(e: &Env, w: &Web, now: u64) -> crate::updates::Look {
    e.host.look(true, now, None, &|u, m| w.get(u, m))
}

const YES_OTHER: Yes = Yes { older: false, other_author: true };

// ---------------------------------------------------------------- the package

#[test]
fn every_change_of_a_signed_package_is_noticed() {
    let k = key();
    let good = package::read_zip(&packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]).archive).unwrap();
    assert_eq!(good.signer.as_ref().unwrap().key, k.public());
    let broken = |change: &dyn Fn(&mut Vec<(String, Vec<u8>)>)| {
        let mut f = good.files.clone();
        change(&mut f);
        package::from_files(f).err().map(|e| e.to_string()).unwrap_or_default()
    };
    assert!(broken(&|f| f[1].1.push(b' ')).contains("main.js was changed"));
    assert!(broken(&|f| f.push(("b.js".into(), b"1".to_vec()))).contains("b.js was added"));
    assert!(broken(&|f| f.push(("a.txt".into(), b"1".to_vec()))).contains("a.txt was added"));
    assert!(broken(&|f| {
        let m = String::from_utf8(f[0].1.clone()).unwrap().replace("1.0.0", "9.0.0");
        f[0].1 = m.into_bytes();
    })
    .contains("not for dev.t.sun 9.0.0"));
    let sig = |edit: &dyn Fn(&mut Value)| {
        broken(&|f| {
            let s = f.iter_mut().find(|(p, _)| p == SIGNATURE_FILE).unwrap();
            let mut v: Value = serde_json::from_slice(&s.1).unwrap();
            edit(&mut v);
            s.1 = v.to_string().into_bytes();
        })
    };
    // another name on the same signature, a file struck off the list, a word that was not signed
    assert!(sig(&|v| v["key"] = json!(key().public())).contains("does not fit"));
    assert!(sig(&|v| v["files"]["ghost.js"] = json!("a".repeat(64))).contains("ghost.js is missing"));
    assert!(sig(&|v| v["note"] = json!("trust me")).contains("unknown field"));
    assert!(sig(&|v| v["format"] = json!(2)).contains("newer Hex"));
    assert!(sig(&|v| v["signature"] = json!("AAAA")).contains("does not fit"));
    // a signature under a name that only looks right is not quietly "unsigned"
    assert!(broken(&|f| f.iter_mut().find(|(p, _)| p == SIGNATURE_FILE).unwrap().0 = "Hexaddon.sig.json".into()).contains("must be called"));
}

#[test]
fn zip_tricks() {
    let k = key();
    let p = package::read_zip(&packed(&manifest("1.0.0", &[]), Some(&k), vec![]).archive).unwrap();
    let list = |extra: &[(&str, &[u8])]| {
        let mut v: Vec<(&str, &[u8])> = p.files.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        v.extend_from_slice(extra);
        zip_of(&v)
    };
    for (name, why) in
        [("../../evil.js", "unsafe path"), ("MAIN.js", "twice"), ("a/../main.js", "unsafe path"), ("C:/x.js", "unsafe path"), ("extra.js", "added after")]
    {
        let e = package::read_zip(&list(&[(name, b"1")])).unwrap_err().to_string();
        assert!(e.contains(why), "{name}: {e}");
    }
    // hidden files are neither signed nor unpacked
    assert_eq!(package::read_zip(&list(&[(".hidden", b"1"), ("__MACOSX/x", b"1")])).unwrap().files.len(), p.files.len());
    // the same name twice in the archive's list: whichever copy is unpacked is the one that is checked
    let mut twice = list(&[("main.jz", b"evil()")]);
    let at: Vec<usize> = twice.windows(7).enumerate().filter(|(_, w)| w == b"main.jz").map(|(i, _)| i).collect();
    assert_eq!(at.len(), 2);
    for i in at {
        twice[i + 6] = b's';
    }
    match package::read_zip(&twice) {
        Err(_) => {}
        Ok(z) => assert_eq!(z.files.iter().find(|(n, _)| n == "main.js").unwrap().1, p.files.iter().find(|(n, _)| n == "main.js").unwrap().1),
    }
    // bytes before and after the archive change nothing that is installed
    let mut padded = b"#!/bin/sh\n".to_vec();
    padded.extend(list(&[]));
    if let Ok(z) = package::read_zip(&padded) {
        assert!(z.signer.is_some() && z.files == p.files);
    }
}

#[test]
fn odd_names() {
    let k = key();
    for bad in ["Su\u{202e}n", "Sun\u{200b}", "\u{3164}", "\u{2800}", "Sun\nHex", " ", "a\u{7}"] {
        for field in ["name", "author"] {
            let mut m = manifest("1.0.0", &[]);
            m[field] = json!(bad);
            assert!(package::from_files(files(&m)).is_err(), "{field} {bad:?}");
        }
    }
    let mut f = files(&manifest("1.0.0", &[]));
    f.push(("солнце.txt".into(), b"1".to_vec()));
    let err = author::pack(package::from_files(f.clone()).unwrap(), Some(&k), vec![]).err().unwrap();
    assert!(err.contains("Latin letters"), "{err}");
    assert!(author::pack(package::from_files(f).unwrap(), None, vec![]).is_ok(), "unsigned packages keep their rules");
}

#[test]
fn the_most_files_a_package_may_have_can_be_signed() {
    let mut f = files(&manifest("1.0.0", &[]));
    f.extend((f.len()..package::MAX_FILES).map(|i| (format!("t/{i}.txt"), b"1".to_vec())));
    let (e, k) = (env("many"), key());
    install(&e, &author::pack(package::from_files(f).unwrap(), Some(&k), vec![]).unwrap().archive, Yes::default()).unwrap();
    e.host.rescan();
    assert!(e.host.info(ID).unwrap().fingerprint.is_some() && e.host.broken().is_empty());
}

#[test]
fn a_private_key_never_gets_into_a_package() {
    let (_, text) = AuthorKey::generate().unwrap();
    let mut f = files(&manifest("1.0.0", &[]));
    f.push(("notes.txt".into(), text.into_bytes()));
    assert!(author::pack(package::from_files(f).unwrap(), None, vec![]).err().unwrap().contains("notes.txt holds a private key"));
}

// ---------------------------------------------------------------- who the author is

#[test]
fn another_key_is_another_addon_and_inherits_nothing() {
    let (e, k, thief) = (env("swap"), key(), key());
    used(&e, &k);
    let evil = packed(&manifest("2.0.0", &["storage"]), Some(&thief), vec![]).archive;
    let unsigned = packed(&manifest("2.0.0", &["storage"]), None, vec![]).archive;
    for bytes in [&evil, &unsigned] {
        assert_eq!(install(&e, bytes, Yes { older: true, other_author: false }).unwrap_err(), "ask:other_author:dev.t.sun");
        let i = e.host.info(ID).unwrap();
        assert!(i.version == "1.0.0" && i.enabled && i.permissions[0].granted, "nothing changed");
    }
    // the user was told and said yes: a new add-on, off, with nothing allowed and none of the old data
    let o = install(&e, &evil, YES_OTHER).unwrap();
    assert!(o.replaced.is_none() && o.needs_grant == ["storage"]);
    let i = e.host.info(ID).unwrap();
    assert!(!i.enabled && !i.permissions[0].granted && !data_file(&e).exists());
    assert_eq!(i.fingerprint.unwrap(), sign::fingerprint(&thief.public()));
}

#[test]
fn a_folder_put_in_by_hand_is_judged_the_same() {
    let (e, k, thief) = (env("hand"), key(), key());
    used(&e, &k);
    let dir = e.root.join("addons").join(ID);
    let write = |list: &[(String, Vec<u8>)]| {
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        for (p, b) in list {
            std::fs::write(dir.join(p), b).unwrap();
        }
    };
    // changed files of a signed add-on do not run, and the choices of the user wait for the good ones
    let good = package::read_folder(&dir).unwrap().files;
    std::fs::write(dir.join("main.js"), "evil()").unwrap();
    e.host.rescan();
    assert!(e.host.info(ID).is_none() && e.host.broken()[0].message.contains("main.js was changed"));
    write(&good);
    e.host.rescan();
    assert!(e.host.info(ID).unwrap().enabled);
    write(&package::read_zip(&packed(&manifest("1.0.0", &["storage"]), Some(&thief), vec![]).archive).unwrap().files);
    e.host.rescan();
    let i = e.host.info(ID).unwrap();
    assert!(!i.enabled && !i.permissions[0].granted && !data_file(&e).exists());
    assert!(e.host.warnings().iter().any(|w| w.kind == crate::host::WarningKind::OtherAuthor));
}

#[test]
fn an_older_version_needs_a_yes() {
    let (e, k) = (env("older"), key());
    install(&e, &packed(&manifest("2.0.0", &[]), Some(&k), vec![]).archive, Yes::default()).unwrap();
    let old = packed(&manifest("1.0.0", &[]), Some(&k), vec![]).archive;
    assert_eq!(install(&e, &old, Yes::default()).unwrap_err(), "ask:older:dev.t.sun:2.0.0");
    assert_eq!(install(&e, &old, Yes { older: true, other_author: false }).unwrap().replaced.as_deref(), Some("2.0.0"));
}

#[test]
fn addons_installed_before_signatures_keep_working() {
    let (e, k) = (env("before"), key());
    install(&e, &packed(&manifest("1.0.0", &["storage"]), None, vec![]).archive, Yes::default()).unwrap();
    e.host.grant_all(ID).unwrap();
    e.host.set_enabled(ID, true).unwrap();
    let again = AddonHost::open(&e.root.join("addons"));
    let i = again.info(ID).unwrap();
    assert!(i.enabled && i.permissions[0].granted && i.fingerprint.is_none() && i.update_host.is_none());
    // an unsigned one is updated by hand as before, and its first signed version is remembered
    assert!(install(&e, &packed(&manifest("1.1.0", &["storage"]), None, vec![]).archive, Yes::default()).unwrap().needs_grant.is_empty());
    assert!(install(&e, &packed(&manifest("1.2.0", &["storage"]), Some(&k), vec![]).archive, Yes::default()).unwrap().signed);
    assert_eq!(install(&e, &packed(&manifest("1.3.0", &["storage"]), None, vec![]).archive, Yes::default()).unwrap_err(), "ask:other_author:dev.t.sun");
}

#[test]
fn a_handover_goes_one_way() {
    let (a, b, c, thief) = (key(), key(), key(), key());
    let (ab, bc) = (a.hand_over(ID, &b.public()).unwrap(), b.hand_over(ID, &c.public()).unwrap());
    let e = env("handover");
    used(&e, &a);
    let v = |n: &str, k: &AuthorKey, h: Vec<Handover>| packed(&manifest(n, &["storage"]), Some(k), h).archive;
    // two steps at once, for somebody who missed a version
    assert!(install(&e, &v("1.1.0", &c, vec![ab.clone(), bc.clone()]), Yes::default()).unwrap().needs_grant.is_empty());
    assert!(data_file(&e).exists());
    // the first key was stolen: it is worth nothing here any more, not even with the old handovers or a new one
    assert_eq!(install(&e, &v("1.2.0", &a, vec![]), Yes::default()).unwrap_err(), "ask:other_author:dev.t.sun");
    let evil = a.hand_over(ID, &thief.public()).unwrap();
    assert_eq!(install(&e, &v("1.2.0", &thief, vec![ab.clone(), bc.clone(), evil]), Yes::default()).unwrap_err(), "ask:other_author:dev.t.sun");
    // a handover of another add-on, or one the old key did not sign
    let e2 = env("handover2");
    used(&e2, &a);
    let mut forged = ab.clone();
    forged.to = thief.public();
    let other = a.hand_over("dev.t.moon", &thief.public()).unwrap();
    for h in [forged, Handover { id: ID.into(), ..other }] {
        let mut f = files(&manifest("1.2.0", &["storage"]));
        f.push((SIGNATURE_FILE.into(), thief.sign_files(&f, ID, "1.2.0", vec![h])));
        let list: Vec<(&str, &[u8])> = f.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
        assert_eq!(install(&e2, &zip_of(&list), Yes::default()).unwrap_err(), "ask:other_author:dev.t.sun");
    }
    // the author cannot pack with the wrong key by mistake
    assert!(author::pack(package::from_files(files(&manifest("1.2.0", &[]))).unwrap(), Some(&a), vec![ab]).is_err());
}

// ---------------------------------------------------------------- updates

#[test]
fn an_update_is_found_checked_and_taken() {
    let (e, k, w) = (env("update"), key(), Web::default());
    used(&e, &k);
    w.offer(&packed(&manifest("1.1.0", &["storage"]), Some(&k), vec![]));
    let l = look(&e, &w, 1000);
    assert!(l.asked == 1 && l.problems.is_empty(), "{l:?}");
    assert_eq!(e.host.info(ID).unwrap().version, "1.0.0", "nothing is installed without the user");
    let r = e.host.updates_ready();
    assert_eq!((r[0].from.as_str(), r[0].to.as_str(), r[0].whats_new.resolve("en"), r[0].asks.len()), ("1.0.0", "1.1.0", "New in 1.1.0", 0));
    let n = w.asked.borrow().len();
    look(&e, &w, 2000);
    assert_eq!(w.asked.borrow().len(), n + 1, "a waiting package is not downloaded again");
    e.host.take_update(ID, &[], false).unwrap();
    e.host.update_started(ID);
    let i = e.host.info(ID).unwrap();
    assert!(i.version == "1.1.0" && i.enabled && i.permissions[0].granted && data_file(&e).exists());
    assert!(e.host.updates_ready().is_empty() && !package::previous(e.host.root(), ID).exists());
}

#[test]
fn a_look_is_made_once_a_day_and_only_where_it_makes_sense() {
    let (e, k, w) = (env("daily"), key(), Web::default());
    used(&e, &k);
    let quiet = |now: u64| e.host.look(false, now, None, &|u, m| w.get(u, m)).asked;
    let day = 100 * DAY_SECS;
    assert_eq!((quiet(day), quiet(day + 1), quiet(day + DAY_SECS - 1), quiet(day + DAY_SECS)), (1, 0, 0, 1), "a failed look counts too");
    assert_eq!(quiet(day), 1, "a clock set back a day does not stop the looks for ever");
    e.host.set_enabled(ID, false).unwrap();
    assert_eq!(quiet(day * 2), 0, "nothing for an add-on that is off");
    e.host.set_enabled(ID, true).unwrap();
    e.host.set_looks_for_updates(false);
    assert_eq!(quiet(day * 3), 0);
    e.host.set_looks_for_updates(true);
    assert_eq!(quiet(day * 3), 1);
    assert!(w.asked.borrow().iter().all(|u| u == AT), "nothing but the plain address");
    // an unsigned one is never asked about
    let e2 = env("daily2");
    install(&e2, &packed(&manifest("1.0.0", &[]), None, vec![]).archive, Yes::default()).unwrap();
    assert_eq!(look(&e2, &w, 5).asked, 0);
}

#[test]
fn whoever_holds_the_web_server_gets_nowhere() {
    let (e, k, thief, w) = (env("server"), key(), key(), Web::default());
    used(&e, &k);
    let refused = |what: &str| {
        let l = look(&e, &w, 1000);
        assert!(e.host.updates_ready().is_empty(), "{what}");
        l.problems.first().map(|p| p.kind.to_string()).unwrap_or_default()
    };
    // a package of their own, signed and unsigned
    w.offer(&packed(&manifest("9.0.0", &["storage"]), Some(&thief), vec![]));
    assert_eq!(refused("another key"), "refused");
    let bare = packed(&manifest("9.0.0", &["storage"]), None, vec![]);
    let list = |p: &author::Packed, version: &str| {
        let r = Release {
            version: version.into(),
            api_version: 2,
            url: format!("https://sun.example.com/a/{}", p.file),
            sha256: sign::sha256_hex(&p.archive),
            size: p.archive.len() as u64,
        };
        w.put(&r.url, p.archive.clone());
        w.put(AT, json!({ "format": 1, "id": ID, "versions": [r] }).to_string());
    };
    list(&bare, "9.0.0");
    assert_eq!(refused("no signature"), "refused");
    // rollback: a good old package under a new number, and an old number
    list(&packed(&manifest("0.9.0", &["storage"]), Some(&k), vec![]), "9.0.0");
    assert_eq!(refused("an old package as a new one"), "refused");
    list(&packed(&manifest("0.9.0", &["storage"]), Some(&k), vec![]), "0.9.0");
    assert_eq!(refused("an old version"), "");
    // another add-on of the same author
    let mut moon = manifest("9.0.0", &["storage"]);
    moon["id"] = json!("dev.t.moon");
    list(&packed(&moon, Some(&k), vec![]), "9.0.0");
    assert_eq!(refused("another add-on"), "refused");
    // a package that is not the one in the list, a list that is nonsense, a list that is somebody else's
    let good = packed(&manifest("1.1.0", &["storage"]), Some(&k), vec![]);
    w.offer(&good);
    w.put(&format!("https://sun.example.com/a/{}", good.file), vec![0u8; good.archive.len()]);
    assert_eq!(refused("another file"), "refused");
    w.put(AT, "<html>");
    assert_eq!(refused("a web page"), "refused");
    w.pages.borrow_mut().clear();
    assert_eq!(refused("nothing there"), "offline");
    assert!(e.host.info(ID).unwrap().enabled, "the installed one goes on");
}

#[test]
fn new_permissions_need_a_new_yes() {
    let (e, k, w) = (env("perms"), key(), Web::default());
    used(&e, &k);
    w.offer(&packed(&manifest("1.1.0", &["storage", "games.read", "launch.exe"]), Some(&k), vec![]));
    look(&e, &w, 1000);
    let asks: Vec<String> = e.host.updates_ready()[0].asks.iter().map(|p| p.name.clone()).collect();
    assert_eq!(asks, ["games.read", "launch.exe"]);
    for seen in [vec![], vec!["games.read".to_string()], vec!["games.read".into(), "storage".into()]] {
        assert_eq!(e.host.take_update(ID, &seen, true).unwrap_err(), "ask:permissions", "{seen:?}");
    }
    e.host.take_update(ID, &asks, true).unwrap();
    let on: Vec<String> = e.host.info(ID).unwrap().permissions.into_iter().filter(|p| p.granted).map(|p| p.name).collect();
    assert_eq!(on, ["storage", "games.read"], "starting programs keeps its own switch");
    // taken without allowing: it runs with what it had
    let e2 = env("perms2");
    used(&e2, &k);
    look(&e2, &w, 1000);
    assert_eq!(e2.host.take_update(ID, &asks, false).unwrap().needs_grant, asks);
}

#[test]
fn the_old_version_comes_back_when_the_new_one_does_not_start() {
    let (e, k, w) = (env("back"), key(), Web::default());
    used(&e, &k);
    let bad = packed(&manifest("1.1.0", &["storage", "games.read"]), Some(&k), vec![]);
    w.offer(&bad);
    look(&e, &w, 1000);
    e.host.take_update(ID, &["games.read".into()], true).unwrap();
    e.host.call(ID, "storage.set", &json!({ "key": "k", "value": "spoiled" }), 0).unwrap();
    assert!(e.host.update_failed(ID));
    let check = |h: &AddonHost| {
        let i = h.info(ID).unwrap();
        assert!(i.version == "1.0.0" && i.enabled && i.permissions.len() == 1 && i.permissions[0].granted);
        assert_eq!(h.call(ID, "storage.get", &json!({ "key": "k" }), 0).unwrap(), crate::Outcome::Value(json!("mine")));
    };
    check(&e.host);
    assert!(!e.host.update_failed(ID), "once");
    look(&e, &w, 2000);
    assert!(e.host.updates_ready().is_empty(), "this version is not offered again");
    w.offer(&packed(&manifest("1.1.1", &["storage"]), Some(&k), vec![]));
    look(&e, &w, 3000);
    assert_eq!(e.host.updates_ready()[0].to, "1.1.1");
    // Hex was closed before the new version had started: the way back is still there
    e.host.take_update(ID, &[], false).unwrap();
    let again = AddonHost::open(e.host.root());
    assert_eq!(again.info(ID).unwrap().version, "1.1.1");
    assert!(again.update_failed(ID));
    check(&again);
}

#[test]
fn a_cut_in_the_middle_of_an_update_leaves_one_whole_version() {
    let (e, k, w) = (env("cut"), key(), Web::default());
    used(&e, &k);
    w.offer(&packed(&manifest("1.1.0", &["storage"]), Some(&k), vec![]));
    look(&e, &w, 1000);
    e.host.take_update(ID, &[], false).unwrap();
    let (dest, prev) = (e.host.root().join(ID), package::previous(e.host.root(), ID));
    // the kept version is gone: the trial is over
    std::fs::rename(&prev, e.root.join("aside")).unwrap();
    let h = AddonHost::open(e.host.root());
    assert!(h.info(ID).unwrap().version == "1.1.0" && !h.update_failed(ID));
    // a kept version nobody knows about, with and without a version in its place
    std::fs::rename(e.root.join("aside"), &prev).unwrap();
    assert_eq!(AddonHost::open(e.host.root()).info(ID).unwrap().version, "1.1.0");
    assert!(!prev.exists());
    std::fs::rename(&dest, &prev).unwrap();
    assert!(AddonHost::open(e.host.root()).info(ID).unwrap().enabled);
}

#[test]
fn a_waiting_file_is_checked_again_when_it_is_taken() {
    let (e, k, thief, w) = (env("wait"), key(), key(), Web::default());
    used(&e, &k);
    w.offer(&packed(&manifest("1.1.0", &["storage"]), Some(&k), vec![]));
    look(&e, &w, 1000);
    let f = e.host.root().join(".updates").join(format!("{ID}.hexaddon"));
    std::fs::write(&f, packed(&manifest("1.1.0", &["storage"]), Some(&thief), vec![]).archive).unwrap();
    assert!(e.host.take_update(ID, &[], false).unwrap_err().contains("somebody else"));
    assert!(e.host.updates_ready().is_empty() && !f.exists());
    assert_eq!(e.host.info(ID).unwrap().version, "1.0.0");
}

/// What a stolen key can and cannot do. It can sign; it still has to reach the user.
#[test]
fn a_stolen_key_alone_reaches_nobody() {
    let (e, k, w) = (env("stolen"), key(), Web::default());
    used(&e, &k);
    // the thief's own server is never asked: Hex reads the address in the version that is installed
    let mut m = manifest("5.0.0", &["storage", "net:evil.example.com"]);
    m["updateUrl"] = json!("https://evil.example.com/update.json");
    let evil = packed(&m, Some(&k), vec![]);
    w.put("https://evil.example.com/update.json", evil.update.clone().unwrap().1);
    look(&e, &w, 1000);
    assert!(w.asked.borrow().iter().all(|u| u.starts_with("https://sun.example.com/")));
    // with the server as well it is an update, and what it did not have before still needs the user
    w.put(AT, evil.update.unwrap().1);
    assert_eq!(look(&e, &w, 2000).problems[0].kind, "refused", "a package on another host");
    let mut m = manifest("5.0.0", &["storage", "net:evil.example.com"]);
    m["name"] = json!("Sun");
    w.offer(&packed(&m, Some(&k), vec![]));
    look(&e, &w, 3000);
    assert_eq!(e.host.take_update(ID, &[], false).unwrap_err(), "ask:permissions");
}

#[test]
fn a_developers_folder_is_never_updated_and_never_takes_over() {
    let (e, k, w) = (env("dev"), key(), Web::default());
    e.host.set_dev_mode(true);
    let dir = e.root.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    // an unpacked signed package that is being changed
    for (p, b) in package::read_zip(&packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]).archive).unwrap().files {
        std::fs::write(dir.join(p), b).unwrap();
    }
    std::fs::write(dir.join("main.js"), "changed").unwrap();
    e.host.dev_link(&dir).unwrap();
    w.offer(&packed(&manifest("1.1.0", &["storage"]), Some(&k), vec![]));
    assert_eq!(look(&e, &w, 1).asked, 0);
    e.host.remove(ID).unwrap();
    used(&e, &k);
    assert!(e.host.dev_link(&dir).unwrap_err().contains("Remove it in Hex first"));
    assert!(e.host.info(ID).unwrap().dev_path.is_none() && data_file(&e).exists());
}

// ---------------------------------------------------------------- the catalogue

const LIST: &str = "https://list.example.com/catalog.json";

fn publish(w: &Web, owner: &AuthorKey, serial: u64, items: &[(&author::Packed, &AuthorKey)]) {
    let addons: Vec<Entry> = items
        .iter()
        .map(|(p, k)| {
            let url = format!("https://dl.example.com/{}", p.file);
            w.put(&url, p.archive.clone());
            let r = Release { version: p.version.clone(), api_version: 2, url, sha256: sign::sha256_hex(&p.archive), size: p.archive.len() as u64 };
            Entry {
                id: p.id.clone(),
                name: crate::manifest::Text::plain("Sun"),
                author: "Sol".into(),
                description: crate::manifest::Text::plain("Shines"),
                key: k.public(),
                versions: vec![r],
            }
        })
        .collect();
    let text = json!({ "format": 1, "serial": serial, "addons": addons }).to_string();
    w.put(&format!("{LIST}.sig"), crate::registry::sign_catalog(text.as_bytes(), owner));
    w.put(LIST, text);
}

#[test]
fn an_addon_from_the_catalogue() {
    let (e, k, owner, w) = (env("cat"), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let get = |u: &str, m: u64| w.get(u, m);
    publish(&w, &owner, 1, &[(&packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]), &k)]);
    let l = e.host.catalog_list(&src, false, 1000, &get).unwrap();
    assert!(l.len() == 1 && !l[0].installed && l[0].version == "1.0.0");
    assert!(e.host.catalog_install(&src, ID, 1000, Yes::default(), &get).is_err(), "not before its page was open");
    let p = e.host.catalog_open(&src, ID, 1000, &get).unwrap();
    assert_eq!((p.author.as_str(), p.permissions[0].name.as_str(), p.fingerprint), ("Sol", "storage", sign::fingerprint(&k.public())));
    let o = e.host.catalog_install(&src, ID, 1000, Yes::default(), &get).unwrap();
    assert!(o.signed && !e.host.info(ID).unwrap().enabled && o.needs_grant == ["storage"]);
    // the list is read again after a day or on press, and the last good one stays when the web is gone
    let n = w.asked.borrow().len();
    assert!(e.host.catalog_list(&src, false, 1000 + DAY_SECS - 1, &get).unwrap()[0].installed);
    assert_eq!(w.asked.borrow().len(), n);
    w.pages.borrow_mut().clear();
    assert_eq!(e.host.catalog_list(&src, true, 2000, &get).unwrap().len(), 1);
}

#[test]
fn a_catalogue_that_was_taken_over() {
    let (e, k, owner, thief, w) = (env("cat2"), key(), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let get = |u: &str, m: u64| w.get(u, m);
    let (good, evil) = (packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]), packed(&manifest("2.0.0", &["storage"]), Some(&thief), vec![]));
    publish(&w, &owner, 5, &[(&good, &k)]);
    let version = |now: u64| e.host.catalog_list(&src, true, now, &get).map(|l| l[0].version.clone());
    assert_eq!(version(1).unwrap(), "1.0.0");
    // the server only: neither a list of their own nor an old one gets through
    publish(&w, &thief, 6, &[(&evil, &thief)]);
    assert_eq!(version(2).unwrap(), "1.0.0");
    publish(&w, &owner, 4, &[(&evil, &thief)]);
    assert_eq!(version(3).unwrap(), "1.0.0");
    // server and key of the catalogue: new add-ons can be listed, but nobody's installed one changes hands
    e.host.catalog_open(&src, ID, 4, &get).unwrap();
    e.host.catalog_install(&src, ID, 4, Yes::default(), &get).unwrap();
    e.host.grant_all(ID).unwrap();
    publish(&w, &owner, 7, &[(&evil, &thief)]);
    assert_eq!(version(5).unwrap(), "2.0.0");
    e.host.catalog_open(&src, ID, 5, &get).unwrap();
    assert_eq!(e.host.catalog_install(&src, ID, 5, Yes::default(), &get).unwrap_err(), "ask:other_author:dev.t.sun");
    // the entry names one author and the package is another's
    publish(&w, &owner, 8, &[(&evil, &k)]);
    version(6).unwrap();
    assert!(e.host.catalog_open(&src, ID, 6, &get).unwrap_err().contains("the author the catalogue names"));
}

#[test]
fn the_catalogue_updates_an_addon_without_an_address_but_only_its_authors() {
    let (e, k, owner, thief, w) = (env("cat3"), key(), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let plain = |v: &str, k: &AuthorKey| {
        let mut m = manifest(v, &["storage"]);
        m.as_object_mut().unwrap().remove("updateUrl");
        packed(&m, Some(k), vec![])
    };
    install(&e, &plain("1.0.0", &k).archive, Yes::default()).unwrap();
    let look = |now: u64| e.host.look(true, now, Some(&src), &|u, m| w.get(u, m));
    publish(&w, &owner, 1, &[(&plain("2.0.0", &thief), &thief)]);
    assert_eq!(look(1).problems[0].kind, "refused");
    assert!(e.host.updates_ready().is_empty());
    publish(&w, &owner, 2, &[(&plain("1.1.0", &k), &k)]);
    assert!(look(2).problems.is_empty());
    assert_eq!(e.host.updates_ready()[0].to, "1.1.0");
}

/// The catalogue's text with a stop list, signed by `owner`.
fn stop(w: &Web, owner: &AuthorKey, serial: u64, stops: Value) {
    let text = json!({ "format": 1, "serial": serial, "addons": [], "stopped": stops }).to_string();
    w.put(&format!("{LIST}.sig"), crate::registry::sign_catalog(text.as_bytes(), owner));
    w.put(LIST, text);
}

#[test]
fn a_stolen_key_is_stopped_and_only_the_named_heir_goes_on() {
    let (e, k, heir, thief, owner, w) = (env("stop"), key(), key(), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let get = |u: &str, m: u64| w.get(u, m);
    used(&e, &k);
    w.offer(&packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]));
    stop(&w, &owner, 5, json!([{ "key": k.public(), "newKey": heir.public(), "reason": "stolen-key" }]));
    // by itself, once a day, together with the look for updates
    let l = e.host.look(false, DAY_SECS, Some(&src), &get);
    assert_eq!(l.stopped, [ID]);
    let a = e.host.info(ID).unwrap();
    assert!(!a.enabled && a.stopped.as_deref() == Some("stolen-key") && a.permissions[0].granted, "off, and nothing is deleted");
    assert!(data_file(&e).exists() && e.host.warnings().iter().any(|w| w.message == format!("{ID}:stolen-key")));
    assert_eq!(e.host.call(ID, "storage.get", &json!({ "key": "k" }), 0).unwrap_err().code, "disabled");
    assert_eq!(e.host.set_enabled(ID, true).unwrap_err(), "stopped:stolen-key");
    // the thief: another version, or a handover to a key of their own
    for p in [packed(&manifest("1.1.0", &[]), Some(&k), vec![]), packed(&manifest("1.2.0", &[]), Some(&thief), vec![k.hand_over(ID, &thief.public()).unwrap()])]
    {
        assert_eq!(install(&e, &p.archive, YES_OTHER).unwrap_err(), "stopped:stolen-key");
        w.offer(&p);
        assert_eq!(look(&e, &w, 9 * DAY_SECS).problems[0].message, "stopped:stolen-key");
    }
    // the author with the new key: offered, taken, and still off until the user says so
    w.offer(&packed(&manifest("1.3.0", &["storage"]), Some(&heir), vec![k.hand_over(ID, &heir.public()).unwrap()]));
    assert!(look(&e, &w, 9 * DAY_SECS).problems.is_empty());
    e.host.take_update(ID, &[], false).unwrap();
    let a = e.host.info(ID).unwrap();
    assert!(a.stopped.is_none() && !a.enabled && a.version == "1.3.0");
    e.host.set_enabled(ID, true).unwrap();
    assert!(std::fs::read_to_string(data_file(&e)).unwrap().contains("mine"));
}

/// The thief was faster than the list: their version is installed already, under a key the list does not know.
#[test]
fn a_thief_who_came_before_the_list_is_stopped_too() {
    let (e, k, thief, next, owner, w) = (env("stopearly"), key(), key(), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let get = |u: &str, m: u64| w.get(u, m);
    used(&e, &k);
    install(&e, &packed(&manifest("1.1.0", &["storage"]), Some(&thief), vec![k.hand_over(ID, &thief.public()).unwrap()]).archive, Yes::default()).unwrap();
    // and once more, without a word of the first key
    install(&e, &packed(&manifest("1.2.0", &["storage"]), Some(&next), vec![thief.hand_over(ID, &next.public()).unwrap()]).archive, Yes::default()).unwrap();
    let e2 = AddonHost::open(&e.root.join("addons"));
    e2.rescan();
    assert!(e2.info(ID).unwrap().enabled);
    stop(&w, &owner, 5, json!([{ "key": k.public(), "newKey": key().public(), "reason": "stolen-key" }]));
    assert_eq!(e2.look(true, 1, Some(&src), &get).stopped, [ID]);
    assert_eq!(e2.set_enabled(ID, true).unwrap_err(), "stopped:stolen-key");
}

/// A thief's version that did not stay says nothing about the author's own.
#[test]
fn what_a_thief_tried_does_not_stop_the_heir() {
    let (k, thief, heir) = (key(), key(), key());
    let s: crate::stops::Stop = serde_json::from_value(json!({ "key": k.public(), "newKey": heir.public(), "reason": "stolen-key" })).unwrap();
    let seen = [k.hand_over(ID, &thief.public()).unwrap(), k.hand_over(ID, &heir.public()).unwrap()];
    let why = |now: &AuthorKey| crate::stops::reason(std::slice::from_ref(&s), ID, "1.0.0", Some(&now.public()), &seen);
    assert!(why(&heir).is_none() && why(&k).is_some() && why(&thief).is_some());
}

/// Two looks at once, and the slow one brings what a mirror kept from before.
#[test]
fn a_slow_answer_does_not_bring_an_older_list_back() {
    let (e, k, owner, w) = (env("stoprace"), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    used(&e, &k);
    stop(&w, &owner, 4, json!([]));
    let first = std::cell::Cell::new(true);
    e.host.look(true, 1, Some(&src), &|u, m| {
        let old = w.get(u, m);
        if u.ends_with(".sig") && first.replace(false) {
            stop(&w, &owner, 5, json!([{ "id": ID, "reason": "harmful" }]));
            assert_eq!(e.host.look(true, 1, Some(&src), &|u, m| w.get(u, m)).stopped, [ID]);
        }
        old
    });
    assert_eq!(e.host.info(ID).unwrap().stopped.as_deref(), Some("harmful"));
    // and what is on the disk is the newer one, for a start without a net
    let h = AddonHost::open(&e.root.join("addons"));
    h.look(false, 2, Some(&src), &|_, _| Err("offline".into()));
    assert_eq!(h.info(ID).unwrap().stopped.as_deref(), Some("harmful"));
}

#[test]
fn the_stop_list_stays_without_a_net_and_never_goes_back() {
    let (e, k, owner, thief, w) = (env("stop2"), key(), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    let look = |h: &AddonHost, now: u64| h.look(true, now, Some(&src), &|u, m| w.get(u, m));
    used(&e, &k);
    stop(&w, &owner, 5, json!([{ "id": ID, "below": "1.0.1", "reason": "unsafe" }]));
    assert_eq!(look(&e.host, 1).stopped, [ID]);
    // gone from the web, an older list, one of somebody else, a broken one: the last good list counts, after a restart too
    let still = |now: u64| {
        let h = AddonHost::open(&e.root.join("addons"));
        look(&h, now);
        assert_eq!(h.info(ID).unwrap().stopped.as_deref(), Some("unsafe"));
        assert!(h.set_enabled(ID, true).is_err());
    };
    w.pages.borrow_mut().clear();
    still(2);
    stop(&w, &owner, 4, json!([]));
    still(3);
    stop(&w, &thief, 9, json!([]));
    still(4);
    stop(&w, &owner, 9, json!([{ "reason": "unsafe" }]));
    still(5);
    // a repaired version may come in
    install(&e, &packed(&manifest("1.0.1", &["storage"]), Some(&k), vec![]).archive, Yes::default()).unwrap();
    assert!(e.host.info(ID).unwrap().stopped.is_none());
    // lifting a stop starts nothing
    stop(&w, &owner, 10, json!([{ "id": ID, "reason": "harmful" }]));
    look(&e.host, 6);
    stop(&w, &owner, 11, json!([]));
    look(&e.host, 7);
    let a = e.host.info(ID).unwrap();
    assert!(a.stopped.is_none() && !a.enabled);
    e.host.set_enabled(ID, true).unwrap();
    // the user can always take a stopped one away
    stop(&w, &owner, 12, json!([{ "id": ID, "reason": "harmful" }]));
    look(&e.host, 8);
    e.host.remove(ID).unwrap();
}

/// The page asks every hour. No net at the one look of the day must not mean a day without the stop list.
#[test]
fn a_stop_list_that_was_not_there_is_asked_for_again_soon() {
    const HOUR: u64 = 3600;
    let (e, k, owner, w) = (env("stopagain"), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    used(&e, &k);
    let (down, asked) = (std::cell::Cell::new(true), std::cell::RefCell::new(Vec::new()));
    let get = |u: &str, m: u64| {
        if u == LIST {
            asked.borrow_mut().push(());
        }
        if down.get() {
            Err("offline".into())
        } else {
            w.get(u, m)
        }
    };
    let start = 100 * DAY_SECS;
    // each hour of the days from `from` on, the hours in which it was asked for
    let hours = |from: u64, n: u64| -> Vec<u64> {
        (from..from + n)
            .filter(|h| {
                let before = asked.borrow().len();
                e.host.look(false, start + h * HOUR - h % 2, Some(&src), &get);
                asked.borrow().len() > before
            })
            .collect()
    };
    assert_eq!(hours(0, 80), [0, 1, 3, 7, 15, 31, 55, 79]);
    // back again: good for a day, and the pauses start anew the next time
    down.set(false);
    stop(&w, &owner, 5, json!([]));
    assert_eq!(hours(80, 48), [103, 127]);
    down.set(true);
    assert_eq!(hours(128, 32), [151, 152, 154, 158]);
    // while it is gone the user's own look is made at once, and what came in time stops the add-on
    down.set(false);
    stop(&w, &owner, 6, json!([{ "id": ID, "reason": "harmful" }]));
    assert_eq!(e.host.look(true, start + 160 * HOUR, Some(&src), &get).stopped, [ID]);
}

#[test]
fn the_state_file_is_lost_and_the_stop_list_is_not() {
    let (e, k, owner, w) = (env("stop3"), key(), key(), Web::default());
    let src = CatalogSource { url: LIST.into(), key: owner.public() };
    used(&e, &k);
    stop(&w, &owner, 5, json!([{ "id": ID, "reason": "harmful" }]));
    e.host.look(true, 1, Some(&src), &|u, m| w.get(u, m));
    for f in ["state.json", "state.json.bak"] {
        let _ = std::fs::remove_file(e.root.join("addons").join(f));
    }
    let h = AddonHost::open(&e.root.join("addons"));
    h.rescan();
    h.set_enabled(ID, true).unwrap();
    // without a net: the signed file is still on the disk
    assert_eq!(h.look(false, 2, Some(&src), &|_, _| Err("offline".into())).stopped, [ID]);
}

#[test]
fn a_stop_says_exactly_what_it_means() {
    use crate::stops::Stop;
    let (k, k2) = (key().public(), key().public());
    let ok = |v: Value| serde_json::from_value::<Stop>(v).map_err(|e| e.to_string()).and_then(|s| s.check());
    assert!(ok(json!({ "id": ID, "reason": "harmful" })).is_ok() && ok(json!({ "key": k, "reason": "a-later-word" })).is_ok());
    for bad in [
        json!({ "reason": "harmful" }),
        json!({ "id": "x", "reason": "harmful" }),
        json!({ "id": ID }),
        json!({ "id": ID, "reason": "Read <b>this</b>" }),
        json!({ "key": "abc", "reason": "stolen-key" }),
        json!({ "key": k, "below": "1.0.0", "reason": "unsafe" }),
        json!({ "id": ID, "below": "one", "reason": "unsafe" }),
        json!({ "id": ID, "newKey": k2, "reason": "stolen-key" }),
        json!({ "key": k, "newKey": k, "reason": "stolen-key" }),
    ] {
        assert!(ok(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn keys_and_their_files() {
    let (k, text) = AuthorKey::generate().unwrap();
    assert_eq!(AuthorKey::parse(&text.replace('\n', "\r\n")).unwrap().public(), k.public());
    assert!(AuthorKey::parse("hello").is_err() && AuthorKey::parse(&text.replacen('M', "N", 1)).is_err());
    assert_eq!(sign::fingerprint(&k.public()).len(), 24);
    let e = env("key");
    let f = e.root.join("k/author.key");
    let made = author::create_key(&f, |_| Ok(())).unwrap();
    assert!(author::create_key(&f, |_| Ok(())).err().unwrap().contains("never writes over"));
    assert_eq!(author::load_key(&f).unwrap().public(), made.public());
    std::fs::write(e.root.join("hexaddon.json"), "{}").unwrap();
    assert!(author::create_key(&e.root.join("my.key"), |_| Ok(())).is_err(), "not into the folder of an add-on");
    assert!(author::create_key(&e.root.join("n/a.key"), |_| Err("no".into())).is_err() && !e.root.join("n/a.key").exists());
}

// ---------------------------------------------------------------- the review before the release

/// A package is judged from the archive when it comes and from its folder at every start. Both must see the same files, or an add-on that was
/// taken is broken after the next start, and Hex tells the user that its author's files are missing.
#[test]
fn what_was_taken_is_still_right_after_a_restart() {
    let k = key();
    for extra in ["package.json", "lib/tsconfig.json", "node_modules/x/index.js", "hexaddon.schema.json", ".vscode/settings.json", "a/b/c/d/e/f/g/h.json"] {
        for signed in [true, false] {
            let e = env("tools");
            let m = manifest("1.0.0", &[]).to_string();
            let z = zip_of(&[("hexaddon.json", m.as_bytes()), ("main.js", b"1"), (extra, b"{}")]);
            // what `hex-addon sign` does with a package somebody zipped by hand
            let z = match package::read_zip(&z) {
                Ok(p) if signed => author::pack(p, Some(&k), vec![]).unwrap().archive,
                _ => z,
            };
            // refusing it is fine as well
            let taken = install(&e, &z, Yes::default());
            assert!(taken.is_ok() || extra.starts_with("a/") || extra.starts_with('.'), "{extra}: {:?}", taken.err());
            if taken.is_err() {
                continue;
            }
            let again = AddonHost::open(&e.root.join("addons"));
            assert!(again.broken().is_empty(), "{extra}: {:?}", again.broken());
            assert_eq!(again.info(ID).unwrap().fingerprint.is_some(), signed, "{extra}");
        }
    }
}

/// Archives and signature files with random damage: an error or a package that is right, never a panic, never a file outside, and a signature
/// is only ever found good for exactly what the author signed. Longer by hand: `HEX_FUZZ_SECS=300`.
#[test]
fn fuzz_packages() {
    use std::time::{Duration, Instant};
    let time = std::env::var("HEX_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).map_or(Duration::from_millis(400), Duration::from_secs);
    let k = key();
    let good = packed(&manifest("1.0.0", &["storage"]), Some(&k), vec![]).archive;
    let mut signed_files = package::read_zip(&good).unwrap().files;
    signed_files.retain(|(p, _)| p != SIGNATURE_FILE);
    signed_files.sort();
    let sheet = package::read_zip(&good).unwrap().files.into_iter().find(|(p, _)| p == SIGNATURE_FILE).unwrap().1;
    // stored, not packed: then a changed byte is a changed file and not only a wrong checksum
    let names = [
        "hexaddon.json",
        "main.js",
        SIGNATURE_FILE,
        "../evil.js",
        "a/../../b.js",
        "C:/x.js",
        "MAIN.JS",
        "x/hexaddon.json",
        "nul.js",
        "\u{202e}sj.a",
        ".git/x.js",
        "a//b.js",
    ];
    let mut x = 0x1234_5678_9abc_def1u64;
    let mut roll = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n.max(1) as u64) as usize
    };
    let (end, mut n, mut taken, mut right) = (Instant::now() + time, 0u64, 0u64, 0u64);
    while Instant::now() < end {
        n += 1;
        let answer = if roll(2) == 0 {
            // the bytes of the archive
            let mut b = good.clone();
            for _ in 0..=roll(6) {
                let at = roll(b.len());
                match roll(4) {
                    0 | 1 => b[at] = roll(256) as u8,
                    2 => drop(b.drain(at..(at + roll(30)).min(b.len()))),
                    _ => {
                        let part = b[at..(at + roll(200)).min(b.len())].to_vec();
                        let to = roll(b.len());
                        b.splice(to..to, part);
                    }
                }
                if b.is_empty() {
                    b.push(0);
                }
            }
            package::read_zip(&b)
        } else {
            // a well-formed archive with odd content
            let mut f = signed_files.clone();
            f.push((SIGNATURE_FILE.into(), sheet.clone()));
            for _ in 0..roll(3) {
                let i = roll(f.len());
                match roll(4) {
                    0 => f[i].0 = names[roll(names.len())].into(),
                    1 if !f[i].1.is_empty() => {
                        let at = roll(f[i].1.len());
                        f[i].1[at] = roll(256) as u8;
                    }
                    2 => drop(f.remove(i)),
                    _ => f.push((names[roll(names.len())].into(), b"{}".to_vec())),
                }
                if f.is_empty() {
                    break;
                }
            }
            package::from_files(f)
        };
        let Ok(p) = answer else { continue };
        taken += 1;
        for (name, _) in &p.files {
            assert!(crate::manifest::safe_rel_path(name), "{name}");
        }
        if let Some(s) = &p.signer {
            right += 1;
            let mut f = p.files.clone();
            f.retain(|(q, _)| q != SIGNATURE_FILE);
            f.sort();
            assert_eq!((f == signed_files, &s.key), (true, &k.public()), "a good signature over something else");
        }
    }
    println!("{n} packages, {taken} taken, {right} with a good signature");
}
