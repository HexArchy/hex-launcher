//! What the open overlay shows for this game and this person: plain facts in, finished sentences out. No launcher and no disk here, so
//! every case is a line of a table in the tests. A card or a button that has nothing to say is left out, never grey.

use crate::texts::T;
use hex_core::Source;
use hex_play::menu::ALL;
use hex_play::wire::{Button, Can, Card, Kind, Line, Page, Sound};

/// Longer names and titles than fit into a line; a page has to stay well below what the helper reads at once.
const LONG: usize = 80;

/// One friend who can be seen right now.
#[derive(Debug, Clone, PartialEq)]
pub struct Mate {
    pub name: String,
    pub game: Option<String>,
    /// Plays what runs here.
    pub same: bool,
    pub who: u64,
    pub can: Vec<Can>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Won {
    pub unlocked: u32,
    pub total: u32,
    /// Name and moment, newest first.
    pub last: Vec<(String, Option<i64>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub source: Source,
    pub child: bool,
    /// Seconds a child may still play today.
    pub left: Option<u64>,
    /// Seconds in this game, this session included.
    pub today: u64,
    pub week: u64,
    /// Empty as well when nobody could be asked for a while.
    pub friends: Vec<Mate>,
    pub trophies: Option<Won>,
    /// The call that is on, drawn by [`super::discord`].
    pub call: Option<Card>,
    /// Discord runs on this PC.
    pub discord: bool,
    /// Steam's own overlay is on for this game, and Hex can open it.
    pub steam: bool,
    pub pictures: bool,
    /// Hex can take one here.
    pub shot: bool,
    /// The person's own words about this game.
    pub note: Option<String>,
    pub sound: Option<Sound>,
    /// False for a game that was started elsewhere: Hex never closes it.
    pub quits: bool,
    pub now: i64,
    /// Minutes between the clock on the wall and UTC.
    pub offset: i32,
}

type Say<'a> = &'a dyn Fn(T, &[(&str, &str)]) -> String;

pub fn page(f: &Facts, say: Say) -> Page {
    let beside = beside(f, say);
    let cards = [friends(f, say), f.call.clone().filter(|_| !f.child), trophies(f, say), today(f, say), note(f, say)].into_iter().flatten().collect();
    let buttons = [
        (Button::Home, true),
        (Button::Beside, beside.is_some()),
        (Button::Shot, f.shot),
        (Button::Pictures, f.pictures),
        (Button::Sound, f.sound.is_some()),
        (Button::Quit, f.quits),
    ];
    Page { cards, buttons: buttons.into_iter().filter(|b| b.1).map(|b| b.0).collect(), sound: f.sound, beside }
}

/// The windows that can come beside the game, by their numbers in [`Line::who`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Discord = 1,
    /// Friends and chats of Steam.
    Chat,
    Guides,
    Talks,
    /// Steam's own overlay, for what only it can do in a game.
    Steam,
}

impl Window {
    const ALL: [Window; 5] = [Window::Discord, Window::Chat, Window::Guides, Window::Talks, Window::Steam];
    pub fn of(who: u64) -> Option<Window> {
        Window::ALL.into_iter().find(|w| *w as u64 == who)
    }
    /// Steam is the only client whose pages can be opened from outside, and it runs beside its own games.
    fn is_there(self, f: &Facts) -> bool {
        match self {
            // during a call its card leads there
            Window::Discord => f.discord && f.call.is_none(),
            Window::Steam => f.steam,
            _ => f.source == Source::Steam,
        }
    }
}

fn beside(f: &Facts, say: Say) -> Option<Card> {
    let name = |w| match w {
        Window::Discord => "Discord".to_string(),
        Window::Chat => say(T::in_chat, &[]),
        Window::Guides => say(T::in_guides, &[]),
        Window::Talks => say(T::in_talks, &[]),
        Window::Steam => say(T::in_steam, &[]),
    };
    let does = |w| if w == Window::Steam { say(T::in_steam_does, &[]) } else { String::new() };
    let line = |w| Line { name: name(w), note: does(w), who: w as u64, can: vec![Can::Open] };
    let lines: Vec<Line> = Window::ALL.into_iter().filter(|w| !f.child && w.is_there(f)).map(line).collect();
    (!lines.is_empty()).then(|| Card { kind: Kind::Beside, title: say(T::in_beside, &[]), head: String::new(), note: String::new(), ran: false, lines })
}

pub fn short(s: &str) -> String {
    match s.char_indices().nth(LONG) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.into(),
    }
}

