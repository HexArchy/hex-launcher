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
        shot: "Снять скриншот".into(),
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
        to_chat: s("Открыть чат"),
        louder: s("← → тише и громче"),
        hears: s("Игра тоже слышит геймпад: поставьте её на паузу"),
        switch: s("Переключить"),
        leave: s("Отключиться"),
        of: s("{n} из {m}"),
        wait: s("Минуту…"),
        silent: s("Ответа нет. Попробуйте ещё раз"),
    };
    Setup { open: true, warn: true, offset: 180, words, ..Setup::default() }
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
    let mut call = card(
        Kind::Call,
        "Discord",
        "Вечерняя команда",
        "Говорит Вера",
        &[
            ("Микрофон", "Включён"),
            ("Звук собеседников", "Включён"),
            ("Отключиться от разговора", ""),
            ("Вера", "Говорит"),
            ("Игорь", "Микрофон выключен"),
            ("Олег", ""),
            ("Роман", ""),
        ],
    );
    for (i, c) in [Can::Mic, Can::Ear, Can::Leave].into_iter().enumerate() {
        (call.lines[i].who, call.lines[i].can) = (i as u64 + 1, vec![c]);
    }
    let mut beside = card(
        Kind::Beside,
        "Рядом с игрой",
        "Google и руководства",
        "Сообщество, Чат Steam",
        &[
            ("Google", "Поиск и любые сайты"),
            ("Руководства", ""),
            ("Сообщество", ""),
            ("Чат Steam", "Нужна клавиатура"),
            ("Discord", "Нужна клавиатура"),
            ("Оверлей Steam", "Покупки и приглашения"),
        ],
    );
    for (i, l) in beside.lines.iter_mut().enumerate() {
        (l.who, l.can) = (i as u64 + 1, vec![Can::Open]);
    }
    let mut trophies = card(
        Kind::Trophies,
        "Трофеи",
        "18 из 42",
        "Последний: Первый перевал",
        &[
            ("Все достижения", ""),
            ("Первый перевал", "Сегодня"),
            ("Ни одной царапины", "Вчера"),
            ("Коллекционер старинных карт и дорожных указателей", "12 декабря"),
        ],
    );
    trophies.lines[0].can = vec![Can::Open];
    Page {
        cards: vec![friends, call, beside, trophies],
        buttons: vec![Button::Home, Button::Shot, Button::Pictures, Button::Sound, Button::Quit],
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

/// In MB: what this program has for itself.
#[cfg(target_os = "macos")]
pub fn memory() -> usize {
    // SAFETY: a struct of the kind that is asked for, about this process.
    unsafe {
        let mut m: libc::rusage_info_v0 = std::mem::zeroed();
        libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V0, (&raw mut m).cast());
        m.ri_phys_footprint as usize >> 20
    }
}
#[cfg(target_os = "macos")]
pub fn cpu() -> Duration {
    // SAFETY: a struct to write to, about this process.
    let u = unsafe {
        let mut u: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut u);
        u
    };
    let n = |t: libc::timeval| Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64);
    n(u.ru_utime) + n(u.ru_stime)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn memory() -> usize {
    0
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn cpu() -> Duration {
    Duration::ZERO
}
