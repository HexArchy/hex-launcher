# Hex Launcher: Store (Магазин) — implementation contract

Branch `store-feature`, worktree `hex-launcher-store`. Rust: new crate `crates/hex-shop` + `crates/hex-app/src/shop.rs`. UI: vanilla ES modules, no build step.
All wire types are `serde(rename_all = "camelCase")`. Money is integer minor units (kopecks / cents) + ISO currency, never floats on the wire.
Every shop command is `async`, runs its network work in `spawn_blocking`, and never returns Err for network trouble: it returns the cached value (marked `stale`) or an empty/"noData" value. `Err(String)` only for programmer errors (bad args).

## 0. Verified endpoints (real requests, 2026-12-12)

| Endpoint | Result | Shape that matters |
|---|---|---|
| `GET store.steampowered.com/api/appdetails?appids=A,B&cc=ru&filters=price_overview` | OK, batch of several appids works with this filter | `{ "<appid>": {success, data: {price_overview:{currency,initial,final,discount_percent,final_formatted}}} }`. Free-to-play or unreleased: `data` is `[]` (an array, not object). Unknown cc still answers (falls back to USD). Without `filters=price_overview` only 1 appid per call. |
| `GET store.steampowered.com/api/storesearch/?term=&l=russian&cc=ru` | OK | `{total, items:[{type:"app",id,name,price?:{currency,initial,final},tiny_image,platforms}]}`; `price` absent for free games. Items also include `bundle`/`sub`/`dlc`-like types: keep `type=="app"` only. |
| `GET store.steampowered.com/api/featuredcategories?cc=ru&l=russian` | OK | `specials.items[]`: `{id,name,discounted,discount_percent,original_price,final_price,currency,discount_expiration,large_capsule_image,small_capsule_image}` (prices in kopecks). Also `dailydeal`, `topsellers`, `newreleases`, `coming_soon`, `spotlight` (ignored). |
| `GET api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":N}],"context":{"language":"russian","country_code":"RU"},"data_request":{"include_basic_info":true}}` | OK, no key, batch | `response.store_items[]: {appid,name,store_url_path,basic_info.short_description,...}`. Use this to name wishlist appids (appdetails basic is 1 id per call). |
| `GET api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid=<id64>` | OK without key for public profiles | `{response:{items:[{appid,priority,date_added}]}}`. Private / empty profile: `{response:{}}` (HTTP 200, no `items`) => UI says "профиль закрыт или список пуст". Verified on 2 public ids (non-empty) and 2 others (empty). |
| `GET store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=ru&country=RU` | OK | `data.Catalog.searchStore.elements[]`: `title,id,offerType,keyImages[{type,url}],price.totalPrice.{discountPrice,originalPrice},offerMappings[0].pageSlug, productSlug, urlSlug, promotions:{promotionalOffers:[{promotionalOffers:[{startDate,endDate,discountSetting:{discountPercentage}}]}],upcomingPromotionalOffers:[...]}`. Gotchas: Epic encodes "100% off" as `discountPercentage: 0`; elements with ordinary sales (20 %, 35 %) also carry `promotionalOffers`. FREE NOW = a current offer with `discountPercentage==0` AND `price.totalPrice.discountPrice==0`. UPCOMING = same test inside `upcomingPromotionalOffers`. `promotions` can be `null`. Placeholder "Mystery Game" has `offerType:"OTHERS"`: show as "Загадочная игра" only if upcoming, no link. Page: `https://store.epicgames.com/<ru|en>/p/<pageSlug>` with pageSlug = `offerMappings[0].pageSlug`, else `productSlug` minus `/home`. Image: `keyImages` type `OfferImageWide` (fallback `Thumbnail`); hosts seen: `cdn1.epicgames.com`, `cdn2.unrealengine.com`(allow both). |
| `GET www.cbr.ru/scripts/XML_daily.asp` | OK, windows-1251 | `<ValCurs Date="12.12.2026">` + `<Valute><CharCode>USD</CharCode><Nominal>1</Nominal><Value>53,7662</Value><VunitRate>..` (decimal comma). Rate = `Value`/`Nominal`. Decode as cp1251 by hand (ASCII tags; digits and codes are ASCII, names ignored: no encoding crate). RUB per 1 unit; ruble itself = 1. |
| `GET plati.market/api/search.ashx?query=<q>&response=json&pagesize=20` | OK (also `plati.io/api/search.ashx`, same JSON; `api.digiseller.com/api/products/search2` works but has another shape: do not use) | `{Pagenum,Pagesize,Totalpages,items:[{id,name,name_eng,price_rur,price_usd,price_eur,url:"https://plati.market/itm/<id>",description,description_eng,image:"//graph.digiseller.com/img.ashx?idd=<id>",seller_id,seller_name,seller_rating,numsold,count_positiveresponses,count_negativeresponses,count_returns,section_id,sales_form}]}`. **There is no 0..5 rating**: `seller_rating` is an unbounded score (e.g. 6973.96). Trust metric used instead: `pos/(pos+neg)` (>= 0.90, == "4.5 of 5") plus `numsold >= 20`. Activation regions are only free text: `description_eng` often starts "Activation regions: AM, AZ, BY, ... RU" (regex `Activation regions?:\s*([A-Z, ]+)`), else the name ("РФ+СНГ", "RU", "Global", "Турция"). Type: name contains `аккаунт|account|offline|оффлайн|аренд|rent|прокат|пополн|top.?up|wallet|кошел` => dropped/unclassified; `подарок|gift` => `gift`; `ключ|key|🔑` => `key`; else dropped. No stable "price of game X" answer: results are fuzzy, so the title must match (normalize_title equality or starts_with + no extra digits/words from a deny list `dlc|soundtrack|season pass|ost|artbook`). Price is the current `price_rur`. |
| `GET catalog.gog.com/v1/catalog?query=like:<q>&countryCode=RU&currencyCode=RUB&productType=in:game&limit=5` | OK | `products[]: {id,slug,title,storeLink,coverHorizontal,coverVertical,price:{final:"356 ₽",base,discount:"-80%",finalMoney:{amount:"356",currency:"RUB"},baseMoney:{amount:"1783",currency:"RUB"}}}`. Search is fuzzy ("elden" returned Morrowind first): accept only normalize_title equality / prefix. `amount` is a decimal string in major units. Free games: `finalMoney.amount == "0"`. |

