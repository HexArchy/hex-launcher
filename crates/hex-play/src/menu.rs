//! The open overlay as a person walks through it: one row of cards, one row of round buttons, and behind some of them one more step. No
//! pixels and no system here.

use crate::wire::{Button, Card, Page, Said, Sound};

pub const CARDS: usize = 4;
/// Lines behind a card.
pub const LINES: usize = 6;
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
    Lines(usize),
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
}

fn tidy(mut p: Page) -> Page {
    p.cards.truncate(CARDS);
    p.cards.iter_mut().for_each(|c| c.lines.truncate(LINES));
    let sound = p.sound.is_some();
    p.buttons.retain(|b| sound || *b != Button::Sound);
    p.buttons.truncate(5);
    p
}

impl Menu {
    pub fn new(page: Page) -> Menu {
        let page = tidy(page);
        let spot = if page.cards.is_empty() { Spot::Button(0) } else { Spot::Card(0) };
        Menu { page, spot, card: 0, inner: None }
    }

    pub fn cards(&self) -> &[Card] {
        &self.page.cards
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

    /// News from Hex while it is open: what was chosen stays chosen, wherever it is now.
    pub fn renew(&mut self, page: Page) {
        let page = tidy(page);
        let card = |i: usize| self.page.cards.get(i).and_then(|c| page.cards.iter().position(|n| n.kind == c.kind));
        let first = if page.cards.is_empty() { Spot::Button(0) } else { Spot::Card(0) };
        self.spot = match self.spot {
            Spot::Card(i) => card(i).map_or(first, Spot::Card),
            Spot::Button(i) => self.page.buttons.get(i).and_then(|b| page.buttons.iter().position(|n| n == b)).map_or(first, Spot::Button),
        };
        self.inner = match self.inner {
            Some(Inner::Lines(i)) => card(i).filter(|n| !page.cards[*n].lines.is_empty()).map(Inner::Lines),
            Some(Inner::Sound) => page.sound.map(|_| Inner::Sound),
            q => q,
        };
        self.card = card(self.card).unwrap_or(0);
        self.page = page;
    }

    /// Whether "yes" does anything where the person is.
    pub fn has_yes(&self) -> bool {
        match (self.inner, self.spot) {
            (Some(Inner::Lines(_)), _) => false,
            (Some(_), _) => true,
            (None, Spot::Card(i)) => self.page.cards.get(i).is_some_and(|c| !c.lines.is_empty()),
            (None, Spot::Button(i)) => i < self.page.buttons.len(),
        }
    }

    pub fn press(&mut self, p: Press) -> Out {
        let none = Out::default();
        match (self.inner, p) {
            (None, Press::No) => return Out { close: true, say: None },
            (Some(_), Press::No) => self.inner = None,
            (Some(Inner::Lines(_)), _) => {}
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
            Spot::Card(i) if self.has_yes() => self.inner = Some(Inner::Lines(i)),
            Spot::Card(_) => {}
            Spot::Button(i) => match self.page.buttons.get(i) {
                Some(Button::Home) => return away(Said::Home),
                Some(Button::Chat) => return away(Said::Chat),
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
        Card { kind, title: "t".into(), head: "h".into(), note: "n".into(), ran: false, lines: vec![("a".into(), "b".into()); lines] }
    }
    pub fn page() -> Page {
        Page {
            cards: vec![card(Kind::Friends, 2), card(Kind::Trophies, 9), card(Kind::Today, 0)],
            buttons: vec![Button::Home, Button::Pictures, Button::Sound, Button::Quit],
            sound: Some(Sound { percent: 98, muted: false }),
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
        assert_eq!((m.inner(), m.cards()[1].lines.len()), (Some(Inner::Lines(1)), LINES));
        assert_eq!(m.press(No), Out::default());
        assert_eq!((m.inner(), m.spot()), (None, Spot::Card(1)));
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
        assert_eq!((m.spot(), m.inner()), (Spot::Card(0), Some(Inner::Lines(0))), "the trophies are first now");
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
