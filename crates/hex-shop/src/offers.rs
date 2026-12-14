//! Pure logic: regions, plati classification and trust filter, best offer, price verdict. No network.

use crate::money::{to_rub, Money, Rates};
use crate::types::{Offer, OfferKind, Price, Verdict};
use crate::wishlist::Point;

// ---- regions ---------------------------------------------------------------------------------------------------------

/// Steam `cc` parameter: `EU` is shown through Germany.
pub fn steam_cc(region: &str) -> String {
    match region.to_ascii_uppercase().as_str() {
        "EU" => "de".into(),
        r => r.to_ascii_lowercase(),
    }
}

/// Epic `country` / GOG `countryCode`.
pub fn country(region: &str) -> String {
    steam_cc(region).to_ascii_uppercase()
}

/// Currency Steam answers in for the region; a different currency in the answer means it is not that region's price.
/// `None`: a country Steam's own table is not known for here (its answers are then taken as they come).
pub fn expected_currency(region: &str) -> Option<&'static str> {
    let r = region.to_ascii_uppercase();
    STEAM_REGIONS.iter().find(|(c, _)| *c == r).map(|(_, cur)| *cur)
}

/// Every country the store setting offers, with the currency Steam prices it in. Steam's catalogue answer carries bare numbers,
/// so a country is offered only when its currency is known. The regional USD groups (CIS, Turkey, Latin America, MENA, South Asia)
/// are real regional prices, not a fallback.
#[rustfmt::skip]
pub const STEAM_REGIONS: &[(&str, &str)] = &[
    ("RU", "RUB"), ("KZ", "KZT"), ("UA", "UAH"), ("US", "USD"), ("PL", "PLN"), ("GB", "GBP"), ("CH", "CHF"), ("LI", "CHF"), ("NO", "NOK"),
    ("EU", "EUR"), ("AT", "EUR"), ("BE", "EUR"), ("BG", "EUR"), ("HR", "EUR"), ("CY", "EUR"), ("CZ", "EUR"), ("DK", "EUR"), ("EE", "EUR"),
    ("FI", "EUR"), ("FR", "EUR"), ("DE", "EUR"), ("GR", "EUR"), ("HU", "EUR"), ("IE", "EUR"), ("IT", "EUR"), ("LV", "EUR"), ("LT", "EUR"),
    ("LU", "EUR"), ("MT", "EUR"), ("NL", "EUR"), ("PT", "EUR"), ("RO", "EUR"), ("SK", "EUR"), ("SI", "EUR"), ("ES", "EUR"), ("SE", "EUR"),
    ("BR", "BRL"), ("JP", "JPY"), ("ID", "IDR"), ("MY", "MYR"), ("PH", "PHP"), ("SG", "SGD"), ("TH", "THB"), ("VN", "VND"), ("KR", "KRW"),
    ("MX", "MXN"), ("CA", "CAD"), ("AU", "AUD"), ("NZ", "NZD"), ("CN", "CNY"), ("IN", "INR"), ("CL", "CLP"), ("PE", "PEN"), ("CO", "COP"),
    ("ZA", "ZAR"), ("HK", "HKD"), ("TW", "TWD"), ("SA", "SAR"), ("AE", "AED"), ("IL", "ILS"), ("KW", "KWD"), ("QA", "QAR"), ("CR", "CRC"),
    ("UY", "UYU"),
    // regional USD
    ("TR", "USD"), ("AR", "USD"), ("BY", "USD"), ("UZ", "USD"), ("AM", "USD"), ("AZ", "USD"), ("GE", "USD"), ("KG", "USD"), ("MD", "USD"),
    ("TJ", "USD"), ("TM", "USD"), ("EG", "USD"), ("MA", "USD"), ("DZ", "USD"), ("TN", "USD"), ("JO", "USD"), ("LB", "USD"), ("IQ", "USD"),
    ("OM", "USD"), ("BH", "USD"), ("PK", "USD"), ("BD", "USD"), ("NP", "USD"), ("LK", "USD"), ("BO", "USD"), ("EC", "USD"), ("PY", "USD"),
    ("GT", "USD"), ("HN", "USD"), ("NI", "USD"), ("PA", "USD"), ("SV", "USD"), ("DO", "USD"), ("VE", "USD"),
];

