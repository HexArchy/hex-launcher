//! The open overlay as a person walks through it: one row of cards, one row of round buttons, and behind some of them one more step. No
//! pixels and no system here.

use crate::wire::{Answer, Button, Can, Card, Line, Page, Said, Sound, SHOT};

pub const CARDS: usize = 4;
/// Lines behind a card that are seen at once.
pub const LINES: usize = 6;
/// Lines behind a card at all.
pub const ALL: usize = 40;
/// In place of the number of a card: what is behind the button "beside".
pub const BESIDE: usize = CARDS;
/// A card that is not there any more.
const GONE: usize = usize::MAX;
const STEP: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Left,
    Right,
    Up,
    Down,
    Yes,
    No,
}

/// What is chosen on the first step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Card(usize),
    Button(usize),
}

/// The second step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inner {
    /// `at`: the line that is chosen, where lines can be.
    Lines {
        card: usize,
        at: usize,
    },
    /// What can be done with this friend.
    Friend {
        card: usize,
        who: u64,
        at: usize,
    },
    /// Asked for; the answer is on its way.
    Wait {
        card: usize,
        who: u64,
    },
    Answer {
        card: usize,
        who: u64,
    },
    Sound,
    /// `leave`: that answer is chosen. The harmless one is chosen first.
    Quit {
        leave: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Out {
    pub close: bool,
    pub say: Option<Said>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    page: Page,
    spot: Spot,
    /// The card to go back up to.
    card: usize,
    inner: Option<Inner>,
    answer: Answer,
}

fn wish(can: Can, who: u64) -> Said {
    match can {
        Can::Join => Said::Join { who },
        Can::Invite => Said::Invite { who },
        Can::Write => Said::Write { who },
        Can::Open => Said::Open { who },
        Can::Mic => Said::Mic,
        Can::Ear => Said::Ear,
        Can::Leave => Said::Leave,
    }
}

fn tidy(mut p: Page) -> Page {
    p.cards.truncate(CARDS);
    p.beside = p.beside.filter(|b| !b.lines.is_empty());
    p.cards.iter_mut().chain(&mut p.beside).for_each(|c| c.lines.truncate(ALL));
    let (sound, beside) = (p.sound.is_some(), p.beside.is_some());
    p.buttons.retain(|b| (sound || *b != Button::Sound) && (beside || *b != Button::Beside));
    p.buttons.truncate(6);
    p
}

/// A card of the row, or what is behind the button "beside".
fn card(p: &Page, at: usize) -> Option<&Card> {
    if at == BESIDE {
        return p.beside.as_ref();
    }
    p.cards.get(at)
}

impl Menu {
    pub fn new(page: Page) -> Menu {
        let page = tidy(page);
        let spot = if page.cards.is_empty() { Spot::Button(0) } else { Spot::Card(0) };
        Menu { page, spot, card: 0, inner: None, answer: Answer::default() }
    }

    pub fn cards(&self) -> &[Card] {
        &self.page.cards
    }
    pub fn card(&self, at: usize) -> Option<&Card> {
        card(&self.page, at)
    }
    pub fn buttons(&self) -> &[Button] {
        &self.page.buttons
    }
    pub fn sound(&self) -> Option<Sound> {
        self.page.sound
    }
    pub fn spot(&self) -> Spot {
        self.spot
    }
    pub fn inner(&self) -> Option<Inner> {
        self.inner
    }
    pub fn answered(&self) -> &Answer {
        &self.answer
    }
    /// The friend one step deeper than the list.
    pub fn friend(&self, card: usize, who: u64) -> Option<&Line> {
        self.card(card)?.lines.iter().find(|l| l.who == who)
    }
    /// Whether one of the lines is chosen: something can be done with one of them, or not all of them are seen.
    pub fn walks(&self, card: usize) -> bool {
        self.card(card).is_some_and(|c| c.lines.len() > LINES || c.lines.iter().any(|l| !l.can.is_empty()))
    }

    /// A picture of the game is taken: there must be nothing over it.
    pub fn hides(&self) -> bool {
        matches!(self.inner, Some(Inner::Wait { who: SHOT, .. }))
    }

    /// True: it is done, the overlay can go.
    pub fn answer(&mut self, a: Answer) -> bool {
        // somebody who went back, or asked something else meanwhile, does not hear of it any more
        let Some(Inner::Wait { card, who }) = self.inner.filter(|i| matches!(i, Inner::Wait { who, .. } if *who == a.who)) else { return false };
        self.inner = Some(Inner::Answer { card, who });
        self.answer = a;
        self.answer.head.is_empty()
    }

    /// News from Hex while it is open: what was chosen stays chosen, wherever it is now.
    pub fn renew(&mut self, page: Page) {
        let page = tidy(page);
        let same = |i: usize| match i {
            BESIDE => page.beside.as_ref().map(|_| BESIDE),
            i => self.page.cards.get(i).and_then(|c| page.cards.iter().position(|n| n.kind == c.kind)),
        };
        let lines = |i: usize| card(&page, i).map_or(&[][..], |c| &c.lines[..]);
        let first = if page.cards.is_empty() { Spot::Button(0) } else { Spot::Card(0) };
        self.spot = match self.spot {
            Spot::Card(i) => same(i).map_or(first, Spot::Card),
            Spot::Button(i) => self.page.buttons.get(i).and_then(|b| page.buttons.iter().position(|n| n == b)).map_or(first, Spot::Button),
        };
        self.inner = match self.inner {
            Some(Inner::Lines { card: i, at }) => same(i).filter(|n| !lines(*n).is_empty()).map(|n| {
                let lines = lines(n);
                let who = self.card(i).and_then(|c| c.lines.get(at)).map_or(0, |l| l.who);
                let at = lines.iter().position(|l| who != 0 && l.who == who).unwrap_or(at).min(lines.len() - 1);
                Inner::Lines { card: n, at }
            }),
            Some(Inner::Friend { card: i, who, at }) => same(i).and_then(|n| {
                let now = lines(n).iter().find(|l| l.who == who).filter(|l| !l.can.is_empty());
                let was = self.friend(i, who).and_then(|l| l.can.get(at));
                match now {
                    Some(l) => Some(Inner::Friend { card: n, who, at: l.can.iter().position(|c| Some(c) == was).unwrap_or(0) }),
                    None => (!lines(n).is_empty()).then_some(Inner::Lines { card: n, at: 0 }),
                }
            }),
            // without friends on the page it is still worth to hear what became of it
            Some(Inner::Wait { card: i, who }) => Some(Inner::Wait { card: same(i).unwrap_or(GONE), who }),
            Some(Inner::Answer { card: i, who }) => Some(Inner::Answer { card: same(i).unwrap_or(GONE), who }),
            Some(Inner::Sound) => page.sound.map(|_| Inner::Sound),
            q => q,
        };
        self.card = same(self.card).unwrap_or(0);
        self.page = page;
    }

    /// Whether "yes" does anything where the person is.
    pub fn has_yes(&self) -> bool {
        match (self.inner, self.spot) {
            (Some(Inner::Lines { card, at }), _) => self.card(card).and_then(|c| c.lines.get(at)).is_some_and(|l| !l.can.is_empty()),
            (Some(Inner::Wait { .. }), _) => false,
            (Some(Inner::Answer { .. }), _) => self.answer.write,
            (Some(_), _) => true,
            (None, Spot::Card(i)) => self.page.cards.get(i).is_some_and(|c| !c.lines.is_empty()),
            (None, Spot::Button(i)) => i < self.page.buttons.len(),
        }
    }

    pub fn press(&mut self, p: Press) -> Out {
        let none = Out::default();
        match (self.inner, p) {
            (None, Press::No) => return Out { close: true, say: None },
            (Some(Inner::Friend { card, who, .. } | Inner::Wait { card, who } | Inner::Answer { card, who }), Press::No) => {
                self.inner = self.list(card, who);
            }
            (Some(_), Press::No) => self.inner = None,
            (Some(Inner::Lines { card, at }), p) => return self.lines(card, at, p),
            (Some(Inner::Friend { card, who, at }), p) => {
                let can = self.friend(card, who).map(|l| l.can.clone()).unwrap_or_default();
                match p {
                    Press::Up => self.inner = Some(Inner::Friend { card, who, at: at.saturating_sub(1) }),
                    Press::Down => self.inner = Some(Inner::Friend { card, who, at: (at + 1).min(can.len().saturating_sub(1)) }),
                    Press::Yes => return can.get(at).map_or(none, |c| self.wish(card, who, *c)),
                    _ => {}
                }
            }
            (Some(Inner::Answer { who, .. }), Press::Yes) if self.answer.write => return Out { close: true, say: Some(Said::Write { who }) },
            (Some(Inner::Wait { .. } | Inner::Answer { .. }), _) => {}
            (Some(Inner::Sound), p) => return Out { close: false, say: self.volume(p) },
            (Some(Inner::Quit { leave }), Press::Yes) => {
                self.inner = None;
                return if leave { Out { close: true, say: Some(Said::Quit) } } else { none };
            }
            (Some(Inner::Quit { .. }), Press::Up) => self.inner = Some(Inner::Quit { leave: false }),
            (Some(Inner::Quit { .. }), Press::Down) => self.inner = Some(Inner::Quit { leave: true }),
            (Some(Inner::Quit { .. }), _) => {}
            (None, Press::Yes) => return self.yes(),
            (None, p) => self.go(p),
        }
        none
    }

    /// Back in the list, at this friend.
    fn list(&self, card: usize, who: u64) -> Option<Inner> {
        let lines = self.card(card).map(|c| &c.lines).filter(|l| !l.is_empty())?;
        Some(Inner::Lines { card, at: lines.iter().position(|l| l.who == who).unwrap_or(0) })
    }

    fn lines(&mut self, card: usize, at: usize, p: Press) -> Out {
        let Some(lines) = self.card(card).map(|c| &c.lines).filter(|_| self.walks(card)) else { return Out::default() };
        let at = match p {
            Press::Up => at.saturating_sub(1),
            Press::Down => (at + 1).min(lines.len().saturating_sub(1)),
            Press::Yes => {
                let Some((who, can)) = lines.get(at).map(|l| (l.who, l.can.clone())) else { return Out::default() };
                match can[..] {
                    [] => {}
                    [one] => return self.wish(card, who, one),
                    _ => self.inner = Some(Inner::Friend { card, who, at: 0 }),
                }
                return Out::default();
            }
            _ => at,
        };
        self.inner = Some(Inner::Lines { card, at });
        Out::default()
    }

    fn wish(&mut self, card: usize, who: u64, can: Can) -> Out {
        // a window of its own comes beside the game; a switch says itself how it stands; the others are answered here
        let close = matches!(can, Can::Write | Can::Open);
        if !close && !can.is_switch() {
            self.inner = Some(Inner::Wait { card, who });
        }
        Out { close, say: Some(wish(can, who)) }
    }

    fn go(&mut self, p: Press) {
        let (cards, buttons) = (self.page.cards.len(), self.page.buttons.len());
        self.spot = match (self.spot, p) {
            (Spot::Card(i), Press::Left) => Spot::Card(i.saturating_sub(1)),
            (Spot::Card(i), Press::Right) => Spot::Card((i + 1).min(cards.saturating_sub(1))),
            (Spot::Card(i), Press::Down) if buttons > 0 => {
                self.card = i;
                // the one below it; both rows stand in the middle
                let x = i as f32 + 0.5 - cards as f32 / 2.0;
                let x = if cards < 2 { 0.0 } else { x / (cards as f32 / 2.0) * (buttons as f32 / 2.0) };
                Spot::Button(((x + buttons as f32 / 2.0) as usize).min(buttons - 1))
            }
            (Spot::Button(i), Press::Left) => Spot::Button(i.saturating_sub(1)),
            (Spot::Button(i), Press::Right) => Spot::Button((i + 1).min(buttons.saturating_sub(1))),
            (Spot::Button(_), Press::Up) if cards > 0 => Spot::Card(self.card.min(cards - 1)),
            (s, _) => s,
        };
    }

    fn yes(&mut self) -> Out {
        let away = |s| Out { close: true, say: Some(s) };
        match self.spot {
            Spot::Card(i) if self.has_yes() => self.inner = Some(Inner::Lines { card: i, at: 0 }),
            Spot::Card(_) => {}
            Spot::Button(i) => match self.page.buttons.get(i) {
                Some(Button::Home) => return away(Said::Home),
                Some(Button::Beside) => self.inner = Some(Inner::Lines { card: BESIDE, at: 0 }),
                // answered here, and nothing of Hex is seen until then
                Some(Button::Shot) => {
                    self.inner = Some(Inner::Wait { card: GONE, who: SHOT });
                    return Out { close: false, say: Some(Said::Shot { left: 0, top: 0, width: 0, height: 0 }) };
                }
                Some(Button::Pictures) => return away(Said::Pictures),
                Some(Button::Sound) => self.inner = Some(Inner::Sound),
                Some(Button::Quit) => self.inner = Some(Inner::Quit { leave: false }),
                None => {}
            },
        }
        Out::default()
    }

    fn volume(&mut self, p: Press) -> Option<Said> {
        let s = self.page.sound.as_mut()?;
        let to = match p {
            Press::Yes => {
                s.muted = !s.muted;
                return Some(Said::Mute { on: s.muted });
            }
            Press::Left => s.percent.saturating_sub(STEP),
            Press::Right => (s.percent + STEP).min(100),
            _ => return None,
        };
        if to == s.percent {
            return None;
        }
        s.percent = to;
        Some(Said::Volume { percent: to })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::wire::Kind;

    pub fn card(kind: Kind, lines: usize) -> Card {
        Card {
            kind,
            title: "t".into(),
            head: "h".into(),
            note: "n".into(),
            ran: false,
            lines: vec![Line { name: "a".into(), note: "b".into(), ..Line::default() }; lines],
        }
    }
    pub fn friends(n: u64) -> Card {
        let line =
            |i: u64| Line { name: format!("f{i}"), note: "b".into(), who: i, can: [Can::Join, Can::Invite, Can::Write][(i as usize % 4).min(3)..].to_vec() };
        Card { lines: (1..=n).map(line).collect(), ..card(Kind::Friends, 0) }
    }
    pub fn page() -> Page {
        Page {
            cards: vec![card(Kind::Friends, 2), card(Kind::Trophies, 9), card(Kind::Today, 0)],
            buttons: vec![Button::Home, Button::Pictures, Button::Sound, Button::Quit],
            sound: Some(Sound { percent: 98, muted: false }),
            beside: None,
        }
    }
    fn walk(m: &mut Menu, keys: &[Press]) -> Out {
        keys.iter().map(|k| m.press(*k)).last().unwrap()
    }
    use Press::*;

    #[test]
    fn along_the_rows_and_back_to_the_same_card() {
        let mut m = Menu::new(page());
        assert_eq!(m.spot(), Spot::Card(0));
        walk(&mut m, &[Left, Right, Right, Right, Right]);
        assert_eq!(m.spot(), Spot::Card(2));
        walk(&mut m, &[Down, Down, Right, Right]);
        assert_eq!(m.spot(), Spot::Button(3));
        m.press(Up);
        assert_eq!(m.spot(), Spot::Card(2));
        assert!(!m.has_yes(), "there is nothing behind this one");
        assert_eq!(m.press(Yes), Out::default());
        assert_eq!(m.inner(), None);
        assert!(m.press(No).close);
    }

    #[test]
    fn behind_a_card_and_back() {
        let mut m = Menu::new(page());
        walk(&mut m, &[Right, Yes]);
        assert_eq!(m.inner(), Some(Inner::Lines { card: 1, at: 0 }));
        for k in [Left, Right, Up, Yes, No] {
            assert_eq!(m.press(k), Out::default());
        }
        assert_eq!((m.inner(), m.spot()), (None, Spot::Card(1)));
    }

    #[test]
    fn windows_beside_the_game_are_behind_their_button() {
        let open = |i| Line { name: format!("w{i}"), who: i, can: vec![Can::Open], ..Line::default() };
        let beside = |n: u64| Some(Card { lines: (1..=n).map(open).collect(), ..card(Kind::Beside, 0) });
        let with = |n| Page { buttons: vec![Button::Home, Button::Beside], beside: beside(n), ..page() };
        let mut m = Menu::new(with(3));
        walk(&mut m, &[Down, Right, Yes, Down]);
        assert_eq!((m.inner(), m.has_yes()), (Some(Inner::Lines { card: BESIDE, at: 1 }), true));
        m.renew(with(2));
        assert_eq!(m.inner(), Some(Inner::Lines { card: BESIDE, at: 1 }));
        assert_eq!(m.clone().press(Yes), Out { close: true, say: Some(Said::Open { who: 2 }) });
        m.renew(Page { beside: None, ..with(2) });
        assert_eq!((m.inner(), m.buttons()), (None, &[Button::Home][..]));
        assert_eq!(Menu::new(with(0)).buttons(), [Button::Home], "nothing to open, no button");
    }

    #[test]
    fn a_switch_of_the_call_is_pressed_where_it_stands() {
        let line = |i: u64, can: &[Can]| Line { name: format!("l{i}"), who: i, can: can.to_vec(), ..Line::default() };
        let call = Card { lines: vec![line(1, &[Can::Mic]), line(2, &[Can::Ear]), line(3, &[Can::Leave]), line(0, &[])], ..card(Kind::Call, 0) };
        let mut m = Menu::new(Page { cards: vec![call.clone()], ..page() });
        for (key, said) in [(Yes, Said::Mic), (Down, Said::Ear), (Down, Said::Leave)] {
            m.press(key);
            assert_eq!(m.press(Yes), Out { close: false, say: Some(said) });
            assert!(matches!(m.inner(), Some(Inner::Lines { .. })), "nothing to wait for");
        }
        m.renew(page());
        assert_eq!(m.inner(), None, "the call is over");
    }

    #[test]
    fn a_friend_in_a_long_list() {
        let mut m = Menu::new(Page { cards: vec![friends(300)], ..Page::default() });
        assert_eq!(m.cards()[0].lines.len(), ALL);
        walk(&mut m, &[Yes, Up, Down]);
        assert_eq!((m.inner(), m.has_yes()), (Some(Inner::Lines { card: 0, at: 1 }), true));
        // the second can only be written to: no step in between, and it is the chat's turn
        assert_eq!(m.press(Yes), Out { close: true, say: Some(Said::Write { who: 2 }) });
        m.press(Down);
        assert!(!m.has_yes() && m.press(Yes) == Out::default(), "nothing can be done with the third");
        walk(&mut m, &[Up, Up, Yes, Up, Down, Down, Down]);
        assert_eq!(m.inner(), Some(Inner::Friend { card: 0, who: 1, at: 1 }));
        assert_eq!(m.press(Up), Out::default());
        assert_eq!(m.press(Yes), Out { close: false, say: Some(Said::Invite { who: 1 }) });
        assert_eq!(m.inner(), Some(Inner::Wait { card: 0, who: 1 }));
        assert!(!m.has_yes() && walk(&mut m, &[Yes, Up, Yes]).say.is_none(), "asked once");
        assert!(!m.answer(Answer { who: 9, head: "x".into(), ..Answer::default() }), "about somebody else");
        assert_eq!(m.inner(), Some(Inner::Wait { card: 0, who: 1 }));
        assert!(!m.answer(Answer { who: 1, head: "x".into(), write: true, ..Answer::default() }));
        assert_eq!(m.press(Yes), Out { close: true, say: Some(Said::Write { who: 1 }) });
        assert_eq!(walk(&mut m, &[No]), Out::default());
        assert_eq!(m.inner(), Some(Inner::Lines { card: 0, at: 0 }));
        assert!(!m.answer(Answer { who: 1, ..Answer::default() }), "too late: nobody waits");
        for _ in 0..100 {
            m.press(Down);
        }
        assert_eq!(m.inner(), Some(Inner::Lines { card: 0, at: ALL - 1 }));
    }

    #[test]
    fn done_and_nothing_to_read_closes_it() {
        let mut m = Menu::new(Page { cards: vec![friends(4)], ..Page::default() });
        walk(&mut m, &[Yes, Down, Down, Down]);
        assert_eq!(walk(&mut m, &[Yes, Yes]).say, Some(Said::Join { who: 4 }));
        assert!(m.answer(Answer { who: 4, ..Answer::default() }));
    }

    #[test]
    fn a_friend_who_goes_or_moves_while_the_list_is_open() {
        let page = |c: Card| Page { cards: vec![c], ..Page::default() };
        let mut m = Menu::new(page(friends(4)));
        walk(&mut m, &[Yes, Down, Down, Down]);
        let mut turned = friends(4);
        turned.lines.reverse();
        m.renew(page(turned));
        assert_eq!(m.inner(), Some(Inner::Lines { card: 0, at: 0 }), "the same friend, now the first");
        walk(&mut m, &[Yes, Down]);
        m.renew(page(friends(4)));
        assert_eq!(m.inner(), Some(Inner::Friend { card: 0, who: 4, at: 1 }));
        let mut less = friends(4);
        less.lines[3].can = vec![Can::Invite, Can::Write];
        m.renew(page(less));
        assert_eq!(m.inner(), Some(Inner::Friend { card: 0, who: 4, at: 0 }), "still on the invitation, never on something else");
        m.renew(page(friends(3)));
        assert_eq!(m.inner(), Some(Inner::Lines { card: 0, at: 0 }), "gone");
        walk(&mut m, &[Yes, Yes]);
        m.renew(Page::default());
        assert_eq!(m.inner(), Some(Inner::Wait { card: GONE, who: 1 }));
        m.answer(Answer { who: 1, head: "x".into(), ..Answer::default() });
        assert_eq!((m.press(No), m.inner()), (Out::default(), None));
    }

    #[test]
    fn quitting_asks_once_and_the_harmless_answer_is_first() {
        let mut m = Menu::new(page());
        walk(&mut m, &[Down, Right, Right, Right, Right]);
        assert_eq!(walk(&mut m, &[Yes, Yes]), Out::default());
        assert_eq!(m.inner(), None);
        assert_eq!(walk(&mut m, &[Yes, Down, Yes]), Out { close: true, say: Some(Said::Quit) });
    }

    #[test]
    fn the_volume_moves_at_once_and_says_so_only_when_it_moved() {
        let mut m = Menu::new(page());
        walk(&mut m, &[Down, Right, Right, Left, Left, Right, Right, Yes]);
        assert_eq!(m.inner(), Some(Inner::Sound));
        assert_eq!(m.press(Right).say, Some(Said::Volume { percent: 100 }));
        assert_eq!(m.press(Right).say, None);
        assert_eq!(m.press(Left).say, Some(Said::Volume { percent: 95 }));
        assert_eq!(m.press(Yes).say, Some(Said::Mute { on: true }));
        assert!(m.sound().unwrap().muted);
    }

    #[test]
    fn news_keeps_the_place() {
        let mut m = Menu::new(page());
        walk(&mut m, &[Right, Yes]);
        let mut p = page();
        p.cards.remove(0);
        m.renew(p);
        assert_eq!((m.spot(), m.inner()), (Spot::Card(0), Some(Inner::Lines { card: 0, at: 0 })), "the trophies are first now");
        m.renew(Page::default());
        assert_eq!((m.spot(), m.inner(), m.has_yes()), (Spot::Button(0), None, false));
        for k in [Left, Right, Up, Down, Yes] {
            assert_eq!(m.press(k), Out::default());
        }
        assert!(m.press(No).close, "even an empty one can be left");
    }

    #[test]
    fn no_sound_no_button() {
        let m = Menu::new(Page { sound: None, ..page() });
        assert!(!m.buttons().contains(&Button::Sound));
    }
}
