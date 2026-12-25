//! HDR screenshots of macOS through ImageIO, the system's own picture reader. From macOS 26 the Screenshot app writes HEIF when its
//! capture format is HDR (<https://support.apple.com/102646>). The system itself brings them down to an ordinary screen
//! (`kCGImageSourceDecodeToSDR`, macOS 14 and later; before that its colour management does). It has no reader for JPEG XR.

use crate::caps::Support;
use crate::desk::Picture;
use crate::error::{PlatformError, Result};
use crate::pictures::HdrPictures;
use objc2_foundation::{NSString, NSURL};
use std::ffi::{c_char, c_void, CStr};
use std::path::Path;
use std::ptr::{from_ref, null};

type Ref = *const c_void;

#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[allow(unsafe_code, reason = "CoreFoundation, CoreGraphics and ImageIO calls")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(v: Ref);
    fn CFDictionaryCreateMutable(alloc: Ref, capacity: isize, keys: *const c_void, values: *const c_void) -> *mut c_void;
    fn CFDictionarySetValue(d: *mut c_void, key: Ref, value: Ref);
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFNumberGetValue(n: Ref, kind: isize, value: *mut c_void) -> u8;
}
#[allow(unsafe_code, reason = "CoreFoundation, CoreGraphics and ImageIO calls")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGImageGetWidth(i: Ref) -> usize;
    fn CGImageGetHeight(i: Ref) -> usize;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGContextDrawImage(c: Ref, r: Rect, i: Ref);
}
#[allow(unsafe_code, reason = "CoreFoundation, CoreGraphics and ImageIO calls")]
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImagePropertyPixelWidth: Ref;
    static kCGImagePropertyPixelHeight: Ref;
    static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
    static kCGImageSourceCreateThumbnailWithTransform: Ref;
    static kCGImageSourceThumbnailMaxPixelSize: Ref;
    fn CGImageSourceCreateWithURL(url: Ref, options: Ref) -> Ref;
    fn CGImageSourceGetType(s: Ref) -> Ref;
    fn CGImageSourceCopyPropertiesAtIndex(s: Ref, i: usize, options: Ref) -> Ref;
    fn CGImageSourceCreateThumbnailAtIndex(s: Ref, i: usize, options: Ref) -> Ref;
}

/// Something a "Create" or "Copy" function gave away.
struct Own(Ref);

impl Own {
    fn new(r: Ref) -> Result<Own> {
        if r.is_null() {
            return Err(PlatformError::Invalid("ImageIO cannot read this picture".into()));
        }
        Ok(Own(r))
    }
}
#[allow(unsafe_code, reason = "CoreFoundation call")]
impl Drop for Own {
    fn drop(&mut self) {
        // SAFETY: never null and released once; it came from a function that gives the caller its own reference.
        unsafe { CFRelease(self.0) }
    }
}

/// `kCFNumberSInt64Type`
const I64: isize = 4;
/// `kCGImageAlphaNoneSkipLast`: four bytes a point, the last one unused.
const RGBX: u32 = 5;
/// Bigger than any screen; a file that says more is not a screenshot.
const MAX_SIDE: i64 = 16_384;

/// A name ImageIO has only on newer systems: asked for at run time, so that Hex starts on older ones.
#[allow(unsafe_code, reason = "a symbol of the system")]
fn newer(name: &CStr) -> Option<Ref> {
    // SAFETY: the name is NUL-terminated; the symbols asked for are constants of type `CFStringRef`.
    unsafe {
        let p: *mut c_void = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr().cast::<c_char>());
        (!p.is_null()).then(|| *p.cast::<Ref>()).filter(|r| !r.is_null())
    }
}

