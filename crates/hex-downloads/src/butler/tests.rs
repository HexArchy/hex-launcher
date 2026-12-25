//! Against a stand-in for butler that speaks the same protocol (names and shapes: butlerd/types.go and a real `butler daemon`
//! 15.32.0 without an account).

use super::*;
use crate::testdir::Dir;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{channel, Sender};

#[derive(Default)]
struct World {
    log: Vec<String>,
    /// (id, position, game, reason, error)
    downloads: Vec<(String, i64, i64, String, Option<i64>)>,
    discarded: Vec<String>,
    caves: Vec<i64>,
    locations: Vec<String>,
    logged_out: bool,
    /// The current download may finish.
    finish: bool,
    fail: Option<i64>,
    /// So many calls of this method fail.
    deaf: Option<(&'static str, u32)>,
    /// The next answer to `Downloads.List` is late: says when it was made, and goes out when told to.
    late: Option<(Sender<()>, Receiver<()>)>,
    ended: u32,
    two_uploads: bool,
    removed: u32,
    /// The tool is not on this PC.
    no_tool: bool,
    /// What Hex answered to butler's questions.
    answers: Vec<Value>,
}

#[derive(Clone)]
struct Fake {
    w: Arc<Mutex<World>>,
    root: PathBuf,
}
struct Ended(Arc<Mutex<World>>);
impl Process for Ended {
    fn end(&mut self, _: Duration) {
        lock(&self.0).ended += 1;
    }
}

fn game(id: i64) -> Value {
    json!({ "id": id, "title": format!("Game {id}"), "classification": "game", "coverUrl": "https://img.itch.zone/a.png" })
}
fn upload(id: i64) -> Value {
    json!({ "id": id, "filename": format!("f{id}.zip"), "displayName": "", "size": 1000 })
}

impl Fake {
    fn new(d: &Dir) -> Fake {
        Fake { w: Arc::default(), root: d.0.clone() }
    }
    fn log(&self) -> Vec<String> {
        lock(&self.w).log.clone()
    }
    fn count(&self, m: &str) -> usize {
        self.log().iter().filter(|x| *x == m).count()
    }
    fn download(&self, x: &(String, i64, i64, String, Option<i64>)) -> Value {
        let staging = self.root.join("lib").join("downloads").join("a-b-c");
        json!({ "id": x.0, "position": x.1, "game": game(x.2), "upload": upload(x.2 * 10), "reason": x.3, "error": x.4.map(|_| "trace"), "errorCode": x.4,
            "finishedAt": x.4.map(|_| "2026-12-23T00:00:00Z"), "startedAt": "2026-12-23T00:00:00Z", "stagingFolder": staging })
    }
    fn answer(&self, m: &str, p: &Value) -> Result<Value, (i64, &'static str)> {
        let mut w = lock(&self.w);
        w.log.push(m.to_string());
        if let Some((_, n)) = w.deaf.as_mut().filter(|(what, n)| *what == m && *n > 0) {
            *n -= 1;
            return Err((-32603, "not now"));
        }
        Ok(match m {
            "Meta.Authenticate" if p["secret"] != "s3cret" => return Err((-32000, "bad secret")),
            "Profile.LoginWithOAuthCode" => {
                json!({ "profile": { "id": 7, "user": { "username": "someone", "displayName": "" } }, "cookie": { "itchio": "c00kie" } })
            }
            "Profile.UseSavedLogin" if w.logged_out => return Err((12000, "invalid key")),
            "Fetch.ProfileOwnedKeys" if p["cursor"].is_null() => {
                json!({ "items": [{ "id": 1, "gameId": 1, "game": game(1) }, { "id": 2, "gameId": 2, "game": game(2) }], "nextCursor": "c2" })
            }
            "Fetch.ProfileOwnedKeys" => json!({ "items": [{ "id": 3, "gameId": 3, "game": game(3) }, { "id": 4, "gameId": 1, "game": game(1) }] }),
            "Fetch.Caves" => {
                let cave = |g: &i64| {
                    let dir = self.root.join("lib").join(format!("g{g}"));
                    std::fs::create_dir_all(&dir).unwrap();
                    json!({ "id": format!("cave-{g}"), "game": game(*g), "upload": upload(g * 10), "stats": { "installedAt": "2026-12-23T00:00:00Z", "secondsRun": 60 },
                        "installInfo": { "installedSize": 5000, "installFolder": dir } })
                };
                json!({ "items": w.caves.iter().map(cave).collect::<Vec<_>>() })
            }
            "Launch.GetTargets" => {
                let g = p["caveId"].as_str().unwrap().trim_start_matches("cave-");
                let exe = self.root.join("lib").join(format!("g{g}")).join("x.exe");
                json!({ "targets": [{ "strategy": { "strategy": "html", "fullTargetPath": "i.html" } }, { "strategy": { "strategy": "native", "fullTargetPath": exe } }] })
            }
            "CheckUpdate" => {
                let u = |g: &i64| json!({ "caveId": format!("cave-{g}"), "game": game(*g), "direct": true, "choices": [{ "upload": upload(g * 10), "build": { "id": 5 }, "confidence": 1.0 }] });
                json!({ "updates": w.caves.iter().filter(|g| **g == 9).map(u).collect::<Vec<_>>(), "warnings": [] })
            }
            "Install.GetUploads" => {
                let g = p["gameId"].as_i64().unwrap();
                let mut u = vec![upload(g * 10)];
                if w.two_uploads {
                    u.push(upload(g * 10 + 1));
                }
                json!({ "game": game(g), "uploads": u })
            }
            "Install.PlanUpload" => json!({ "info": { "diskUsage": { "finalDiskUsage": 5000, "neededFreeSpace": 6000 } } }),
            "Install.Locations.List" => json!({ "installLocations": w.locations.iter().map(|l| json!({ "id": l, "path": l })).collect::<Vec<_>>() }),
            "Install.Locations.Add" => {
                let l = p["path"].as_str().unwrap().to_string();
                assert!(Path::new(&l).is_dir(), "butler wants an existing folder");
                w.locations.push(l.clone());
                json!({ "installLocation": { "id": l, "path": l } })
            }
            "Install.Queue" => {
                assert_eq!(p["queueDownload"], true);
                let g = p["upload"]["id"].as_i64().unwrap() / 10;
                let n = w.downloads.len() as i64;
                w.downloads.push((format!("d{g}"), n, g, p["reason"].as_str().unwrap().into(), None));
                json!({ "id": format!("d{g}") })
            }
            "Downloads.List" => json!({ "downloads": w.downloads.iter().map(|x| self.download(x)).collect::<Vec<_>>() }),
            "Downloads.Prioritize" => {
                let first = w.downloads.iter().map(|x| x.1).min().unwrap_or(0);
                w.downloads.iter_mut().filter(|x| p["downloadId"] == *x.0).for_each(|x| x.1 = first - 1);
                json!({})
            }
            "Downloads.Retry" => {
                w.downloads.iter_mut().filter(|x| p["downloadId"] == *x.0).for_each(|x| x.4 = None);
                json!({})
            }
            "Downloads.Discard" => {
                let id = p["downloadId"].as_str().unwrap().to_string();
                w.downloads.retain(|x| x.0 != id);
                w.discarded.push(id);
                json!({})
            }
            "Uninstall.Perform" => {
                w.caves.retain(|g| p["caveId"] != format!("cave-{g}"));
                json!({})
            }
            _ => json!({}),
        })
    }
    fn serve(&self, s: TcpStream) {
        let mut out = s.try_clone().unwrap();
        s.set_read_timeout(Some(Duration::from_millis(10))).unwrap();
        let mut r = BufReader::new(s);
        let (mut line, mut drive, mut at) = (String::new(), None::<i64>, String::new());
        let mut external: Option<(i64, PathBuf)> = None;
        let send = |out: &mut TcpStream, v: Value| out.write_all(format!("{v}\n").as_bytes()).is_ok();
        loop {
            match r.read_line(&mut line) {
                Ok(0) => return,
                Ok(_) => {
                    let m: Value = serde_json::from_str(&line).unwrap();
                    line.clear();
                    let (id, method) = (m["id"].as_i64().unwrap(), m["method"].as_str().unwrap_or(""));
                    if method.is_empty() {
                        lock(&self.w).answers.push(m.clone());
                        // as in endpoints/launch/license.go and external launches
                        match external.clone() {
                            Some((call, dir)) if id == 800 => {
                                if m["result"]["accept"] == true {
                                    let text = std::fs::read(dir.join(".itch/sla.txt")).unwrap();
                                    std::fs::write(dir.join(".itch/sla-accepted-hash.sha256"), <sha2::Sha256 as sha2::Digest>::digest(&text)).unwrap();
                                    send(
                                        &mut out,
                                        json!({ "jsonrpc": "2.0", "id": 801, "method": "ExternalLaunch", "params": { "installFolder": dir, "args": [], "env": {} } }),
                                    );
                                } else {
                                    external = None;
                                    send(&mut out, json!({ "jsonrpc": "2.0", "id": call, "error": { "code": 499, "message": "cancelled" } }));
                                }
                            }
                            Some((call, _)) if id == 801 => {
                                external = None;
                                send(&mut out, json!({ "jsonrpc": "2.0", "id": call, "error": { "code": 499, "message": "cancelled" } }));
                            }
                            _ => {}
                        }
                        continue;
                    }
                    let a = self.answer(method, &m["params"]);
                    let late = (method == "Downloads.List").then(|| lock(&self.w).late.take()).flatten();
                    if let Some((made, go)) = late {
                        made.send(()).unwrap();
                        go.recv().unwrap();
                    }
                    if method == "Launch.External" {
                        let dir = self.root.join("lib").join(m["params"]["caveId"].as_str().unwrap().replace("cave-", "g"));
                        let text = std::fs::read_to_string(dir.join(".itch/sla.txt")).unwrap();
                        external = Some((id, dir));
                        send(&mut out, json!({ "jsonrpc": "2.0", "id": 800, "method": "AcceptLicense", "params": { "text": text } }));
                        continue;
                    }
                    if method == "Downloads.Drive" {
                        (drive, at) = (Some(id), String::new());
                        continue;
                    }
                    if method == "Downloads.Drive.Cancel" {
                        if let Some(d) = drive.take() {
                            send(&mut out, json!({ "jsonrpc": "2.0", "id": d, "result": {} }));
                        }
                    }
                    send(
                        &mut out,
                        match a {
                            Ok(v) => json!({ "jsonrpc": "2.0", "id": id, "result": v }),
                            Err((c, t)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": c, "message": t } }),
                        },
                    );
                }
                Err(_) if drive.is_some() => {
                    let mut notes = Vec::new();
                    {
                        let mut w = lock(&self.w);
                        for id in std::mem::take(&mut w.discarded) {
                            notes.push(("Discarded", json!({ "download": { "id": id } })));
                        }
                        let first = w.downloads.iter().filter(|x| x.4.is_none()).min_by_key(|x| x.1).cloned();
                        if let Some(x) = first {
                            if at != x.0 {
                                at = x.0.clone();
                                notes.push(("Started", json!({ "download": self.download(&x) })));
                                w.log.push(format!("works on {at}"));
                            }
                            notes.push((
                                "Progress",
                                json!({ "download": self.download(&x), "progress": { "stage": "download", "progress": 0.5, "bps": 100.0, "eta": 5.0 } }),
                            ));
                            if let Some(code) = w.fail.take() {
                                w.downloads.iter_mut().filter(|d| d.0 == x.0).for_each(|d| d.4 = Some(code));
                                notes.push(("Errored", json!({ "download": { "id": x.0 } })));
                            } else if std::mem::take(&mut w.finish) {
                                w.downloads.retain(|d| d.0 != x.0);
                                if !w.caves.contains(&x.2) {
                                    w.caves.push(x.2);
                                }
                                notes.push(("Finished", json!({ "download": { "id": x.0 } })));
                            }
                        }
                    }
                    for (n, p) in notes {
                        send(&mut out, json!({ "jsonrpc": "2.0", "method": format!("Downloads.Drive.{n}"), "params": p }));
                    }
                    // butler may ask in the middle of anything
                    if lock(&self.w).log.len() % 7 == 3 {
                        send(&mut out, json!({ "jsonrpc": "2.0", "id": 900, "method": "PickUpload", "params": {} }));
                    }
                }
                Err(_) => {}
            }
        }
    }
}

impl Tool for Fake {
    fn exe(&self) -> Option<PathBuf> {
        (!lock(&self.w).no_tool).then(|| self.root.join("butler.exe"))
    }
    fn remove(&self) {
        lock(&self.w).removed += 1;
    }
    fn fetch(&self) -> Result<(), String> {
        Ok(())
    }
    fn start(&self, _: &Path) -> Result<tool::Started, Fault> {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        lock(&self.w).log.push("start".into());
        let me = self.clone();
        std::thread::spawn(move || {
            if let Ok((s, _)) = l.accept() {
                me.serve(s);
            }
        });
        Ok(tool::Started { addr, secret: "s3cret".into(), process: Box::new(Ended(self.w.clone())) })
    }
}

fn itch(d: &Dir, f: &Fake) -> Itch {
    let lib = d.0.join("lib");
    let places = Box::new(move || vec![lib.clone(), lib.with_file_name("lib2")]);
    let i = Itch::new(Box::new(f.clone()), d.0.join("itch"), "client".into(), places, Official::none(Source::Itch));
    i.edit(|s| {
        s.queue.account = Some(Account { id: 7, name: "someone".into(), ..Default::default() });
        s.lib.signed_in = true;
    });
    i
}
fn req(game: i64, action: DownloadAction) -> DownloadRequest {
    DownloadRequest {
        id: format!("itch:{game}"),
        source: Source::Itch,
        native_id: game.to_string(),
        title: String::new(),
        action,
        target: None,
        owned: true,
        install_dir: None,
        size_bytes: None,
        variant: None,
        at: 0,
    }
}
/// Looks again until it is so.
fn until(i: &Itch, what: &str, f: impl Fn(&[ObservedDownload]) -> bool) {
    for _ in 0..300 {
        let game = lock(&i.state).game;
        i.keep(game);
        if f(&i.watch(true).unwrap()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{what}: {:?}", i.watch(true));
}
fn is(v: &[ObservedDownload], game: i64, s: DownloadState) -> bool {
    v.iter().any(|o| o.native_id == game.to_string() && o.state == s)
}
use DownloadAction as A;
use DownloadState as S;

#[test]
fn installs_shows_progress_and_finishes() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    let (v, need) = i.offer(&req(1, A::Install)).unwrap();
    assert_eq!((v.len(), v[0].name.as_str(), need), (1, "f10.zip", Some(6000)));
    assert!(i.act(&DownloadRequest { target: Some(d.0.join("elsewhere")), ..req(1, A::Install) }).is_err(), "only the offered folders");
    i.act(&DownloadRequest { target: Some(d.0.join("lib2")), ..req(1, A::Install) }).unwrap();
    assert_eq!(lock(&f.w).locations, [d.0.join("lib2").to_string_lossy()]);
    until(&i, "downloads", |v| is(v, 1, S::Downloading));
    let o = &i.watch(true).unwrap()[0];
    assert_eq!((o.bytes_done, o.bytes_total, o.speed_bps, o.estimated), (Some(500), Some(1000), Some(100), true));
    assert_eq!(o.folder, Some(d.0.join("lib")), "from the staging folder");
    assert!(!i.has("1"));
    lock(&f.w).finish = true;
    until(&i, "done", <[_]>::is_empty);
    assert!(i.has("1"));
    // the library the scan reads
    let lib = HexLibrary::read(&d.0.join("itch/library.json"));
    assert_eq!(lib.caves[0].exe, Some(d.0.join("lib/g1/x.exe")));
    assert!(lib.launch(&lib.caves[0]).is_some());
}

/// Butler tells once that a download is over, and works on until it is stopped.
#[test]
fn a_finished_game_arrives_although_butler_did_not_answer_right_then() {
    for what in ["Downloads.List", "Fetch.Caves"] {
        let d = Dir::new("itch-deaf");
        let f = Fake::new(&d);
        let i = itch(&d, &f);
        i.act(&req(1, A::Install)).unwrap();
        until(&i, "downloads", |v| is(v, 1, S::Downloading));
        {
            let mut w = lock(&f.w);
            (w.deaf, w.finish) = (Some((what, 1)), true);
        }
        until(&i, what, <[_]>::is_empty);
        assert!(i.has("1"), "{what}");
    }
}

#[test]
fn a_pause_or_cancel_while_butler_answers_counts() {
    let d = Dir::new("itch-late");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.act(&req(1, A::Install)).unwrap();
    i.act(&req(2, A::Install)).unwrap();
    let ((made, was_made), (go, wait)) = (channel(), channel());
    lock(&f.w).late = Some((made, wait));
    std::thread::scope(|s| {
        let look = s.spawn(|| i.reload_in_turn(&i.running().unwrap()));
        was_made.recv().unwrap();
        // what a pause and a cancel do here; butler's own answer to the cancel can overtake the list
        i.hold("d1", true);
        i.edit(|s| s.queue.rows.retain(|r| r.id != "d2"));
        go.send(()).unwrap();
        look.join().unwrap().unwrap();
    });
    let rows = lock(&i.state).queue.rows.clone();
    assert_eq!(rows.iter().map(|r| (r.id.as_str(), r.held)).collect::<Vec<_>>(), [("d1", true)]);
}

/// The disk was full, or the file held, when the game came.
#[test]
fn a_library_that_could_not_be_written_is_written_later() {
    let d = Dir::new("itch-full");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.act(&req(1, A::Install)).unwrap();
    until(&i, "downloads", |v| is(v, 1, S::Downloading));
    let file = d.0.join("itch/library.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    lock(&f.w).finish = true;
    until(&i, "done", <[_]>::is_empty);
    assert!(i.has("1"));
    std::fs::remove_dir(&file).unwrap();
    i.keep(false);
    assert_eq!(HexLibrary::read(&file).caves.len(), 1);
}

#[test]
fn a_choice_of_files_is_the_users() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    lock(&f.w).two_uploads = true;
    let i = itch(&d, &f);
    let (v, need) = i.offer(&req(1, A::Install)).unwrap();
    assert_eq!((v.len(), need), (2, None));
    assert_eq!(i.offer(&DownloadRequest { variant: Some("11".into()), ..req(1, A::Install) }).unwrap().1, Some(6000));
    assert!(i.act(&DownloadRequest { variant: Some("999".into()), ..req(1, A::Install) }).is_err());
}

#[test]
fn a_pause_is_for_one_download() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.act(&req(1, A::Install)).unwrap();
    i.act(&req(2, A::Install)).unwrap();
    until(&i, "first", |v| is(v, 1, S::Downloading) && is(v, 2, S::Queued));
    i.act(&req(1, A::Pause)).unwrap();
    until(&i, "second goes on", |v| is(v, 1, S::Paused) && is(v, 2, S::Downloading));
    i.act(&req(2, A::Pause)).unwrap();
    assert!(i.running().is_some_and(|l| lock(&l.drive).is_none()), "nothing left to do: butler's queue is stopped");
    let n = f.count("works on d1") + f.count("works on d2");
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(n, f.count("works on d1") + f.count("works on d2"));
    i.act(&req(1, A::Resume)).unwrap();
    until(&i, "first again", |v| is(v, 1, S::Downloading) && is(v, 2, S::Paused));
    // a pause outlives Hex
    i.close();
    drop(i);
    let q: Queue = serde_json::from_slice(&std::fs::read(d.0.join("itch/queue.json")).unwrap()).unwrap();
    assert_eq!(q.rows.iter().map(|r| (r.game_id, r.held)).collect::<Vec<_>>(), [(1, false), (2, true)]);
}

#[test]
fn nothing_downloads_while_a_game_runs() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.keep(true);
    i.act(&req(1, A::Install)).unwrap();
    assert_eq!(f.count("Downloads.Drive"), 0);
    assert_eq!(i.watch(true).unwrap()[0].wait, Some(DownloadWait::GameRunning));
    i.keep(false);
    until(&i, "after the game", |v| is(v, 1, S::Downloading));
    i.keep(true);
    assert!(is(&i.watch(true).unwrap(), 1, S::Queued));
    assert_eq!(f.count("Downloads.Drive.Cancel"), 1);
}

#[test]
fn cancel_deletes_the_files_and_leaves_the_others() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.act(&req(1, A::Install)).unwrap();
    i.act(&req(2, A::Install)).unwrap();
    i.act(&req(2, A::Pause)).unwrap();
    i.act(&req(1, A::Cancel)).unwrap();
    assert!(lock(&f.w).discarded.is_empty(), "butler has cleaned up");
    let v = i.watch(true).unwrap();
    assert!(v.len() == 1 && is(&v, 2, S::Paused), "{v:?}");
    assert!(i.running().is_some_and(|l| lock(&l.drive).is_none()));
}

