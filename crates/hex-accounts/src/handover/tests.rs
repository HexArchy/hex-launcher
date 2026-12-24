use super::*;
use crate::http::{Http, Resp};
use hex_platform::secret::{KeySealer, MemoryStore};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const T: i64 = 1_800_000_000;

/// Stores that hand out a new refresh token with every use and end the session when an old one comes back.
#[derive(Default)]
struct World {
    s: Mutex<Sessions>,
}
#[derive(Default)]
struct Sessions {
    n: u32,
    /// refresh token -> (store, session)
    live: BTreeMap<String, (String, u32)>,
    spent: BTreeMap<String, u32>,
    codes: BTreeMap<String, String>,
    /// This store ends every other session when a new one starts.
    one_session: Option<&'static str>,
    /// This store takes the first keys of a session only once and ends the other sessions then.
    late_kill: Option<&'static str>,
    no_page: bool,
    down: bool,
    stranger: bool,
    /// Microsoft access tokens of somebody else.
    foreign: Vec<String>,
}

impl World {
    fn set(&self, f: impl FnOnce(&mut Sessions)) {
        f(&mut self.s.lock().unwrap());
    }
    /// A sign-in by the user.
    fn sign_in(&self, a: &Accounts, key: &str) {
        let c = self.s.lock().unwrap().start(key);
        let name = Some(format!("Name of {key}"));
        let c = Credential { user_id: Some(format!("{key}-user")), display_name: name, ..c };
        match source(key) {
            Some(s) => a.store_credential(s, c).unwrap(),
            None => a.put_named(key, c).unwrap(),
        }
    }
    /// Uses the key like the next start of Hex does. False: the user would have to sign in again.
    fn works(&self, a: &Accounts, key: &str) -> bool {
        let Some(c) = a.named_credential(key) else { return false };
        let r = match key {
            "epic" => crate::epic::refresh(self, &c),
            "gog" => crate::gog::refresh(self, &c),
            _ => crate::xbox::refresh(self, &c),
        };
        r.map(|c| a.put_named(key, c).unwrap()).is_ok()
    }
}

impl Sessions {
    fn start(&mut self, key: &str) -> Credential {
        self.n += 1;
        let session = self.n;
        if self.one_session
            == Some(match key {
                "epic" => "epic",
                "gog" => "gog",
                _ => "xbox",
            })
        {
            self.live.retain(|_, v| v.0 != key);
        }
        self.keys(key, session)
    }
    fn keys(&mut self, key: &str, session: u32) -> Credential {
        self.n += 1;
        let rt = format!("SECRET-refresh-{key}-{}", self.n);
        self.live.insert(rt.clone(), (key.to_string(), session));
        Credential { access_token: Some(format!("SECRET-access-{key}-{}", self.n)), refresh_token: Some(rt), expires_at: Some(5), ..Default::default() }
    }
    fn refresh(&mut self, key: &str, rt: &str) -> Option<Credential> {
        if let Some(s) = self.spent.get(rt).copied() {
            self.live.retain(|_, v| v.1 != s);
            return None;
        }
        let (k, session) = self.live.remove(rt)?;
        assert_eq!(k, key);
        self.spent.insert(rt.into(), session);
        if self.late_kill == Some("gog") && key == "gog" {
            self.live.retain(|_, v| v.0 != "gog" || v.1 == session);
        }
        Some(self.keys(key, session))
    }
}