/// `only`: the kinds of picture that are read, whatever the file is called.
#[allow(unsafe_code, reason = "CoreFoundation, CoreGraphics and ImageIO calls")]
fn read(file: &Path, width: u32, only: &[&str]) -> Result<Picture> {
    let bad = |s: &str| PlatformError::Invalid(s.into());
    let url = NSURL::fileURLWithPath(&NSString::from_str(file.to_str().ok_or_else(|| bad("not a text path"))?));
    // SAFETY: NSURL is toll-free bridged to CFURL and NSString to CFString. Everything created is held by an `Own` that outlives its use,
    // the values of the dictionary are retained by it, and the bitmap is as big as the context is told and outlives it.
    unsafe {
        let src = Own::new(CGImageSourceCreateWithURL(from_ref(&*url).cast(), null()))?;
        let kind = CGImageSourceGetType(src.0);
        if kind.is_null() || !only.contains(&(*kind.cast::<NSString>()).to_string().as_str()) {
            return Err(bad("another kind of picture"));
        }
        let props = Own::new(CGImageSourceCopyPropertiesAtIndex(src.0, 0, null()))?;
        let side = |key: Ref| {
            let (n, mut v) = (CFDictionaryGetValue(props.0, key), 0i64);
            (!n.is_null() && CFNumberGetValue(n, I64, (&raw mut v).cast()) != 0 && (1..=MAX_SIDE).contains(&v))
                .then_some(v)
                .ok_or_else(|| bad("size of the picture"))
        };
        let (w, h) = (side(kCGImagePropertyPixelWidth)?, side(kCGImagePropertyPixelHeight)?);
        // the limit is for the longer side
        let longest = (w.max(h) * i64::from(width.max(1)) / w).clamp(1, w.max(h));
        let options = CFDictionaryCreateMutable(null(), 0, &raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        let options = Own::new(options)?;
        let set = |k: Ref, v: Ref| CFDictionarySetValue(options.0.cast_mut(), k, v);
        let limit = Own::new(CFNumberCreate(null(), I64, from_ref(&longest).cast()))?;
        set(kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue);
        set(kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue);
        set(kCGImageSourceThumbnailMaxPixelSize, limit.0);
        if let (Some(k), Some(v)) = (newer(c"kCGImageSourceDecodeRequest"), newer(c"kCGImageSourceDecodeToSDR")) {
            set(k, v);
        }
        let img = Own::new(CGImageSourceCreateThumbnailAtIndex(src.0, 0, options.0))?;
        let (w, h) = (CGImageGetWidth(img.0), CGImageGetHeight(img.0));
        if w == 0 || h == 0 || w > MAX_SIDE as usize || h > MAX_SIDE as usize {
            return Err(bad("size of the picture"));
        }
        let mut px = vec![0u8; w * h * 4];
        let space = Own::new(CGColorSpaceCreateWithName(kCGColorSpaceSRGB))?;
        let ctx = Own::new(CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, space.0, RGBX))?;
        CGContextDrawImage(ctx.0, Rect { x: 0.0, y: 0.0, w: w as f64, h: h as f64 }, img.0);
        drop(ctx);
        Ok(Picture { rgb: px.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(), width: w, height: h })
    }
}

pub struct ImageIo;

impl HdrPictures for ImageIo {
    fn support(&self) -> Support {
        Support::Full
    }
    fn kinds(&self) -> &'static [&'static str] {
        &["heic", "heif"]
    }
    fn read(&self, file: &Path, width: u32) -> Result<Picture> {
        read(file, width, &["public.heic", "public.heif"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(unsafe_code, reason = "ImageIO calls")]
    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        fn CGImageDestinationCreateWithURL(url: Ref, kind: Ref, n: usize, options: Ref) -> Ref;
        fn CGImageDestinationAddImageFromSource(d: Ref, s: Ref, i: usize, options: Ref);
        fn CGImageDestinationFinalize(d: Ref) -> u8;
    }

    fn url(p: &Path) -> objc2::rc::Retained<NSURL> {
        NSURL::fileURLWithPath(&NSString::from_str(p.to_str().unwrap()))
    }

    /// The same picture as HEIF, written by the system. False: this Mac has no encoder for it (some virtual ones).
    #[allow(unsafe_code, reason = "ImageIO calls")]
    fn as_heic(png: &Path, heic: &Path) -> bool {
        let (from, to, kind) = (url(png), url(heic), NSString::from_str("public.heic"));
        // SAFETY: as in `read`; the destination is finished before it is released.
        unsafe {
            let src = Own::new(CGImageSourceCreateWithURL(from_ref(&*from).cast(), null())).unwrap();
            let Ok(d) = Own::new(CGImageDestinationCreateWithURL(from_ref(&*to).cast(), from_ref(&*kind).cast(), 1, null())) else { return false };
            CGImageDestinationAddImageFromSource(d.0, src.0, 0, null());
            CGImageDestinationFinalize(d.0) != 0
        }
    }

    #[test]
    fn a_picture_comes_out_the_right_way_round() {
        let d = std::env::temp_dir().join(format!("hex-imageio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        // red on top, blue below
        let p = Picture { rgb: (0..64 * 32).flat_map(|i| if i < 64 * 16 { [255, 0, 0] } else { [0, 0, 255] }).collect(), width: 64, height: 32 };
        let png = d.join("a.png");
        std::fs::write(&png, crate::desk::png_of(&p).unwrap()).unwrap();
        let look = |p: &Picture| {
            let last = p.rgb.len() - 3;
            assert!(p.rgb[0] > 200 && p.rgb[2] < 60 && p.rgb[last] < 60 && p.rgb[last + 2] > 200, "{:?} {:?}", &p.rgb[..3], &p.rgb[last..]);
        };
        let r = read(&png, 4000, &["public.png"]).unwrap();
        assert_eq!((r.width, r.height, r.rgb.len()), (64, 32, 64 * 32 * 3), "never enlarged");
        look(&r);
        let r = read(&png, 16, &["public.png"]).unwrap();
        assert_eq!((r.width, r.height), (16, 8));
        assert!(ImageIo.read(&png, 16).is_err(), "a PNG is none, whatever it is called");
        assert!(ImageIo.read(&d.join("none.heic"), 16).is_err());
        let heic = d.join("a.heic");
        if as_heic(&png, &heic) {
            look(&ImageIo.read(&heic, 64).unwrap());
        } else {
            eprintln!("no HEIF encoder here: only the PNG was read");
        }
        std::fs::write(&heic, b"not a picture").unwrap();
        assert!(ImageIo.read(&heic, 16).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
