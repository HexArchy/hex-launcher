//! Themes: CSS custom properties only. An addon names a few of Hex's colour variables and gives each a colour; nothing else gets through
//! (no selectors, no `url()`, no other properties), so a theme can recolour the launcher but never inject content or load anything.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `#rgb` or `#rrggbb`.
    Hex,
    /// Space separated `R G B` channels, 0-255 (used as `rgb(var(--x) / .9)` in the CSS).
    Channels,
}

/// The variables a theme may set (see `ui/css/theme.css`).
pub const ALLOWED: [(&str, Kind); 7] = [
    ("--bg-base", Kind::Hex),
    ("--bg-layer", Kind::Hex),
    ("--bg-plain", Kind::Hex),
    ("--bg-settings", Kind::Hex),
    ("--accent", Kind::Channels),
    ("--accent-ink", Kind::Channels),
    ("--tint", Kind::Channels),
];

fn valid_value(kind: Kind, v: &str) -> bool {
    match kind {
        Kind::Hex => {
            let d = v.strip_prefix('#').unwrap_or("");
            (d.len() == 3 || d.len() == 6) && d.bytes().all(|b| b.is_ascii_hexdigit())
        }
        Kind::Channels => {
            let parts: Vec<&str> = v.split(' ').collect();
            parts.len() == 3
                && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255))
        }
    }
}

/// How well white text can be read on a colour of a theme, as WCAG counts it (1 to 21). `None` for something that is not a colour.
pub fn contrast_with_white(v: &str) -> Option<f64> {
    let rgb: Vec<f64> = match v.strip_prefix('#') {
        Some(d) if d.len() == 3 => d.chars().filter_map(|c| c.to_digit(16)).map(|x| f64::from(x * 17)).collect(),
        Some(d) if d.len() == 6 && d.is_ascii() => (0..3).filter_map(|i| u8::from_str_radix(&d[i * 2..i * 2 + 2], 16).ok()).map(f64::from).collect(),
        Some(_) => return None,
        None => v.split(' ').filter_map(|p| p.parse().ok()).collect(),
    };
    let line = |c: f64| if c / 255.0 <= 0.04045 { c / 255.0 / 12.92 } else { ((c / 255.0 + 0.055) / 1.055).powf(2.4) };
    let [r, g, b] = rgb.as_slice() else { return None };
    Some(1.05 / (0.2126 * line(*r) + 0.7152 * line(*g) + 0.0722 * line(*b) + 0.05))
}

/// Checks the variables of one theme.
pub fn validate_vars(vars: &BTreeMap<String, String>) -> Result<(), String> {
    if vars.is_empty() {
        return Err("a theme needs at least one variable".into());
    }
    for (k, v) in vars {
        let Some((_, kind)) = ALLOWED.iter().find(|(n, _)| n == k) else {
            return Err(format!("{k} is not a themeable variable"));
        };
        if !valid_value(*kind, v) {
            return Err(format!("{k}: {}", if *kind == Kind::Hex { "a colour like #1a2b3c" } else { "three channels like 120 130 140" }));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn accepts_colours_and_channels() {
        assert!(validate_vars(&m(&[("--bg-base", "#102030"), ("--accent", "255 200 0"), ("--bg-layer", "#fff")])).is_ok());
    }

    #[test]
    fn white_text_on_a_colour() {
        assert!(contrast_with_white("#000").unwrap() > 20.9 && contrast_with_white("255 255 255").unwrap() < 1.01);
        assert!(contrast_with_white("#1c1b19").unwrap() > 15.0 && contrast_with_white("#f4f1ea").unwrap() < 1.2);
        assert!(contrast_with_white("red").is_none());
    }

    #[test]
    fn rejects_everything_else() {
        assert!(validate_vars(&m(&[])).is_err());
        assert!(validate_vars(&m(&[("--bg-base", "red")])).is_err());
        assert!(validate_vars(&m(&[("--bg-base", "#12")])).is_err());
        assert!(validate_vars(&m(&[("--bg-base", "#102030; background: url(http://x)")])).is_err());
        assert!(validate_vars(&m(&[("--bg-base", "url(http://evil/x.png)")])).is_err());
        assert!(validate_vars(&m(&[("--accent", "300 0 0")])).is_err());
        assert!(validate_vars(&m(&[("--accent", "1 2")])).is_err());
        assert!(validate_vars(&m(&[("--accent", "#fff")])).is_err());
        assert!(validate_vars(&m(&[("--u", "1px")])).is_err());
        assert!(validate_vars(&m(&[("background", "#fff")])).is_err());
        assert!(validate_vars(&m(&[("--bg-base}body{display:none", "#fff")])).is_err());
    }
}