fn friends(f: &Facts, say: Say) -> Option<Card> {
    if f.child || f.friends.is_empty() {
        return None;
    }
    let mut all: Vec<&Mate> = f.friends.iter().collect();
    all.sort_by_key(|m| (!m.same, m.game.is_none(), m.name.to_lowercase()));
    let names = |list: &[&Mate]| list.iter().take(3).map(|m| short(&m.name)).collect::<Vec<_>>().join(", ");
    let same = all.iter().filter(|m| m.same).count();
    let online = |n: usize| say(T::in_online, &[("n", &n.to_string())]);
    let (head, note) = match same {
        0 => (online(all.len()), names(&all)),
        1 => (say(T::in_same_one, &[("name", &short(&all[0].name))]), if all.len() > 1 { online(all.len()) } else { String::new() }),
        n => (names(&all[..n]), say(T::in_same, &[])),
    };
    let does = |m: &Mate| if m.same { say(T::in_same, &[]) } else { m.game.clone().unwrap_or_default() };
    let line = |m: &&Mate| Line { name: short(&m.name), note: short(&does(m)), who: m.who, can: m.can.clone() };
    let lines = all.iter().take(ALL).map(line).collect();
    Some(Card { kind: Kind::Friends, title: say(T::in_friends, &[]), head, note, ran: false, lines })
}

fn trophies(f: &Facts, say: Say) -> Option<Card> {
    let w = f.trophies.as_ref().filter(|w| w.total > 0)?;
    let (n, m) = (w.unlocked.to_string(), w.total.to_string());
    let day = |at: i64| (at + i64::from(f.offset) * 60).div_euclid(86_400);
    let when = |at: &Option<i64>| match at.map(|a| day(f.now) - day(a)) {
        Some(0) => say(T::in_day_0, &[]),
        Some(1) => say(T::in_day_1, &[]),
        _ => String::new(),
    };
    Some(Card {
        kind: Kind::Trophies,
        title: say(T::in_trophies, &[]),
        head: say(T::in_of, &[("n", &n), ("m", &m)]),
        note: w.last.first().map(|(name, _)| say(T::in_latest, &[("name", &short(name))])).unwrap_or_default(),
        ran: false,
        lines: w.last.iter().map(|(name, at)| Line { name: short(name), note: when(at), ..Line::default() }).collect(),
    })
}

/// A child sees the time that is left and nothing else; without a limit there is nothing to see.
fn today(f: &Facts, say: Say) -> Option<Card> {
    let (head, note) = if f.child {
        (say(T::in_left, &[("time", &time(f.left?, say))]), String::new())
    } else {
        let week = if f.week > f.today { say(T::in_week, &[("time", &time(f.week, say))]) } else { String::new() };
        (time(f.today, say), week)
    };
    Some(Card { kind: Kind::Today, title: say(T::in_today, &[]), head, note, ran: !f.child, lines: vec![] })
}

/// Letters in a line of the note; the lines behind a card do not wrap by themselves.
const WIDE: usize = 52;

/// The last of the cards: during a call with friends and trophies there is no room for it.
fn note(f: &Facts, say: Say) -> Option<Card> {
    let text = f.note.as_deref().filter(|n| !f.child && !n.trim().is_empty())?;
    let mut lines: Vec<String> = Vec::new();
    for row in text.lines().map(str::trim).filter(|r| !r.is_empty()) {
        let mut now = String::new();
        for word in row.split_whitespace() {
            if !now.is_empty() && now.chars().count() + word.chars().count() >= WIDE {
                lines.push(std::mem::take(&mut now));
            }
            if !now.is_empty() {
                now.push(' ');
            }
            now += &short(word);
        }
        lines.push(now);
    }
    lines.truncate(ALL);
    let line = |name: String| Line { name, ..Line::default() };
    let head = short(lines.first()?);
    Some(Card { kind: Kind::Note, title: say(T::in_note, &[]), head, note: String::new(), ran: false, lines: lines.into_iter().map(line).collect() })
}

