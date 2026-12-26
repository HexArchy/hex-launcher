//! "Take a screenshot" over a game: a picture of the screen the game is on, into the folder of the Game Bar and named as it names its own,
//! so the gallery knows the game at once. The overlay has made itself invisible before it asked.

use hex_platform::surface::Area;
use hex_store::zone::civil;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Until Windows has put a picture without the overlay on the screen: several frames, also of a slow game.
const GONE: Duration = Duration::from_millis(150);
const LONG: usize = 80;

pub fn take(app: &AppHandle, id: &str, area: Area) -> Result<(), String> {
    let p = crate::platform::get();
    let title = app.state::<crate::state::AppState>().store.lock().map_err(|e| e.to_string())?.game(id).ok_or("no such game")?.title;
    let to = p.folders().captures();
    let dir = to.gamebar.or(to.screenshots).ok_or("no folder for pictures")?;
    std::thread::sleep(GONE);
    let pixels = p.overlay().shoot(area).map_err(|e| e.to_string())?;
    let now = hex_store::now_unix() + i64::from(p.system().utc_offset_min().unwrap_or(0)) * 60;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    save(&free(&dir, &name(&title, now)), (area.width, area.height), &pixels).map_err(|e| e.to_string())
}

/// As the Game Bar of Windows names its own; `now`: seconds of the clock on the wall.
fn name(title: &str, now: i64) -> String {
    let (y, m, d) = civil(now.div_euclid(86_400));
    let s = now.rem_euclid(86_400);
    let plain: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).take(LONG).collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let plain = plain.trim_matches('.').trim();
    format!("{} {y:04}-{m:02}-{d:02} {:02}-{:02}-{:02}", if plain.is_empty() { "Hex" } else { plain }, s / 3600, s / 60 % 60, s % 60)
}

/// Two in one second are two pictures.
fn free(dir: &Path, name: &str) -> PathBuf {
    let one = |n: u32| dir.join(if n < 2 { format!("{name}.png") } else { format!("{name} ({n}).png") });
    (1..100).map(one).find(|p| !p.exists()).unwrap_or_else(|| one(100))
}

/// Under another name until it is whole: the gallery looks into this folder.
fn save(path: &Path, (w, h): (u32, u32), rgb: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    let done = (|| {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut to = enc.write_header()?;
        to.write_image_data(rgb)?;
        to.finish()?;
        out.flush()?;
        drop(out);
        std::fs::rename(&part, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_windows_takes() {
        assert_eq!(name("Half-Life: Alyx?", 1_714_597_451), "Half-Life Alyx 2024-05-01 21-04-11");
        assert_eq!(name("...", 0), "Hex 1970-01-01 00-00-00");
        assert!(name(&"я".repeat(300), 0).chars().count() < 110);
    }

    #[test]
    fn a_whole_picture_and_the_next_one_beside_it() {
        let d = std::env::temp_dir().join(format!("hex-shot-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let first = free(&d, "a");
        save(&first, (2, 1), &[1, 2, 3, 4, 5, 6]).unwrap();
        assert_eq!(free(&d, "a").file_name().unwrap(), "a (2).png");
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&first).unwrap())).read_info().unwrap();
        let mut b = vec![0; r.output_buffer_size().unwrap()];
        r.next_frame(&mut b).unwrap();
        assert_eq!(b, [1, 2, 3, 4, 5, 6]);
        assert!(save(&d.join("b.png"), (2, 1), &[1]).is_err());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1, "nothing half made stays");
        let _ = std::fs::remove_dir_all(&d);
    }
}
