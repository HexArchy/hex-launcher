//! One block of a store's requirements ("Minimum", "Recommended") as numbers and part names. The text is written by people, in any
//! language, with or without labels; what is not understood stays empty.

use super::cpu::{self, Cpu};
use super::gpu::{self, Card};
use super::words::{amounts, plain, without_refusals, words, Word};
use super::Os;

/// What a line of the text is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Os,
    Cpu,
    Memory,
    Graphics,
    VideoMemory,
    DirectX,
    Disk,
    Other,
}

/// Label beginnings in the languages of Steam's own pages and what studios write by hand; the longer of two similar ones first.
const LABELS: [(Field, &[&str]); 8] = [
    (
        Field::VideoMemory,
        &[
            "video memory",
            "video ram",
            "vram",
            "graphics memory",
            "\u{432}\u{438}\u{434}\u{435}\u{43e}\u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}",
            "grafikspeicher",
            "dedicated video ram",
            "pami\u{119}\u{107} wideo",                                                              // pamięć wideo
            "ekran kart\u{131} belle\u{11f}i",                                                       // ekran kartı belleği
            "\u{432}\u{456}\u{434}\u{435}\u{43e}\u{43f}\u{430}\u{43c}'\u{44f}\u{442}\u{44c}",        // відеопам'ять
            "\u{432}\u{456}\u{434}\u{435}\u{43e}\u{43f}\u{430}\u{43c}\u{2019}\u{44f}\u{442}\u{44c}", // відеопам’ять
            "显存",
            "ビデオメモリ",
            "비디오 메모리",
        ],
    ),
    (
        Field::Disk,
        &[
            "storage",
            "hard drive",
            "hard disk",
            "harddisk",
            "hard-disk",
            "disk space",
            "disc space",
            "disk",
            "hdd",
            "free space",
            "available space",
            "space",
            "drive space",
            "game size",
            "install size",
            "\u{43c}\u{435}\u{441}\u{442}\u{43e} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{435}", // место на диске
            "\u{436}\u{435}\u{441}\u{442}\u{43a}\u{438}\u{439} \u{434}\u{438}\u{441}\u{43a}",         // жесткий диск
            "\u{441}\u{432}\u{43e}\u{431}\u{43e}\u{434}\u{43d}\u{43e}\u{435} \u{43c}\u{435}\u{441}\u{442}\u{43e}", // свободное место
            "\u{434}\u{438}\u{441}\u{43a}",
            "speicherplatz",
            "festplatte",
            "espace disque",
            "disque dur",
            "almacenamiento",
            "disco duro",
            "armazenamento",
            "miejsce na dysku",
            "dysk",
            "archiviazione",
            "spazio",
            "\u{5b58}\u{50a8}\u{7a7a}\u{95f4}",
            "\u{786c}\u{76d8}",
            "przestrze\u{144} dyskowa", // przestrzeń dyskowa
            "depolama",
            "sabit disk",
            "disk alan\u{131}",                                                                       // disk alanı
            "\u{43c}\u{456}\u{441}\u{446}\u{435} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{443}", // місце на диску
            "\u{436}\u{43e}\u{440}\u{441}\u{442}\u{43a}\u{438}\u{439} \u{434}\u{438}\u{441}\u{43a}",  // жорсткий диск
            "\u{432}\u{456}\u{43b}\u{44c}\u{43d}\u{435} \u{43c}\u{456}\u{441}\u{446}\u{435}",         // вільне місце
            "可用空间",
            "ストレージ",
            "空き容量",
            "ハードディスク",
            "저장 공간",
            "저장공간",
            "하드 디스크",
            "하드디스크",
        ],
    ),
    (
        Field::Memory,
        &[
            "memory",
            "ram",
            "system ram",
            "system memory",
            "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430}\u{44f} \u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}", // оперативная память
            "\u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}",
            "\u{43e}\u{437}\u{443}",
            "arbeitsspeicher",
            "m\u{e9}moire",
            "memoria",
            "mem\u{f3}ria",
            "pami\u{119}\u{107}",
            "\u{5185}\u{5b58}",
            "bellek",
            "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430} \u{43f}\u{430}\u{43c}'\u{44f}\u{442}\u{44c}", // оперативна пам'ять
            "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430} \u{43f}\u{430}\u{43c}\u{2019}\u{44f}\u{442}\u{44c}", // оперативна пам’ять
            "\u{43f}\u{430}\u{43c}'\u{44f}\u{442}\u{44c}",                                                                        // пам'ять
            "\u{43f}\u{430}\u{43c}\u{2019}\u{44f}\u{442}\u{44c}",                                                                 // пам’ять
            "\u{43e}\u{437}\u{43f}",                                                                                              // озп
            "メモリ",
            "メモリー",
            "메모리",
        ],
    ),
    (
        Field::Cpu,
        &[
            "processor",
            "cpu",
            "\u{43f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{441}\u{43e}\u{440}",
            "\u{446}\u{43f}",
            "prozessor",
            "processeur",
            "procesador",
            "processador",
            "procesor",
            "processore",
            "\u{5904}\u{7406}\u{5668}",
            "i\u{307}\u{15f}lemci",                                     // i̇şlemci
            "i\u{15f}lemci",                                            // işlemci
            "\u{43f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{43e}\u{440}", // процесор
            "プロセッサ",
            "プロセッサー",
            "프로세서",
        ],
    ),
    (
        Field::Graphics,
        &[
            "graphics",
            "graphic",
            "video card",
            "videocard",
            "video adapter",
            "video",
            "gpu",
            "display",
            "3d",
            "\u{432}\u{438}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}", // видеокарта
            "\u{432}\u{438}\u{434}\u{435}\u{43e}",
            "\u{433}\u{440}\u{430}\u{444}\u{438}\u{43a}\u{430}",
            "grafik",
            "graphique",
            "graphiques",
            "gr\u{e1}ficos",
            "tarjeta",
            "placa de v\u{ed}deo",
            "karta graficzna",
            "scheda video",
            "\u{663e}\u{5361}",
            "ekran kart\u{131}",                                                      // ekran kartı
            "\u{432}\u{456}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}", // відеокарта
            "\u{433}\u{440}\u{430}\u{444}\u{456}\u{43a}\u{430}",                      // графіка
            "\u{432}\u{456}\u{434}\u{435}\u{43e}",                                    // відео
            "图形",
            "グラフィック",
            "グラフィックス",
            "グラフィックカード",
            "ビデオカード",
            "그래픽",
            "그래픽 카드",
            "그래픽카드",
        ],
    ),
    (Field::DirectX, &["directx", "direct x", "dx version"]),
    (
        Field::Os,
        &[
            "os",
            "operating system",
            "supported os",
            "\u{43e}\u{441}",
            "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{446}\u{438}\u{43e}\u{43d}\u{43d}\u{430}\u{44f} \u{441}\u{438}\u{441}\u{442}\u{435}\u{43c}\u{430}",
            "betriebssystem",
            "syst\u{e8}me d'exploitation",
            "so",
            "sistema operativo",
            "system operacyjny",
            "\u{64cd}\u{4f5c}\u{7cfb}\u{7edf}",
            "オペレーティングシステム",
            "운영체제",
            "운영 체제",
            "windows",
            "macos",
            "mac os",
            "i\u{307}\u{15f}letim sistemi", // i̇şletim sistemi
            "i\u{15f}letim sistemi",        // işletim sistemi
            "\u{43e}\u{43f}\u{435}\u{440}\u{430}\u{446}\u{456}\u{439}\u{43d}\u{430} \u{441}\u{438}\u{441}\u{442}\u{435}\u{43c}\u{430}", // операційна система
        ],
    ),
    (
        Field::Other,
        &[
            "additional",
            "notes",
            "network",
            "sound",
            "audio",
            "vr support",
            "internet",
            "input",
            "controller",
            "online",
            "other",
            "peripherals",
            "\u{434}\u{43e}\u{43f}\u{43e}\u{43b}\u{43d}\u{438}\u{442}\u{435}\u{43b}\u{44c}\u{43d}\u{43e}", // дополнительно
            "\u{441}\u{435}\u{442}\u{44c}",
            "\u{437}\u{432}\u{443}\u{43a}\u{43e}\u{432}\u{430}\u{44f}",
            "\u{43f}\u{43e}\u{434}\u{434}\u{435}\u{440}\u{436}\u{43a}\u{430}",
            "minimum",
            "recommended",
            "\u{43c}\u{438}\u{43d}\u{438}\u{43c}\u{430}\u{43b}\u{44c}\u{43d}\u{44b}\u{435}",
            "\u{440}\u{435}\u{43a}\u{43e}\u{43c}\u{435}\u{43d}\u{434}\u{43e}\u{432}\u{430}\u{43d}\u{43d}\u{44b}\u{435}",
            "mindestanforderungen",
            "empfohlen",
            "minimale",
            "recommand\u{e9}e",
            "m\u{ed}nimo",
            "recomendado",
            "\u{6700}\u{4f4e}\u{914d}\u{7f6e}",
            "\u{63a8}\u{8350}\u{914d}\u{7f6e}",
            "konfiguracja",
            "\u{7f51}\u{7edc}",
            "\u{58f0}\u{5361}",
            "\u{9644}\u{6ce8}",
            "zus\u{e4}tzliche",
            "netzwerk",
            "soundkarte",
            "notes suppl",
            "r\u{e9}seau",
            "carte son",
            "red",
            "tarjeta de sonido",
            "notas",
            "rede",
            "placa de som",
            "outras",
            "sie\u{107}",
            "karta d\u{17a}wi\u{119}kowa",
            "dodatkowe",
            "uwagi",
            "minimalna",
            "zalecana",
            "a\u{11f}",        // ağ
            "ses kart\u{131}", // ses kartı
            "ek notlar",
            "\u{f6}nerilen",                                                                               // önerilen
            "\u{43c}\u{435}\u{440}\u{435}\u{436}\u{430}",                                                  // мережа
            "\u{437}\u{432}\u{443}\u{43a}\u{43e}\u{432}\u{430}",                                           // звукова
            "\u{434}\u{43e}\u{434}\u{430}\u{442}\u{43a}",                                                  // додатк
            "\u{43f}\u{456}\u{434}\u{442}\u{440}\u{438}\u{43c}\u{43a}\u{430}",                             // підтримка
            "\u{43c}\u{456}\u{43d}\u{456}\u{43c}\u{430}\u{43b}\u{44c}\u{43d}\u{456}",                      // мінімальні
            "\u{440}\u{435}\u{43a}\u{43e}\u{43c}\u{435}\u{43d}\u{434}\u{43e}\u{432}\u{430}\u{43d}\u{456}", // рекомендовані
            "附注事项",
            "最低",
            "推奨",
            "サウンドカード",
            "追記事項",
            "ネットワーク",
            "최소",
            "권장",
            "사운드카드",
            "사운드 카드",
            "추가 사항",
            "네트워크",
        ],
    ),
];

