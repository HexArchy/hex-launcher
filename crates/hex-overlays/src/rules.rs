//! When Steam's overlay has to stay on. Payments in a game are confirmed in it, invitations come through it, and Steam's own layouts for a
//! controller lean on it. What is not known counts as a reason to leave it.

use serde_json::Value;

/// `Some(false)`: it is known that this is not so.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reasons {
    /// Things are sold inside the game.
    pub shop: Option<bool>,
    /// It is played with others, on whatever way: they are invited through the overlay.
    pub others: Option<bool>,
    /// Steam Input is on for it.
    pub steam_input: Option<bool>,
    /// A protection against cheating, or a launcher or an account of its own.
    pub guard: Option<bool>,
    /// Another store's copy: that store's overlay is not Steam's to switch.
    pub foreign: Option<bool>,
}

impl Reasons {
    pub fn may_go(&self) -> bool {
        [self.shop, self.others, self.steam_input, self.guard, self.foreign].iter().all(|r| *r == Some(false))
    }
}

/// Steam's marks: things sold inside.
const SHOP: u64 = 35;
const ALONE: u64 = 2;
/// Several players, together, MMO, across systems, against and with each other online, at one screen or in the home network, and
/// "Remote Play Together", which is an invitation.
const OTHERS: [u64; 13] = [1, 9, 20, 24, 27, 36, 37, 38, 39, 44, 47, 48, 49];
/// Valve's own protection.
const VAC: u64 = 8;
/// In a headset Steam's overlay is the only menu there is.
const HEADSET: [u64; 4] = [31, 52, 53, 54];

/// What the page of the game in Steam's store says: things sold, others, and a guard or an account of its own. `data` is that of an
/// `appdetails` answer. A page without marks says nothing.
pub fn from_page(data: &Value) -> Reasons {
    let ids: Vec<u64> = data.get("categories").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("id")?.as_u64()).collect();
    let has = |of: &[u64]| ids.iter().any(|i| of.contains(i));
    if ids.is_empty() || has(&HEADSET) {
        return Reasons::default();
    }
    let paid = data.get("is_free").and_then(Value::as_bool) == Some(false);
    let says = |key: &str| data.get(key).and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty());
    Reasons {
        // a free game that sells nothing is rare enough to be doubted
        shop: if has(&[SHOP]) { Some(true) } else { paid.then_some(false) },
        others: if has(&OTHERS) { Some(true) } else { has(&[ALONE]).then_some(false) },
        guard: Some(has(&[VAC]) || says("ext_user_account_notice") || says("drm_notice")),
        ..Reasons::default()
    }
}

/// Two answers to one question: a yes wins, and one that does not know spoils a no.
pub fn both(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CLEAR: Reasons = Reasons { shop: Some(false), others: Some(false), steam_input: Some(false), guard: Some(false), foreign: Some(false) };

    #[test]
    fn one_yes_or_one_unknown_keeps_it_on() {
        assert!(CLEAR.may_go());
        assert!(!Reasons::default().may_go());
        for v in [None, Some(true)] {
            let each = [
                Reasons { shop: v, ..CLEAR },
                Reasons { others: v, ..CLEAR },
                Reasons { steam_input: v, ..CLEAR },
                Reasons { guard: v, ..CLEAR },
                Reasons { foreign: v, ..CLEAR },
            ];
            assert!(each.iter().all(|r| !r.may_go()), "{v:?}");
        }
    }

    fn page(ids: &[u64], more: Value) -> Reasons {
        let mut v = json!({ "is_free": false, "categories": ids.iter().map(|i| json!({ "id": i })).collect::<Vec<_>>() });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        from_page(&v)
    }

    #[test]
    fn what_the_page_says() {
        let r = |ids: &[u64]| page(ids, json!({}));
        let (yes, no) = (Some(true), Some(false));
        let one = r(&[2, 22, 28]);
        assert_eq!((one.shop, one.others, one.guard, one.steam_input, one.foreign), (no, no, no, None, None), "the page knows nothing of the rest");
        assert_eq!((r(&[2, 35]).shop, r(&[2, 44]).others, r(&[2, 24]).others, r(&[2, 8]).guard), (yes, yes, yes, yes));
        assert_eq!(r(&[22]).others, None, "it does not even say that it is played alone");
        assert_eq!((r(&[]), r(&[2, 54])), (Reasons::default(), Reasons::default()));
        assert_eq!(page(&[2], json!({ "is_free": true })).shop, None);
        assert_eq!(page(&[2], json!({ "is_free": null })).shop, None);
        assert_eq!(page(&[2], json!({ "ext_user_account_notice": "An account of the publisher" })).guard, yes);
        for junk in [json!(null), json!([]), json!({ "categories": "2" }), json!({ "categories": [{ "id": "2" }] })] {
            assert_eq!(from_page(&junk), Reasons::default(), "{junk}");
        }
    }

    #[test]
    fn two_answers() {
        let (y, n) = (Some(true), Some(false));
        assert_eq!([both(y, None), both(None, y), both(n, n), both(n, None), both(None, None)], [y, y, n, None, None]);
    }
}
