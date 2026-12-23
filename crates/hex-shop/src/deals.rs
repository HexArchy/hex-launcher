//! Which discounts are worth showing, and in what order. Pure logic: no network, no disk.

use crate::providers::catalog::{RawGame, GENERIC_TAGS, HIDDEN_DESCRIPTORS, HIDDEN_TAGS};
use crate::types::DealReason;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Fewer reviews than this is a game nobody vouches for yet.
const MIN_REVIEWS: u64 = 100;
const MIN_SCORE: u32 = 65;
pub const MAX_DEALS: usize = 40;

/// Tags of the games the user plays and wants, by weight. Computed and kept on this PC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Taste {
    pub tags: BTreeMap<u32, f64>,
}

impl Taste {
    /// `games`: the most played first.
    pub fn of(games: &[RawGame]) -> Taste {
        let mut tags: BTreeMap<u32, f64> = BTreeMap::new();
        for (i, g) in games.iter().enumerate() {
            for (tag, w) in telling_tags(g) {
                *tags.entry(tag).or_default() += w / (1.0 + i as f64 * 0.1);
            }
        }
        Taste { tags }
    }

    /// 0..1: how much a game's tags are those the user plays most.
    pub fn affinity(&self, g: &RawGame) -> f64 {
        let mut top: Vec<f64> = self.tags.values().copied().collect();
        top.sort_by(|a, b| b.total_cmp(a));
        let best: f64 = top.iter().take(6).sum();
        if best <= 0.0 {
            return 0.0;
        }
        let sum: f64 = telling_tags(g).map(|(t, w)| w * self.tags.get(&t).copied().unwrap_or(0.0)).sum();
        (sum / best).clamp(0.0, 1.0)
    }
}

/// The service lists tags by votes, so the first ones describe the game best.
fn telling_tags(g: &RawGame) -> impl Iterator<Item = (u32, f64)> + '_ {
    g.tags.iter().filter(|t| !GENERIC_TAGS.contains(t)).take(10).enumerate().map(|(i, t)| (*t, 1.0 / (1.0 + i as f64 * 0.15)))
}

/// Never suggested: adult content, add-ons, and games with few or poor reviews.
pub fn is_filler(g: &RawGame) -> bool {
    g.parent_appid.is_some()
        || g.descriptors.iter().any(|d| HIDDEN_DESCRIPTORS.contains(d))
        || g.tags.iter().any(|t| HIDDEN_TAGS.contains(t))
        || g.score.is_some_and(|s| s < MIN_SCORE || g.score_count < MIN_REVIEWS)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Signals {
    pub wish: bool,
    pub target_hit: bool,
    pub at_low: bool,
    pub real_discount: u32,
    pub affinity: f64,
    pub score: Option<u32>,
    pub reviews: u64,
}

pub fn rank(s: &Signals) -> f64 {
    let on = |b: bool, w: f64| if b { w } else { 0.0 };
    // few reviews pull the score towards an average game
    let n = s.reviews as f64;
    let score = s.score.map_or(70.0, |p| (p as f64 * n + 70.0 * 200.0) / (n + 200.0));
    on(s.target_hit, 60.0)
        + on(s.wish, 60.0)
        + on(s.at_low, 12.0)
        + (score - 70.0)
        + (n + 1.0).log10() * 3.0
        + s.affinity * 35.0
        + s.real_discount.min(75) as f64 * 0.25
}

/// The one reason shown on the tile.
pub fn reason(s: &Signals) -> Option<DealReason> {
    if s.target_hit {
        Some(DealReason::Target)
    } else if s.wish {
        Some(DealReason::Wishlist)
    } else if s.at_low {
        Some(DealReason::Low)
    } else if s.affinity >= 0.5 {
        Some(DealReason::Taste)
    } else if s.score.is_some_and(|p| p >= 90) && s.reviews >= 500 {
        Some(DealReason::Rating)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(tags: &[u32], score: u32, n: u64) -> RawGame {
        RawGame { tags: tags.to_vec(), score: Some(score), score_count: n, ..Default::default() }
    }

    #[test]
    fn filler_is_dropped() {
        assert!(is_filler(&game(&[], 95, 12)));
        assert!(is_filler(&game(&[], 40, 9000)));
        assert!(is_filler(&RawGame { parent_appid: Some(1), ..game(&[], 95, 9000) }));
        assert!(!is_filler(&game(&[], 88, 9000)));
        assert!(!is_filler(&RawGame::default()), "nothing known yet: a curated item stays");
    }

    #[test]
    fn quality_and_taste_beat_a_raw_discount() {
        let taste = Taste::of(&[game(&[1695, 1662], 90, 1000), game(&[1695], 90, 1000)]);
        let (close, far) = (taste.affinity(&game(&[1695, 1662], 0, 0)), taste.affinity(&game(&[701], 0, 0)));
        assert!(close > 0.5 && far == 0.0, "{close} {far}");
        let good = Signals { real_discount: 40, affinity: close, score: Some(94), reviews: 20000, ..Default::default() };
        let cheap = Signals { real_discount: 95, score: Some(70), reviews: 150, ..Default::default() };
        let wish = Signals { wish: true, real_discount: 20, score: Some(85), reviews: 5000, ..Default::default() };
        assert!(rank(&wish) > rank(&good) && rank(&good) > rank(&cheap));
        assert_eq!(reason(&good), Some(DealReason::Taste));
        assert_eq!(reason(&cheap), None);
    }
}