/// "RU" -> true: ISO alpha-2 or `EU`, two ASCII letters.
pub fn normalize_region(s: &str) -> Option<String> {
    let t = s.trim().to_ascii_uppercase();
    (t.len() == 2 && t.chars().all(|c| c.is_ascii_uppercase())).then_some(t)
}

const CIS: [&str; 10] = ["RU", "KZ", "BY", "AM", "AZ", "KG", "MD", "TJ", "TM", "UZ"];

/// A CIS country: where plati.ru keys are bought and activated.
pub fn is_cis(region: &str) -> bool {
    CIS.contains(&region.trim().to_ascii_uppercase().as_str())
}

/// Does an activation-region list (tokens from [`activation_regions`]) cover the user's region?
pub fn regions_cover(tokens: &[String], region: &str) -> bool {
    let region = region.to_ascii_uppercase();
    tokens.iter().any(|t| t == &region || t == "GLOBAL" || (t == "CIS" && CIS.contains(&region.as_str())))
}

fn token_alias(w: &str) -> Option<&'static str> {
    Some(match w {
        "RU" | "РФ" | "РОССИЯ" | "РОССИИ" | "RUSSIA" | "RUS" => "RU",
        "СНГ" | "CIS" => "CIS",
        "GLOBAL" | "ГЛОБАЛ" | "ГЛОБАЛЬНЫЙ" | "WORLDWIDE" | "WW" => "GLOBAL",
        "TR" | "ТУРЦИЯ" | "TURKEY" => "TR",
        "UA" | "УКРАИНА" | "UKRAINE" => "UA",
        "KZ" | "КАЗАХСТАН" | "KAZAKHSTAN" => "KZ",
        "BY" | "БЕЛАРУСЬ" | "BELARUS" => "BY",
        "AR" | "АРГЕНТИНА" | "ARGENTINA" => "AR",
        "EU" | "ЕВРОПА" | "EUROPE" => "EU",
        "US" | "USA" | "США" => "US",
        "PL" | "ПОЛЬША" | "POLAND" => "PL",
        "AM" => "AM",
        "AZ" => "AZ",
        "KG" => "KG",
        "MD" => "MD",
        "TJ" => "TJ",
        "TM" => "TM",
        "UZ" | "УЗБЕКИСТАН" | "UZBEKISTAN" => "UZ",
        _ => return None,
    })
}

fn words_upper(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_uppercase()).collect()
}

const NEGATIONS: [&str; 7] = ["КРОМЕ", "EXCEPT", "EXCLUDING", "NOT", "БЕЗ", "WITHOUT", "NO"];

/// Activation regions of a listing: from "Activation regions: AM, AZ, ... RU" in the English description when present, else from
/// words of the title ("РФ+СНГ", "RU", "Global", "Турция"). Any negation ("кроме РФ") makes the list unusable (empty): such a
/// listing is never treated as buyable.
pub fn activation_regions(name: &str, description_eng: &str) -> Vec<String> {
    let desc = strip_tags(description_eng);
    let lower = desc.to_lowercase();
    let list_text: String = if let Some(i) = lower.find("activation region") {
        // `i` is an offset into `lower` (to_lowercase may change byte lengths): slice `lower`, not `desc`
        let after = &lower[i..];
        let after = after.split_once(':').map(|x| x.1).unwrap_or("");
        let line = after.split(['\n', '\r']).next().unwrap_or("");
        // stop at the first sentence end
        line.split(". ").next().unwrap_or(line).chars().take(300).collect()
    } else {
        String::new()
    };
    let source = if list_text.is_empty() { name.to_string() } else { list_text };
    let words = words_upper(&source);
    if words.iter().any(|w| NEGATIONS.contains(&w.as_str())) {
        return vec![];
    }
    let mut out: Vec<String> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let alias = if w == "REGION" && words.get(i + 1).map(String::as_str) == Some("FREE") { Some("GLOBAL") } else { token_alias(w) };
        if let Some(a) = alias {
            if !out.iter().any(|x| x == a) {
                out.push(a.to_string());
            }
        }
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => o.push(c),
            _ => {}
        }
    }
    o
}

// ---- plati -----------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlatiItem {
    pub id: u64,
    pub name: String,
    pub name_eng: String,
    pub price_rub_minor: i64,
    pub url: String,
    pub description_eng: String,
    pub seller_name: String,
    pub positive: u32,
    pub negative: u32,
    pub sold: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Classified {
    pub item: PlatiItem,
    pub kind: OfferKind,
    pub regions: Vec<String>,
    pub risky: bool,
}

