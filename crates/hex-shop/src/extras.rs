//! Store extras: target price, recently viewed, wishlist import by profile link, sale calendar, GOG / Epic catalogue rows.

use crate::cache::{hash_key, Cached, TTL_META};
use crate::money::Money;
use crate::net::enc;
use crate::offers::{expected_currency, make_price};
use crate::providers::{epic, gog};
use crate::service::{empty_item, ShopService};
use crate::types::*;

/// Who a pasted profile link / text points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileRef {
    Id64(String),
    Vanity(String),
}

/// Accepts a 17-digit SteamID64, `steamcommunity.com/profiles/<id64>`, `steamcommunity.com/id/<name>` (with or without scheme, query,
/// trailing slash) or a bare custom URL name.
pub fn parse_profile(input: &str) -> Option<ProfileRef> {
    let s = input.trim();
    if s.is_empty() || s.len() > 200 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let is_id64 = |x: &str| x.len() == 17 && x.starts_with("7656") && x.bytes().all(|b| b.is_ascii_digit());
    let vanity_ok = |x: &str| (2..=32).contains(&x.len()) && x.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    let bare = s.trim_start_matches("https://").trim_start_matches("http://");
    if let Some(rest) = bare.strip_prefix("www.").unwrap_or(bare).strip_prefix("steamcommunity.com/") {
        let path = rest.split(['?', '#']).next().unwrap_or("");
        let mut it = path.split('/').filter(|p| !p.is_empty());
        return match (it.next(), it.next()) {
            (Some("profiles"), Some(id)) if is_id64(id) => Some(ProfileRef::Id64(id.into())),
            (Some("id"), Some(v)) if vanity_ok(v) => Some(ProfileRef::Vanity(v.into())),
            _ => None,
        };
    }
    if is_id64(s) {
        return Some(ProfileRef::Id64(s.into()));
    }
    (!s.contains('/') && !s.contains('.') && vanity_ok(s)).then(|| ProfileRef::Vanity(s.into()))
}

/// `<steamID64>7656...</steamID64>` out of the public profile XML.
pub fn parse_profile_xml(body: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(body);
    let a = s.find("<steamID64>")? + "<steamID64>".len();
    let id = s[a..].split('<').next()?.trim();
    (id.len() == 17 && id.bytes().all(|b| b.is_ascii_digit())).then(|| id.to_string())
}

// ---- sale calendar -----------------------------------------------------------------------------------------------------
// Static list, easy to update: (id, store, first day, last day, YYYY-MM-DD, UTC). The UI names an event through `sale.<id>` in i18n.
// Dates are the stores' announced / usual windows; they are marked `approx` and may shift.
const SALES: &[(&str, &str, &str, &str)] = &[
    ("steamWinter", "steam", "2026-12-17", "2027-01-05"),
    ("epicHoliday", "epic", "2026-12-17", "2027-01-08"),
    ("gogWinter", "gog", "2026-12-18", "2027-01-05"),
    ("steamNextFest", "steam", "2027-02-22", "2027-03-01"),
    ("steamSpring", "steam", "2027-03-18", "2027-03-25"),
    ("epicMega", "epic", "2027-05-13", "2027-06-10"),
    ("steamSummer", "steam", "2027-06-24", "2027-07-08"),
    ("steamAutumn", "steam", "2027-11-24", "2027-12-01"),
    ("steamWinter27", "steam", "2027-12-23", "2028-01-06"),
];

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn unix_of(date: &str) -> Option<i64> {
    let mut p = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (p.next()??, p.next()??, p.next()??);
    Some(days_from_civil(y, m, d) * 86400)
}

/// Sales that are running or still ahead, soonest first (at most `max`).
pub fn upcoming_sales(now: i64, max: usize) -> Vec<SaleEvent> {
    let mut v: Vec<SaleEvent> = SALES
        .iter()
        .filter_map(|(id, store, a, b)| {
            let (starts_at, ends_at) = (unix_of(a)?, unix_of(b)? + 86400);
            (ends_at > now).then(|| SaleEvent { id: (*id).into(), store: (*store).into(), starts_at, ends_at, approx: true, active: starts_at <= now })
        })
        .collect();
    v.sort_by_key(|s| s.starts_at);
    v.truncate(max);
    v
}