#[test]
fn a_failure_can_be_tried_again() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    lock(&f.w).fail = Some(3003);
    i.act(&req(1, A::Install)).unwrap();
    until(&i, "failed", |v| is(v, 1, S::Failed));
    assert_eq!(i.watch(true).unwrap()[0].issue, Some(DownloadIssue::NoSpace));
    assert!(!i.has_work());
    i.act(&req(1, A::Install)).unwrap();
    assert_eq!(f.count("Downloads.Retry"), 1);
    until(&i, "again", |v| is(v, 1, S::Downloading));
}

#[test]
fn library_updates_and_uninstall() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    lock(&f.w).caves = vec![2, 9];
    let i = itch(&d, &f);
    i.sync(50).unwrap();
    assert_eq!(i.owned_count(), 3, "two pages, one game twice");
    assert_eq!(i.account().unwrap().last_sync, Some(50));
    let v = i.watch(true).unwrap();
    assert!(v.len() == 1 && v[0].native_id == "9" && v[0].wait == Some(DownloadWait::StoreQueue), "{v:?}");
    assert_eq!(i.act(&req(2, A::Update)), Err(DownloadIssue::UpToDate));
    i.act(&req(9, A::Update)).unwrap();
    assert_eq!(i.uninstall("9"), Err(DownloadIssue::NotNow), "not under a running update");
    until(&i, "update", |v| is(v, 9, S::Downloading) && v[0].kind == DownloadKind::Update);
    lock(&f.w).finish = true;
    until(&i, "updated", <[_]>::is_empty);
    i.uninstall("2").unwrap();
    assert!(!i.has("2") && i.has("9"));
}