Not verified / failed: `store.steampowered.com/wishlist/.../wishlistdata` (empty/legacy, not used). The Steam appdetails price for a region that does not exist silently returns USD: always compare the returned `currency` to the expected one for `cc`. Epic/other stores have no public price API: "нет данных" (no invented prices). No Steam login, no Plati login, no scraping HTML.

Hosts for the fetcher (https only, exact host or suffix, redirects re-checked per hop like `steamart::url_allowed`): `store.steampowered.com`, `api.steampowered.com`, `store-site-backend-static.ak.epicgames.com`, `www.cbr.ru`, `plati.market`, `plati.io`, `catalog.gog.com`. Plus `*.steamstatic.com` (images, already allowed). Do NOT widen `hex_store::steamart::url_allowed`: hex-shop has its own allow-list (`net::allowed`) with these hosts.

CSP (`tauri.conf.json`): `img-src 'self' data: blob: http://heximg.localhost heximg: https://shared.akamai.steamstatic.com https://cdn.akamai.steamstatic.com https://cdn1.epicgames.com https://cdn2.unrealengine.com https://images.gog-statics.com https://graph.digiseller.com`. `connect-src` unchanged (UI never fetches).

## 1. Crate `crates/hex-shop`

`Cargo.toml`: workspace member; deps `hex-core`, `hex-store` (Paths, `normalize_title`, `now_unix`), `serde`, `serde_json`, `thiserror`, `ureq` (same features as hex-store: `default-features=false, features=["native-tls"]`), `native-tls`. Add `hex-shop = { path = "crates/hex-shop" }` to workspace deps and `members`, dep in `hex-app`. No async runtime: blocking code, called from `spawn_blocking`.

Modules:
- `net.rs` — `trait Http: Send + Sync { fn get(&self, url: &str) -> Result<Vec<u8>, NetError>; }`, `UreqHttp` (timeouts 10 s connect / 25 s total, 2 MB body cap, UA `HexLauncher/<ver>`, redirects off + manual up to 3 with `allowed()`), `NetError::{Blocked, NotFound, Status(u16), Net(String)}`. `pub fn allowed(url:&str)->bool`. Tests use `FakeHttp(HashMap<String, Vec<u8>>)`. Also `RateGate`: min 400 ms between Steam calls, hard cap 150 requests / 5 min (Steam limit ~200), over the cap => serve cache only.
- `money.rs` — `Money { minor: i64, currency: String }`, `Money::rub(minor)`, `fn to_rub(&Money, &Rates) -> Option<i64>`; `Rates { date: String /*CBR date dd.mm.yyyy*/, fetchedAt: i64, perRub: BTreeMap<String,f64> /*RUB per 1 unit*/ }`; `parse_cbr(bytes)->Rates`; `fmt_rub(minor)` ("3 599 ₽" with NBSP thousands). `≈` is added by the UI when `approx==true`.
- `cache.rs` — `Cache { root: PathBuf /* <data>/shop */ }`: `get<T>(key, ttl) -> Cached<T> { value: Option<T>, fetchedAt: i64, stale: bool }`, `put(key, &T)`; atomic write (tmp + rename), `schemaVersion` in each file; corrupt file => ignored (like `persist.rs`). Layout (all under `<data root>/shop/`, root from `hex_store::Paths::root`):
  - `rates.json` (TTL 12 h), `free.json` (1 h), `specials-<CC>.json` (6 h), `steam-price/<CC>/<appid>.json` (6 h), `steam-meta/<appid>.json` (names/images, 30 d), `search/<sha-like-fnv-hash of cc+term>.json` (6 h, prune >200 files), `plati/<hash>.json` (2 h), `gog/<CC>/<hash>.json` (6 h), `wishlist.json` (user data, never expires, see below).
  - `Cached.stale = now - fetchedAt > ttl`; a failed refresh returns the old value with `stale=true`; no file => `value=None`.
