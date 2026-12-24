//! What the gallery of the user's own captures needs from the system: its recycle bin, and its decoder for HDR screenshots.

use crate::caps::Support;
use crate::desk::Picture;
use crate::error::Result;
use std::path::Path;

/// The system's recycle bin. A file that cannot go there stays where it is: nothing is ever deleted for good.
pub trait Trash: Send + Sync {
    fn support(&self) -> Support;
    fn put(&self, file: &Path) -> Result<()>;
}

/// HDR screenshots, brought down to an ordinary screen: JPEG XR of Xbox Game Bar and NVIDIA, HEIF of macOS.
pub trait HdrPictures: Send + Sync {
    fn support(&self) -> Support;
    /// The endings of the files it reads, in small letters.
    fn kinds(&self) -> &'static [&'static str] {
        &[]
    }
    /// At most about `width` wide; never enlarged.
    fn read(&self, file: &Path, width: u32) -> Result<Picture>;
}

/// scRGB writes 80 nits as 1.0. Games draw their white at about 200 nits, so that becomes the white of the ordinary picture.
const PAPER_WHITE: f32 = 2.5;
/// Up to here a brightness stays as it is, the rest is folded into what is left.
const KNEE: f32 = 0.75;

/// One linear scRGB point as sRGB bytes. The brightest channel is folded and takes the others with it, so a flame stays orange.
pub fn tone(p: [f32; 3]) -> [u8; 3] {
    let p = p.map(|c| if c.is_finite() { (c / PAPER_WHITE).max(0.0) } else { 0.0 });
    let top = p[0].max(p[1]).max(p[2]);
    let k = if top <= KNEE { 1.0 } else { (KNEE + (1.0 - KNEE) * (1.0 - (-(top - KNEE) / (1.0 - KNEE)).exp())) / top };
    p.map(|c| {
        let c = (c * k).min(1.0);
        let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0 + 0.5) as u8
    })
}

/// A bin that is a folder (tests).
pub struct FolderTrash(pub std::path::PathBuf);

impl Trash for FolderTrash {
    fn support(&self) -> Support {
        Support::Full
    }
    fn put(&self, file: &Path) -> Result<()> {
        let name = file.file_name().ok_or_else(|| crate::PlatformError::Invalid("no file name".into()))?;
        Ok(std::fs::rename(file, self.0.join(name))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_points_keep_their_order_and_colour() {
        assert_eq!(tone([0.0; 3]), [0; 3]);
        assert_eq!(tone([f32::NAN, -1.0, 0.0]), [0; 3]);
        let mut last = 0;
        for i in 0..200 {
            let v = tone([i as f32 * 0.25; 3])[0];
            assert!(v >= last, "brighter never becomes darker");
            last = v;
        }
        assert_eq!(last, 255);
        assert!(tone([2.5; 3])[0] > 225, "the white of a game stays white");
        let [r, g, b] = tone([40.0, 12.0, 2.0]);
        assert!(r > g && g > b && b > 0, "{r} {g} {b}");
    }
}