#[test]
fn an_old_key_asks_for_a_new_sign_in_and_signing_out_forgets() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    lock(&f.w).caves = vec![2];
    let i = itch(&d, &f);
    i.sync(1).unwrap();
    lock(&f.w).logged_out = true;
    assert_eq!(i.sync(2), Err(DownloadIssue::SignIn));
    assert!(i.account().unwrap().expired && i.owned_count() == 3, "the list stays");
    i.sign_out().unwrap();
    assert_eq!(f.count("Profile.Forget"), 1);
    let lib = HexLibrary::read(&d.0.join("itch/library.json"));
    assert!(lib.owned.is_empty() && !lib.signed_in && lib.caves.len() == 1);
    assert!(lib.launch(&lib.caves[0]).is_some_and(|c| !lib.is_butler(&c)), "starts without butler");
    assert_eq!(i.info().level, ControlLevel::WatchOnly);
}

/// Out again: as if itch.io had never been there.
#[test]
fn signing_out_takes_downloads_and_butlers_data_along() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.sync(1).unwrap();
    i.act(&req(1, A::Install)).unwrap();
    i.act(&req(2, A::Install)).unwrap();
    d.put("itch/butler.db", "x");
    i.sign_out().unwrap();
    assert!(lock(&f.w).downloads.is_empty() && lock(&f.w).discarded.is_empty(), "the half-loaded files are gone");
    assert!(i.watch(true).unwrap().is_empty() && !i.has_work());
    assert!(!d.0.join("itch").exists() && lock(&f.w).removed == 1 && i.running().is_none());
    let n = f.log().len();
    i.keep(false);
    assert_eq!(f.log().len(), n, "nothing starts any more");
}

