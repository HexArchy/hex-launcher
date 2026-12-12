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
