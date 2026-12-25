//! Made-up contents of the overlay, for the pictures and for the trial. Nobody of these exists.
#![allow(unsafe_code)] // two questions about this very process
#![allow(dead_code)] // each program takes what it needs

use hex_play::wire::{Button, Can, Card, Kind, Line, Page, Setup, Sound, Words};
use std::time::Duration;

pub fn setup() -> Setup {
    let s = |t: &str| t.to_string();
    let words = Words {
        fps: s("{n} к/с"),
        stutters: s("рывки {n} %"),
        comma: s(","),
        smooth: s("Идёт плавно"),
        slow: s("Мало кадров"),
        sometimes: s("Иногда рывки"),
        often: s("Часто рывки"),
        open: s("Открыть"),
        to_game: s("В игру"),
        back: s("Назад"),
        choose: s("Выбрать"),
        home: s("Открыть Hex"),
        chat: s("Чат Steam"),
        pictures: s("Скриншоты игры"),
        sound: s("Громкость"),
        quit: s("Закрыть игру"),
        mute: s("Выключить звук"),
        unmute: s("Включить звук"),
        percent: s("{n} %"),
        quit_ask: s("Закрыть игру?"),
        quit_note: s("Несохранённое пропадёт"),
        quit_stay: s("Остаться в игре"),
        join: s("Присоединиться"),
        invite: s("Пригласить"),
        write: s("Написать"),
        of: s("{n} из {m}"),
        wait: s("Минуту…"),
        silent: s("Ответа нет. Попробуйте ещё раз"),
    };
    Setup { open: true, offset: 180, words, ..Setup::default() }
}

fn card(kind: Kind, title: &str, head: &str, note: &str, lines: &[(&str, &str)]) -> Card {
    let lines = lines.iter().map(|(a, b)| Line { name: a.to_string(), note: b.to_string(), ..Line::default() }).collect();
    Card { kind, title: title.into(), head: head.into(), note: note.into(), ran: kind == Kind::Today, lines }
}

pub fn page() -> Page {
    let mut friends = card(
        Kind::Friends,
        "Друзья",
        "Анна играет в это же",
        "В сети: 8",
        &[
            ("Анна", "В этой же игре"),
            ("Максим", "Другая игра"),
            ("Вера", "В сети"),
            ("Даша", "В сети"),
            ("Игорь", "В сети"),
            ("Олег", "В сети"),
            ("Роман", "В сети"),
            ("Юля", "В сети"),
        ],
    );
    for (i, l) in friends.lines.iter_mut().enumerate() {
        l.who = i as u64 + 1;
        l.can = [Can::Join, Can::Invite, Can::Write][usize::from(i > 0)..].to_vec();
    }
    Page {
        cards: vec![
            friends,
            card(
                Kind::Trophies,
                "Трофеи",
                "18 из 42",
                "Последний: Первый перевал",
                &[("Первый перевал", "Сегодня"), ("Ни одной царапины", "Вчера"), ("Коллекционер старинных карт и дорожных указателей", "12 декабря")],
            ),
            card(Kind::Today, "Сегодня", "1 ч 20 мин", "За неделю 6 ч", &[]),
        ],
        buttons: vec![Button::Home, Button::Chat, Button::Pictures, Button::Sound, Button::Quit],
        sound: Some(Sound { percent: 65, muted: false }),
    }
}

pub fn child() -> Page {
    let cards = vec![card(Kind::Trophies, "Трофеи", "18 из 42", "", &[]), card(Kind::Today, "Сегодня", "Осталось 40 мин", "", &[])];
    Page { cards, buttons: vec![Button::Home, Button::Sound, Button::Quit], ..page() }
}

/// Memory of this program that is its own, in MB; 0 where nobody says.
#[cfg(windows)]
pub fn memory() -> usize {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: a struct of the size that is given, about this process.
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(), size) };
    m.PrivateUsage >> 20
}

/// Processor time this program has used.
#[cfg(windows)]
pub fn cpu() -> Duration {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut t = [FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut t;
    // SAFETY: four structs to write to, about this process.
    let _ = unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) };
    let n = |f: FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    Duration::from_nanos((n(t[2]) + n(t[3])) * 100)
}

#[cfg(not(windows))]
pub fn memory() -> usize {
    0
}
#[cfg(not(windows))]
pub fn cpu() -> Duration {
    Duration::ZERO
}