#[test]
fn signing_out_works_without_the_tool_and_the_last_game_takes_the_rest_along() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    lock(&f.w).caves = vec![2];
    let i = itch(&d, &f);
    i.sync(1).unwrap();
    i.stop();
    lock(&f.w).no_tool = true;
    let n = f.count("start");
    i.sign_out().unwrap();
    assert_eq!(f.count("start"), n, "nothing is fetched or started for it");
    assert!(i.account().is_none() && i.has("2") && lock(&f.w).removed == 0);
    lock(&f.w).no_tool = false;
    i.uninstall("2").unwrap();
    assert!(!d.0.join("itch").exists() && lock(&f.w).removed == 1);
}

#[test]
fn signs_in_through_the_browser_and_keeps_no_secret() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.edit(|s| s.queue.account = None);
    let open = |url: &str| {
        let get = |k: &str| url.split(['?', '&']).find_map(|p| p.strip_prefix(k)).unwrap().to_string();
        let port: u16 = get("redirect_uri=").split("%3A").last().unwrap().split("%2F").next().unwrap().parse().unwrap();
        let state = get("state=");
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET /callback?code=c0de&state={state} HTTP/1.1\r\n\r\n").unwrap();
            let _ = std::io::Read::read_to_string(&mut s, &mut String::new());
        });
        true
    };
    i.sign_in(&open, "ok", &|| false).unwrap();
    assert_eq!(i.account().unwrap().name, "someone");
    let all: String = ["library.json", "queue.json"].iter().map(|n| std::fs::read_to_string(d.0.join("itch").join(n)).unwrap()).collect();
    assert!(!all.contains("c0de") && !all.contains("c00kie") && !all.contains("s3cret"));
    let none = Itch::new(Box::new(f.clone()), d.0.join("x"), String::new(), Box::new(Vec::new), Official::none(Source::Itch));
    assert!(!none.available());
    assert_eq!(none.sign_in(&open, "", &|| false), Err("no-client-id"));
}

