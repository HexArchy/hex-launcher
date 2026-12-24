//! hex-shop: the store behind the launcher's "Магазин" tab. Prices (Steam, GOG, Epic, plati.ru: each switchable, defaults by region), Epic free games, CBR rates,
//! a local wishlist with price history. Blocking code with a disk cache; every failure degrades to "no data".

pub mod backup;
pub mod cache;
pub mod catalog_service;
pub mod deals;
mod deals_service;
pub mod extras;
pub mod fit;
pub mod guides;
pub mod markup;
pub mod money;
pub mod net;
pub mod news;
pub mod offers;
pub mod pricebook;
pub mod providers;
pub mod service;
pub mod share;
pub mod titleart;
pub mod types;
pub mod wishlist;

pub use backup::{BackupItem, BackupMerge, ShopBackup};
pub use service::{steam_app_id, LateNews, ShopService};
pub use types::*;
