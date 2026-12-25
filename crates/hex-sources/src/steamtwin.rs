//! Battle.net games that Steam sells as well, by product: for them Steam's page, reviews, requirements and the wiki page of the number are
//! the game's own. Only products looked up at Steam by hand are here; a title is never searched for.

use crate::battlenet::product_of;

/// `(product, app number)`, each one asked for at Steam on 25 December 2026.
const STEAM: [(&str, u32); 13] = [
    ("fen", 2_344_520),
    ("prometheus", 2_357_570),
    ("osi", 2_536_520),
    ("auks", 1_938_090),
    ("odin", 2_000_950),
    ("zeus", 1_985_810),
    ("fore", 1_985_820),
    ("wlby", 1_378_990),
    ("aris", 3_017_860),
    ("scorpio", 1_172_620),
    ("arkansas", 1_449_110),
    ("libra", 2_545_710),
    ("aqua", 2_457_220),
];

/// The Steam app of a Battle.net product (`fen`, `fen_enus`). A test version (`prometheus_ptr`) is a product of its own and has none.
pub fn steam_appid(uid: &str) -> Option<u32> {
    let p = product_of(uid);
    STEAM.iter().find(|(u, _)| u.eq_ignore_ascii_case(p)).map(|(_, a)| *a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn products_and_nothing_else() {
        for (uid, _) in STEAM {
            assert!(crate::battlenet::launch_code(uid).is_some(), "{uid} is no product of Battle.net");
        }
        assert_eq!((steam_appid("fen"), steam_appid("Fen_enUS"), steam_appid("scorpio")), (Some(2_344_520), Some(2_344_520), Some(1_172_620)));
        for none in ["prometheus_ptr", "wow", "fenris", "", "_enus"] {
            assert_eq!(steam_appid(none), None, "{none}");
        }
    }
}