const DROP_WORDS: [&str; 24] = [
    "аккаунт",
    "account",
    "offline",
    "оффлайн",
    "офлайн",
    "аренд",
    "rent",
    "прокат",
    "пополн",
    "top up",
    "top-up",
    "topup",
    "wallet",
    "кошел",
    "подписк",
    "subscription",
    "gamepass",
    "game pass",
    "xbox live",
    "psn",
    "random",
    "рандом",
    "семейн",
    "family",
];

/// Latin single words match as whole words (plural `s` allowed): "Accounting+" or "Family Feud" are games, not accounts.
/// Everything else (Russian stems, phrases) matches as a substring. Words of the wanted title never count as drop words.
fn has_drop_word(text: &str, wanted: &str) -> bool {
    let own: Vec<String> = words_upper(wanted).iter().map(|w| w.to_lowercase()).collect();
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !own.iter().any(|o| o == w)).map(str::to_string).collect();
    let rest = words.join(" ");
    DROP_WORDS.iter().any(|w| {
        if w.chars().all(|c| c.is_ascii_alphabetic()) {
            words.iter().any(|x| x == w || (x.len() == w.len() + 1 && x.starts_with(w) && x.ends_with('s')))
        } else {
            rest.contains(&w.replace('-', " "))
        }
    })
}

/// Key / gift / nothing (accounts, offline, rent, wallet top-ups and listings that do not say what they sell are dropped).
/// `wanted` is the title being searched: its own words are not drop words.
pub fn classify_plati_item(name: &str, name_eng: &str, wanted: &str) -> Option<OfferKind> {
    let t = format!("{name} {name_eng}").to_lowercase();
    if has_drop_word(&t, wanted) {
        return None;
    }
    if t.contains("подарок") || t.contains("подарка") || t.contains("подарком") || t.contains("gift") {
        Some(OfferKind::Gift)
    } else if t.contains("ключ") || t.contains("key") || t.contains('🔑') {
        Some(OfferKind::Key)
    } else {
        None
    }
}

const NOISE: &[&str] = &[
    "steam",
    "key",
    "keys",
    "ключ",
    "ключи",
    "gift",
    "gifts",
    "подарок",
    "подарком",
    "ru",
    "cis",
    "рф",
    "снг",
    "россия",
    "russia",
    "region",
    "regions",
    "free",
    "global",
    "worldwide",
    "ww",
    "pc",
    "пк",
    "digital",
    "цифровая",
    "version",
    "версия",
    "license",
    "лицензия",
    "activation",
    "активация",
    "instant",
    "auto",
    "autodelivery",
    "автодоставка",
    "автовыдача",
    "delivery",
    "доставка",
    "tr",
    "kz",
    "ua",
    "by",
    "eu",
    "us",
    "turkey",
    "турция",
    "регион",
    "standard",
    "edition",
    "и",
    "and",
    "для",
    "аккаунт",
];

fn title_words(s: &str) -> Vec<String> {
    hex_store::normalize_title(s).split_whitespace().map(str::to_string).collect()
}

/// Same game? Noise words (steam, key, region names...) are removed from the listing title and what remains must equal the
/// wanted title. Sequels, DLC, other editions and other games ("Elden Ring Nightreign") therefore never match.
pub fn title_matches(wanted: &str, listing: &str) -> bool {
    let strip = |w: Vec<String>| -> Vec<String> { w.into_iter().filter(|x| !NOISE.contains(&x.as_str())).collect() };
    let want = strip(title_words(wanted));
    if want.is_empty() {
        return false;
    }
    // text in brackets is seller decoration
    let mut plain = String::new();
    let mut depth = 0;
    for c in listing.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            c if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    strip(title_words(&plain)) == want
}

/// Trust filter: positive share of reviews >= 0.90 and at least 20 sales.
pub fn is_risky(positive: u32, negative: u32, sold: u32) -> bool {
    let total = positive + negative;
    let share = if total == 0 { 0.0 } else { positive as f64 / total as f64 };
    share < 0.90 || sold < 20
}

