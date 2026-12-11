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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DealSource {
    SteamSpecial,
    Wishlist,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub item: StoreItem,
    pub discount_percent: u32,
    pub ends_at: Option<i64>,
    pub source: DealSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HeroKind {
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
    pub updated_at: i64,
    pub offline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlatiNote {
    NoData,
    Ok,
    Unavailable,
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
    pub best: Option<Offer>,
    pub steam: Option<Offer>,
    pub low: Option<Money>,
    pub verdict: Verdict,
    pub plati: PlatiBlock,
    pub official: Vec<OfficialRow>,
    pub regions: Vec<RegionPrice>,
    pub rates_date: Option<String>,
    pub settings: ShopSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ShopSettings {
    pub region: String,
    pub hide_risky_sellers: bool,
    pub notify_toast: bool,
}

impl Default for ShopSettings {
    fn default() -> Self {
        ShopSettings { region: "RU".into(), hide_risky_sellers: true, notify_toast: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropInfo {
    pub key: String,
    pub title: String,
    pub from: Money,
    pub to: Money,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropReport {
    pub drops: Vec<DropInfo>,
    pub new_free: Vec<String>,
    pub badge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    Ok,
    NotSignedIn,
    PrivateOrEmpty,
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
        Owned { list, by_title, by_id }
    }

    /// Match by store id first (`steam:<appid>` is a library id too), then by normalised title.
    pub fn check(&self, key: &str, title: &str) -> Ownership {
        let hit = self.by_id.get(key).or_else(|| {
            let n = hex_store::normalize_title(title);
            if n.is_empty() {
                None
            } else {
                self.by_title.get(&n)
            }
        });
        match hit.map(|&i| &self.list[i]) {
            Some(o) => Ownership { owned: true, game_id: Some(o.id.clone()), installed: o.installed },
            None => Ownership::default(),
        }
    }
}