- `types.rs` — wire types (section 2).
- `providers/mod.rs` — traits (all take `&dyn Http`, `&Cache`):
  ```rust
  pub trait PriceProvider  { fn id(&self)->&'static str; fn quote(&self, q:&Query, region:&str, now:i64)->Vec<Offer>; }   // never fails: empty vec = no data
  pub trait FreeProvider   { fn free_games(&self, country:&str, lang:&str)->Vec<FreeGame>; }
  pub trait CatalogSearch  { fn search(&self, term:&str, region:&str)->Vec<StoreItem>; }
  ```
  `Query { steamAppId: Option<u32>, title: String, gogSlug: Option<String> }`.
  Impls: `steam.rs` (`SteamProvider`: appdetails price, storesearch, featuredcategories specials, GetItems names, wishlist import), `epic.rs` (`EpicFree`), `gog.rs` (`GogProvider`, PriceProvider), `plati.rs` (`PlatiProvider`, PriceProvider; if its endpoint fails or returns zero usable items => empty Vec; the UI shows "нет данных от plati.ru"), `cbr.rs` (rates). `fn default_providers() -> Vec<Box<dyn PriceProvider>>` = [Steam, Gog, Plati].
- `offers.rs` — pure logic (unit-tested without network): `filter_plati`, `best_offer(offers, region) -> Option<Offer>` (only `buyable==true`, i.e. offers purchasable with an account of `region`; sorted by `priceRub`), `verdict(price, low)`, `classify_plati_item`, `activation_regions`.
- `wishlist.rs` — `Wishlist { items: Vec<WishItem>, settings: ShopSettings, schemaVersion }` file `<data>/shop/wishlist.json` via `hex_store::persist` helpers if usable, else own atomic write. Functions: `add`, `remove`, `record_price(appid, region, Money, at)` (history only for wishlist items), `yearly_low(item, region)`, `check_drops(&mut self, new_prices) -> Vec<Drop>`, `import_steam(steamid, http)`.
- `service.rs` — `ShopService { http: Arc<dyn Http>, cache: Cache, providers, state: Mutex<Wishlist>, region… }` — the one object `hex-app` holds. Methods (all blocking; names mirror commands in section 3): `store_home(region)`, `free_games()`, `specials(region)`, `search(term, region)`, `game_page(key, ctx)`, `wishlist()`, `wishlist_add/remove`, `import_steam_wishlist(steamid)`, `check_price_drops() -> DropReport`, `settings()/set_settings()`, `refresh_rates()`.
- `lib.rs` — `pub use` of service + types; `ShopService::open(paths: &Paths) -> ShopService`; `ShopService::with_http(paths, Arc<dyn Http>)` for tests.