/// Seller passes the trust rule (same thresholds as [`is_risky`]).
pub fn seller_trusted(s: &crate::types::Seller) -> bool {
    s.good_share >= 0.90 && s.sold >= 20
}

pub fn good_share(positive: u32, negative: u32) -> f64 {
    let total = positive + negative;
    if total == 0 {
        0.0
    } else {
        positive as f64 / total as f64
    }
}

/// Keep listings of the wanted game that sell a key/gift. Returns `(kept, hidden)`: with `hide_risky` the untrusted ones are
/// counted in `hidden` instead of kept. Sorted by price.
pub fn filter_plati(items: Vec<PlatiItem>, wanted_title: &str, hide_risky: bool) -> (Vec<Classified>, u32) {
    let mut kept = Vec::new();
    let mut hidden = 0;
    for item in items {
        if !title_matches(wanted_title, &item.name) && !title_matches(wanted_title, &item.name_eng) {
            continue;
        }
        let Some(kind) = classify_plati_item(&item.name, &item.name_eng, wanted_title) else { continue };
        let risky = is_risky(item.positive, item.negative, item.sold);
        if risky && hide_risky {
            hidden += 1;
            continue;
        }
        let regions = activation_regions(&item.name, &item.description_eng);
        kept.push(Classified { item, kind, regions, risky });
    }
    kept.sort_by_key(|c| c.item.price_rub_minor);
    (kept, hidden)
}

// ---- prices ----------------------------------------------------------------------------------------------------------

pub fn make_price(money: Money, initial: Option<Money>, discount: u32, rates: Option<&Rates>, fetched_at: i64, stale: bool) -> Price {
    let rub = match rates {
        Some(r) => to_rub(&money, r),
        None => (money.currency == "RUB").then_some(money.minor),
    };
    let approx = money.currency != "RUB";
    Price { money, rub, approx, fetched_at, stale, initial: initial.filter(|_| discount > 0), discount_percent: discount }
}

/// Cheapest offer among those purchasable with an account of the user's region.
pub fn best_offer(offers: &[Offer]) -> Option<&Offer> {
    offers
        .iter()
        .filter(|o| o.buyable && o.price.rub.is_some())
        .min_by_key(|o| (o.price.rub.unwrap_or(i64::MAX), matches!(o.kind, OfferKind::Official) as u8 ^ 1))
}

const DAY: i64 = 86400;

/// Lowest price of the last 365 days.
pub fn low_of(points: &[Point], now: i64) -> Option<i64> {
    points.iter().filter(|p| now - p.at <= 365 * DAY).map(|p| p.minor).min()
}

