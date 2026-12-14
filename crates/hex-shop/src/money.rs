//! Money in integer minor units, CBR rates, formatting.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    pub minor: i64,
    pub currency: String,
}

impl Money {
    pub fn new(minor: i64, currency: &str) -> Money {
        Money { minor, currency: currency.to_ascii_uppercase() }
    }
    pub fn rub(minor: i64) -> Money {
        Money { minor, currency: "RUB".into() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rates {
    /// CBR date, dd.mm.yyyy.
    pub date: String,
    pub fetched_at: i64,
    /// RUB per 1 unit of the currency.
    pub per_rub: BTreeMap<String, f64>,
}

/// RUB minor units for a price; `None` when the currency has no CBR rate.
pub fn to_rub(m: &Money, rates: &Rates) -> Option<i64> {
    if m.currency == "RUB" {
        return Some(m.minor);
    }
    let r = rates.per_rub.get(&m.currency)?;
    Some((m.minor as f64 * r).round() as i64)
}

/// `<ValCurs Date="..">` + `<Valute>` blocks. The file is windows-1251: only ASCII tags and digits matter, names are skipped.
pub fn parse_cbr(bytes: &[u8], now: i64) -> Option<Rates> {
    let text: String = bytes.iter().map(|&b| b as char).collect(); // latin-1 view: ASCII intact
    let date = attr(&text, "Date")?;
    let mut per = BTreeMap::new();
    for block in text.split("<Valute").skip(1) {
        let block = block.split("</Valute>").next().unwrap_or("");
        let (Some(code), Some(nom), Some(val)) = (tag(block, "CharCode"), tag(block, "Nominal"), tag(block, "Value")) else { continue };
        let nom: f64 = nom.trim().replace(',', ".").parse().unwrap_or(0.0);
        let val: f64 = val.trim().replace(',', ".").parse().unwrap_or(0.0);
        if nom > 0.0 && val > 0.0 && code.len() == 3 {
            per.insert(code.trim().to_string(), val / nom);
        }
    }
    if per.is_empty() {
        return None;
    }
    Some(Rates { date, fetched_at: now, per_rub: per })
}

fn tag<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let i = s.find(&open)? + open.len();
    let j = s[i..].find("</")? + i;
    Some(&s[i..j])
}

fn attr(s: &str, name: &str) -> Option<String> {
    let head = &s[s.find("<ValCurs")?..];
    let k = format!("{name}=\"");
    let i = head.find(&k)? + k.len();
    let j = head[i..].find('"')? + i;
    Some(head[i..j].to_string())
}

/// "3 599 ₽" (NBSP thousands); kopecks only when present: "3 599,50 ₽".
pub fn fmt_rub(minor: i64) -> String {
    let neg = minor < 0;
    let m = minor.abs();
    let (r, k) = (m / 100, m % 100);
    let digits = r.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    if k != 0 {
        let _ = write!(out, ",{k:02}");
    }
    format!("{}{}\u{a0}₽", if neg { "-" } else { "" }, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cbr_cp1251_and_nominal() {
        let b = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cbr_xml_daily.xml")).unwrap();
        assert!(b.iter().any(|&x| x >= 0x80), "fixture really is cp1251");
        let r = parse_cbr(&b, 5).unwrap();
        assert_eq!(r.date, "12.12.2026");
        assert!((r.per_rub["USD"] - 82.7937).abs() < 1e-9);
        assert!((r.per_rub["CNY"] - 11.45).abs() < 1e-9, "nominal 10 divided");
        assert!((r.per_rub["KZT"] - 0.163).abs() < 1e-9);
        assert_eq!(r.fetched_at, 5);
    }

    #[test]
    fn conversion() {
        let r = parse_cbr(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cbr_xml_daily.xml")).unwrap(), 0).unwrap();
        assert_eq!(to_rub(&Money::new(1000, "usd"), &r), Some(82794)); // 10.00 USD
        assert_eq!(to_rub(&Money::rub(5), &r), Some(5));
        assert_eq!(to_rub(&Money::new(1, "XXX"), &r), None);
        assert!(parse_cbr(b"garbage", 0).is_none());
    }

    #[test]
    fn formats() {
        assert_eq!(fmt_rub(359900), "3\u{a0}599\u{a0}₽");
        assert_eq!(fmt_rub(100), "1\u{a0}₽");
        assert_eq!(fmt_rub(123450), "1\u{a0}234,50\u{a0}₽");
        assert_eq!(fmt_rub(0), "0\u{a0}₽");
        assert_eq!(fmt_rub(100000000), "1\u{a0}000\u{a0}000\u{a0}₽");
    }
}