### Ownership, regions, rules (implemented in `offers.rs` / `service.rs`)
- Settings `ShopSettings { region: String /* ISO-3166 alpha-2, default "RU" */, currency: "RUB" fixed in v1, hideRiskySellers: bool (default true), notifyToast: bool (default false) }` stored in `wishlist.json` (not in the global Settings struct: no change to hex-core `Settings`/mock settings). Region -> Steam `cc` lowercased; Epic `country`; GOG `countryCode`; currency code for GOG/Steam is whatever the response says, converted to RUB with CBR when it is not RUB (then `approx=true`).
- Item key: `StoreKey = "steam:<appid>"` for Steam-known games; `"epic:<offerId>"` for Epic free games; `"gog:<slug>"`. Wishlist is keyed by `steam:<appid>` only (v1); other stores' items are added through search results that carry a steam appid, or Epic free items show only in "Бесплатно".
- Buyable-by-region: Steam price in the user's `cc` is `buyable=true`. Steam prices in other regions are `buyable=false` (reference only) and are never `best`, never in deals. GOG price returned for the user's countryCode is buyable. Plati offer is buyable only if `type in {key,gift}` and the offer's activation regions contain the user's region, or are `GLOBAL`/`РФ+СНГ` aliases covering it (RU -> `RU|CIS|СНГ|РФ|Россия|Global|Worldwide`). If regions cannot be parsed: `regions=[]`, `buyable=false`, shown under "регион не указан" and excluded from `best`.
- Ownership: `shop.rs` builds the owned set from `Store::games()` (`owned == true`): ids `steam:<appid>` match `steam:<appid>` directly; for others `normalize_title(g.title) == normalize_title(item.title)`. Result `Ownership { owned: bool, gameId: Option<String>, installed: bool }`. An owned game is not offered for purchase anywhere (no best price; the page shows only the library block, price rows collapse to "справка").
- Currency: `Price { money, rub: Option<i64>, approx: bool, fetchedAt, stale }` — `rub` for non-RUB sources via CBR rate; `approx=true` then; `Rates.date` is returned in `StoreHome.ratesDate` and shown "≈ по курсу ЦБ от 12.12.2026". Age: UI shows "обновлено N мин назад" from `fetchedAt`; `stale` greys the row.
- Local yearly low: `history[region] = [{at, minor}]` per wishlist item, one point per price change (dedupe equal consecutive, prune > 400 days). `low = min(minor over last 365 d)`; verdict `goodPrice` when `current <= low * 1.05` and at least 2 points exist and the span of the history >= 14 days (otherwise `unknown`); `atLow` when `current <= low`. History is recorded only for games on the wishlist and only from the day they were added (and the first check after add records the first point).

## 2. Wire types (Rust `hex_shop::types`, mirrored by mock.js)