fn time(secs: u64, say: Say) -> String {
    let (h, m) = (secs / 3600, secs % 3600 / 60);
    let (hs, ms) = (h.to_string(), m.to_string());
    match (h, m) {
        (0, _) => say(T::in_min, &[("m", &ms)]),
        (_, 0) => say(T::in_hour, &[("h", &hs)]),
        _ => say(T::in_hour_min, &[("h", &hs), ("m", &ms)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::t;
    use hex_core::lang::{fill, Lang};

    fn ru(key: T, v: &[(&str, &str)]) -> String {
        fill(t(Lang::Ru, key), v)
    }
    fn mate(name: &str, game: Option<&str>, same: bool) -> Mate {
        Mate { name: name.into(), game: game.map(Into::into), same, who: 0, can: vec![] }
    }
    fn full(source: Source) -> Facts {
        Facts {
            source,
            child: false,
            left: None,
            today: 4800,
            week: 21_600,
            friends: vec![mate("Максим", None, false), mate("Анна", Some("Игра"), true)],
            trophies: Some(Won { unlocked: 18, total: 42, last: vec![("Первый перевал".into(), Some(999_000)), ("Другой".into(), None)] }),
            call: None,
            discord: false,
            steam: false,
            pictures: true,
            shot: false,
            note: None,
            sound: Some(Sound { percent: 50, muted: false }),
            quits: true,
            now: 1_000_000,
            offset: 180,
        }
    }
    fn kinds(p: &Page) -> Vec<Kind> {
        p.cards.iter().map(|c| c.kind).collect()
    }
    use Button::{Beside, Home, Pictures, Quit};
    use Kind::{Friends, Today, Trophies};

    #[test]
    fn every_launcher() {
        for s in Source::ALL {
            let p = page(&full(s), &ru);
            assert_eq!(kinds(&p), [Friends, Trophies, Today], "{s:?}");
            let want = if s == Source::Steam { vec![Home, Beside, Pictures, Button::Sound, Quit] } else { vec![Home, Pictures, Button::Sound, Quit] };
            assert_eq!(p.buttons, want, "{s:?}");
            let child = page(&Facts { child: true, left: Some(2400), ..full(s) }, &ru);
            assert_eq!((kinds(&child), child.buttons.contains(&Beside)), (vec![Trophies, Today], false), "{s:?}");
        }
    }

    #[test]
    fn windows_beside_the_game() {
        let names = |f: Facts| page(&f, &ru).beside.map(|c| c.lines.into_iter().map(|l| (l.name, Window::of(l.who).unwrap())).collect::<Vec<_>>());
        let with = |source, discord, child| names(Facts { discord, child, ..full(source) });
        assert_eq!(with(Source::Epic, false, false), None);
        assert_eq!(with(Source::Epic, true, false), Some(vec![("Discord".into(), Window::Discord)]));
        assert_eq!(with(Source::Steam, true, false).unwrap().iter().map(|l| l.1).collect::<Vec<_>>(), Window::ALL[..4]);
        let own = page(&Facts { steam: true, ..full(Source::Steam) }, &ru).beside.unwrap().lines.pop().unwrap();
        assert_eq!((own.name.as_str(), own.note.as_str(), Window::of(own.who)), ("Оверлей Steam", "Покупки и приглашения", Some(Window::Steam)));
        assert_eq!(with(Source::Steam, true, true), None, "not for a child");
        assert_eq!((Window::of(0), Window::of(6)), (None, None));
    }

    #[test]
    fn the_call_stands_after_the_friends_and_not_before_a_child() {
        let call = Card { kind: Kind::Call, title: "Discord".into(), head: "Room".into(), note: String::new(), ran: false, lines: vec![] };
        let f = Facts { call: Some(call), ..full(Source::Epic) };
        assert_eq!(kinds(&page(&f, &ru)), [Friends, Kind::Call, Trophies, Today]);
        assert!(!kinds(&page(&Facts { child: true, ..f }, &ru)).contains(&Kind::Call));
    }

    #[test]
    fn the_note_is_cut_at_words_and_not_for_a_child() {
        let text = "Ключ от башни у кузнеца, он откроет её только ночью после третьего задания\n\n Потом на север ";
        let f = Facts { note: Some(text.into()), shot: true, ..full(Source::Epic) };
        let p = page(&f, &ru);
        assert_eq!(kinds(&p), [Friends, Trophies, Today, Kind::Note]);
        assert_eq!(p.buttons, [Home, Button::Shot, Pictures, Button::Sound, Quit]);
        let lines: Vec<&str> = p.cards[3].lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(lines, ["Ключ от башни у кузнеца, он откроет её только ночью", "после третьего задания", "Потом на север"]);
        assert!(!kinds(&page(&Facts { child: true, ..f.clone() }, &ru)).contains(&Kind::Note));
        assert!(!kinds(&page(&Facts { note: Some(" \n".into()), ..f }, &ru)).contains(&Kind::Note));
    }

    #[test]
    fn what_is_missing_is_not_there() {
        let f = full(Source::Epic);
        type Case = (&'static str, Facts, Vec<Kind>, Vec<Button>);
        let cases: Vec<Case> = vec![
            ("no network, nobody was asked", Facts { friends: vec![], ..f.clone() }, vec![Trophies, Today], vec![Home, Pictures, Button::Sound, Quit]),
            ("no trophies", Facts { trophies: None, ..f.clone() }, vec![Friends, Today], vec![Home, Pictures, Button::Sound, Quit]),
            ("a game that has none", Facts { trophies: Some(Won::default()), ..f.clone() }, vec![Friends, Today], vec![Home, Pictures, Button::Sound, Quit]),
            ("no picture taken", Facts { pictures: false, ..f.clone() }, vec![Friends, Trophies, Today], vec![Home, Button::Sound, Quit]),
            ("no sound device", Facts { sound: None, ..f.clone() }, vec![Friends, Trophies, Today], vec![Home, Pictures, Quit]),
            ("started elsewhere", Facts { quits: false, ..f.clone() }, vec![Friends, Trophies, Today], vec![Home, Pictures, Button::Sound]),
            ("a child without a limit", Facts { child: true, ..f }, vec![Trophies], vec![Home, Pictures, Button::Sound, Quit]),
        ];
        for (name, f, cards, buttons) in cases {
            let p = page(&f, &ru);
            assert_eq!((kinds(&p), &p.buttons), (cards, &buttons), "{name}");
        }
    }

    #[test]
    fn the_words() {
        let f = full(Source::Steam);
        let card = |f: &Facts, k: Kind| {
            let c = page(f, &ru).cards.into_iter().find(|c| c.kind == k).unwrap();
            (c.head, c.note)
        };
        let is = |a: (String, String), head: &str, note: &str| assert_eq!((a.0.as_str(), a.1.as_str()), (head, note));
        is(card(&f, Friends), "Анна играет в это же", "В сети: 2");
        is(card(&Facts { friends: vec![mate("Анна", None, true)], ..f.clone() }, Friends), "Анна играет в это же", "");
        let two = vec![mate("Анна", None, true), mate("Ян", None, true), mate("Олег", None, false)];
        is(card(&Facts { friends: two, ..f.clone() }, Friends), "Анна, Ян", "В этой же игре");
        let away = vec![mate("Олег", None, false), mate("Ян", Some("Другая"), false)];
        is(card(&Facts { friends: away, ..f.clone() }, Friends), "В сети: 2", "Ян, Олег");
        is(card(&f, Trophies), "18 из 42", "Последний: Первый перевал");
        is(card(&f, Today), "1 ч 20 мин", "За неделю 6 ч");
        is(card(&Facts { week: 4800, ..f.clone() }, Today), "1 ч 20 мин", "");
        let child = Facts { child: true, left: Some(2400), ..f.clone() };
        is(card(&child, Today), "Осталось 40 мин", "");
        let p = page(&child, &ru);
        assert!(p.cards.iter().all(|c| !c.ran), "no word on how the game runs, and no numbers of it");
        let lines: Vec<(String, String)> = page(&f, &ru).cards.remove(1).lines.into_iter().map(|l| (l.name, l.note)).collect();
        assert_eq!(lines, [("Первый перевал".to_string(), "Сегодня".to_string()), ("Другой".into(), String::new())]);
    }

    #[test]
    fn it_fits_into_a_line_of_the_helper() {
        let mut f = full(Source::Steam);
        let can = vec![Can::Join, Can::Invite, Can::Write];
        let one = |i| Mate { who: u64::MAX, can: can.clone(), ..mate(&format!("{}{i}", "\u{202e}\"\\\n".repeat(30)), Some(&"я".repeat(200)), i == 1000) };
        // so many friends online that the line would end the helper
        f.friends = (0..2000).map(one).collect();
        let p = page(&f, &ru);
        assert!(p.cards[0].lines.len() == ALL && p.cards[0].lines[0].name.chars().count() <= LONG + 1);
        assert_eq!(p.cards[0].lines[0].note, "В этой же игре", "who plays the same is never cut off");
        let line = serde_json::to_string(&hex_play::wire::Tell::Page(p)).unwrap();
        assert!(!line.contains('\n') && line.len() < 40 * 1024, "{}", line.len());
    }
}
