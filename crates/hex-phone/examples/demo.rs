//! The phone page with made-up games, on 127.0.0.1 only: `cargo run -p hex-phone --example demo [folder with pictures]`.
//! Prints the address with a code; lines on stdin change what Hex "shows": `home`, `settings`, `ask`, `away`, `game`, `stop`, `link`, `code`, `kick`,
//! `child` (a child asks for time), `childgame` (for a game), `childshut` (this phone may not answer), `grown` (back in a grown-up profile).
//! `note` (the note of the first game is changed at the PC), `lang` (Hex speaks the other language), `fill` / `three` (so many in "Play next"), `down` (Hex is closed), `up` (and started again).
//! `send` (the first picture named "wide" goes to every phone), `clip` (the file clip.mp4 of that folder does).
//! Everything the phone does is printed. tools/phone-page.mjs drives it.
#![allow(clippy::unwrap_used, clippy::print_stdout)]
use hex_phone::sent::Data;
use hex_phone::{Action, Backend, Field, GameCard, Limits, Link, Phone, Playing, PowerCan, Question, Refusal, Reply, Step, Ui, Volume};
use hex_platform::lan::LanNet;
use hex_platform::secret::{KeySealer, MemoryStore};
use std::collections::HashMap;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const TITLES: [&str; 12] = [
    "Hades II",
    "Baldur's Gate 3",
    "Balatro",
    "Cyberpunk 2077",
    "Disco Elysium",
    "ELDEN RING",
    "Factorio",
    "Hollow Knight: Silksong",
    "Outer Wilds",
    "Stardew Valley",
    "The Witcher 3: Wild Hunt",
    "Vampire Survivors",
];

struct Demo {
    ui: Mutex<Ui>,
    game: Mutex<bool>,
    link: Mutex<Option<Link>>,
    next: Mutex<Vec<String>>,
    child: Mutex<bool>,
    question: Mutex<Option<Question>>,
    volume: Mutex<Volume>,
    lang: Mutex<String>,
    notes: Mutex<HashMap<String, String>>,
    pictures: Vec<PathBuf>,
}

impl Demo {
    fn card(&self, i: usize) -> GameCard {
        let id = format!("demo:{i}");
        GameCard {
            note: self.notes.lock().unwrap().get(&id).cloned().unwrap_or_default(),
            id,
            title: TITLES[i % 12].into(),
            installed: i % 4 != 3,
            away: false,
            favorite: false,
            minutes: (i as u64 * 517) % 4000,
        }
    }
    fn screen(&self, overlay: &str, layer: &str, field: Option<Field>) {
        *self.ui.lock().unwrap() = Ui { front: true, screen: "home".into(), overlay: overlay.into(), layer: layer.into(), field, ..Ui::default() };
    }
}