/// `goodPrice` at or near (<= low * 1.05) the local yearly low, `atLow` at/below it; needs >= 2 points over >= 14 days.
pub fn verdict(current: i64, points: &[Point], now: i64) -> Verdict {
    let recent: Vec<&Point> = points.iter().filter(|p| now - p.at <= 365 * DAY).collect();
    if recent.len() < 2 {
        return Verdict::Unknown;
    }
    let span = recent.iter().map(|p| p.at).max().unwrap_or(0) - recent.iter().map(|p| p.at).min().unwrap_or(0);
    // the history is only as old as the wishlist entry: the span also counts up to "now"
    let span = span.max(now - recent.iter().map(|p| p.at).min().unwrap_or(now));
    if span < 14 * DAY {
        return Verdict::Unknown;
    }
    let low = recent.iter().map(|p| p.minor).min().unwrap_or(current);
    if current <= low {
        Verdict::AtLow
    } else if (current as f64) <= low as f64 * 1.05 {
        Verdict::GoodPrice
    } else {
        Verdict::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Provider;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn regions_from_description_and_title() {
        assert_eq!(activation_regions("x", "<b>Activation regions: AM, AZ, BY, KZ, RU</b>"), s(&["AM", "AZ", "BY", "KZ", "RU"]));
        assert_eq!(activation_regions("Elden Ring РФ+СНГ ключ", ""), s(&["RU", "CIS"]));
        assert_eq!(activation_regions("Elden Ring Global", ""), s(&["GLOBAL"]));
        assert_eq!(activation_regions("Elden Ring Region Free", ""), s(&["GLOBAL"]));
        assert_eq!(activation_regions("Elden Ring ключ Турция", ""), s(&["TR"]));
        assert_eq!(activation_regions("Elden Ring ключ", ""), Vec::<String>::new());
        assert!(activation_regions("Elden Ring Global кроме РФ", "").is_empty(), "negation = unusable");
        assert!(activation_regions("x", "Activation regions: Worldwide except RU").is_empty());
    }

    #[test]
    fn lowercase_changes_byte_length() {
        assert_eq!(activation_regions("x", "İİİ Activation regions: RU"), s(&["RU"]));
        assert_eq!(activation_regions("x", "\u{212A}\u{212A} activation region: RU, KZ"), s(&["RU", "KZ"]));
    }

    #[test]
    fn region_coverage() {
        assert!(regions_cover(&s(&["RU"]), "RU"));
        assert!(regions_cover(&s(&["CIS"]), "ru"));
        assert!(regions_cover(&s(&["CIS"]), "KZ"));
        assert!(!regions_cover(&s(&["CIS"]), "TR"));
        assert!(regions_cover(&s(&["GLOBAL"]), "TR"));
        assert!(!regions_cover(&s(&["TR"]), "RU"));
        assert!(!regions_cover(&[], "RU"));
    }

    #[test]
    fn classification() {
        assert_eq!(classify_plati_item("Elden Ring (Steam key)", "", "Elden Ring"), Some(OfferKind::Key));
        assert_eq!(classify_plati_item("Elden Ring ключ Steam", "", "Elden Ring"), Some(OfferKind::Key));
        assert_eq!(classify_plati_item("ELDEN RING подарок Steam Gift", "", "Elden Ring"), Some(OfferKind::Gift));
        assert_eq!(classify_plati_item("Elden Ring аккаунт Steam", "", "Elden Ring"), None);
        assert_eq!(classify_plati_item("Elden Ring key offline", "", "Elden Ring"), None);
        assert_eq!(classify_plati_item("Elden Ring аренда ключ", "", "Elden Ring"), None);
        assert_eq!(classify_plati_item("Пополнение кошелька Steam", "", "Elden Ring"), None);
        assert_eq!(classify_plati_item("Elden Ring Steam", "", "Elden Ring"), None);
        // game titles containing drop words
        assert_eq!(classify_plati_item("Family Feud Steam key", "", "Family Feud"), Some(OfferKind::Key));
        assert_eq!(classify_plati_item("Accounting+ Steam key", "", "Accounting+"), Some(OfferKind::Key));
        assert_eq!(classify_plati_item("Accounting+ Steam key", "", "Other"), Some(OfferKind::Key), "whole words only");
        assert_eq!(classify_plati_item("Family Feud account", "", "Family Feud"), None);
        assert_eq!(classify_plati_item("Steam wallet top-up", "", "Elden Ring"), None);
        assert_eq!(classify_plati_item("Elden Ring top up key", "", "Elden Ring"), None);
    }

    #[test]
    fn title_matching_is_strict() {
        assert!(title_matches("ELDEN RING", "Elden Ring (Steam key) RU+CIS"));
        assert!(title_matches("Elden Ring", "ключ Steam ELDEN RING РФ"));
        assert!(!title_matches("Elden Ring", "Elden Ring Nightreign key"));
        assert!(!title_matches("Elden Ring", "Elden Ring 2 key"));
        assert!(!title_matches("Elden Ring", "Elden Ring Shadow of the Erdtree DLC key"));
        assert!(!title_matches("Portal", "Portal 2 key"));
        assert!(!title_matches("The Witcher 3: Wild Hunt", "Witcher 3 Wild Hunt GOTY key Steam"));
        assert!(!title_matches("", "anything"));
    }

    #[test]
    fn trust_rule() {
        assert!(!is_risky(228, 2, 1153));
        assert!(is_risky(50, 30, 400));
        assert!(is_risky(2, 0, 3));
        assert!(is_risky(0, 0, 100));
        assert!(is_risky(19, 1, 19), "needs 20 sales");
        assert!(!is_risky(18, 2, 20), "exactly 90% passes");
    }

    fn item(id: u64, name: &str, price: i64, pos: u32, neg: u32, sold: u32) -> PlatiItem {
        PlatiItem {
            id,
            name: name.into(),
            name_eng: name.into(),
            price_rub_minor: price,
            url: String::new(),
            description_eng: String::new(),
            seller_name: "s".into(),
            positive: pos,
            negative: neg,
            sold,
        }
    }

    #[test]
    fn filter_keeps_sorted_and_counts_hidden() {
        let items = vec![
            item(1, "Elden Ring key RU", 300000, 100, 1, 500),
            item(2, "Elden Ring key RU", 250000, 10, 10, 500), // risky
            item(3, "Elden Ring account", 100, 100, 0, 500),   // dropped
            item(4, "Elden Ring gift RU", 280000, 100, 1, 500),
            item(5, "Other Game key", 1, 100, 0, 500),
        ];
        let (kept, hidden) = filter_plati(items.clone(), "Elden Ring", true);
        assert_eq!(kept.iter().map(|c| c.item.id).collect::<Vec<_>>(), vec![4, 1]);
        assert_eq!(hidden, 1);
        let (kept, hidden) = filter_plati(items, "Elden Ring", false);
        assert_eq!(kept.len(), 3);
        assert_eq!(hidden, 0);
        assert!(kept.iter().any(|c| c.risky));
    }

    fn offer(rub: i64, buyable: bool, kind: OfferKind) -> Offer {
        Offer {
            provider: Provider::Plati,
            kind,
            title: "x".into(),
            url: "u".into(),
            price: make_price(Money::rub(rub), None, 0, None, 0, false),
            buyable,
            regions: vec![],
            seller: None,
        }
    }

    #[test]
    fn best_only_buyable() {
        let v = vec![offer(100, false, OfferKind::Key), offer(300, true, OfferKind::Key), offer(200, true, OfferKind::Gift)];
        assert_eq!(best_offer(&v).unwrap().price.rub, Some(200));
        assert!(best_offer(&[offer(1, false, OfferKind::Official)]).is_none());
        assert!(best_offer(&[]).is_none());
        // equal price: the official one wins
        let v = vec![offer(200, true, OfferKind::Key), offer(200, true, OfferKind::Official)];
        assert_eq!(best_offer(&v).unwrap().kind, OfferKind::Official);
    }

    fn pts(v: &[(i64, i64)]) -> Vec<Point> {
        v.iter().map(|&(d, m)| Point { at: d * DAY, minor: m }).collect()
    }

    #[test]
    fn verdicts() {
        let now = 100 * DAY;
        assert_eq!(verdict(100, &pts(&[(90, 100)]), now), Verdict::Unknown, "one point");
        assert_eq!(verdict(100, &pts(&[(95, 100), (99, 120)]), now), Verdict::Unknown, "history too short");
        let h = pts(&[(10, 400), (40, 300), (70, 500)]);
        assert_eq!(verdict(300, &h, now), Verdict::AtLow);
        assert_eq!(verdict(310, &h, now), Verdict::GoodPrice);
        assert_eq!(verdict(400, &h, now), Verdict::Normal);
        assert_eq!(low_of(&h, now), Some(300));
        assert_eq!(low_of(&pts(&[(1, 5)]), 500 * DAY), None, "older than a year");
    }

    #[test]
    fn price_building() {
        let p = make_price(Money::new(1000, "USD"), Some(Money::new(2000, "USD")), 50, None, 1, false);
        assert!(p.approx && p.rub.is_none() && p.initial.is_some());
        let p = make_price(Money::rub(500), Some(Money::rub(500)), 0, None, 1, true);
        assert!(!p.approx && p.rub == Some(500) && p.initial.is_none() && p.stale);
    }

    #[test]
    fn region_maps() {
        assert_eq!(steam_cc("EU"), "de");
        assert_eq!(steam_cc("RU"), "ru");
        assert_eq!(country("eu"), "DE");
        assert_eq!(expected_currency("tr"), Some("USD"));
        assert_eq!(expected_currency("ar"), Some("USD"));
        assert_eq!(expected_currency("BY"), Some("USD"));
        assert_eq!(expected_currency("JP"), Some("JPY"));
        assert_eq!(expected_currency("se"), Some("EUR"));
        assert_eq!(expected_currency("XX"), None);
        let mut seen = std::collections::HashSet::new();
        assert!(STEAM_REGIONS.iter().all(|(c, cur)| seen.insert(*c) && c.len() == 2 && cur.len() == 3), "one row per country");
        assert_eq!(normalize_region(" ru "), Some("RU".into()));
        assert_eq!(normalize_region("RUS"), None);
        assert_eq!(normalize_region("1a"), None);
    }
}