fn answer(key: &str, c: Option<Credential>) -> crate::Result<Resp> {
    let Some(c) = c else { return Ok(Resp { status: 400, body: r#"{"error":"invalid_grant","errorCode":"invalid_grant"}"#.into(), location: None }) };
    let mut v = serde_json::json!({ "access_token": c.access_token, "refresh_token": c.refresh_token, "expires_in": 3600 });
    match key {
        "epic" => v["account_id"] = "epic-user".into(),
        "gog" => v["user_id"] = "gog-user".into(),
        _ => {}
    }
    Ok(Resp { status: 200, body: v.to_string(), location: None })
}

impl World {
    fn token(&self, key: &str, form: &BTreeMap<String, String>) -> crate::Result<Resp> {
        let mut s = self.s.lock().unwrap();
        if s.down {
            return Err(AccError::Network("down".into()));
        }
        let c = if let Some(rt) = form.get("refresh_token") {
            s.refresh(key, rt)
        } else {
            let code = form.get("code").or_else(|| form.get("exchange_code")).unwrap();
            s.codes.remove(code).filter(|k| k == key).map(|_| s.start(key))
        };
        let stranger = s.stranger;
        if stranger && !form.contains_key("refresh_token") {
            s.foreign.extend(c.iter().filter_map(|c| c.access_token.clone()));
        }
        drop(s);
        let mut r = answer(key, c)?;
        if stranger && !form.contains_key("refresh_token") {
            r.body = r.body.replace("-user", "-somebody-else");
        }
        Ok(r)
    }
    fn new_code(&self, key: &str) -> String {
        let mut s = self.s.lock().unwrap();
        s.n += 1;
        let code = format!("SECRETcode{}", s.n);
        s.codes.insert(code.clone(), key.into());
        code
    }
}

impl Http for World {
    fn get(&self, url: &str, _: &[(&str, &str)]) -> crate::Result<Resp> {
        if url.ends_with("/oauth/exchange") {
            return Ok(Resp { status: 200, body: format!(r#"{{"code":"{}"}}"#, self.new_code("epic")), location: None });
        }
        assert!(url.starts_with("https://auth.gog.com/token"), "{url}");
        let q = url::Url::parse(url).unwrap().query_pairs().into_owned().collect();
        self.token("gog", &q)
    }
    fn post_form(&self, url: &str, _: &[(&str, &str)], form: &[(&str, &str)]) -> crate::Result<Resp> {
        let form = form.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        self.token(if url.contains("epicgames") { "epic" } else { "xbox" }, &form)
    }
    /// Xbox: whose Microsoft token is it?
    fn post_json(&self, url: &str, _: &[(&str, &str)], body: &str) -> crate::Result<Resp> {
        let v: serde_json::Value = serde_json::from_str(body).unwrap();
        let ticket = v.pointer(if url.contains("xsts") { "/Properties/UserTokens/0" } else { "/Properties/RpsTicket" }).unwrap().as_str().unwrap();
        let foreign = self.s.lock().unwrap().foreign.iter().any(|t| ticket.ends_with(t.as_str()));
        let xid = if foreign { "xbox-somebody-else" } else { "xbox-user" };
        Ok(Resp {
            status: 200,
            body: serde_json::json!({ "Token": ticket, "DisplayClaims": { "xui": [{ "uhs": "1", "xid": xid }] } }).to_string(),
            location: None,
        })
    }
    fn delete(&self, _: &str, _: &[(&str, &str)]) -> crate::Result<Resp> {
        unreachable!()
    }
}

struct Via(Arc<World>);
impl Http for Via {
    fn get(&self, u: &str, h: &[(&str, &str)]) -> crate::Result<Resp> {
        self.0.get(u, h)
    }
    fn post_form(&self, u: &str, h: &[(&str, &str)], f: &[(&str, &str)]) -> crate::Result<Resp> {
        self.0.post_form(u, h, f)
    }
    fn post_json(&self, u: &str, h: &[(&str, &str)], b: &str) -> crate::Result<Resp> {
        self.0.post_json(u, h, b)
    }
    fn delete(&self, u: &str, h: &[(&str, &str)]) -> crate::Result<Resp> {
        self.0.delete(u, h)
    }
}
impl Stores for Via {
    fn http(&self, _: &str) -> crate::Result<Box<dyn Http>> {
        Ok(Box::new(Via(self.0.clone())))
    }
    fn code(&self, key: &str) -> Option<String> {
        let no_page = self.0.s.lock().unwrap().no_page;
        (!no_page).then(|| self.0.new_code(key))
    }
}

struct Lab {
    root: PathBuf,
    cloud: PathBuf,
    world: Arc<World>,
}
struct Pc {
    root: PathBuf,
    sealer: Arc<dyn hex_platform::Sealer>,
    acc: Accounts,
}

impl Lab {
    fn new(name: &str) -> Lab {
        let root = std::env::temp_dir().join(format!("hex-handover-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cloud = root.join("cloud");
        std::fs::create_dir_all(&cloud).unwrap();
        Lab { root, cloud, world: Arc::default() }
    }
    fn pc(&self, name: &str) -> Pc {
        let root = self.root.join(name);
        std::fs::create_dir_all(&root).unwrap();
        let sealer: Arc<dyn hex_platform::Sealer> = Arc::new(KeySealer::new(Arc::new(MemoryStore::default())));
        Pc { acc: Accounts::open_with(&root, sealer.clone()), root, sealer }
    }
    /// A device with every sign-in Hex knows.
    fn full(&self, name: &str) -> Pc {
        let p = self.pc(name);
        for k in KEYS {
            self.world.sign_in(&p.acc, k);
        }
        p
    }
    fn give(&self, from: &Pc, id: &str, code: &str, now: i64) -> Res<Given> {
        give(&from.acc, &self.cloud, id, code, "Old PC", now, &Via(self.world.clone()))
    }
    fn files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(self.cloud.join(DIR)).into_iter().flatten().map(|e| e.unwrap().path()).collect();
        v.sort();
        v
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
impl Pc {
    fn ask(&self, l: &Lab, now: i64) -> (String, String) {
        ask(&self.acc, &l.cloud, "New Mac", now).unwrap();
        self.open()
    }
    fn open(&self) -> (String, String) {
        let w = self.acc.handover().waiting.unwrap();
        (w.id.clone(), w.code())
    }
    fn tick(&self, l: &Lab, now: i64) -> Tick {
        tick(&self.acc, &l.cloud, now).unwrap()
    }
    fn restart(&mut self) {
        self.acc = Accounts::open_with(&self.root, self.sealer.clone());
    }
}

const ALL_GIVEN: [(&str, bool); 5] = [("steam", false), ("epic", true), ("gog", true), ("ea", false), ("xbox", true)];
fn given(v: &[(&str, bool)]) -> Given {
    v.iter().map(|(k, b)| (k.to_string(), *b)).collect()
}

#[test]
fn the_sign_ins_arrive_a_day_later_and_both_devices_stay_signed_in() {
    let l = Lab::new("whole");
    let (mut old, mut new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    new.restart();
    assert_eq!(new.open(), (id.clone(), code.clone()), "the code can be read again after a restart");
    // the other computer is switched on the next day
    let day = T + DAY;
    assert_eq!(asks(&old.acc, &l.cloud, day), [AskView { id: id.clone(), label: "New Mac".into(), at: T }]);
    assert_eq!(asks(&new.acc, &l.cloud, day), []);
    assert_eq!(l.give(&old, &id, &code.to_lowercase(), day).unwrap(), given(&ALL_GIVEN));
    assert_eq!(asks(&old.acc, &l.cloud, day), []);
    old.restart();
    // and this one the day after
    let t = new.tick(&l, day + DAY);
    assert_eq!((t.arrived, t.brought.clone()), (true, vec!["epic".to_string(), "gog".into(), "xbox".into()]));
    assert!(l.files().is_empty(), "nothing stays in the folder: {:?}", l.files());
    new.restart();
    for _ in 0..3 {
        for k in ["epic", "gog", "xbox"] {
            assert!(l.world.works(&old.acc, k) && l.world.works(&new.acc, k), "{k}");
        }
    }
    let h = new.acc.handover();
    assert!(h.waiting.is_none());
    assert_eq!(
        h.todo.iter().map(|i| (i.store.as_str(), i.name.as_deref())).collect::<Vec<_>>(),
        [("steam", Some("Name of steam")), ("ea", Some("Name of ea"))]
    );
    assert_eq!((h.links[0].label.as_str(), old.acc.handover().links[0].label.as_str()), ("Old PC", "New Mac"));
    let card = new.acc.info(Source::Epic, false, None);
    assert_eq!((card.state, card.display_name.as_deref()), (hex_core::AccountState::SignedIn, Some("Name of epic")));
    todo_done(&new.acc, Some("steam")).unwrap();
    assert_eq!(new.acc.handover().todo.len(), 1);
    assert_eq!(new.tick(&l, day + 2 * DAY), Tick::default());
}

#[test]
fn nothing_secret_is_readable_in_any_file_or_message() {
    let l = Lab::new("plain");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    let bare = code.replace('-', "");
    let look = |l: &Lab| {
        let mut dirs = vec![l.root.clone()];
        let mut n = 0;
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
                if e.is_dir() {
                    dirs.push(e);
                    continue;
                }
                n += 1;
                let s = String::from_utf8_lossy(&std::fs::read(&e).unwrap()).into_owned();
                for bad in ["SECRET", "refresh_token", "refreshToken", &code, &bare] {
                    assert!(!s.contains(bad), "{bad} in {e:?}");
                }
                if e.starts_with(&l.cloud) {
                    assert!(!s.contains("Name of") && !s.contains("epic") && !s.contains("-user"), "who plays where: {e:?}");
                }
            }
        }
        n
    };
    look(&l);
    l.give(&old, &id, &code, T + 5).unwrap();
    assert!(look(&l) >= 4);
    new.tick(&l, T + 9);
    look(&l);
    for h in [old.acc.handover(), new.acc.handover()] {
        assert!(!format!("{h:?}").contains("SECRET") && !format!("{h:?}").contains(&bare));
        assert!(!format!("{h:?}").contains(&h.links[0].key));
    }
}

#[test]
fn a_wrong_code_sends_nothing_and_can_be_corrected() {
    let l = Lab::new("wrong");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    let before = l.files();
    for bad in ["", "0000-0000-0000", "abc"] {
        assert_eq!(l.give(&old, &id, bad, T), Err(Fail::WrongCode));
    }
    assert_eq!(l.files(), before);
    assert!(old.acc.handover().is_empty());
    assert!(l.give(&old, &id, &code, T).is_ok());
}

#[test]
fn an_answer_works_once_and_old_copies_of_any_file_do_nothing() {
    let l = Lab::new("replay");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    let ask_file = (l.files()[0].clone(), std::fs::read(&l.files()[0]).unwrap());
    l.give(&old, &id, &code, T).unwrap();
    let give_file = l.files().into_iter().find(|p| p.to_string_lossy().contains("give-")).map(|p| (p.clone(), std::fs::read(&p).unwrap())).unwrap();
    assert_eq!(l.give(&old, &id, &code, T), Err(Fail::Gone), "a second answer is never made");
    new.tick(&l, T + 1);
    assert!(l.world.works(&new.acc, "epic"));
    let mine = new.acc.named_credential("epic");
    // the cloud brings both files back
    std::fs::write(&ask_file.0, &ask_file.1).unwrap();
    std::fs::write(&give_file.0, &give_file.1).unwrap();
    assert_eq!(new.tick(&l, T + 2), Tick::default());
    assert_eq!(new.acc.named_credential("epic"), mine);
    assert_eq!(asks(&old.acc, &l.cloud, T + 2), []);
    assert_eq!(l.give(&old, &id, &code, T + 2), Err(Fail::Gone));
    // also for a new request of the same device: the old answer does not fit it
    let (id2, _) = new.ask(&l, T + 3);
    assert_ne!(id, id2);
    assert!(!new.tick(&l, T + 4).arrived);
    // and long after everything is forgotten
    let late = T + TTL + 3 * DAY;
    old.tick(&l, late);
    std::fs::write(&ask_file.0, &ask_file.1).unwrap();
    assert_eq!(asks(&old.acc, &l.cloud, late), []);
    assert_eq!(l.give(&old, &id, &code, late), Err(Fail::Expired));
    old.tick(&l, late);
    assert!(!ask_file.0.exists() && !give_file.0.exists(), "leftovers are swept");
}

#[test]
fn a_cut_or_changed_answer_waits_and_the_whole_one_still_works() {
    let l = Lab::new("cut");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    let p = l.files().into_iter().find(|p| p.to_string_lossy().contains("give-")).unwrap();
    let good = std::fs::read(&p).unwrap();
    for n in [0, 20, good.len() / 2, good.len() - 2] {
        std::fs::write(&p, &good[..n]).unwrap();
        let t = new.tick(&l, T + 1);
        assert!(!t.arrived && new.acc.named_credential("epic").is_none());
    }
    let mut j: serde_json::Value = serde_json::from_slice(&good).unwrap();
    j["at"] = (T + 1).into();
    std::fs::write(&p, j.to_string()).unwrap();
    let t = new.tick(&l, T + 1);
    assert!(t.damaged && !t.arrived);
    // the good one comes as the "conflicted copy" of some cloud
    std::fs::write(p.with_file_name("give (conflict 1).json"), &good).unwrap();
    assert!(new.tick(&l, T + 2).arrived);
    assert!(l.files().is_empty());
}

#[test]
fn a_transfer_that_takes_too_long_ends_on_both_sides() {
    let l = Lab::new("late");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    assert_eq!(l.give(&old, &id, &code, T + TTL + 1), Err(Fail::Expired));
    assert_eq!(l.give(&old, &id, &code, T - 2 * DAY), Err(Fail::Clock));
    l.give(&old, &id, &code, T + TTL - 1).unwrap();
    let t = new.tick(&l, T + TTL + 1);
    assert!(t.expired && !t.arrived && new.acc.handover().waiting.is_none() && l.files().is_empty());
    // taken back by hand: an answer that is on its way stays closed
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    let kept: Vec<_> = l.files().into_iter().map(|p| (p.clone(), std::fs::read(p).unwrap())).collect();
    cancel(&new.acc, Some(&l.cloud)).unwrap();
    assert!(l.files().is_empty());
    kept.iter().for_each(|(p, b)| std::fs::write(p, b).unwrap());
    assert!(!new.tick(&l, T + 1).arrived && new.acc.named_credential("epic").is_none());
}

#[test]
fn two_new_devices_and_two_old_ones_do_not_get_in_each_others_way() {
    let l = Lab::new("many");
    let (old, old2, a, b) = (l.full("old"), l.pc("old2"), l.pc("a"), l.pc("b"));
    l.world.sign_in(&old2.acc, "gog");
    let ((ia, ca), (ib, cb)) = (a.ask(&l, T), b.ask(&l, T + 1));
    assert_eq!(asks(&old.acc, &l.cloud, T + 2).len(), 2);
    assert_eq!(l.give(&old, &ia, &cb, T + 2), Err(Fail::WrongCode));
    l.give(&old, &ia, &ca, T + 2).unwrap();
    // both old devices answer the same request
    l.give(&old, &ib, &cb, T + 2).unwrap();
    l.give(&old2, &ib, &cb, T + 2).unwrap();
    assert!(a.tick(&l, T + 3).arrived && b.tick(&l, T + 3).arrived);
    assert!(l.files().is_empty());
    for p in [&old, &a, &b] {
        assert!(l.world.works(&p.acc, "gog"));
    }
    assert!(l.world.works(&old2.acc, "gog"));
}

#[test]
fn a_store_with_one_session_per_account_is_never_shared() {
    for (one, late) in [(Some("epic"), None), (None, Some("gog"))] {
        let l = Lab::new(if one.is_some() { "single" } else { "latekill" });
        l.world.set(|s| (s.one_session, s.late_kill) = (one, late));
        let (old, new) = (l.full("old"), l.pc("new"));
        let (id, code) = new.ask(&l, T);
        let key = one.or(late).unwrap();
        let g = l.give(&old, &id, &code, T).unwrap();
        assert!(g.contains(&(key.to_string(), false)), "{g:?}");
        new.tick(&l, T);
        assert!(new.acc.named_credential(key).is_none() && new.acc.handover().todo.iter().any(|i| i.store == key));
        assert!(l.world.works(&old.acc, key), "{key}: the device that has the sign-in keeps it");
    }
}

#[test]
fn a_planted_request_cannot_bring_its_own_code_or_break_the_clock() {
    let l = Lab::new("planted");
    let (old, thief) = (l.full("old"), l.pc("thief"));
    // the name is the only text a stranger can put on the screen: it must not carry the code
    let w = seal::ask_as(|code| format!("PC, code {}", code.to_lowercase()), T).unwrap();
    std::fs::create_dir_all(l.cloud.join(DIR)).unwrap();
    let p = l.cloud.join(DIR).join("ask-x.json");
    std::fs::write(&p, w.ask_file()).unwrap();
    assert_eq!(l.give(&old, &w.id, &w.code(), T), Err(Fail::WrongCode));
    assert!(old.acc.handover().is_empty());
    // a time no clock has: not offered, and cleaned up
    let mut v: serde_json::Value = serde_json::from_slice(w.ask_file()).unwrap();
    v["at"] = i64::MIN.into();
    std::fs::write(&p, v.to_string()).unwrap();
    assert!(asks(&old.acc, &l.cloud, T).is_empty());
    thief.tick(&l, T);
    assert!(l.files().is_empty());
}

#[test]
fn what_cannot_be_split_is_left_to_the_user() {
    let l = Lab::new("byhand");
    l.world.set(|s| s.no_page = true);
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    assert_eq!(l.give(&old, &id, &code, T).unwrap(), given(&[("steam", false), ("epic", true), ("gog", false), ("ea", false), ("xbox", false)]));
    assert!(l.world.works(&old.acc, "gog") && l.world.works(&old.acc, "xbox"));
    // the page of the store is signed in as somebody else
    l.world.set(|s| (s.no_page, s.stranger) = (false, true));
    let (id, code) = new.ask(&l, T);
    let g = l.give(&old, &id, &code, T).unwrap();
    assert!(g.contains(&("gog".into(), false)) && l.world.works(&old.acc, "gog"));
    assert!(g.contains(&("xbox".into(), false)) && l.world.works(&old.acc, "xbox"), "another Microsoft account is not sent under this name");
    // offline: nothing is sent, nothing is lost, and the same request can be answered later
    let (id, code) = new.ask(&l, T);
    l.world.set(|s| (s.down, s.stranger) = (true, false));
    assert_eq!(l.give(&old, &id, &code, T), Err(Fail::Network));
    l.world.set(|s| s.down = false);
    assert!(l.give(&old, &id, &code, T).is_ok());
    // no sign-ins at all
    let (id, code) = new.ask(&l, T);
    assert_eq!(l.give(&l.pc("empty"), &id, &code, T), Err(Fail::Nothing));
}

#[test]
fn a_sign_in_that_is_already_here_stays() {
    let l = Lab::new("stay");
    let (old, new) = (l.full("old"), l.pc("new"));
    l.world.sign_in(&new.acc, "epic");
    l.world.sign_in(&new.acc, "steam");
    let mine = new.acc.named_credential("epic");
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    assert_eq!(new.tick(&l, T).brought, ["gog", "xbox"]);
    assert_eq!(new.acc.named_credential("epic"), mine);
    assert_eq!(new.acc.handover().todo.iter().map(|i| i.store.as_str()).collect::<Vec<_>>(), ["ea"]);
}

#[test]
fn a_missing_folder_and_a_lost_request_are_survived() {
    let l = Lab::new("gone");
    let (old, new) = (l.full("old"), l.pc("new"));
    assert_eq!(ask(&new.acc, &l.root.join("nowhere"), "x", T), Err(Fail::NoFolder));
    assert!(new.acc.handover().is_empty() && !l.root.join("nowhere").exists());
    let (id, code) = new.ask(&l, T);
    let away = l.root.join("away");
    std::fs::rename(&l.cloud, &away).unwrap();
    assert_eq!(tick(&new.acc, &l.cloud, T), Err(Fail::NoFolder));
    assert_eq!(l.give(&old, &id, &code, T), Err(Fail::NoFolder));
    std::fs::rename(&away, &l.cloud).unwrap();
    std::fs::remove_dir_all(l.cloud.join(DIR)).unwrap();
    new.tick(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    assert!(new.tick(&l, T).arrived);
}

/// The answer is there, but only as a name: the cloud has not brought its content.
#[cfg(windows)]
#[test]
fn an_answer_that_is_only_in_the_cloud_is_waited_for() {
    let l = Lab::new("offline");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    let mark = |how: &str| l.files().iter().for_each(|f| assert!(std::process::Command::new("attrib").arg(how).arg(f).status().unwrap().success()));
    mark("+O");
    let t = new.tick(&l, T);
    assert!(!t.arrived && !t.damaged && !t.expired);
    mark("-O");
    assert!(new.tick(&l, T).arrived);
}

/// Two new computers made "Hex Launcher" at the same moment and the cloud kept both.
#[test]
fn a_request_in_a_doubled_folder_is_seen_and_removed() {
    let l = Lab::new("double");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    let double = l.cloud.join("Hex Launcher 2");
    std::fs::rename(l.cloud.join("Hex Launcher"), &double).unwrap();
    assert_eq!(asks(&old.acc, &l.cloud, T).len(), 1);
    l.give(&old, &id, &code, T).unwrap();
    assert!(new.tick(&l, T).arrived);
    let left = std::fs::read_dir(double.join("Sign-in")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("ask-")).count();
    assert_eq!(left, 0);
}

/// Without protected storage there is nowhere to put a key: nothing starts.
#[test]
fn a_system_without_a_secret_store_says_so_before_anything_is_sent() {
    struct Locked;
    impl hex_platform::Sealer for Locked {
        fn seal(&self, _: &[u8]) -> hex_platform::Result<Vec<u8>> {
            Err(hex_platform::PlatformError::Secret("locked".into()))
        }
        fn open(&self, _: &[u8]) -> hex_platform::Result<Vec<u8>> {
            Err(hex_platform::PlatformError::Secret("locked".into()))
        }
    }
    let l = Lab::new("locked");
    let root = l.root.join("p");
    std::fs::create_dir_all(&root).unwrap();
    let acc = Accounts::open_with(&root, Arc::new(Locked));
    assert_eq!(ask(&acc, &l.cloud, "x", T), Err(Fail::NoVault));
    assert!(acc.handover().is_empty() && l.files().is_empty());
}

#[test]
fn removing_a_device_signs_it_out_when_it_comes_back() {
    let l = Lab::new("bye");
    let (old, new) = (l.full("old"), l.pc("new"));
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    new.tick(&l, T);
    // since then the user signed in to GOG there with another account
    new.acc.put_named("gog", Credential { user_id: Some("other".into()), refresh_token: Some("r".into()), ..Default::default() }).unwrap();
    // the folder is not secret: somebody else's note is no order
    let forged = seal::note(Step::Bye, &id, &[9; 32], T).unwrap();
    std::fs::write(l.cloud.join(DIR).join("bye.json"), forged.bytes()).unwrap();
    assert_eq!(new.tick(&l, T + 1), Tick::default());
    unlink(&old.acc, Some(&l.cloud), &id, T + 2).unwrap();
    assert_eq!(old.acc.handover().links[0].bye_at, Some(T + 2));
    // the note got lost in the cloud and is written again
    for f in l.files() {
        std::fs::remove_file(f).unwrap();
    }
    old.tick(&l, T + 3);
    let t = new.tick(&l, T + 40 * DAY);
    assert_eq!(t.sign_out, [(id.clone(), vec!["epic".to_string(), "xbox".into()])]);
    assert_eq!(new.tick(&l, T + 40 * DAY).sign_out.len(), 1, "until it is really done");
    obeyed(&new.acc, &l.cloud, &id, T + 40 * DAY).unwrap();
    assert!(new.tick(&l, T + 41 * DAY).sign_out.is_empty());
    old.tick(&l, T + 41 * DAY);
    assert!(old.acc.handover().links.is_empty() && l.files().is_empty());
    // the other direction only forgets
    let (id, code) = new.ask(&l, T);
    l.give(&old, &id, &code, T).unwrap();
    new.tick(&l, T);
    unlink(&new.acc, None, &id, T).unwrap();
    assert!(new.acc.handover().links.is_empty() && new.acc.named_credential("xbox").is_some());
}
