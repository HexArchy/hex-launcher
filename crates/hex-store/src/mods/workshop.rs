//! Steam Workshop: `steamapps/workshop/appworkshop_<app>.acf` lists the installed items, `workshop/content/<app>/<item>` holds them.
//! Names are not in there; they come from Steam's public answer when the page is opened (hex-app).

use super::files::{self, sub, SMALL};
use super::{group, Finds, Mod, Outside, Query};
use hex_platform::vdf::{parse_text, Vdf};
use std::path::{Path, PathBuf};

fn steamapps(dir: &Path) -> Option<PathBuf> {
    let common = dir.parent().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("common")))?;
    common.parent().map(Path::to_path_buf)
}

fn number(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())
}

/// When Steam last changed the files of the game (`LastUpdated` of its manifest).
pub fn updated_at(dir: &Path, app: u32) -> Option<i64> {
    let v = parse_text(&files::read(&steamapps(dir)?.join(format!("appmanifest_{app}.acf")), SMALL)?).ok()?;
    v.path(&["AppState"])?.get_str("LastUpdated")?.parse().ok().filter(|t| *t > 0)
}

struct Items {
    /// (number, bytes)
    items: Vec<(String, u64)>,
    bytes: Option<u64>,
    folder: Option<PathBuf>,
}

fn items(q: &Query) -> Option<Items> {
    let app = q.steam?;
    let ws = sub(&steamapps(q.dir?)?, "workshop")?;
    let v = parse_text(&files::read(&ws.join(format!("appworkshop_{app}.acf")), 8 * SMALL)?).ok()?;
    let list = v.path(&["AppWorkshop", "WorkshopItemsInstalled"]).map(Vdf::children).unwrap_or_default();
    let items: Vec<_> = list.iter().filter(|(id, _)| number(id)).take(20_000).map(|(id, i)| (id.clone(), i.get_u64("size").unwrap_or(0))).collect();
    let bytes = items.iter().map(|x| x.1).fold(0, u64::saturating_add);
    (!items.is_empty()).then(|| Items { items, bytes: (bytes > 0).then_some(bytes), folder: sub(&ws, &format!("content/{app}")) })
}

pub(super) fn read(q: &Query, f: &mut Finds) {
    let Some(i) = items(q) else { return };
    let mut g = group("workshop", "workshop", "Steam Workshop");
    (g.always, g.bytes, g.folder) = (true, i.bytes, i.folder);
    f.groups.push(g.with_mods(i.items.into_iter().map(|(id, _)| Mod { name: id.clone(), item: Some(id), ..Default::default() }).collect()));
}

pub(super) fn outside(q: &Query) -> Option<Outside> {
    let i = items(q)?;
    Some(Outside { dir: i.folder?, bytes: i.bytes })
}