```ts
type Money = { minor: number; currency: string };            // minor units
type Price = { money: Money; rub: number|null; approx: boolean; fetchedAt: number; stale: boolean;
               initial: Money|null; discountPercent: number };  // initial = price before discount, null if none
type Verdict = 'goodPrice' | 'atLow' | 'normal' | 'unknown';
type Offer = {                       // one row in the page's price list
  provider: 'steam'|'gog'|'epic'|'plati';
  type: 'key'|'gift'|'official';     // explicit item type shown to the user
  title: string; url: string;        // opens in the browser (open_external), plati: "Открыть на plati.ru ↗"
  price: Price; buyable: boolean; regions: string[];
  seller?: { name: string; goodShare: number; sold: number }  // plati only; goodShare 0..1
  hidden?: false };                  // risky rows are not sent unless includeHidden
type StoreItem = { key: string; title: string; image: string|null; hero: string|null;   // https image urls (allow-listed CDNs)
                   steamAppId: number|null; price: Price|null; free: boolean;
                   ownership: Ownership; inWishlist: boolean };
type Ownership = { owned: boolean; gameId: string|null; installed: boolean };
type WishItem = StoreItem & { addedAt: number; priceNow: Price|null; low: Money|null; verdict: Verdict;
                              dropped: boolean /* cheaper than at the previous check or than when added */; droppedFrom: Money|null };
type FreeGame = { key: string; title: string; image: string|null; endsAt: number|null; startsAt: number|null;
                  state: 'now'|'upcoming'; url: string /* Epic page */; store: 'epic'; ownership: Ownership };
type Deal = { item: StoreItem; discountPercent: number; endsAt: number|null; source: 'steamSpecial'|'wishlist' };
type StoreHome = { region: string; ratesDate: string|null; hero: Hero|null; badge: boolean;
                   wishlist: WishItem[]; free: FreeGame[]; deals: Deal[]; steamSignedIn: boolean; updatedAt: number; offline: boolean };
type Hero = { kind: 'wishlistDrop'|'yearLow'|'freeGame'; item: StoreItem|null; free: FreeGame|null; text: string /* i18n key + params resolved in UI */ };
type StorePage = { key: string; title: string; image: string|null; hero: string|null; description: string|null;
                   ownership: Ownership; inWishlist: boolean;
                   best: Offer|null;                    // block 2: best buyable offer for the region (never regional/reference)
                   steam: Offer|null; low: Money|null; verdict: Verdict;   // block 3
                   plati: { offers: Offer[]; hiddenCount: number; note: 'noData'|'ok'|'unavailable'|'off' };  // block 4 ('off': plati.ru switched off, no block)
                   official: Array<{ store: 'gog'|'epic'|'ea'|'ubisoft'|'xbox'; offer: Offer|null; note: 'noData'|null }>;  // a switched-off source has no row
                   regions: Array<{ region: string; price: Price }>;    // block 5, buyable=false, reference only
                   ratesDate: string|null; settings: ShopSettings };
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
type DropReport = { drops: Array<{ key: string; title: string; from: Money; to: Money }>; newFree: string[] /*keys*/; badge: boolean };
```
Block 2 (`best`) = lowest `price.rub` among `buyable` offers (Steam in region, GOG in region, plati key/gift whose regions cover the user's). The UI labels it with `offer.type` ("ключ" / "гифт" / "официально").

## 3. Tauri commands (crates/hex-app/src/shop.rs; registered in `main.rs` `generate_handler!` as `shop::<name>`)

`AppState` gets one new field `pub shop: Arc<hex_shop::ShopService>` created in `AppState::init` with `hex_shop::ShopService::open(store.paths())`. Owned-set / steam id come inside each command, NOT inside hex-shop (it stays free of hex-accounts):
```rust
fn owned_snapshot(state:&AppState)->Vec<OwnedRef /*{id,title,installed,source}*/>   // from store.lock().games() where owned
fn steam_id(app:&AppHandle)->Option<String>                                          // accounts.credential(Source::Steam).and_then(|c| c.user_id); None unless signed in
```
All commands `async fn x(app: AppHandle, ...) -> Result<T, String>`, work inside `tauri::async_runtime::spawn_blocking`; the store mutex is held only to copy the owned snapshot.

| command | args | returns |
|---|---|---|
| `shop_home` | `{}` | `StoreHome` (cached-first: returns what is on disk at once; refresh in background emits `shop-changed`) |
| `shop_free` | `{}` | `FreeGame[]` |
| `shop_deals` | `{}` | `Deal[]` |
| `shop_search` | `{ term: string }` | `StoreItem[]` (Steam storesearch in the region, `ownership` filled, max 12, term >= 2 chars) |
| `shop_page` | `{ key: string, title?: string }` | `StorePage` (`key` = `steam:<appid>`; for `gog:`/`epic:` keys: title-driven, fields `steam`/`low` null) |
| `shop_wishlist` | `{}` | `WishItem[]` |
| `shop_wishlist_add` | `{ key: string, title: string }` | `WishItem` |
| `shop_wishlist_remove` | `{ key: string }` | `()` |
| `shop_wishlist_import_steam` | `{}` | `{ added: number, total: number, status: 'ok'|'notSignedIn'|'privateOrEmpty'|'failed' }` (steamid from `steam_id`; owned games are skipped) |
| `shop_get_settings` / `shop_set_settings` | `{}` / `{ settings: ShopSettings }` | `ShopSettings` (region normalised to 2 uppercase letters, offered list and Steam currency per country = `offers::STEAM_REGIONS`, mirrored in `ui/js/regions.js`; a first start takes the computer's country when it is in that list; `currency` empty or 3 letters; changing the region clears nothing, caches are keyed by region) |
| `shop_open_external` | `{ url: string }` | `()` — only `https://` URLs whose host is in {`store.epicgames.com`, `store.steampowered.com`, `www.gog.com`, `plati.market`, `plati.io`}; opens with `state.launch.run_untracked(&LaunchCmd::uri(url))` (same path as `open_store_download`) |
| `shop_rates` | `{}` | `{ date, fetchedAt, perRub: { [code]: number } } \| null` (CBR, RUB per unit; the "show prices in" setting converts with it in the UI) |
| `shop_badge` | `{}` | `boolean` (cheap, cache only) |
| `shop_mark_seen` | `{}` | `()` clears the badge (called when the Store tab is opened) |

Events (`app.emit`): `shop-changed` (payload `{ what: 'home'|'wishlist'|'free'|'badge' }`), `shop-badge` (payload `boolean`).
Background: `shop::start_background(app)` called in `main.rs` next to `accounts::start_background_sync`: thread, first run after 20 s, then every 6 h (`HEX_NO_SHOP=1` disables): `refresh_rates`, wishlist prices for the region (batched <=100 appids per `appdetails` call, spaced by `RateGate`), `free_games`, `check_price_drops` -> set `badge` (persisted in `wishlist.json` as `badgeSince`), emit `shop-badge`. Optional toast: if `notifyToast`, a Windows toast via `winrt-notification` is deferred (not in v1; the setting exists but is hidden in UI until implemented). Never runs when `state.prepare_running` or the wizard is open (`!setup_done`).

## 4. UI

### Routes / state (`state.js`)
New fields: `homeTab: 'games'|'store'` (replaces `tab` as the top tab; keep `tab` for old persisted code paths? NO: remove `tab`, `tabLaunchers()` stays for the library chip), `storeTab: 'wishlist'|'free'|'deals'`, `storePageKey: string|null`, `store: StoreHome|null`, `storeBadge: boolean`, `shopSettings: ShopSettings|null`. `screen` gains `'store'` and `'storepage'`: `screen==='home'` renders the Games tab; Store tab = `screen==='store'`; `pageFrom` may now be `'store'`/`'search'`. Top tabs set `screen` (Games -> `'home'`, Store -> `'store'`); `state.tab` no longer exists. `SPECIAL_STORE` launcher tile is removed from `buildEntries()` (home.js) and `row.js` (the `bag` tile); the "open launcher" action stays reachable via `launcherMenuItems()` in the library source chip menu (item "Открыть <Launcher>").
Persisted view: `currentSettings()` writes `view: 'home'|'library'` as before; store screens are not persisted (open on Games). The setting `launcher` (library filter) is unchanged and now is the "Источник" chip.
Hash routes (mock/design time, `hashstate.js`): `#store/wishlist`, `#store/free`, `#store/deals`, `#storepage/steam:1245620`, `#search/<text>`; `&keys=` replay unchanged. Existing `#home/<tab>/<n>` keeps working with the tab argument ignored.

### Files to add
- `js/views/store.js` — `mountStore(root)`: hero + sub-tabs (`.stabs`: Желаемое · Бесплатно · Скидки) + a horizontal/ grid list of cards. Returns `{ command(cmd), refresh() }`.
- `js/views/storepage.js` — `mountStorePage(root)`: the 5-block page, vertical focusable list. Returns `{ command(cmd), open(key) }`.
- `js/parts/storecard.js` — `createStoreCard(item|free|deal)` => square tile (art via `<img src=https url>`, fallback gradient via `fillFace`-like helper), title, price line (`₽`, old price struck, `-NN%`), owned mark.
- `js/parts/priceline.js` — `priceText(price)` ("≈ 3 599 ₽", `fmt` using `Intl.NumberFormat('ru-RU')`), `ageText(fetchedAt)` ("обновлено 12 мин назад", i18n plural), `stale` class.
- `js/shop.js` — state glue: `loadStore()` (calls `api.shopHome()`, sets `state.store`, `storeBadge`), `openStorePage(key,title)`, `toggleWish(item)`, `openExternal(url)`, listens to `shop-changed`/`shop-badge`.
- `css/store.css` — all store styling, sizes in `calc(N * var(--u))`, no colour accents (white/greys only; discount shown as white pill with dark text, "owned" as a dim check icon). Linked in `index.html`; `<section id="store" class="screen store">` and `<section id="storepage" class="screen storepage">` added next to `#page`.

### Files to change
- `parts/topbar.js`: tabs = `[{id:'home',label:t('tab.games')},{id:'store',label:t('tab.store')}]` with a `.tab .dot` badge (CSS circle 14u, white) when `state.storeBadge`; click => `set({ screen })`; `tabs.inert` only for page screens; `moveLine` unchanged. Active tab by `screen`. Heading (`h1`) shows library title on `library`, hidden on store screens like home. `cycleTab` in `input.js` (LB/RB, Ctrl+arrows): home<->store, or sub-tabs inside the store when focus is in the store zone (see below).
- `views/home.js`: remove `SPECIAL_STORE` entry, `state.tab` references (use all non-hidden games), subscribe to `screen` instead of `tab`; `fillInfo` else-branch drops the launcher text.
- `state.js`: `homeGames()` = all games (no tab filter); `libraryGames()` unchanged (already has `launcher` filter); remove `tabLaunchers` use from topbar but keep export for library.
- `views/library.js`: the existing `dropLaun` becomes `Источник: Все/Steam/...` (`lib.launcher` -> `'Источник'`/`'Source'`); each `.lcell` gets a small `.src` mark (launcher glyph via `parts/launchermark.js`) only here (in `grid.js` `renderGrid(grid, list, { showSource })`; home and search do not pass it). Menu gets an extra last item "Открыть <лаунчер>" when a source is selected.
- `views/search.js`: two sections. `run()`: `libList = searchGames(q)`; `shopList` from `api.shopSearch(q)` debounced 300 ms (only when `q.length>=2`, race-guarded by a counter); items already owned (`ownership.owned`) are dropped from `shopList` and shown as part of `libList` (by `gameId`). Render: header "В библиотеке" + grid, header "В магазине" + grid (store cards with price). Focus list is the concatenation; `fi` indexes into it; Enter on a library item = `openGame`, on a store item = `openStorePage(key)` (closing the overlay, `pageFrom:'search'` -> Esc returns to the screen that was open). Empty store section shows "Нет в магазине" only after the request ended; offline => section hidden.
- `api.js`: add wrappers `shopHome, shopFree, shopDeals, shopSearch(term), shopPage(key,title), shopWishlist, shopWishlistAdd(key,title), shopWishlistRemove(key), shopWishlistImportSteam, shopGetSettings, shopSetSettings(settings), shopOpenExternal(url), shopBadge, shopMarkSeen`, and `onShopChanged(fn)`, `onShopBadge(fn)`. `imgUrl()` already passes through `https:`.
- `mock.js`: implement all `shop_*` commands (same names/shapes as section 2/3) with deterministic data, see below; emit `shop-changed` after wishlist add/remove; `shop_wishlist_import_steam` returns `{status:'privateOrEmpty'}` when `#nosteam` in hash else `{added:3,...}`; `shop_open_external` no-op; `?empty`/`#shopempty` hash flags give empty wishlist; `#offline` makes `shop_home` return `offline:true` and empty lists; `#plati-none` makes `plati.note='noData'`.
- `main.js`: mount `store`, `storepage`; `screens` map gets `store`, `storepage`; `mountInput({ home, page, library, search, settings, store, storepage, wizard })`; call `loadStore()` after boot (not blocking); `keys.has('screen')` + `state.screen==='store'` triggers `store.refresh()` and `shop_mark_seen`.
- `input.js`: `ZONES.store = ['#topbar','#store-tabs']`, `ZONES.storepage = []` (page, like `page`); topbar hidden on `storepage` via CSS `[data-screen="storepage"] .topbar` same as `page`. `cycleTab`: `screen==='home'|'store'` => switch top tab; with focus in `#store-tabs` => sub-tab. Wheel: `storepage` + wheel up at top => back, like `page`. `Back` on `store` => `set({screen:'home'})`; on `storepage` => `set({screen: state.storeFrom || 'store'})` (add `storeFrom`).
- `i18n.js` (RU + EN, both tables): `tab.games` Игры/Games, `tab.store` Магазин/Store, `lib.source` Источник/Source, `store.wishlist` Желаемое/Wishlist, `store.free` Бесплатно/Free, `store.deals` Скидки/Deals, `store.heroDrop` "Подешевело: {title}", `store.heroLow` "Минимум за год: {title}", `store.heroFree` "Бесплатно: {title}", `store.emptyWish` "В списке желаемого пока ничего нет", `store.importSteam` "Импорт из Steam", `store.addSearch` "Добавить через поиск", `store.importPrivate` "Профиль Steam закрыт или список пуст", `store.claimEpic` "Забрать в Epic ↗", `store.freeUntil` "до {date}", `store.freeSoon` "Скоро бесплатно", `store.noFree` "Сейчас бесплатных игр нет", `store.noDeals` "Скидок для вашего региона нет", `store.owned` "В библиотеке", `store.play`/`store.install` reuse `play.*`, `store.best` "Лучшая цена для вашего региона", `store.typeKey` ключ/key, `store.typeGift` гифт/gift, `store.typeOfficial` "официально", `store.steamPrice` "Цена в Steam ({region})", `store.goodPrice` "Сейчас хорошая цена", `store.yearLow` "Минимум за год: {price}", `store.noHistory` "История цены копится с момента добавления в желаемое", `store.platiTitle` "Предложения на plati.ru", `store.openPlati` "Открыть на plati.ru ↗", `store.regions` "Другие регионы Steam — для справки (нельзя купить с аккаунта {region})", `store.noData` "нет данных", `store.platiNoData` "plati.ru не ответил", `store.hiddenOffers` "Скрыто сомнительных предложений: {n}", `store.age` "обновлено {n} мин назад" (+ `ч`/`дн`), `store.rates` "≈, курс ЦБ от {date}", `store.sold` "продаж: {n}", `store.sellerGood` "{p}% положит.", `store.addWish`/`store.removeWish` "В желаемое"/"Убрать из желаемого", `store.region` "Регион магазина", `store.offline` "Нет связи — показаны сохранённые данные", `search.inLibrary` "В библиотеке", `search.inStore` "В магазине", `search.storeNone` "В магазине ничего нет", `settings.shop` "Магазин". `views/settings.js`: new section "Магазин" with a "Регион магазина" selector (RU default; options RU, KZ, BY, UA, TR, AR, US, EU(DE), PL; value `shopSettings.region`) and the toggle `hideRiskySellers`; saved via `shopSetSettings`.

### Layout and focus model (design units on 2560x1440; follow home/library styling)
- Store screen (`#store`): top tabs from the topbar (zone 0); under it the hero strip (`calc(420*u)` high, left 230u margin like home): big art (hero image of the item, tinted scrim as in `background.js`), one line text, primary button (wishlist drop/low => "Открыть", free => "Забрать в Epic ↗"). Below: `#store-tabs` zone with 3 text sub-tabs (same look as `.tab`, smaller 40u, underline). Content under it: `.sgrid` of square tiles (like `.lib-grid`, `COLS` shared with grid.js) for Желаемое/Скидки; Бесплатно is a row of wide cards (2 columns) with date and the Epic button. All scrolls vertically inside `.lib-scroll`-style container.
- Focus order (store): zone `#topbar` (Игры, Магазин) <-> hero button <-> `#store-tabs` <-> grid. `up` from first grid row goes to sub-tabs; from sub-tabs to the hero button (if any), then to the top tabs. Arrows move one cell; `Enter` opens the item page (or, on a free card, the Epic button is its own focus step: `right` from the card focuses `Забрать`, Enter opens). `Esc/B` = back to Games. `X`/menu on a card: menu "Открыть", "В желаемое/Убрать", "Открыть в магазине ↗". `Y`/Ctrl+F: search (shared). LB/RB: sub-tab when focus is below the top tabs else top tab.
- Store page (`#storepage`): left column art + title + ownership/primary action (big button, ring like `.play`), right column scrolls the five blocks as focusable rows (`button.srow`): arrows `up/down` move between rows, `Enter` on an offer row opens its URL via `shopOpenExternal`, on the "regions" header toggles collapse (collapsed by default), on the wishlist button toggles. `Esc/B` back. Ownership: owned => the primary button is `Играть`/`Установить` (`play`/`install` from actions.js with `ownership.gameId`), block 2-5 collapsed under "Справка", no buy button.
- Dot badge: `.tab .dot` absolutely positioned top-right of the "Магазин" tab (`calc(16*u)` circle, `#fff`).
- Reduced-motion / `html.kbd` ring rules reuse existing classes (`.ringable`, `.ring`).

### Mock data (mock.js)
`shopData`: region RU, rates date `12.12.2026`. Wishlist 5 items: ELDEN RING (steam:1245620, 3599 ₽, was 3999, `dropped:true`), Hades II, Hollow Knight: Silksong (owned? no), Black Myth: Wukong (in mock library as installed => `ownership.owned`), Alan Wake 2; one item with `verdict:'atLow'`, one `goodPrice`, one `unknown`. Free: 2 Epic games now (end date 7 days ahead) + 1 upcoming (Mystery Game). Deals: 8 items (3 Steam specials with `endsAt`, 2 wishlist-discounted). `shop_page` returns a full `StorePage` for any key: `best` = plati key 3 150 ₽ (type key, RU-CIS region), `steam` 3 599 ₽, `low` 3 199 ₽, `plati.offers` 4 rows (key x2, gift x1, one with 91% share) + `hiddenCount: 3`, `official` rows GOG with price for keys that have one and ea/ubisoft/xbox `noData`, `regions` TR/AR/US/KZ with prices. `shop_search` filters a pool of 20 titles by substring and sets `ownership` for titles in the mock library. Art: reuse `art()` SVG data URIs.

## 5. Order of work (agents, one commit each, all must build: `cargo build -p hex-shop`, `cargo test -p hex-shop`, then `cargo build -p hex-app`)
1. `hex-shop` core: net/money/cache/types/wishlist/offers + unit tests with `FakeHttp` fixtures taken from the verified responses (Steam price, storesearch, specials, Epic free with discountPercentage 0, CBR cp1251, Plati item, GOG product).
2. Providers + service + `hex-app/src/shop.rs` + commands in `main.rs` + CSP + background thread.
3. UI: topbar/home/state/library/search/input/i18n changes (Games tab, source chip, search split).
4. UI: store.js, storepage.js, storecard/priceline, store.css, mock.js, settings section, hashstate routes; browser check with mock (`#store/wishlist`, `#storepage/steam:1245620`) at 2560x1440 and a small window.
5. Integration review: all strings RU/EN, no network on the UI thread, `HEX_NO_SHOP=1`, allow-list tests (`allowed("https://plati.market@evil")` false, `plati.market.evil.com` false, http:// false), release notes.

## 6. Non-goals / risks
- No purchase inside the app; every buy button opens the browser. No logins to any shop. No price scraping of protected sites (Epic/Xbox/EA/Ubisoft prices: "нет данных").
- Plati's search is fuzzy and not an official price API: results can be wrong editions; matching and the deny-list reduce but not remove this, hence "для справки/проверьте на сайте" wording and the trust filter. If the endpoint breaks, the block shows `store.platiNoData` and `best` falls back to Steam/GOG.
- Steam `featuredcategories` specials are a curated set (~10 items): that is the intended size of "Скидки".
- Steam appdetails `price_overview` returns USD for an unsupported cc: guard by comparing the currency with the expected one for the region (map: RU RUB, KZ KZT, TR TRY (Steam uses USD for TR since 2023: then treated as reference-only), UA UAH, BY->none (Steam has no BYN: treat as reference), US USD, EU EUR, PL PLN); mismatch => the price is not `buyable`.
