//! Covers of itch.io games: most of them are in no other store, so the picture the itch app itself shows is the only art there is.
//! It is a small landscape picture (315 x 250); it is fitted whole into the portrait cover and the square tile over a blurred
//! copy of itself, never cropped. Part of the `squareart` network pass; nothing is fetched twice.

use crate::squareart::{compose_fit_rect, save_jpeg, Net, FALLBACK, SIZE};
use std::path::{Path, PathBuf};

pub const COVER: &str = "art-itch-cover.jpg";
/// Smaller pictures would only be a blur on a tile.
const MIN_SIDE: u32 = 120;

/// Only itch.io's picture host.
pub fn url_ok(url: &str) -> bool {
    url.strip_prefix("https://img.itch.zone/").is_some_and(|p| !p.is_empty())
}

/// The cover on disk, made from `url` when it is not there yet. `Err(true)`: this picture is no use, do not ask again soon.
pub fn cover(net: &dyn Net, url: &str, dir: &Path) -> Result<PathBuf, bool> {
    let dest = dir.join(COVER);
    if dest.is_file() {
        return Ok(dest);
    }
    if !url_ok(url) {
        return Err(true);
    }
    let bytes = net.get(url).map_err(|e| matches!(e, crate::steamart::FetchError::NotFound))?;
    // an animated cover without a still copy is a GIF, which is not decoded here
    let img = crate::images::decode_bytes(&bytes).ok().filter(|i| i.width() >= MIN_SIDE && i.height() >= MIN_SIDE).ok_or(true)?;
    let square = dir.join(FALLBACK);
    if !square.is_file() {
        let _ = save_jpeg(&compose_fit_rect(&img, SIZE, SIZE), &square);
    }
    save_jpeg(&compose_fit_rect(&img, 600, 900), &dest).map_err(|_| false)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steamart::FetchError;

    struct One(Vec<u8>);
    impl Net for One {
        fn get(&self, _: &str) -> Result<Vec<u8>, FetchError> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn makes_a_portrait_and_a_square() {
        let d = std::env::temp_dir().join(format!("hex-itchart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(315, 250, image::Rgb([200, 60, 40])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let net = One(png.into_inner());
        assert_eq!(cover(&net, "https://evil.example/x.png", &d), Err(true));
        assert_eq!(cover(&One(b"GIF89a".to_vec()), "https://img.itch.zone/a.gif", &d), Err(true));
        let c = cover(&net, "https://img.itch.zone/a.png", &d).unwrap();
        assert_eq!(image::image_dimensions(c).unwrap(), (600, 900));
        assert_eq!(image::image_dimensions(d.join(FALLBACK)).unwrap(), (SIZE, SIZE));
        let _ = std::fs::remove_dir_all(&d);
    }
}
