# Store tab: contract

Rust: crate `crates/hex-shop` + `crates/hex-app/src/shop.rs`. UI: `ui/js/shop.js`, `ui/js/catalog.js`, `ui/js/views/store.js`, `ui/js/views/storepage.js`, `ui/js/parts/storecard.js`, `ui/js/parts/priceline.js`, `ui/css/store.css`; mock `ui/mockshop.js`.
All wire types are `serde(rename_all = "camelCase")`. Money is integer minor units (kopecks / cents) + ISO currency, never floats on the wire.
Every shop command is `async`, runs its network work in `spawn_blocking`, and never returns Err for network trouble: it returns the cached value (marked `stale`) or an empty/"noData" value. `Err(String)` only for programmer errors (bad args).

## 0. Verified endpoints (real requests, 2026-12-12)

| Endpoint | Result | Shape that matters |
|---|---|---|
| `GET store.steampowered.com/api/appdetails?appids=A,B&cc=ru&filters=price_overview` | OK, batch of several appids works with this filter | `{ "<appid>": {success, data: {price_overview:{currency,initial,final,discount_percent,final_formatted}}} }`. Free-to-play or unreleased: `data` is `[]` (an array, not object). Unknown cc still answers (falls back to USD). Without `filters=price_overview` only 1 appid per call. |
| `GET store.steampowered.com/api/storesearch/?term=&l=russian&cc=ru` | OK | `{total, items:[{type:"app",id,name,price?:{currency,initial,final},tiny_image,platforms}]}`; `price` absent for free games. Items also include `bundle`/`sub`/`dlc`-like types: keep `type=="app"` only. |
| `GET store.steampowered.com/api/featuredcategories?cc=ru&l=russian` | OK | `specials.items[]`: `{id,name,discounted,discount_percent,original_price,final_price,currency,discount_expiration,large_capsule_image,small_capsule_image}` (prices in kopecks). Also `dailydeal`, `topsellers`, `newreleases`, `coming_soon`, `spotlight` (ignored). |
| `GET api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":N}],"context":{"language":"russian","country_code":"RU"},"data_request":{"include_basic_info":true}}` | OK, no key, batch | `response.store_items[]: {appid,name,store_url_path,basic_info.short_description,...}`. Use this to name wishlist appids (appdetails basic is 1 id per call). With an empty `data_request`: `best_purchase_option.{final_price_in_cents (a string),discount_pct,active_discounts[].discount_end_date}`, the only place that says when a sale ends; no currency, so it counts only beside an equal price of `appdetails`. |
| `GET api.steampowered.com/IStoreQueryService/SearchSuggestions/v1/?input_json={"query_name":"search","search_term":"..","use_spellcheck":true,...}` | OK, no key | `response.ids[].appid`: what Steam takes a mistyped word for, filled up with games that have nothing to do with it. |
| `GET api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid=<id64>` | OK without key for public profiles | `{response:{items:[{appid,priority,date_added}]}}`. Private / empty profile: `{response:{}}` (HTTP 200, no `items`) => UI says "The Steam profile is private or the list is empty". Verified on 2 public ids (non-empty) and 2 others (empty). |
| `GET store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=ru&country=RU` | OK | `data.Catalog.searchStore.elements[]`: `title,id,offerType,keyImages[{type,url}],price.totalPrice.{discountPrice,originalPrice},offerMappings[0].pageSlug, productSlug, urlSlug, promotions:{promotionalOffers:[{promotionalOffers:[{startDate,endDate,discountSetting:{discountPercentage}}]}],upcomingPromotionalOffers:[...]}`. Gotchas: Epic encodes "100% off" as `discountPercentage: 0`; elements with ordinary sales (20 %, 35 %) also carry `promotionalOffers`. FREE NOW = a current offer with `discountPercentage==0` AND `price.totalPrice.discountPrice==0`. UPCOMING = same test inside `upcomingPromotionalOffers`. `promotions` can be `null`. Hex asks as KZ for the regions RU and BY, where Epic hides the weekly game. Placeholder "Mystery Game" has `offerType:"OTHERS"`: show as "Mystery game" only if upcoming, no link. Page: `https://store.epicgames.com/<ru|en>/p/<pageSlug>` with pageSlug = `offerMappings[0].pageSlug`, else `productSlug` minus `/home`. Image: `keyImages` type `OfferImageWide` (fallback `Thumbnail`); hosts seen: `cdn1.epicgames.com`, `cdn2.unrealengine.com`(allow both). |
| `GET www.cbr.ru/scripts/XML_daily.asp` | OK, windows-1251 | `<ValCurs Date="12.12.2026">` + `<Valute><CharCode>USD</CharCode><Nominal>1</Nominal><Value>53,7662</Value><VunitRate>..` (decimal comma). Rate = `Value`/`Nominal`. Decode as cp1251 by hand (ASCII tags; digits and codes are ASCII, names ignored: no encoding crate). RUB per 1 unit; ruble itself = 1. |
| `GET plati.market/api/search.ashx?query=<q>&response=json&pagesize=20` | OK (also `plati.io/api/search.ashx`, same JSON; `api.digiseller.com/api/products/search2` works but has another shape: do not use) | `{Pagenum,Pagesize,Totalpages,items:[{id,name,name_eng,price_rur,price_usd,price_eur,url:"https://plati.market/itm/<id>",description,description_eng,image:"//graph.digiseller.com/img.ashx?idd=<id>",seller_id,seller_name,seller_rating,numsold,count_positiveresponses,count_negativeresponses,count_returns,section_id,sales_form}]}`. **There is no 0..5 rating**: `seller_rating` is an unbounded score (e.g. 6973.96). Trust metric used instead: `pos/(pos+neg)` (>= 0.90, == "4.5 of 5") plus `numsold >= 20`. Activation regions are only free text: `description_eng` often starts "Activation regions: AM, AZ, BY, ... RU" (regex `Activation regions?:\s*([A-Z, ]+)`), else the name ("РФ+СНГ", "RU", "Global", "Турция"). Type: name contains `аккаунт|account|offline|оффлайн|аренд|rent|прокат|пополн|top.?up|wallet|кошел` => dropped/unclassified; `подарок|gift` => `gift`; `ключ|key|🔑` => `key`; else dropped. No stable "price of game X" answer: results are fuzzy, so the title must match: without brackets and noise words (steam, key, region names) it must equal the wanted one (`offers::title_matches`). Price is the current `price_rur`. |
| `GET catalog.gog.com/v1/catalog?query=like:<q>&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5` | OK | `products[]: {id,slug,title,storeLink,coverHorizontal,coverVertical,price:{final:"356 ₽",base,discount:"-80%",finalMoney:{amount:"356",currency:"RUB"},baseMoney:{amount:"1783",currency:"RUB"}}}`. Search is fuzzy ("elden" returned Morrowind first): accept only normalize_title equality (or the exact slug). `amount` is a decimal string in major units. Free games: `finalMoney.amount == "0"`. |