#[test]
fn a_forgotten_key_is_wiped_from_the_file() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    lock(&f.w).caves = vec![2]; // a game stays, so the file does too
    let i = itch(&d, &f);
    i.sync(1).unwrap();
    // what butler's file looks like after its row was deleted
    let db = d.put("itch/butler.db", "head....KEYKEYKEYKEYKEYKEY....tail KEYKEYKEYKEYKEYKEY");
    lock(&i.gone).push("KEYKEYKEYKEYKEYKEY".into());
    i.erase();
    assert!(std::fs::read_to_string(&db).unwrap().contains("KEY"), "not while butler runs");
    let wal = d.put("itch/butler.db-wal", "log");
    i.stop();
    assert!(std::fs::read_to_string(&db).unwrap().contains("KEY"), "not under an open log");
    std::fs::remove_file(wal).unwrap();
    i.sign_out().unwrap();
    let now = std::fs::read_to_string(&db).unwrap();
    assert!(!now.contains("KEY") && now.starts_with("head....\0") && now.contains("....tail \0") && now.len() == 53, "{now:?}");
    assert!(lock(&i.gone).is_empty() && i.running().is_none());
}

#[test]
fn butler_ends_when_idle_and_with_hex() {
    let d = Dir::new("itch");
    let f = Fake::new(&d);
    let i = itch(&d, &f);
    i.keep(false);
    assert_eq!(f.count("start"), 0, "nothing to do, nothing runs");
    i.sync(1).unwrap();
    i.keep(false);
    assert_eq!(lock(&f.w).ended, 0);
    lock(&i.state).used = Instant::now() - IDLE - Duration::from_secs(1);
    i.keep(false);
    assert_eq!(f.count("Meta.Shutdown"), 1);
    assert_eq!(lock(&f.w).ended, 1);
    i.act(&req(1, A::Install)).unwrap();
    i.close();
    assert_eq!(lock(&f.w).ended, 2);
    i.keep(false);
    assert_eq!((f.count("start"), i.sync(2)), (2, Err(DownloadIssue::NotNow)));
}

