//! "To the phone": one picture or clip the user picked here goes to one phone whose page is open (hex-phone's `sent`). The phone gets this
//! file and nothing else; it is not told what more there is.

use super::{look, picture_file, scan};
use hex_phone::sent::{Data, MAX_CLIP};
use hex_store::Sight;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::AppHandle;

/// A picture goes as it is up to this size, a bigger one (a 4K screenshot as PNG) as a JPEG of the same width.
const AS_IT_IS: u64 = 6 * 1024 * 1024;

/// The type of a clip the browsers of iPhones and Android both play.
fn clip_type(name: &str) -> Option<&'static str> {
    match Path::new(name).extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        _ => None,
    }
}

/// What the file is called on the phone: with the game's name, unless that has to stay on this PC (then the file name, which may hold it,
/// stays too).
fn name_for(file: &str, title: Option<&str>, ext: &str) -> String {
    let stem = scan::stem(file);
    let base = match title {
        None => "Hex".to_string(),
        Some(t) if stem.to_lowercase().contains(&t.to_lowercase()) => stem.to_string(),
        Some(t) if scan::is_recording(file) || stem.is_empty() => t.to_string(),
        Some(t) => format!("{t} {stem}"),
    };
    let clean: String = base.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(120).collect();
    format!("{}.{ext}", clean.trim())
}

fn picture(app: &AppHandle, real: &Path) -> Result<(&'static str, &'static str, Vec<u8>), String> {
    let file = picture_file(app, real)?;
    let mime = crate::images::mime(&file);
    let ext = match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/avif" => "avif",
        _ => return Err("kind".into()),
    };
    let size = std::fs::metadata(&file).map_err(|_| "gone")?.len();
    if size > 200 * 1024 * 1024 {
        return Err("big".into());
    }
    let bytes = std::fs::read(&file).map_err(|_| "gone")?;
    if size <= AS_IT_IS {
        return Ok((mime, ext, bytes));
    }
    let _slot = crate::images::Slot::take(real.to_string_lossy().into_owned(), u32::MAX);
    let i = hex_store::images::decode_bytes(&bytes).map_err(|_| "kind")?.to_rgb8();
    let jpeg = hex_store::images::jpeg_of(i.as_raw(), i.width(), i.height(), 92).ok_or("kind")?;
    if jpeg.len() > hex_phone::sent::MAX_PICTURE {
        return Err("big".into());
    }
    Ok(("image/jpeg", "jpg", jpeg))
}

/// The real file and its game, by the rules of this moment and not the last answer: hiding a game does not throw that one away.
/// Some(None): the game is hidden and must not be named.
fn now(app: &AppHandle, path: &str) -> Option<(PathBuf, Option<Option<String>>)> {
    let look = look(app);
    let real = look.check(Path::new(path))?;
    let game = look.of.by_path.get(Path::new(path)).and_then(|i| look.game(*i));
    Some((real, game.map(|g| (g.sight == Sight::Shown).then(|| g.titles[0].clone()))))
}

/// `device`: an id of `phone_here`. Errors the page has words for: `big`, `kind`, `recording`, `away`.
#[tauri::command(async)]
pub fn media_send(app: AppHandle, path: String, device: String) -> Result<(), String> {
    let (real, title) = now(&app, &path).ok_or("not in the gallery")?;
    // no game: nothing to keep back; a hidden one: nothing of it is said
    let (shown, may_name) = match &title {
        Some(Some(t)) => (t.as_str(), true),
        Some(None) => ("", false),
        None => ("", true),
    };
    let file = real.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let name = |ext: &str| name_for(file, may_name.then_some(shown), ext);
    if scan::is_recording(file) {
        return Err("recording".into());
    }
    let ok = if scan::is_video(file) {
        let kind = clip_type(file).ok_or("kind")?;
        let plain = hex_platform::files::plain(&real);
        if std::fs::metadata(&plain).map_err(|_| "gone")?.len() > MAX_CLIP {
            return Err("big".into());
        }
        let ext = if kind == "video/mp4" { "mp4" } else { "mov" };
        crate::phone::send(&device, shown, &name(ext), kind, Data::file(plain).ok_or("gone")?)
    } else {
        let (kind, ext, bytes) = picture(&app, &real)?;
        crate::phone::send(&device, shown, &name(ext), kind, Data::Bytes(Arc::new(bytes)))
    };
    // it may have been locked away or hidden while it was prepared
    if now(&app, &path).is_none_or(|(_, t)| t != title) {
        crate::phone::unsend();
        return Err("away".into());
    }
    ok.then_some(()).ok_or_else(|| "away".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_on_the_phone() {
        assert_eq!(name_for("20240501210411_1.jpg", Some("Hades"), "jpg"), "Hades 20240501210411_1.jpg");
        assert_eq!(name_for("Hades 2024-05-01 10-11-12.png", Some("Hades"), "jpg"), "Hades 2024-05-01 10-11-12.jpg");
        assert_eq!(name_for("a.png", Some("Doom: Eternal/<x>"), "png"), "Doom Eternalx a.png");
        assert_eq!(name_for("Secret 2024.png", None, "png"), "Hex.png", "a hidden game is not named by its file either");
        assert_eq!(name_for("Photo 2024.png", Some(""), "png"), "Photo 2024.png");
        assert_eq!((clip_type("a.MP4"), clip_type("a.mov"), clip_type("a.webm")), (Some("video/mp4"), Some("video/quicktime"), None));
    }
}
