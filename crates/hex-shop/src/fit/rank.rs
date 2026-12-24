//! Comparing two parts whose strength is only roughly known.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Other,
}

/// A class between `lo` and `hi`: equal for a part known by its exact name, wide for "a quad core".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    pub maker: Maker,
    pub lo: u16,
    pub hi: u16,
}

/// No upper end: "a Core i5", without a year to tell which ones existed. On the side of this computer: newer than the tables, so it
/// is at least `lo` and never too weak.
pub const OPEN: u16 = u16::MAX;

/// Below this distance two parts of different makers are "about the same", and that is not a no.
const CLOSE: u16 = 5;
const CLOSE_SAME: u16 = 2;

/// Does `own` reach what is asked for? `None`: too close, too vague or unknown. The alternatives of a text ("GTX 1060 or RX 580") are
/// one level seen by several makers, so the own maker's one counts, else the strongest for a yes and the weakest for a no.
pub fn meets(own: Rank, need: &[Rank]) -> Option<bool> {
    let same = || need.iter().filter(|n| n.maker == own.maker);
    let weakest = need.iter().map(|n| n.lo).min()?;
    let yes = match same().map(|n| n.hi).min() {
        Some(hi) => own.lo >= hi,
        None => need.iter().all(|n| own.lo >= n.hi),
    };
    if yes {
        return Some(true);
    }
    let close = if same().next().is_some() && need.iter().all(|n| n.maker == own.maker) { CLOSE_SAME } else { CLOSE };
    (own.hi.saturating_add(close) < weakest).then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Maker::*;

    fn r(maker: Maker, lo: u16, hi: u16) -> Rank {
        Rank { maker, lo, hi }
    }

    #[test]
    fn yes_no_and_not_sure() {
        let need = [r(Nvidia, 40, 40), r(Amd, 52, 52)];
        assert_eq!(meets(r(Nvidia, 41, 41), &need), Some(true));
        assert_eq!(meets(r(Amd, 45, 45), &need), None, "over one alternative, under its own maker's");
        assert_eq!(meets(r(Intel, 45, 45), &need), None);
        assert_eq!(meets(r(Intel, 60, 60), &need), Some(true));
        assert_eq!(meets(r(Amd, 37, 37), &need), None, "about the same");
        assert_eq!(meets(r(Amd, 24, 24), &need), Some(false));
        assert_eq!(meets(r(Amd, 24, 24), &[]), None);
        assert_eq!(meets(r(Intel, 90, 90), &[r(Intel, 16, OPEN)]), None, "no year, no upper end");
        assert_eq!(meets(r(Intel, 9, 9), &[r(Intel, 16, OPEN)]), Some(false));
    }
}