Not verified / failed: `store.steampowered.com/wishlist/.../wishlistdata` (empty/legacy, not used). The Steam appdetails price for a region that does not exist silently returns USD: always compare the returned `currency` to the expected one for `cc`. EA, Ubisoft and Xbox have no public price API: "no data" (no invented prices); Epic's price comes from its unofficial graphql (section 2). No Steam login, no Plati login, no scraping HTML.

Hosts for the fetcher (https only, exact host, `*.steamstatic.com` or the Wikipedia of an interface language, redirects re-checked per hop): the list is `HOSTS` in `net.rs`, tested by `net::allowed`; it serves the store tab and the facts of games (Wikipedia, Wikidata, PCGamingWiki, HowLongToBeat, Riot). `hex_store::steamart::url_allowed` is a list of its own; do not widen it for the store. Which hosts a picture may come from is the CSP in `tauri.conf.json`; the UI never fetches a store itself.

## 1. Crate `crates/hex-shop`

Depends on `hex-core` and `hex-store` (Paths, `normalize_title`, `now_unix`). No async runtime: blocking code, called from `spawn_blocking`.

Modules:
- `net.rs`: `trait Http` with `UreqHttp` for real use and `FakeHttp` for tests, `NetError`, `allowed()`, `RateGate` (Steam: at least 200 ms between calls, at most 150 in 5 minutes, for its store and its API each; background work at least 600 ms apart, at most 60; over that the cache answers) and `Backoff` (a host that failed is left alone for a while).
- `money.rs`: `Money { minor, currency }`, `Rates` (rubles per unit, from `parse_cbr`), `to_rub`, `fmt_rub`. The `≈` is added by the UI when `approx` is set.
- `cache.rs`: `Cache` under `<data>/shop/`: `get(key, ttl, now) -> Cached { value, fetchedAt, stale }`, `put`, `prune`; atomic write, a corrupt file is ignored. A failed refresh returns the old value with `stale` set. How long an answer stays fresh: the `TTL_*` constants (prices 6 h, but a discount no longer than it lasts; free games 1 h, but never across the start or end of a giveaway; rates 12 h, plati.ru 2 h, names and pictures 30 days, the catalogue 1 h).
- `providers/`: one file per source (`steam`, `gog`, `epic`, `plati`, `cbr`, and `catalog` for Steam's catalogue). Plain functions that take a `Ctx` (http, cache, time, rates, settings) and degrade to "no data", never to an error. `cached_fetch` in `mod.rs` is the common way through the cache.
- `offers.rs`: pure rules, tested without network: `filter_plati`, `classify_plati_item`, `activation_regions`, `best_offer` (only offers a buyer in this region can use, cheapest first), `verdict`, `STEAM_REGIONS`.
- `wishlist.rs`: `Wishlist` in `<data>/shop/wishlist.json`: the games, their target prices and price histories, what was announced already, and the settings. `pricebook.rs`: every Steam price Hex has seen (below).
- `deals.rs`, `deals_service.rs`: which discounts are shown and in what order. `catalog_service.rs`: the catalogue tab. `extras.rs`: sales calendar, target prices, a wishlist from a profile address.
- `fit/`: "Will it run here?" (`docs/will-it-run.md`). `guides.rs`, `news.rs`, `titleart.rs`, `share.rs`: guides and maps, update notes, pictures by title for tiles, the wishlist for sync between PCs. `backup.rs`: the wishlist in a backup.
- `service.rs`: `ShopService`, the one object `hex-app` holds: `open(paths)`, `offline(paths)`, `with_http(paths, http)` for tests; its methods are named after the commands in section 3.

### Ownership, regions, rules (implemented in `offers.rs` / `service.rs`)
- `ShopSettings` (region, currency shown, which price sources are on, risky sellers hidden by default, system notices off by default) is stored in `wishlist.json`, not in the global `Settings`. Region -> Steam `cc` lowercased, Epic `country`, GOG `countryCode`. What an answer costs is in the currency the answer names; it is converted with the CBR rate when it is shown in another one (then `approx=true`).
- Item key: `StoreKey = "steam:<appid>"` for Steam-known games; `"epic:<offerId>"` for Epic free games; `"gog:<slug>"`. Wishlist is keyed by `steam:<appid>` only (v1); other stores' items are added through search results that carry a steam appid, or Epic free items show only in "Free".
- Buyable-by-region: Steam price in the user's `cc` is `buyable=true`. Steam prices in other regions are `buyable=false` (reference only) and are never `best`, never in deals. GOG price returned for the user's countryCode is buyable. Plati offer is buyable only if `type in {key,gift}` and the offer's activation regions contain the user's region, or are `GLOBAL`/`РФ+СНГ` aliases covering it (RU -> `RU|CIS|СНГ|РФ|Россия|Global|Worldwide`). If regions cannot be parsed: `regions=[]`, `buyable=false`, shown with "region not stated" and excluded from `best`.
- Ownership: `shop.rs` builds the owned set from the bought copies in the library (a game the Steam family lends is not owned): ids `steam:<appid>` match `steam:<appid>` directly; for others `normalize_title(g.title) == normalize_title(item.title)`. Result `Ownership { owned: bool, gameId: Option<String>, installed: bool }`. An owned game is not offered for purchase anywhere (no best price; the page has no prices).
- Currency: `Price { money, rub: Option<i64>, approx: bool, fetchedAt, stale }` — `rub` for non-RUB sources via CBR rate; `approx=true` then; `Rates.date` is returned in `StoreHome.ratesDate` and shown "≈, CBR rate of …". A `stale` price is grey and says "updated … ago" (from `fetchedAt`).
- Price book (`pricebook.rs`, `<data>/shop/prices.json`): every Steam price Hex looked up, per region and game, as `[since, price, price before the discount]`. At most 1000 games (the longest unseen go first, wishlist games last) and 40 changes each (the lowest is never dropped), 400 days; another currency starts the track again; the first start takes over the wishlist histories. `low`, `verdict`, `history` and `inflated` on tiles and pages come from it. `low` (the lowest of the last 365 days) is null until a second price was seen. `verdict` is `unknown` until there are 2 points and the first is 14 days old; then `atLow` when `current <= low`, `goodPrice` when `current <= low * 1.05`.
- Inflated discount: with at least 30 known days in the last 120, a "sale" price that held 60 % of the time is the usual price; a crossed-out price more than 10 % above anything Hex saw undiscounted counts from the seen one, and under 10 % left is not a discount. Such games are not in Deals, and their tile and page show the plain price with "the usual price".
- Deals (`deals.rs`, `deals_service.rs`): wishlist games on sale, Steam's specials and one filtered catalogue page (20 %+ off, 75 %+ positive, kept 6 h, not shown when older than 2 days). Dropped: owned, "not interested", adult, add-ons, under 100 reviews or 65 % (wishlist games stay). Order: target and wishlist first, then reviews, likeness to the tags of the 30 most played Steam games and the newest 10 wishes (`taste.json`, one GetItems request a week, kept on this PC), then the checked discount.
- Wishlist giveaway: a wishlist title that Epic gives away now (exact normalised title), or a 100 % discount on Steam, sets `freeNow`; it is announced once per giveaway. System notifications (`notifyToast`, off by default) stay silent while a game runs.
- Release of a wished game: a game seen as not yet out is remembered (`awaited`) and announced once when it comes out (notice kind `release`), at most 14 days late and never for an owned game. The wishlist can be sorted by release while something on it is still to come.
- Similar games are ranked by shared tags (very broad tags count for nothing), without other parts of the same product; the makers' games stand only in their own row, best known first. A row with fewer than 4 games is not shown.
- `StoreHome.failed` lists the stores that did not answer the last pass; `offline` = all of them; `updatedAt` = age of the shown data.
- Wishlist history (drives "got cheaper"): `history[region] = [{at, minor}]` per wishlist item, one point per price change (dedupe equal consecutive, prune > 400 days). It is recorded only for games on the wishlist and only from the day they were added (and the first check after add records the first point).

## 2. Wire types (Rust `hex_shop::types`, mirrored by mock.js)

```ts
type Money = { minor: number; currency: string };            // minor units
type Price = { money: Money; rub: number|null; approx: boolean; fetchedAt: number; stale: boolean;
               initial: Money|null; discountPercent: number;  // initial = price before discount, null if none
               endsAt?: number };  // when the discount ends: Steam only, when known and still ahead
type Verdict = 'goodPrice' | 'atLow' | 'normal' | 'unknown';
type Offer = {                       // one row in the page's price list
  provider: 'steam'|'gog'|'epic'|'plati';
  type: 'key'|'gift'|'official';     // explicit item type shown to the user
  title: string; url: string;        // opens in the browser (open_external), plati.ru: the listing
  price: Price; buyable: boolean; regions: string[];
  seller?: { name: string; goodShare: number; sold: number } };  // plati only; goodShare 0..1. Hidden risky sellers are only counted (`hiddenCount`)
type StoreItem = { key: string; title: string; image: string|null; hero: string|null;   // https image urls (allow-listed CDNs)
                   steamAppId: number|null; price: Price|null; free: boolean;
                   ownership: Ownership; inWishlist: boolean;
                   comingSoon?: boolean; releaseAt?: number|null; releaseBy?: 'day'|'month'|'quarter'|'year'|null;   // how exact the date is
                   guess?: boolean };   // search only: not the typed name, but close to it
type Ownership = { owned: boolean; gameId: string|null; installed: boolean };
type WishItem = StoreItem & { addedAt: number; priceNow: Price|null; low: Money|null; verdict: Verdict;
                              freeNow: { key: string; url: string; endsAt: number|null }|null; inflated: boolean;
                              dropped: boolean /* cheaper than at the previous check or than when added */; droppedFrom: Money|null;
                              target: Money|null; targetHit: boolean };
type FreeGame = { key: string; title: string; image: string|null; endsAt: number|null; startsAt: number|null;
                  state: 'now'|'upcoming'; url: string /* Epic page */; store: 'epic'; inWishlist: boolean; ownership: Ownership;
                  mystery: boolean /* Epic has not named it yet */ };
type Deal = { item: StoreItem; discountPercent: number; endsAt: number|null; source: 'steamSpecial'|'wishlist'|'pick';
              realDiscount: number; score: number|null; reason: 'target'|'wishlist'|'low'|'taste'|'rating'|null };
type StoreHome = { region: string; ratesDate: string|null; hero: Hero|null; badge: boolean;
                   wishlist: WishItem[]; free: FreeGame[]; deals: Deal[]; steamSignedIn: boolean; updatedAt: number; offline: boolean; failed: Array<'steam'|'epic'> };
// `hero` is still sent, the UI has no banner for it
type Hero = { kind: 'wishFree'|'targetHit'|'wishlistDrop'|'yearLow'|'freeGame'; item: StoreItem|null; free: FreeGame|null; text: string /* i18n key + params resolved in UI */ };
type StorePage = { key: string; title: string; image: string|null; hero: string|null; description: string|null;
                   ownership: Ownership; inWishlist: boolean; ignored: boolean; info: GameInfo|null; target: Money|null;
                   best: Offer|null;                    // block 2: best buyable offer for the region (never regional/reference)
                   steam: Offer|null; low: Money|null; lowAt: number|null; verdict: Verdict; inflated: boolean;   // block 3
                   history: Array<{ at: number; minor: number }>; historySeenAt: number; historyCurrency: string|null;   // chart on the second screen
                   plati: { offers: Offer[]; hiddenCount: number; note: 'noData'|'ok'|'unavailable'|'off' };  // block 4 ('off': plati.ru switched off, no block)
                   official: Array<{ store: 'gog'|'epic'|'ea'|'ubisoft'|'xbox'; offer: Offer|null; note: 'noData'|null }>;  // a switched-off source has no row
                   regions: Array<{ region: string; price: Price }>;    // reference only, not on the page now; filled when `cached` is absent, else ask `shop_page_regions`
                   ratesDate: string|null; settings: ShopSettings;
                   pending: Array<'steam'|'gog'|'epic'|'plati'> /* shops that have not answered yet */ };
type ShopSettings = { region: string; hideRiskySellers: boolean; notifyToast: boolean; gogCatalog: boolean; epicCatalog: boolean;
                      currency: string /* '' = Steam's own currency of the region; else an ISO code converted at the CBR rate (≈) */;
                      sources: { steam?: boolean|null; gog?: boolean|null; epic?: boolean|null; plati?: boolean|null } /* hand choices; null = by region */;
                      active: { steam: boolean; gog: boolean; epic: boolean; plati: boolean } /* in effect now; filled by the backend, ignored on save */ };
// Price sources by region (hand choices win): Steam and GOG on everywhere; plati.ru on only in the CIS (RU KZ BY AM AZ KG MD TJ TM UZ);
// Epic on everywhere except RU and BY. A source that is off sends no price request: GOG / Epic / plati.ru: no price or cover look-up, and switched off by hand no catalogue row either (the rows are their own opt-in, so an Epic row picked in RU stays; Epic free games
// are a separate feature and stay); Steam: only the game page's Steam price and reference regions are skipped (catalogue, search,
// wishlist prices, deals and game facts are built on Steam and stay). Epic's price is found by
// title through the unofficial store graphql (exact normalised title, cached 6 h, quietly "noData" on failure).
// First start: the region is the system's country (Windows location / locale, macOS AppleLocale, LC_ALL / LANG), else US.
type DropReport = { drops: Array<{ key: string; title: string; from: Money; to: Money; target: boolean }>; wishFree: same as drops, to = 0; newFree: string[] /*keys*/; released: Array<[key: string, title: string]>; badge: boolean };
```
Block 2 (`best`) = lowest `price.rub` among `buyable` offers (Steam in region, GOG in region, plati key/gift whose regions cover the user's). The UI labels an offer of plati.ru with `offer.type` ("key" / "gift").

## 3. Tauri commands (crates/hex-app/src/shop.rs; registered in `main.rs` `generate_handler!` as `shop::<name>`)

`AppState` has the field `pub shop: Arc<hex_shop::ShopService>`, made with `ShopService::open(&paths)` (`offline` with `HEX_NO_SHOP=1`). Owned-set / steam id come inside each command, NOT inside hex-shop (it stays free of hex-accounts):
```rust
fn owned_snapshot(app: &AppHandle) -> Owned          // the bought copies: {id, title, installed}, and what is played most
fn steam_id(app: &AppHandle) -> Option<String>       // accounts.credential(Source::Steam).and_then(|c| c.user_id); None unless signed in
```
All commands `async fn x(app: AppHandle, ...) -> Result<T, String>`, work inside `tauri::async_runtime::spawn_blocking`; the store mutex is held only to copy the owned snapshot.

| command | args | returns |
|---|---|---|
| `shop_home` | `{}` | `StoreHome` (cached-first: returns what is on disk at once; data older than 10 min is refreshed in the background, which emits `shop-changed`) |
| `shop_search` | `{ term: string }` | `StoreItem[]` (Steam storesearch in the region, `ownership` filled, max 12, term >= 2 chars). When Steam has no game of that name: at most three with `guess: true` whose names look like the term, "Perhaps you meant" |
| `shop_page` | `{ key: string, title?: string, lang?: string, cached?: boolean }` | `StorePage` (`cached`: absent = the whole answer, `false` = without the other regions, `true` = only what is on disk; `key` = `steam:<appid>`; for `gog:`/`epic:` keys: title-driven, fields `steam`/`low` null) |
| `shop_wishlist_add` | `{ key: string, title: string }` | `WishItem` |
| `shop_wishlist_remove` | `{ key: string }` | `()` |
| `shop_wishlist_import_steam` | `{}` | `{ added: number, total: number, status: 'ok'|'notSignedIn'|'privateOrEmpty'|'failed' }` (steamid from `steam_id`; owned games are skipped; `addedAt` is the day of the wish on Steam, the price history starts now) |
| `shop_get_settings` / `shop_set_settings` | `{}` / `{ settings: ShopSettings }` | `ShopSettings` (region normalised to 2 uppercase letters, offered list and Steam currency per country = `offers::STEAM_REGIONS`, mirrored in `ui/js/regions.js`; a first start takes the computer's country when it is in that list; `currency` empty or 3 letters; changing the region clears nothing, caches are keyed by region) |
| `shop_open_external` | `{ url: string }` | `()` — only `https://` URLs whose host is in {`store.epicgames.com`, `store.steampowered.com`, `www.gog.com`, `plati.market`, `plati.io`}, the two pages with the Steam and RetroAchievements keys, and Riot's game sites. A game page of Epic opens in the Epic launcher when it is installed; opens with `state.launch.run_untracked(&LaunchCmd::uri(url))` (same path as `open_store_download`) |
| `shop_rates` | `{}` | `{ date, fetchedAt, perRub: { [code]: number } } \| null` (CBR, RUB per unit; the "show prices in" setting converts with it in the UI) |
| `shop_mark_seen` | `{}` | `()` clears the badge (called when the Store tab is opened) |

The later commands (catalogue, other regions, target price, import by link, refresh and more) are in the store table of `docs/ARCHITECTURE.md`.

Events (`app.emit`): `shop-changed` (payload `{ what: 'home'|'wishlist'|'rates'|'page', key? }`), `shop-badge` (payload `boolean`), `shop-target-hit` (a wishlist game at its target price or free).
Background: `shop::start_background(app)` called in `main.rs`: a thread, first run after 20 s, then every 6 h, and for Epic's free games when a giveaway begins or ends (`HEX_NO_SHOP=1` stops this and every request of the store). A pass without a network is made up for when it is back. One pass is `refresh_all_with` of `hex-shop`: free games and specials first (then the home redraws), the catalogue and the wishlist prices for the region (batched, spaced by the rate limits of `net.rs`), and what became cheaper. The badge is kept in `wishlist.json` as `badgeSince`. Price hits go to the notification centre (`docs/system-batch.md`). It waits while the art is being prepared or the first setup is not done (asks again in 1 min), and while a game runs or the window is hidden (5 min).

## 4. UI

### Routes

The top tabs are Games (`screen === 'home'`) and Store (`screen === 'store'`); a store game opens as `storepage`. Store screens are not persisted (the app opens on Games). Design-time hash routes are listed at the top of `ui/js/hashstate.js` (`#store/wishlist`, `#store/free`, `#store/deals`, `#store/catalog`, `#storepage/steam:1245620`).

### Layout and focus model (design units on 2560x1440; follow home/library styling)
- Store screen (`#store`): top tabs from the topbar (zone 0), then the `#store-tabs` zone with the text sub-tabs where the Library has its tabs, then the content. There is no banner: the first tiles say the same.
- Focus order (store): zone `#topbar` (Games, Store) <-> `#store-tabs` <-> grid. `up` from the first row goes to the sub-tabs, then to the top tabs. Arrows move one cell; `Enter` opens the game page. `Esc/B` = back to Games, from a catalogue list back to the place on the front it was opened from. `X`/menu on a card: the wishlist, the target price, "Open in the store ↗". `Y`/Ctrl+F: search (shared). View/F2 in the catalogue: the filters. LB/RB: the sub-tabs, stopping at the first and the last (`docs/ui-rules.md`).
- Store page (`#storepage`): left column art, title, three facts and the main button with "..."; the main button is "Play"/"Install" for an owned game (`ownership.gameId`), the claim for one that is free now, otherwise the wishlist (Steam games only). The right column is one list "Prices" of focusable rows (`button.srow`): the best offer, Steam, the other stores, then one row that folds the other sellers of plati.ru open, then the target price of a wished game; below it "will it run". An owned or free game has no prices. `Enter` on an offer opens its URL via `shopOpenExternal` and says so. `Esc/B` back.
- Dot badge: `.tab .dot` absolutely positioned top-right of the Store tab (`calc(16*u)` circle, `#fff`).
- Reduced-motion / `html.kbd` ring rules reuse existing classes (`.ringable`, `.ring`).

## 5. Non-goals and risks
- No purchase inside the app; every buy button opens the browser. No logins to any shop. No price scraping of protected sites (Xbox/EA/Ubisoft prices: "no data").
- Plati's search is fuzzy and not an official price API: results can be wrong editions; the exact title match and the trust filter reduce but not remove this. If the endpoint breaks, the page has no rows of plati.ru and `best` falls back to Steam/GOG.
- Steam `featuredcategories` specials are a curated set (~10 items); "Deals" adds the wishlist and a filtered catalogue page to them.
- Steam appdetails `price_overview` returns USD for an unsupported cc: guard by comparing the currency with the expected one for the region (`offers::STEAM_REGIONS`; TR, BY and others have real regional prices in USD); mismatch => the price is not `buyable`.
