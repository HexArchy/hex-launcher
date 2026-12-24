//! A child's question on a parent's phone (docs/phone.md, "A child's question"). In a child's profile the phone is closed; only while a
//! question waits does the page of a grown-up profile answer, and then with nothing but that question.

use crate::phone::{choose, dry, read_cfg, DEVICES_FILE, LOOK};
use hex_phone::{Action, Backend, GameCard, Limits, Link, Phone, Playing, PowerCan, Question, Refusal, Reply, Step, Ui, Volume};
use hex_platform::lan::LanNet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// The phone gets its answer before the port closes.
const LAST_WORDS: Duration = Duration::from_millis(1500);

static OPEN: Mutex<Option<Phone>> = Mutex::new(None);

fn now_open() -> MutexGuard<'static, Option<Phone>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Asker {
    app: AppHandle,
    lang: String,
}

/// Everything but the question is empty. The server refuses the rest before it gets here (`only_questions`).
impl Backend for Asker {
    fn ui(&self) -> Ui {
        Ui::default()
    }
    fn lang(&self) -> String {
        self.lang.clone()
    }
    fn game_active(&self) -> bool {
        false
    }
    fn playing(&self) -> Vec<Playing> {
        Vec::new()
    }
    fn games(&self, _: &str, _: bool, _: usize, _: usize) -> (usize, Vec<GameCard>) {
        (0, Vec::new())
    }
    fn game(&self, _: &str) -> Option<GameCard> {
        None
    }
    fn picture(&self, _: &str, _: bool) -> Option<(&'static str, Vec<u8>)> {
        None
    }
    fn next(&self) -> Vec<GameCard> {
        Vec::new()
    }
    fn place(&self, _: &str, _: bool, _: Option<&str>) -> Result<(), Refusal> {
        Err(Refusal::Closed)
    }
    fn set_note(&self, _: &str, _: &str, _: &str) -> Result<(), Refusal> {
        Err(Refusal::Closed)
    }
    fn link(&self) -> Option<Link> {
        None
    }
    fn volume(&self) -> Option<Volume> {
        None
    }
    fn power(&self) -> PowerCan {
        PowerCan::default()
    }
    fn step(&self, _: Step, _: &Ui) {}
    fn text(&self, _: u64, _: &str, _: bool) {}
    fn play(&self, _: &str) -> bool {
        false
    }
    fn set_volume(&self, _: u8) -> bool {
        false
    }
    fn set_muted(&self, _: bool) -> bool {
        false
    }
    fn run_power(&self, _: Action, _: bool) -> bool {
        false
    }
    fn changed(&self, _: Option<&str>) {}
    fn now(&self) -> i64 {
        hex_store::now_unix()
    }
    fn only_questions(&self) -> bool {
        true
    }
    fn question(&self) -> Option<Question> {
        crate::family::ask::question()
    }
    fn reply(&self, n: &str, a: Reply) -> bool {
        crate::family::ask::reply(&self.app, n, a)
    }
}

fn nets() -> Vec<LanNet> {
    if dry() {
        return vec![LanNet::this_pc()];
    }
    hex_platform::Platform::shared().lan().nets().map(|n| choose(&n).0).unwrap_or_default()
}

/// Opens the page for the question that has just been asked. False: no profile in `roots` has the phone switched on with a phone that may
/// answer, or the network does not allow it. The port is the one of that profile and no other: the phone's browser keeps its key there.
pub fn open(app: &AppHandle, roots: Vec<PathBuf>, lang: &str) -> bool {
    if std::env::var("HEX_NO_PHONE").as_deref() == Ok("1") {
        return false;
    }
    let mut open = now_open();
    if let Some(p) = open.as_ref() {
        p.poke();
        return true;
    }
    let found = roots.iter().find_map(|root| {
        let cfg = read_cfg(root);
        if !cfg.enabled || cfg.place.is_empty() || !root.join(DEVICES_FILE).exists() {
            return None;
        }
        let me = Arc::new(Asker { app: app.clone(), lang: crate::phone::page_lang(lang) });
        let phone = Phone::new(me, &root.join(DEVICES_FILE), hex_platform::Platform::shared().sealer_arc(), &cfg.place, Limits::default());
        phone.view().devices.iter().any(|d| d.answers).then_some((phone, cfg.port()))
    });
    let Some((phone, port)) = found else { return false };
    phone.listen_on(&nets(), port);
    if phone.addresses().is_empty() {
        return false;
    }
    let (app, mine) = (app.clone(), phone.clone());
    let watch = std::thread::Builder::new().name("hex-phone-ask".into()).spawn(move || watch(&app, &mine, port));
    if watch.is_err() {
        phone.stop();
        return false;
    }
    *open = Some(phone);
    true
}

/// Closes the page with the question.
fn watch(app: &AppHandle, phone: &Phone, port: u16) {
    let mut looked = Instant::now();
    loop {
        while crate::family::ask::question().is_some() {
            std::thread::sleep(Duration::from_millis(500));
            if looked.elapsed() >= LOOK {
                looked = Instant::now();
                // a network that became public meanwhile is left
                phone.listen_on(&nets(), port);
            }
        }
        crate::family::ask::expired(app);
        phone.poke();
        std::thread::sleep(LAST_WORDS);
        let mut open = now_open();
        // the child asked again in the last moment: the same page goes on
        if crate::family::ask::question().is_none() {
            phone.stop();
            *open = None;
            return;
        }
    }
}

/// The question changed or is gone.
pub fn poke() {
    if let Some(p) = now_open().as_ref() {
        p.poke();
    }
}