/// A game with a licence: the whole text comes to Hex, butler gets exactly the user's answer, and the game is not started by it.
#[test]
fn a_licence_is_shown_and_only_the_users_answer_is_passed_on() {
    let d = Dir::new("butler-licence");
    let f = Fake::new(&d);
    lock(&f.w).caves = vec![5, 6];
    let i = itch(&d, &f);
    i.sync(1).unwrap();
    assert_eq!(i.licence("5"), Ok(None), "no licence, no question");
    assert_eq!(f.count("Launch.External"), 0);
    let dir = d.0.join("lib").join("g6");
    std::fs::create_dir_all(dir.join(".itch")).unwrap();
    let text = "LICENCE\r\n".to_string() + &"Every word counts. ".repeat(5000) + "END";
    std::fs::write(dir.join(".itch").join("sla.txt"), &text).unwrap();
    assert!(licence::pending(&dir));
    let said = |f: &Fake| lock(&f.w).answers.iter().map(|a| a["result"].clone()).collect::<Vec<_>>();

    assert_eq!(i.licence("6").unwrap().as_deref(), Some(&*text));
    assert!(said(&f).is_empty(), "nothing is answered before the user does");
    assert!(i.answer_licence("5", true).is_err(), "an answer for another game counts for nothing");
    assert_eq!(i.answer_licence("6", false), Ok(false));
    assert_eq!(said(&f), [json!({ "accept": false })]);
    assert!(licence::pending(&dir) && i.answer_licence("6", true).is_err(), "the question is over");

    assert!(i.licence("6").unwrap().is_some());
    assert_eq!(i.answer_licence("6", true), Ok(true));
    assert_eq!(said(&f)[1..], [json!({ "accept": true }), json!({ "started": false })]);
    assert_eq!(i.licence("6"), Ok(None));
    // a new version brings a new text
    std::fs::write(dir.join(".itch").join("sla.txt"), "other").unwrap();
    assert!(i.licence("6").unwrap().is_some());
    // Hex closes with the question open: that is no agreement
    i.close();
    assert_eq!(said(&f).last(), Some(&json!({ "accept": false })));
    assert!(licence::pending(&dir));
}
