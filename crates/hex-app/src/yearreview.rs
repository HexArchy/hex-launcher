//! "Your year in games" (UI: `ui/js/views/yearreview.js`, inside Statistics). The facts come from the play log
//! (`hex-store::wrapup`), the trophies from what is already on the disk, and the picture to keep is drawn by the page and only
//! written to a file or the clipboard here. Nothing of this ever leaves the PC.

use crate::stats::log_of;
use base64::Engine;
use hex_store::wrapup::{self, Period, Review};
use hex_store::zone::Zone;
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

type CmdResult<T> = Result<T, String>;

/// The two shapes the page draws.
const SHAPES: [(u32, u32); 2] = [(1080, 1350), (1920, 1080)];
/// A picture of that size without any compression would be 8 MB.
const MOST_BYTES: usize = 12 << 20;

fn period_of(s: &str) -> CmdResult<Period> {
    Period::parse(s).ok_or_else(|| "bad period".into())
}

/// `null`: there is too little to tell.
#[tauri::command]
pub async fn year_review(app: AppHandle, period: String, tz_offset_min: i32, zones: Option<Vec<(i64, i32)>>) -> CmdResult<Option<Review>> {
    tauri::async_runtime::spawn_blocking(move || {
        let zone = Zone::new(zones.unwrap_or_default(), tz_offset_min);
        Ok(wrapup::review(&log_of(&app)?, &zone, hex_store::now_unix(), period_of(&period)?))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Trophies earned in the period, as far as their dates are known.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YearTrophies {
    pub count: u32,
    /// The rarest one of them.
    pub name: String,
    pub id: String,
    pub game: String,
    /// Percent of the players who have it.
    pub rarity: Option<f32>,
}

/// `at`: (when, name, game id, game, rarity).
fn trophies_in(earned: Vec<crate::trophies::Earned>, (from, to): (i64, i64)) -> Option<YearTrophies> {
    let mine: Vec<_> = earned.into_iter().filter(|t| (from..to).contains(&t.at)).collect();
    let count = mine.len() as u32;
    let rare = |t: &crate::trophies::Earned| t.rarity.filter(|r| *r > 0.0).unwrap_or(f32::MAX);
    let best = mine.into_iter().min_by(|a, b| rare(a).total_cmp(&rare(b)).then(b.at.cmp(&a.at)))?;
    Some(YearTrophies { count, name: best.name, id: best.game_id, game: best.game, rarity: best.rarity.filter(|r| *r > 0.0) })
}

/// Only what is on the disk already: the screen never waits for Steam. `null`: none.
#[tauri::command]
pub async fn year_trophies(
    app: AppHandle,
    period: String,
    tz_offset_min: i32,
    zones: Option<Vec<(i64, i32)>>,
    lang: String,
) -> CmdResult<Option<YearTrophies>> {
    tauri::async_runtime::spawn_blocking(move || {
        let zone = Zone::new(zones.unwrap_or_default(), tz_offset_min);
        let bounds = period_of(&period)?.bounds(&zone);
        Ok(trophies_in(crate::trophies::earned_on_disk(&app, &lang), bounds))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// What the page sent, if it really is one of its pictures.
fn picture(data: &str) -> CmdResult<Vec<u8>> {
    if data.len() > MOST_BYTES / 3 * 4 + 4 {
        return Err("picture too large".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "bad picture")?;
    let info = png::Decoder::new(std::io::Cursor::new(&bytes)).read_info().map_err(|_| "not a png")?.info().size();
    if !SHAPES.contains(&info) {
        return Err("not a picture of the year".into());
    }
    Ok(bytes)
}

/// `Hex 2026.png`, `Hex 2026 (2).png`, ...: a picture that is there already is the user's and stays.
fn write_new(dir: &Path, period: &str, bytes: &[u8]) -> CmdResult<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for n in 1..1000 {
        let name = if n == 1 { format!("Hex {period}.png") } else { format!("Hex {period} ({n}).png") };
        let path = dir.join(name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
                    drop(f);
                    let _ = std::fs::remove_file(&path);
                    return Err(e.to_string());
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("too many pictures".into())
}

/// The user's pictures folder; an off-screen test run writes into its own data folder.
fn album(app: &AppHandle) -> PathBuf {
    let own = || crate::details::cache_dir(app).unwrap_or_else(std::env::temp_dir);
    if crate::devenv::is_set("HEX_WINDOW") {
        return own().join("pictures");
    }
    crate::platform::get().folders().known().pictures.unwrap_or_else(own).join("Hex Launcher")
}

/// Writes the picture and answers with its path.
#[tauri::command(async)]
pub fn year_picture_save(app: AppHandle, period: String, png: String) -> CmdResult<PathBuf> {
    period_of(&period)?;
    write_new(&album(&app), &period, &picture(&png)?)
}

/// Shows a saved picture in the file manager. Only a picture this screen wrote.
#[tauri::command(async)]
pub fn year_picture_show(app: AppHandle, path: PathBuf) -> CmdResult<()> {
    if path.parent() != Some(album(&app).as_path()) || !path.is_file() {
        return Err("gone".into());
    }
    crate::platform::get().launcher().reveal(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn year_picture_can_copy() -> bool {
    crate::dialogs::can_copy()
}

/// The clipboard takes a file and its points, so the picture is put into the cache folder first; the next one replaces it.
#[tauri::command(async)]
pub fn year_picture_copy(app: AppHandle, period: String, png: String) -> CmdResult<()> {
    period_of(&period)?;
    let bytes = picture(&png)?;
    let path = crate::details::cache_dir(&app).ok_or("no folder")?.join("year-picture").join(format!("Hex {period}.png"));
    std::fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    let points = || {
        let i = hex_store::images::decode_bytes(&bytes).ok()?.to_rgb8();
        let (width, height) = (i.width() as usize, i.height() as usize);
        Some(hex_platform::desk::Picture { rgb: i.into_raw(), width, height })
    };
    crate::dialogs::copy_file(&app, &path, &points)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trophies::Earned;

    fn png_of(w: u32, h: u32) -> String {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w, h);
        e.set_color(png::ColorType::Grayscale);
        e.write_header().unwrap().write_image_data(&vec![0; (w * h) as usize]).unwrap();
        base64::engine::general_purpose::STANDARD.encode(out)
    }

    #[test]
    fn only_its_own_pictures_are_written() {
        assert!(picture(&png_of(1080, 1350)).is_ok() && picture(&png_of(1920, 1080)).is_ok());
        assert!(picture(&png_of(64, 64)).is_err());
        assert!(picture("TVqQAAMAAAA=").is_err(), "a program");
        assert!(picture("not base64!").is_err());
        assert!(period_of("../../x").is_err());
    }

    #[test]
    fn an_older_picture_is_never_replaced() {
        let d = std::env::temp_dir().join(format!("hex-year-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name(write_new(&d, "2026", b"one").unwrap()), "Hex 2026.png");
        assert_eq!(name(write_new(&d, "2026", b"two").unwrap()), "Hex 2026 (2).png");
        assert_eq!(std::fs::read(d.join("Hex 2026.png")).unwrap(), b"one");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn trophies_of_the_year_and_the_rarest_one() {
        let t = |name: &str, at, rarity| Earned { at, name: name.into(), game_id: "steam:1".into(), game: "G".into(), rarity };
        let all = vec![t("old", 5, Some(0.1)), t("common", 10, Some(60.0)), t("rare", 11, Some(1.5)), t("unknown", 12, None), t("next", 20, Some(0.2))];
        let y = trophies_in(all.clone(), (10, 20)).unwrap();
        assert_eq!((y.count, y.name.as_str(), y.rarity), (3, "rare", Some(1.5)));
        assert!(trophies_in(all, (100, 200)).is_none());
    }
}