/// What a graphics line asks for besides, or instead of, a named card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Graphics {
    pub cards: Vec<Card>,
    /// GB, when the text names an amount.
    pub vram: Option<f32>,
    /// Graphics inside the processor are said to be enough, or anything is.
    pub any: bool,
    /// Only what the card has to understand is named (DirectX 11, OpenGL 3.3, Shader Model 3).
    pub feature: Option<Feature>,
    /// The text says that graphics inside the processor do not do.
    pub no_integrated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feature {
    /// Anything made since about 2010.
    Old,
    /// DirectX 12, Vulkan.
    New,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block {
    pub memory: Option<f32>,
    pub disk: Option<f32>,
    pub cpus: Vec<Cpu>,
    pub graphics: Option<Graphics>,
    /// The line was there, understood or not: what is not asked for is no gap.
    pub says_cpu: bool,
    pub says_graphics: bool,
    pub says_memory: bool,
    /// Lowest version named for the own system: Windows 7, 8, 10, 11 (8.1 as 8) or macOS as major.minor.
    pub os: Option<(u32, u32)>,
}

fn label(low: &str) -> Option<(Field, usize)> {
    let head = low.split_once(':').map_or("", |(h, _)| h);
    let head = head.trim().trim_end_matches(['*', ' ']);
    if head.is_empty() || head.chars().count() > 45 {
        return None;
    }
    let starts = |l: &&&str| head.starts_with(**l) && head[l.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
    // the longest match wins: "video" is the card, "video memory" is not
    let best = LABELS.iter().flat_map(|(f, l)| l.iter().filter(starts).map(move |l| (*f, l.len()))).max_by_key(|x| x.1);
    best.map(|(f, _)| (f, low.find(':').map_or(0, |p| p + 1)))
}

/// GB. More than this is a joke or a slip ("2341234 MB").
const LARGEST_GAME: f32 = 600.0;

fn sane_memory(gb: f32) -> bool {
    // "4 MB RAM" next to Windows 7 is a slip of the pen
    (0.03..=256.0).contains(&gb)
}

fn graphics(text: &str, into: &mut Graphics) {
    let (text, refused) = without_refusals(text);
    let own_chip = |t: &str| {
        [
            "integrated",
            "integriert",
            "int\u{e9}gr",
            "integrad",
            "onboard",
            "集成显卡",
            "核显",
            "オンボード",
            "内蔵",
            "내장",
            "on-board",
            "\u{432}\u{441}\u{442}\u{440}\u{43e}\u{435}\u{43d}",
            "\u{438}\u{43d}\u{442}\u{435}\u{433}\u{440}",
        ]
        .iter()
        .any(|x| t.contains(x))
    };
    into.no_integrated |= refused
        || ["dedicated", "dediziert", "d\u{e9}di\u{e9}", "dedicad", "discrete", "\u{434}\u{438}\u{441}\u{43a}\u{440}\u{435}\u{442}"]
            .iter()
            .any(|x| text.contains(x))
            && !own_chip(&text);
    let (cards, _) = gpu::cards(&text);
    into.cards.extend(cards);
    // "any dedicated card, or Intel UHD 620"
    into.no_integrated &= !into.cards.iter().any(|c| c.integrated);
    let w = words(&text);
    let vram = amounts(&w).into_iter().map(|x| x.1).filter(|g| (0.007..=48.0).contains(g)).reduce(f32::min);
    into.vram = into.vram.or(vram);
    let is = |s: &str| w.iter().any(|x| x.s == s);
    into.any |= own_chip(&text) || is("any") || text.contains("\u{43b}\u{44e}\u{431}\u{430}\u{44f}") || text.trim() == "none" || text.contains("not required");
    into.feature = into.feature.max(feature(&text, &w));
}

fn feature(text: &str, w: &[Word]) -> Option<Feature> {
    let after = |names: &[&str]| {
        (0..w.len()).filter(|i| names.contains(&w[*i].s.as_str())).filter_map(|i| w.iter().skip(i + 1).take(4).find_map(Word::float)).reduce(f32::min)
    };
    if text.contains("vulkan") || text.contains("ray tracing") || text.contains("mesh shader") {
        return Some(Feature::New);
    }
    if let Some(v) = after(&["directx", "dx", "direct", "d"]) {
        return Some(if v >= 12.0 { Feature::New } else { Feature::Old });
    }
    if let Some(v) = after(&["opengl", "gl"]) {
        return Some(if v > 4.4 { Feature::New } else { Feature::Old });
    }
    ["shader", "metal", "directx", "direct3d", "opengl", "\u{448}\u{435}\u{439}\u{434}\u{435}\u{440}"].iter().any(|s| text.contains(s)).then_some(Feature::Old)
}

/// The lowest version of the system that is named.
fn os_version(text: &str, os: Os) -> Option<(u32, u32)> {
    // "Windows 10,11"
    let w = words(&text.replace(',', " "));
    match os {
        Os::Windows => w
            .iter()
            .filter_map(|x| match x.s.as_str() {
                "xp" | "vista" | "98" | "95" | "2000" | "7" | "me" => Some(7),
                "8" | "8.1" | "8.10" => Some(8),
                "10" | "10.0" => Some(10),
                "11" | "11.0" => Some(11),
                _ => None,
            })
            .min()
            .map(|v| (v, 0)),
        Os::Macos => {
            const NAMES: [(&str, u32, u32); 10] = [
                ("high sierra", 10, 13),
                ("sierra", 10, 12),
                ("el capitan", 10, 11),
                ("yosemite", 10, 10),
                ("mojave", 10, 14),
                ("catalina", 10, 15),
                ("big sur", 11, 0),
                ("monterey", 12, 0),
                ("ventura", 13, 0),
                ("sonoma", 14, 0),
            ];
            let number = w.iter().filter_map(|x| {
                let (a, b) = x.s.split_once('.').unwrap_or((&x.s, "0"));
                let v = (a.parse().ok()?, b.parse().ok()?);
                (v.0 == 10 && (4..=15).contains(&v.1) || (11..=30).contains(&v.0)).then_some(v)
            });
            number.min().or_else(|| NAMES.iter().find(|n| text.contains(n.0)).map(|n| (n.1, n.2)))
        }
        Os::Linux => None,
    }
}

/// `lines` are plain text, one entry of the list each.
pub fn read(lines: &[String], os: Os) -> Block {
    let mut b = Block::default();
    let mut g = Graphics::default();
    let mut now: Option<Field> = None;
    let mut cpu_text = String::new();
    for line in lines {
        let low = plain(line).replace(['\u{2022}', '\u{a0}'], " ").replace('\u{ff1a}', ":");
        let low = low.trim().trim_start_matches(['-', '*', ' ']);
        // a page for Macs writes "M1" and means Apple's
        let apple = if os == Os::Macos { "apple " } else { "" };
        if low.is_empty() {
            continue;
        }
        let (field, text) = match label(low) {
            // old pages: "Minimum: Windows XP, 1 GHz, 256 MB RAM, ..." in one line
            Some((Field::Other, at)) if low.starts_with("min") || low.starts_with("rec") => (None, &low[at..]),
            Some((f, at)) => {
                now = Some(f);
                (Some(f), &low[at..])
            }
            // a second line under the same label, unless it talks about something else
            None => (now.filter(|f| *f != Field::Os), low),
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let Some(field) = field else {
            loose(text, os, &mut b, &mut g, &mut cpu_text);
            continue;
        };
        match field {
            Field::Memory => {
                b.says_memory = true;
                let w = words(text);
                // "8 GB RAM, 2 GB VRAM"
                let a = amounts(&w)
                    .into_iter()
                    .filter(|(i, _)| !w.get(i + 2).is_some_and(|x| x.s.starts_with("vram") || x.s == "video"))
                    .map(|x| x.1)
                    .find(|g| sane_memory(*g));
                b.memory = b.memory.or(a).or_else(|| bare_gb(&w));
            }
            Field::Cpu => {
                cpu_text.push_str(apple);
                cpu_text.push_str(text);
                cpu_text.push_str(" / ");
            }
            Field::Graphics => {
                b.says_graphics = true;
                graphics(&format!("{apple}{text}"), &mut g);
            }
            Field::VideoMemory => {
                b.says_graphics = true;
                g.vram = amounts(&words(text)).first().map(|x| x.1).or(g.vram);
            }
            Field::DirectX => {}
            Field::Disk => b.disk = b.disk.or_else(|| amounts(&words(text)).first().map(|x| x.1).filter(|g| *g <= LARGEST_GAME)),
            Field::Os => b.os = b.os.or_else(|| os_version(text, os)),
            Field::Other => {}
        }
    }
    if !cpu_text.is_empty() {
        b.says_cpu = true;
        b.cpus = cpu::processors(&without_refusals(&cpu_text).0);
    }
    if b.says_graphics || g != Graphics::default() {
        b.says_graphics = true;
        let understood = !g.cards.is_empty() || g.vram.is_some() || g.any || g.feature.is_some();
        b.graphics = understood.then_some(g);
    }
    b
}

/// "Memory: 8" without a unit.
fn bare_gb(w: &[Word]) -> Option<f32> {
    match w {
        [n] | [n, _] if !n.glued => n.float().filter(|g| [2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 32.0].contains(g)),
        _ => None,
    }
}

/// A line without labels: every piece tells by its own words what it is about.
fn loose(text: &str, os: Os, b: &mut Block, g: &mut Graphics, cpu_text: &mut String) {
    for part in text.split([',', ';']).flat_map(|p| p.split(". ")) {
        let has = |l: &[&str]| l.iter().any(|x| part.contains(x));
        let w = words(part);
        let gb = amounts(&w).first().map(|x| x.1);
        if has(&["video", "graphic", "geforce", "radeon", "vram", "directx", "\u{432}\u{438}\u{434}\u{435}\u{43e}"]) {
            graphics(part, g);
        } else if has(&["hard", "disk", "disc", "hdd", "space", "\u{434}\u{438}\u{441}\u{43a}"]) {
            b.disk = b.disk.or(gb);
        } else if gb.is_some() && has(&["ram", "memory", "\u{43f}\u{430}\u{43c}\u{44f}\u{442}", "\u{43e}\u{437}\u{443}"]) {
            b.says_memory = true;
            b.memory = b.memory.or(gb.filter(|g| sane_memory(*g)));
        } else if has(&["ghz", "mhz", "processor", "cpu", "pentium", "athlon", "\u{433}\u{433}\u{446}", "\u{43f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{441}"]) {
            cpu_text.push_str(part);
            cpu_text.push_str(" / ");
        } else if has(&["windows", "mac os", "macos", "os x"]) {
            b.os = b.os.or_else(|| os_version(part, os));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(lines: &[&str]) -> Block {
        read(&lines.iter().map(|s| s.to_string()).collect::<Vec<_>>(), Os::Windows)
    }

    #[test]
    fn labels_of_a_few_languages() {
        let en = of(&[
            "Minimum:",
            "\u{2022} OS *: Windows 7 / 8.1 / 10",
            "\u{2022} Processor: Intel Core i5-8400",
            "\u{2022} Memory: 12 GB RAM",
            "\u{2022} Graphics: GTX 1060 3 GB",
            "\u{2022} Storage: 60 GB available space",
        ]);
        assert_eq!((en.memory, en.disk, en.os, en.cpus.len()), (Some(12.0), Some(60.0), Some((7, 0)), 1));
        assert_eq!(en.graphics.unwrap().cards[0].vram, Some(3.0));
        let ru = of(&["\u{41e}\u{421}: Windows 10", "\u{41e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430}\u{44f} \u{43f}\u{430}\u{43c}\u{44f}\u{442}\u{44c}: 8 GB \u{41e}\u{417}\u{423}", "\u{41c}\u{435}\u{441}\u{442}\u{43e} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{435}: 1.5 \u{413}\u{411}", "\u{412}\u{438}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}: GTX 960"]);
        assert_eq!((ru.memory, ru.disk, ru.os), (Some(8.0), Some(1.5), Some((10, 0))));
        assert_eq!(ru.graphics.unwrap().cards.len(), 1);
        assert_eq!(of(&["\u{5185}\u{5b58}\u{ff1a} 8 GB RAM"]).memory, Some(8.0));
        let pt = of(&["SO: Windows 10", "Mem\u{f3}ria: 16 GB de RAM", "Placa de v\u{ed}deo: GTX 1060", "Armazenamento: 60 GB de espa\u{e7}o dispon\u{ed}vel"]);
        assert_eq!((pt.memory, pt.disk, pt.os, pt.graphics.unwrap().cards.len()), (Some(16.0), Some(60.0), Some((10, 0)), 1));
        let fr = of(&["M\u{e9}moire vive : 8 GB de m\u{e9}moire", "Graphiques : GTX 960", "Espace disque : 50 GB d\u{2019}espace disque disponible"]);
        assert_eq!((fr.memory, fr.disk, fr.graphics.unwrap().cards.len()), (Some(8.0), Some(50.0), 1));
        assert_eq!(of(&["Speicherplatz: 40 GB verf\u{fc}gbarer Speicherplatz", "Arbeitsspeicher: 16 GB RAM"]).disk, Some(40.0));
        let pl = of(&[
            "System operacyjny: Windows 10",
            "Pami\u{119}\u{107}: 16 GB RAM",
            "Karta graficzna: GTX 1060",
            "Miejsce na dysku: 60 GB dost\u{119}pnej przestrzeni",
        ]);
        assert_eq!((pl.memory, pl.disk, pl.os, pl.graphics.unwrap().cards.len()), (Some(16.0), Some(60.0), Some((10, 0)), 1));
        let tr = of(&[
            "\u{130}\u{15f}letim Sistemi: Windows 10",
            "\u{130}\u{15f}lemci: Core i5-8400",
            "Bellek: 16 GB RAM",
            "Ekran Kart\u{131}: GTX 1060",
            "Depolama: 60 GB kullan\u{131}labilir alan",
        ]);
        assert_eq!((tr.memory, tr.disk, tr.os, tr.cpus.len(), tr.graphics.unwrap().cards.len()), (Some(16.0), Some(60.0), Some((10, 0)), 1, 1));
        let uk = of(&[
            "\u{41e}\u{421}: Windows 10",
            "\u{41f}\u{440}\u{43e}\u{446}\u{435}\u{441}\u{43e}\u{440}: Core i5-8400",
            "\u{41e}\u{43f}\u{435}\u{440}\u{430}\u{442}\u{438}\u{432}\u{43d}\u{430} \u{43f}\u{430}\u{43c}\u{2019}\u{44f}\u{442}\u{44c}: 16 GB \u{41e}\u{41f}",
            "\u{412}\u{456}\u{434}\u{435}\u{43e}\u{43a}\u{430}\u{440}\u{442}\u{430}: GTX 1060",
            "\u{41c}\u{456}\u{441}\u{446}\u{435} \u{43d}\u{430} \u{434}\u{438}\u{441}\u{43a}\u{443}: 60 GB \u{434}\u{43e}\u{441}\u{442}\u{443}\u{43f}\u{43d}\u{43e}\u{433}\u{43e} \u{43c}\u{456}\u{441}\u{446}\u{44f}",
        ]);
        assert_eq!((uk.memory, uk.disk, uk.os, uk.cpus.len(), uk.graphics.unwrap().cards.len()), (Some(16.0), Some(60.0), Some((10, 0)), 1, 1));
        for lines in [
            ["内存: 需要 16 GB RAM", "存储空间: 需要 40 GB 可用空间", "显卡: GeForce GTX 1060", "附注事项: SSD"],
            ["メモリー: 16 GB RAM", "ストレージ: 40 GBの空き容量", "グラフィック: GeForce GTX 1060", "追記事項: SSD"],
            ["메모리: 16 GB RAM", "저장 공간: 40 GB 사용 가능 공간", "그래픽: GeForce GTX 1060", "추가 사항: SSD"],
        ] {
            let b = of(&lines);
            assert_eq!((b.memory, b.disk, b.says_graphics), (Some(16.0), Some(40.0), true), "{lines:?}");
        }
    }

    #[test]
    fn video_memory_is_not_memory() {
        let b = of(&["Video Memory: 4 GB", "Memory: 512 MB RAM"]);
        assert_eq!((b.memory, b.graphics.unwrap().vram), (Some(0.5), Some(4.0)));
        assert_eq!(of(&["Memory: 4 MB RAM"]).memory, None, "a slip, not a need");
    }

    #[test]
    fn a_text_without_labels() {
        let b = of(&["Minimum: Windows XP, 1.0 GHz processor, 256MB RAM, 64MB video card with DirectX 9, 700 MB free hard disk space"]);
        assert_eq!((b.memory, b.os), (Some(0.25), Some((7, 0))));
        assert!((b.disk.unwrap() - 0.68).abs() < 0.01);
        assert_eq!(b.graphics.unwrap().vram, Some(0.0625));
        assert_eq!(b.cpus.len(), 1);
    }

    #[test]
    fn vague_graphics() {
        let g = |s: &str| of(&[s]).graphics.unwrap_or_default();
        assert!(g("Graphics: Integrated graphics").any);
        assert_eq!(g("Graphics: DirectX 11 compatible graphics card").feature, Some(Feature::Old));
        assert_eq!(g("Graphics: Vulkan 1.3").feature, Some(Feature::New));
        assert!(g("Graphics: GTX 960 (Intel integrated graphics are not supported)").no_integrated);
        assert!(!g("Graphics: GTX 960 (Intel integrated graphics are not supported)").any);
        assert!(!g("Graphics: Any dedicated GPU, or Intel UHD 620 or better").no_integrated);
        let b = of(&["Graphics: tba"]);
        assert!(b.says_graphics && b.graphics.is_none());
    }

    #[test]
    fn mac_versions() {
        let m = |s: &str| read(&[s.to_string()], Os::Macos).os;
        assert_eq!(m("OS: macOS 12.0 or later"), Some((12, 0)));
        assert_eq!(m("OS: OS X 10.9"), Some((10, 9)));
        assert_eq!(m("OS: Big Sur"), Some((11, 0)));
    }
}
