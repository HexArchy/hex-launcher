//! Wire types (camelCase JSON, money as minor units). Mirrored by `ui/js/mock.js`.

use crate::money::Money;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Price {
    pub money: Money,
    pub rub: Option<i64>,
    pub approx: bool,
    pub fetched_at: i64,
    pub stale: bool,
    /// Price before the discount; `None` when not discounted.
    pub initial: Option<Money>,
    pub discount_percent: u32,
    /// When the discount ends (Steam only, and only when it is known and still ahead).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    GoodPrice,
    AtLow,
    Normal,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Steam,
    Gog,
    Epic,
    Plati,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OfferKind {
    Key,
    Gift,
    Official,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seller {
    pub name: String,
    /// Share of positive reviews, 0..1.
    pub good_share: f64,
    pub sold: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub provider: Provider,
    #[serde(rename = "type")]
    pub kind: OfferKind,
    pub title: String,
    pub url: String,
    pub price: Price,
    pub buyable: bool,
    pub regions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub seller: Option<Seller>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ownership {
    pub owned: bool,
    pub game_id: Option<String>,
    pub installed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreItem {
    pub key: String,
    pub title: String,
    pub image: Option<String>,
    pub hero: Option<String>,
    pub steam_app_id: Option<u32>,
    pub price: Option<Price>,
    pub free: bool,
    pub ownership: Ownership,
    pub in_wishlist: bool,
    /// Not released yet (known only for items looked up for it: search hits and recent pages without a price).
    #[serde(default)]
    pub coming_soon: bool,
    #[serde(default)]
    pub release_at: Option<i64>,
    /// How exact `release_at` is for a game that is not out: `day` | `month` | `quarter` | `year` (Steam gives the last day of the span).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_by: Option<String>,
    /// Not what was typed into the search but close to it: the store knows no game of that name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guess: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WishItem {
    #[serde(flatten)]
    pub item: StoreItem,
    pub added_at: i64,
    pub price_now: Option<Price>,
    pub low: Option<Money>,
    pub verdict: Verdict,
    pub dropped: bool,
    pub dropped_from: Option<Money>,
    /// "Ждать ≤ N" and whether the price is at or below it now.
    pub target: Option<Money>,
    pub target_hit: bool,
    /// Free to keep right now (Epic's giveaway, or 0 on Steam).
    #[serde(default)]
    pub free_now: Option<WishFree>,
    /// The discount is counted from a price Hex never saw, or this is the usual price.
    #[serde(default)]
    pub inflated: bool,
}

/// Where a wishlist game can be taken for free.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WishFree {
    /// Key of the giveaway (`epic:...`), or the game's own key.
    pub key: String,
    pub url: String,
    pub ends_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FreeState {
    Now,
    Upcoming,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeGame {
    pub key: String,
    pub title: String,
    pub image: Option<String>,
    pub ends_at: Option<i64>,
    pub starts_at: Option<i64>,
    pub state: FreeState,
    /// Epic store page (empty for the "Mystery Game" placeholder).
    pub url: String,
    pub store: String,
    pub ownership: Ownership,
    /// Epic's untitled placeholder: the UI shows "Загадочная игра" and no link.
    #[serde(default)]
    pub mystery: bool,
    /// The same title is on the wishlist.
    #[serde(default)]
    pub in_wishlist: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DealSource {
    SteamSpecial,
    Wishlist,
    /// A well-reviewed discounted game from the catalogue.
    Pick,
}

/// Why a deal is worth a look (one per tile).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DealReason {
    Target,
    Wishlist,
    Low,
    Taste,
    Rating,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub item: StoreItem,
    pub discount_percent: u32,
    pub ends_at: Option<i64>,
    pub source: DealSource,
    /// The discount against the prices Hex saw (never above `discount_percent`).
    #[serde(default)]
    pub real_discount: u32,
    #[serde(default)]
    pub score: Option<u32>,
    #[serde(default)]
    pub reason: Option<DealReason>,
}

impl Deal {
    pub(crate) fn new(item: StoreItem, source: DealSource, ends_at: Option<i64>) -> Deal {
        let d = item.price.as_ref().map_or(0, |p| p.discount_percent);
        Deal { item, discount_percent: d, ends_at, source, real_discount: d, score: None, reason: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeroKind {
    WishFree,
    TargetHit,
    WishlistDrop,
    YearLow,
    FreeGame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hero {
    pub kind: HeroKind,
    pub item: Option<StoreItem>,
    pub free: Option<FreeGame>,
    /// i18n key (`store.heroDrop` / `store.heroLow` / `store.heroFree`); the UI fills `{title}`.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreHome {
    pub region: String,
    pub rates_date: Option<String>,
    pub hero: Option<Hero>,
    pub badge: bool,
    pub wishlist: Vec<WishItem>,
    pub free: Vec<FreeGame>,
    pub deals: Vec<Deal>,
    pub steam_signed_in: bool,
    /// When the shown data was fetched.
    pub updated_at: i64,
    /// No store answered the last refresh.
    pub offline: bool,
    /// The stores that did not answer the last refresh (`steam`, `epic`).
    #[serde(default)]
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlatiNote {
    NoData,
    Ok,
    Unavailable,
    /// plati.ru is off in the price sources (outside the CIS by default): no request, no block on the page.
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatiBlock {
    pub offers: Vec<Offer>,
    pub hidden_count: u32,
    pub note: PlatiNote,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialRow {
    pub store: String,
    pub offer: Option<Offer>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionPrice {
    pub region: String,
    pub price: Price,
}

/// How much of a store page is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageAsk {
    /// Everything in one answer, the other regions too: for a page that does not ask for them by itself.
    Whole,
    /// Without the other regions: five calls to Steam fewer, see `ShopService::regions`. A shop that takes too long is named in
    /// `StorePage::pending` and announced when it has answered.
    Short,
    /// What is on the disk, at once: no request, and nothing is written down.
    Disk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorePage {
    pub key: String,
    pub title: String,
    pub image: Option<String>,
    pub hero: Option<String>,
    pub description: Option<String>,
    pub ownership: Ownership,
    pub in_wishlist: bool,
    /// The user marked it "не интересует".
    #[serde(default)]
    pub ignored: bool,
    pub best: Option<Offer>,
    pub steam: Option<Offer>,
    pub low: Option<Money>,
    pub verdict: Verdict,
    pub plati: PlatiBlock,
    pub official: Vec<OfficialRow>,
    pub regions: Vec<RegionPrice>,
    pub rates_date: Option<String>,
    pub settings: ShopSettings,
    /// Genres, tags, score, date, languages, Deck (None when Steam gave nothing).
    pub info: Option<GameInfo>,
    /// Prices Hex itself saw (region currency), oldest first.
    pub history: Vec<HistoryPoint>,
    /// When the last of them was confirmed.
    #[serde(default)]
    pub history_seen_at: i64,
    /// When the lowest price was last in force.
    #[serde(default)]
    pub low_at: Option<i64>,
    /// See `WishItem::inflated`.
    #[serde(default)]
    pub inflated: bool,
    pub history_currency: Option<String>,
    pub target: Option<Money>,
    /// Shops (`steam`, `gog`, `epic`, `plati`) whose answer is not in this page yet: `best` may still change.
    #[serde(default)]
    pub pending: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub at: i64,
    pub minor: i64,
}

/// One entry of the static sale calendar (`extras::upcoming_sales`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleEvent {
    /// Stable id; the UI names it through i18n (`sale.<id>`).
    pub id: String,
    pub store: String,
    pub starts_at: i64,
    pub ends_at: i64,
    /// Dates announced in advance; the store may shift them.
    pub approx: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopSettings {
    pub region: String,
    pub hide_risky_sellers: bool,
    pub notify_toast: bool,
    /// GOG catalogue rows (public catalog.gog.com, no key).
    pub gog_catalog: bool,
    /// Epic catalogue rows (unofficial graphql, may stop working): off by default, fails quietly.
    pub epic_catalog: bool,
    /// Currency prices are shown in (ISO code with a CBR rate, or `RUB`); empty = as before: rubles where a rate exists.
    pub currency: String,
    /// Price sources the user switched by hand; an untouched one (`None`) follows the region (see [`PriceSources::auto`]).
    pub sources: PriceSources,
    /// The sources in effect now (hand choice, else the region's default). Filled for the UI; ignored when read back.
    #[serde(skip_deserializing)]
    pub active: SourceFlags,
    /// The language of the interface, put in by the service.
    #[serde(skip)]
    pub ui_lang: Option<hex_core::Lang>,
}

impl Default for ShopSettings {
    fn default() -> Self {
        ShopSettings {
            region: "RU".into(),
            hide_risky_sellers: true,
            notify_toast: false,
            gog_catalog: true,
            epic_catalog: false,
            currency: String::new(),
            sources: PriceSources::default(),
            active: PriceSources::auto("RU"),
            ui_lang: None,
        }
    }
}

/// Where game-page prices come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Steam,
    Gog,
    Epic,
    Plati,
}

/// A hand choice per source; `None` = automatic for the region.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PriceSources {
    pub steam: Option<bool>,
    pub gog: Option<bool>,
    pub epic: Option<bool>,
    pub plati: Option<bool>,
}

/// On / off of every source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceFlags {
    pub steam: bool,
    pub gog: bool,
    pub epic: bool,
    pub plati: bool,
}

impl PriceSources {
    /// Defaults of a region: Steam and GOG everywhere; plati.ru (a CIS key marketplace) only in the CIS; Epic everywhere except
    /// Russia and Belarus, where the Epic store does not sell.
    pub fn auto(region: &str) -> SourceFlags {
        let r = region.trim().to_ascii_uppercase();
        SourceFlags { steam: true, gog: true, epic: !matches!(r.as_str(), "RU" | "BY"), plati: crate::offers::is_cis(&r) }
    }
}

impl ShopSettings {
    /// Is a price source on (the hand choice, else the region's default)?
    pub fn source_on(&self, s: Source) -> bool {
        let auto = PriceSources::auto(&self.region);
        match s {
            Source::Steam => self.sources.steam.unwrap_or(auto.steam),
            Source::Gog => self.sources.gog.unwrap_or(auto.gog),
            Source::Epic => self.sources.epic.unwrap_or(auto.epic),
            Source::Plati => self.sources.plati.unwrap_or(auto.plati),
        }
    }

    /// The language for names of games: that of the interface when it is one of the newer ones, else Russian (Steam falls back to English).
    pub fn names_lang(&self) -> &'static str {
        self.ui_lang.filter(|l| l.is_newer()).unwrap_or(hex_core::Lang::Ru).code()
    }

    /// Fills `active` from the region and the hand choices.
    pub fn with_active(mut self) -> ShopSettings {
        self.active = SourceFlags {
            steam: self.source_on(Source::Steam),
            gog: self.source_on(Source::Gog),
            epic: self.source_on(Source::Epic),
            plati: self.source_on(Source::Plati),
        };
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropInfo {
    pub key: String,
    pub title: String,
    pub from: Money,
    pub to: Money,
    /// The target price was reached (`from` is then the target).
    #[serde(default)]
    pub target: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropReport {
    pub drops: Vec<DropInfo>,
    /// Wishlist games that became free (announced once per giveaway; `to` is 0).
    #[serde(default)]
    pub wish_free: Vec<DropInfo>,
    pub new_free: Vec<String>,
    /// Wishlist games that came out: (key, title), told once.
    #[serde(default)]
    pub released: Vec<(String, String)>,
    pub badge: bool,
}

impl DropReport {
    pub(crate) fn join(&mut self, next: DropReport) {
        self.drops.extend(next.drops);
        self.wish_free.extend(next.wish_free);
        self.new_free.extend(next.new_free);
        self.released.extend(next.released);
        self.badge = next.badge;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    Ok,
    NotSignedIn,
    PrivateOrEmpty,
    /// The pasted text is not a profile link / id / name (or the name does not exist).
    BadLink,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub added: u32,
    pub total: u32,
    pub status: ImportStatus,
}

/// A game the user owns (from the library), as the app passes it in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedRef {
    pub id: String,
    pub title: String,
    pub installed: bool,
}

/// Library snapshot used to answer "do I own this?".
#[derive(Debug, Clone, Default)]
pub struct Owned {
    list: Vec<OwnedRef>,
    /// Steam appids of the most played games, most played first (what deals are matched to).
    pub taste: Vec<u32>,
    by_title: std::collections::HashMap<String, usize>,
    by_id: std::collections::HashMap<String, usize>,
}

impl Owned {
    pub fn new(list: Vec<OwnedRef>) -> Owned {
        let mut by_title = std::collections::HashMap::new();
        let mut by_id = std::collections::HashMap::new();
        for (i, o) in list.iter().enumerate() {
            let n = hex_store::normalize_title(&o.title);
            if !n.is_empty() {
                by_title.entry(n).or_insert(i);
            }
            by_id.insert(o.id.clone(), i);
        }
        Owned { list, taste: Vec::new(), by_title, by_id }
    }

    /// Match by store id first (`steam:<appid>` is a library id too), then by normalised title.
    pub fn check(&self, key: &str, title: &str) -> Ownership {
        let hit = self.by_id.get(key).or_else(|| self.by_title.get(&hex_store::normalize_title(title)));
        match hit.map(|&i| &self.list[i]) {
            Some(o) => Ownership { owned: true, game_id: Some(o.id.clone()), installed: o.installed },
            None => Ownership::default(),
        }
    }
}

// -- catalogue (Steam IStoreQueryService, no key) --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogSort {
    #[default]
    Popular,
    New,
    Discount,
    Rating,
    /// The service cannot sort by price: this orders each loaded page by price (cheapest first).
    Price,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuLang {
    #[default]
    Any,
    Interface,
    Voice,
    Subtitles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeckFilter {
    #[default]
    Any,
    /// Verified or playable.
    Playable,
    Verified,
}

/// Everything the "Фильтры" sheet can set. `max_price` is in minor units of the region's currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CatalogQuery {
    pub sort: CatalogSort,
    /// Raw offset into the service's list (a page's `next_start`).
    pub start: u32,
    pub tags: Vec<u32>,
    pub max_price: Option<i64>,
    pub min_discount: u32,
    pub min_rating: u32,
    pub released_only: bool,
    /// Only unreleased games ("Скоро выйдут").
    pub coming_soon: bool,
    pub free_to_play: bool,
    pub ru: RuLang,
    pub deck: DeckFilter,
    /// Full controller support.
    pub controller: bool,
    pub hide_owned: bool,
    pub hide_ignored: bool,
    /// `ru` | `en`
    pub lang: String,
}

impl Default for CatalogQuery {
    fn default() -> Self {
        CatalogQuery {
            sort: CatalogSort::Popular,
            start: 0,
            tags: vec![],
            max_price: None,
            min_discount: 0,
            min_rating: 0,
            released_only: true,
            coming_soon: false,
            free_to_play: false,
            ru: RuLang::Any,
            deck: DeckFilter::Any,
            controller: false,
            hide_owned: false,
            hide_ignored: true,
            lang: "ru".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: u32,
    pub name: String,
}

/// A tile of the catalogue: a store item plus what the tile / filters need.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    #[serde(flatten)]
    pub item: StoreItem,
    /// Share of positive reviews, 0..100.
    pub score: Option<u32>,
    pub release_at: Option<i64>,
    pub coming_soon: bool,
    pub ignored: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    pub items: Vec<CatalogItem>,
    /// Pass as `start` to get the next page.
    pub next_start: u32,
    pub has_more: bool,
    pub total: u64,
    /// The service did not answer and nothing was cached.
    pub offline: bool,
    pub stale: bool,
}

/// Lists for the filter sheet: genres (a short curated set), all tags, and price steps for the region's currency.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMeta {
    pub genres: Vec<Tag>,
    pub tags: Vec<Tag>,
    pub currency: String,
    /// Price caps offered in the sheet, in major units (500 = 500 ₽).
    pub price_steps: Vec<i64>,
    pub offline: bool,
}

/// Rows on the front of the catalogue tab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreFront {
    pub top_sellers: Vec<CatalogItem>,
    pub new_releases: Vec<CatalogItem>,
    pub coming_soon: Vec<CatalogItem>,
    pub genres: Vec<Tag>,
    pub updated_at: i64,
    pub offline: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuSupport {
    pub interface: bool,
    pub voice: bool,
    pub subtitles: bool,
}

/// Facts shown on the store game page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfo {
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub score: Option<u32>,
    pub score_label: Option<String>,
    pub score_count: u64,
    pub release_at: Option<i64>,
    /// "Скоро выйдет" or a custom message when there is no date.
    pub release_text: Option<String>,
    /// See `StoreItem::release_by`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_by: Option<String>,
    pub coming_soon: bool,
    pub ru: RuSupport,
    /// Names of the interface languages (max 12).
    pub languages: Vec<String>,
    pub language_count: u32,
    /// 0 unknown, 1 unsupported, 2 playable, 3 verified.
    pub deck: u8,
    /// `full` | `partial` | `None`
    pub controller: Option<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
}

/// Second-screen extras of a store game.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Related {
    pub dlc: Vec<StoreItem>,
    pub demo: Option<StoreItem>,
    pub similar: Vec<CatalogItem>,
    /// Other games of the same developer (after the similar ones on the page); `developer` is its name as the store writes it.
    #[serde(default)]
    pub by_developer: Vec<CatalogItem>,
    #[serde(default)]
    pub developer: Option<String>,
    pub offline: bool,
}