impl Backend for Demo {
    fn ui(&self) -> Ui {
        self.ui.lock().unwrap().clone()
    }
    fn lang(&self) -> String {
        self.lang.lock().unwrap().clone()
    }
    fn game_active(&self) -> bool {
        *self.game.lock().unwrap()
    }
    fn playing(&self) -> Vec<Playing> {
        let g = self.card(0);
        self.game_active().then_some(Playing { id: g.id, title: g.title, starting: false, secs: 4385, note: g.note }).into_iter().collect()
    }
    fn games(&self, text: &str, installed: bool, from: usize, count: usize) -> (usize, Vec<GameCard>) {
        let t = text.to_lowercase();
        let all: Vec<GameCard> = (0..120).map(|i| self.card(i)).filter(|g| (g.installed || !installed) && g.title.to_lowercase().contains(&t)).collect();
        (all.len(), all.into_iter().skip(from).take(count).collect())
    }
    fn game(&self, id: &str) -> Option<GameCard> {
        id.strip_prefix("demo:")?.parse().ok().filter(|i| *i < 120).map(|i| self.card(i))
    }
    fn picture(&self, id: &str, wide: bool) -> Option<(&'static str, Vec<u8>)> {
        let i: usize = id.strip_prefix("demo:")?.parse().ok()?;
        let fit: Vec<&PathBuf> =
            self.pictures.iter().filter(|p| !p.to_string_lossy().ends_with(".mp4") && p.to_string_lossy().contains("wide") == wide).collect();
        let p = fit.get(i % fit.len().max(1))?;
        let kind = if p.extension()? == "png" { "image/png" } else { "image/jpeg" };
        Some((kind, std::fs::read(p).ok()?))
    }
    fn next(&self) -> Vec<GameCard> {
        self.next.lock().unwrap().iter().filter_map(|id| self.game(id)).collect()
    }
    fn link(&self) -> Option<Link> {
        self.link.lock().unwrap().clone()
    }
    fn volume(&self) -> Option<Volume> {
        Some(*self.volume.lock().unwrap())
    }
    fn power(&self) -> PowerCan {
        PowerCan { sleep: true, shutdown: true }
    }
    fn step(&self, step: Step, _: &Ui) {
        println!("step {step:?}");
    }
    fn text(&self, field: u64, text: &str, done: bool) {
        println!("text {field} {text:?} {done}");
    }
    fn play(&self, id: &str) -> bool {
        println!("play {id}");
        true
    }
    fn place(&self, id: &str, on: bool, before: Option<&str>) -> Result<(), Refusal> {
        println!("place {id} {on} {}", before.unwrap_or("last"));
        let mut n = self.next.lock().unwrap();
        if on && n.len() >= 10 && !n.iter().any(|x| x == id) {
            return Err(Refusal::Full);
        }
        n.retain(|x| x != id);
        if on {
            let at = before.and_then(|b| n.iter().position(|x| x == b)).unwrap_or(n.len());
            n.insert(at, id.into());
        }
        Ok(())
    }
    fn set_note(&self, id: &str, was: &str, text: &str) -> Result<(), Refusal> {
        let mut all = self.notes.lock().unwrap();
        let ok = all.get(id).map_or("", String::as_str) == was;
        println!("note {id} {text:?} {ok}");
        if !ok {
            return Err(Refusal::Changed);
        }
        all.insert(id.into(), text.trim().into());
        Ok(())
    }
    fn set_volume(&self, level: u8) -> bool {
        println!("volume {level}");
        self.volume.lock().unwrap().level = level;
        true
    }
    fn set_muted(&self, muted: bool) -> bool {
        println!("mute {muted}");
        self.volume.lock().unwrap().muted = muted;
        true
    }
    fn run_power(&self, action: Action, with_game: bool) -> bool {
        println!("power {action:?} {with_game}");
        true
    }
    fn changed(&self, paired: Option<&str>) {
        if let Some(name) = paired {
            println!("paired {name}");
        }
    }
    fn now(&self) -> i64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
    fn only_questions(&self) -> bool {
        *self.child.lock().unwrap()
    }
    fn question(&self) -> Option<Question> {
        self.question.lock().unwrap().clone()
    }
    fn reply(&self, n: &str, a: Reply) -> bool {
        let ok = self.question.lock().unwrap().take_if(|q| q.n == n).is_some();
        println!("reply {a:?} {ok}");
        ok
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pictures = args.first().and_then(|d| std::fs::read_dir(d).ok()).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    let demo = Arc::new(Demo {
        ui: Mutex::default(),
        game: Mutex::new(false),
        link: Mutex::default(),
        next: Mutex::default(),
        child: Mutex::default(),
        question: Mutex::default(),
        volume: Mutex::new(Volume { level: 46, muted: false }),
        lang: Mutex::new(args.get(1).cloned().unwrap_or_else(|| "ru".into())),
        notes: Mutex::new(HashMap::from([("demo:0".into(), "Собрать пепел для котла. Дальше пробую лук и третий круг без щита.".into())])),
        pictures,
    });
    demo.screen("", "", None);
    let file = std::env::temp_dir().join(format!("hex-phone-demo-{}.bin", std::process::id()));
    let sealer = Arc::new(KeySealer::new(MemoryStore::default()));
    let start = || Phone::new(demo.clone(), &file, sealer.clone(), "demo", Limits::default());
    let mut phone = start();
    for e in phone.listen_on(&[LanNet::this_pc()], 0) {
        println!("error {e}");
    }
    let port = phone.addresses()[0].port();
    let code = |phone: &Phone| {
        phone.show_code();
        let v = phone.view();
        println!("open http://{}/#k={}", v.addresses[0], v.code.unwrap().code);
    };
    code(&phone);
    let field = |id: u64, label: &str, value: &str| Some(Field { id, label: label.into(), value: value.into(), max: 60, lines: false });
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        match line.trim() {
            "home" => demo.screen("", "", None),
            "settings" => demo.screen("settings", "ask", field(5, "Ключ Steam", "secret")),
            "ask" => demo.screen("search", "", field(6, "Поиск", "")),
            "away" => *demo.ui.lock().unwrap() = Ui::default(),
            "game" => *demo.game.lock().unwrap() = true,
            "stop" => *demo.game.lock().unwrap() = false,
            "link" => {
                let url = "https://eldenring.wiki.gg/".into();
                let mut link = demo.link.lock().unwrap();
                let n = link.as_ref().map_or(1, |l| l.n + 1);
                *link = Some(Link { n, what: "wiki".into(), title: "ELDEN RING".into(), url });
            }
            c @ ("child" | "childgame" | "childshut") => {
                *demo.child.lock().unwrap() = true;
                phone.view().devices.iter().for_each(|d| {
                    phone.set_answers(&d.id, c != "childshut");
                });
                let game = (c == "childgame").then(|| "Hollow Knight: Silksong".into());
                let who = if demo.lang() == "ru" { "Маша" } else { "Kid" };
                *demo.question.lock().unwrap() = Some(Question { n: c.into(), who: who.into(), game, used: 60 });
            }
            "grown" => *demo.child.lock().unwrap() = false,
            "code" => code(&phone),
            n @ ("fill" | "three") => *demo.next.lock().unwrap() = (0..if n == "fill" { 10 } else { 3 }).map(|i| format!("demo:{i}")).collect(),
            "note" => drop(demo.notes.lock().unwrap().insert("demo:0".into(), "Записано на ПК".into())),
            "lang" => {
                let mut l = demo.lang.lock().unwrap();
                *l = if *l == "ru" { "en" } else { "ru" }.into();
            }
            "down" => phone.stop(),
            "up" => {
                phone = start();
                for e in phone.listen_on(&[LanNet::this_pc()], port) {
                    println!("error {e}");
                }
            }
            "kick" => phone.view().devices.iter().for_each(|d| {
                phone.remove(&d.id);
            }),
            what @ ("send" | "clip") => {
                let name = if what == "send" { "wide" } else { "clip.mp4" };
                if let Some(p) = demo.pictures.iter().find(|p| p.to_string_lossy().contains(name)) {
                    let (kind, file, data) = if what == "send" {
                        ("image/jpeg", "Hades II.jpg", Data::Bytes(Arc::new(std::fs::read(p).unwrap())))
                    } else {
                        ("video/mp4", "Hades II.mp4", Data::file(p.clone()).unwrap())
                    };
                    for d in phone.view().devices {
                        println!("sent {}", phone.send(&d.id, TITLES[0], file, kind, data.clone()));
                    }
                }
            }
            _ => break,
        }
        phone.poke();
    }
    phone.stop();
    let _ = std::fs::remove_file(file);
}