impl ShopService {
    /// "Ждать ≤ N": `minor` in the region currency; `None` clears the target. Only wishlist games have one.
    pub fn set_target(&self, key: &str, minor: Option<i64>) -> Result<Option<Money>, String> {
        let target = match minor {
            None => None,
            Some(m) if (1..=100_000_000).contains(&m) => {
                let region = self.settings().region;
                let cur = {
                    let w = self.lock();
                    w.currency(key, &region).map(str::to_string)
                }
                .or_else(|| expected_currency(&region).map(str::to_string))
                .ok_or("no currency for this region")?;
                Some(Money::new(m, &cur))
            }
            Some(_) => return Err("target price out of range".into()),
        };
        let mut w = self.lock();
        if !w.set_target(key, target.clone()) {
            return Err("the game is not on the wishlist".into());
        }
        self.save(&w);
        Ok(target)
    }

    /// Recently opened store pages, newest first.
    pub fn recent(&self, owned: &Owned) -> Vec<StoreItem> {
        let (list, wl) = {
            let w = self.lock();
            (w.recent.clone(), w.clone())
        };
        self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let mut items: Vec<StoreItem> = list
                .iter()
                .map(|r| match crate::service::steam_app_id(&r.key) {
                    Some(id) => self.steam_item_nolock(ctx, id, &r.title, None, owned, wl.contains(&r.key)),
                    None => StoreItem { key: r.key.clone(), title: r.title.clone(), ownership: owned.check(&r.key, &r.title), ..empty_item(ctx) },
                })
                .collect();
            self.fill_unpriced(ctx, &mut items, false);
            // an Epic page has no Steam art either: the picture the free-games list already has on disk (no request)
            if items.iter().any(|i| i.image.is_none() && i.key.starts_with("epic:")) {
                let (country, lang) = crate::service::free_args(ctx);
                let free = crate::providers::epic::free_cached(ctx, &country, lang, false).value.unwrap_or_default();
                for it in items.iter_mut().filter(|i| i.image.is_none() && i.key.starts_with("epic:")) {
                    if let Some(img) = free.iter().find(|g| g.key == it.key).and_then(|g| g.image.clone()) {
                        it.image = Some(img.clone());
                        it.hero = Some(img);
                    }
                }
            }
            // a GOG page has no Steam art: the cover from GOG's own catalogue (cached search by title / slug)
            for it in items.iter_mut().filter(|i| i.image.is_none()) {
                let Some(slug) = it.key.strip_prefix("gog:") else { continue };
                // GOG switched off in the price sources: only what is cached, no request
                let found = crate::providers::gog::search(ctx, &it.title, &region, ctx.settings.source_on(Source::Gog)).value.unwrap_or_default();
                if let Some(c) = crate::providers::gog::pick(&found, &it.title, Some(slug)).and_then(|p| p.cover.clone()) {
                    it.image = Some(c.clone());
                    it.hero = Some(c);
                }
            }
            items
        })
    }

    /// Import the public wishlist behind a profile link / id / custom URL name (no login).
    pub fn import_profile(&self, input: &str, owned: &Owned) -> ImportResult {
        let bad = ImportResult { added: 0, total: 0, status: ImportStatus::BadLink };
        let Some(r) = parse_profile(input) else { return bad };
        let id = match r {
            ProfileRef::Id64(id) => id,
            ProfileRef::Vanity(v) => {
                let resolved = self.with_ctx(true, |ctx| {
                    let key = format!("vanity/{}", hash_key(&v.to_lowercase()));
                    let c: Cached<String> = ctx.cache.get(&key, TTL_META, ctx.now);
                    if let Some(id) = c.value.filter(|_| !c.stale) {
                        return Some(id);
                    }
                    let id = ctx.http.get(&format!("https://steamcommunity.com/id/{}/?xml=1", enc(&v))).ok().and_then(|b| parse_profile_xml(&b))?;
                    ctx.cache.put(&key, &id, ctx.now);
                    Some(id)
                });
                match resolved {
                    Some(id) => id,
                    None => return bad,
                }
            }
        };
        self.import_steam_wishlist(Some(&id), owned)
    }

    /// Rows for the catalogue from an extra source (`gog` | `epic`). Off in the settings / unreachable = empty (quietly).
    pub fn extra_catalog(&self, source: &str, owned: &Owned) -> Vec<CatalogItem> {
        let s = self.settings();
        let enabled = match source {
            // the row is its own opt-in (kept for Russia, where Epic prices are off by default); a store switched off by hand sends nothing
            "gog" => s.gog_catalog && s.sources.gog != Some(false),
            "epic" => s.epic_catalog && s.sources.epic != Some(false),
            _ => false,
        };
        if !enabled {
            return vec![];
        }
        let wl = self.lock().clone();
        self.with_ctx(true, |ctx| {
            let region = ctx.settings.region.clone();
            let mk = |key: String, title: String, image: Option<String>, cur: &str, base: i64, fin: i64, at: i64, stale: bool| {
                let discount = if base > fin && base > 0 { (100.0 - fin as f64 * 100.0 / base as f64).round() as u32 } else { 0 };
                let price = make_price(Money::new(fin, cur), Some(Money::new(base, cur)), discount, ctx.rates, at, stale);
                CatalogItem {
                    item: StoreItem {
                        ownership: owned.check(&key, &title),
                        in_wishlist: wl.contains(&key),
                        key,
                        title,
                        image: image.clone(),
                        hero: image,
                        price: Some(price),
                        ..empty_item(ctx)
                    },
                    score: None,
                    release_at: None,
                    coming_soon: false,
                    ignored: false,
                }
            };
            match source {
                "gog" => {
                    let c = gog::trending(ctx, &region, true);
                    let (at, stale) = (c.fetched_at, c.stale);
                    c.value
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|p| p.final_minor > 0)
                        .map(|p| mk(format!("gog:{}", p.slug), p.title, p.cover, &p.currency, p.base_minor, p.final_minor, at, stale))
                        .collect()
                }
                _ => {
                    let lang = if matches!(region.as_str(), "RU" | "BY" | "KZ" | "UZ" | "UA") { "ru" } else { "en" };
                    let c = epic::catalog(ctx, &crate::service::epic_country(&region), lang, true);
                    let (at, stale) = (c.fetched_at, c.stale);
                    c.value
                        .unwrap_or_default()
                        .into_iter()
                        .map(|p| mk(format!("epic:{}", p.slug), p.title, p.image, &p.currency, p.base_minor, p.final_minor, at, stale))
                        .collect()
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_links() {
        let id = "76561198000000000";
        assert_eq!(parse_profile(id), Some(ProfileRef::Id64(id.into())));
        assert_eq!(parse_profile(&format!("https://steamcommunity.com/profiles/{id}/")), Some(ProfileRef::Id64(id.into())));
        assert_eq!(parse_profile(&format!("steamcommunity.com/profiles/{id}/wishlist?x=1")), Some(ProfileRef::Id64(id.into())));
        assert_eq!(parse_profile("https://steamcommunity.com/id/some_name/"), Some(ProfileRef::Vanity("some_name".into())));
        assert_eq!(parse_profile("http://www.steamcommunity.com/id/Some-Name/wishlist"), Some(ProfileRef::Vanity("Some-Name".into())));
        assert_eq!(parse_profile("some_name"), Some(ProfileRef::Vanity("some_name".into())));
        for bad in [
            "",
            " ",
            "https://evil.com/id/x",
            "https://steamcommunity.com/id/",
            "https://steamcommunity.com/groups/x",
            "a b",
            "x",
            "https://steamcommunity.com/id/a/../../b?",
        ] {
            assert_eq!(parse_profile(bad), None, "{bad}");
        }
    }

    #[test]
    fn profile_xml() {
        assert_eq!(parse_profile_xml(b"<profile>\n<steamID64>76561197960287930</steamID64>"), Some("76561197960287930".into()));
        assert_eq!(parse_profile_xml(b"<profile><steamID64>x</steamID64>"), None);
        assert_eq!(parse_profile_xml(b"<html>Cloudflare</html>"), None);
    }

    #[test]
    fn calendar() {
        assert_eq!(unix_of("1970-01-02"), Some(86400));
        assert_eq!(unix_of("2000-03-01"), Some(951_868_800));
        let now = unix_of("2026-12-20").unwrap();
        let v = upcoming_sales(now, 4);
        assert_eq!(v.len(), 4);
        assert!(v[0].active && v[0].id == "steamWinter");
        assert!(v.windows(2).all(|w| w[0].starts_at <= w[1].starts_at));
        assert!(upcoming_sales(unix_of("2099-01-01").unwrap(), 5).is_empty());
        let later = upcoming_sales(unix_of("2027-01-10").unwrap(), 3);
        assert!(later.iter().all(|s| !s.active) && later[0].id == "steamNextFest");
    }
}
