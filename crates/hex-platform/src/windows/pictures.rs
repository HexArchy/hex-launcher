//! The recycle bin through the shell, JPEG XR through the Windows Imaging Component (both are part of Windows).

use super::audio::{com_err, Com};
use crate::caps::Support;
use crate::desk::Picture;
use crate::error::{PlatformError, Result};
use crate::pictures::{tone, HdrPictures, Trash};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::{implement, Ref, Result as WinResult, PCWSTR};
use windows::Win32::Foundation::{E_ABORT, GENERIC_READ};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatWmp, GUID_WICPixelFormat128bppRGBAFloat, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx, CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName, FOFX_ADDUNDORECORD,
    FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// Stops the shell when it is about to delete a file for good (no bin on that drive, too big for it, bin switched off).
#[implement(IFileOperationProgressSink)]
struct OnlyRecycle;

#[allow(non_snake_case, reason = "names of the interface")]
impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: windows::core::HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: windows::core::HRESULT, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: windows::core::HRESULT, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, _: windows::core::HRESULT, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> WinResult<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, _: windows::core::HRESULT, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, _: windows::core::HRESULT, _: Ref<IShellItem>) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
}

fn recycle(path: &[u16]) -> WinResult<bool> {
    // SAFETY: this thread's own apartment is opened and closed here and every interface is dropped before it is closed; `path` is
    // NUL-terminated and outlives the calls.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let r = (|| {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_SILENT | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOFX_EARLYFAILURE | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD)?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>)?;
            let sink: IFileOperationProgressSink = OnlyRecycle.into();
            op.DeleteItem(&item, &sink)?;
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        })();
        CoUninitialize();
        r
    }
}

pub struct RecycleBin;

impl Trash for RecycleBin {
    fn support(&self) -> Support {
        Support::Full
    }
    fn put(&self, file: &Path) -> Result<()> {
        if !file.is_absolute() || !file.is_file() {
            return Err(PlatformError::NotFound(file.display().to_string()));
        }
        let path = wide(file);
        // the shell wants a single-threaded apartment, which a pool thread must not become
        let done = std::thread::spawn(move || recycle(&path)).join().map_err(|_| PlatformError::Other("the shell failed".into()))?.map_err(com_err)?;
        if done && !file.exists() {
            Ok(())
        } else {
            Err(PlatformError::Other("the recycle bin did not take the file".into()))
        }
    }
}

pub struct Wic;

/// Bigger than any screen; a file that says more is not a screenshot.
const MAX_SIDE: u32 = 16_384;

fn factory() -> WinResult<IWICImagingFactory> {
    // SAFETY: plain activation of a system class; the caller holds a `Com`.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn read(path: &[u16], width: u32) -> Result<Picture> {
    let _com = Com::new();
    let f = factory().map_err(com_err)?;
    // SAFETY: `path` is NUL-terminated and outlives the calls; the only buffer is as long as the rectangle asked for.
    unsafe {
        let dec = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).map_err(com_err)?;
        // whatever the name says: no other decoder of the system is let loose on the file
        if dec.GetContainerFormat().map_err(com_err)? != GUID_ContainerFormatWmp {
            return Err(PlatformError::Invalid("not a JPEG XR picture".into()));
        }
        let frame = dec.GetFrame(0).map_err(com_err)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h).map_err(com_err)?;
        if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
            return Err(PlatformError::Invalid("size of the picture".into()));
        }
        let conv = f.CreateFormatConverter().map_err(com_err)?;
        conv.Initialize(&frame, &GUID_WICPixelFormat128bppRGBAFloat, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).map_err(com_err)?;
        // whole points are averaged in linear light, a strip at a time: a 4K picture is 130 MB when decoded at once
        let n = (w / width.max(1)).max(1);
        let (ow, oh) = (w / n, (h / n).max(1));
        let mut rgb = Vec::with_capacity(ow as usize * oh as usize * 3);
        let mut strip = vec![0f32; w as usize * n as usize * 4];
        for y in 0..oh {
            let rows = n.min(h - y * n);
            // a picture lower than one block has fewer rows
            let area = (n * rows) as f32;
            let rect = WICRect { X: 0, Y: (y * n) as i32, Width: w as i32, Height: rows as i32 };
            let bytes = std::slice::from_raw_parts_mut(strip.as_mut_ptr().cast::<u8>(), w as usize * rows as usize * 16);
            conv.CopyPixels(&rect, w * 16, bytes).map_err(com_err)?;
            for x in 0..ow as usize {
                let mut sum = [0f32; 3];
                for r in 0..rows as usize {
                    for c in 0..n as usize {
                        let i = (r * w as usize + x * n as usize + c) * 4;
                        for (s, v) in sum.iter_mut().zip(&strip[i..i + 3]) {
                            *s += v;
                        }
                    }
                }
                rgb.extend(tone(sum.map(|s| s / area)));
            }
        }
        Ok(Picture { rgb, width: ow as usize, height: oh as usize })
    }
}

impl HdrPictures for Wic {
    fn support(&self) -> Support {
        Support::Full
    }
    fn kinds(&self) -> &'static [&'static str] {
        &["jxr", "wdp"]
    }
    fn read(&self, file: &Path, width: u32) -> Result<Picture> {
        read(&wide(file), width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Graphics::Imaging::WICBitmapEncoderNoCache;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("hex-pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Black on the left, a bright red on the right.
    fn write_jxr(file: &Path, w: u32, h: u32) {
        let px: Vec<f32> = (0..w * h).flat_map(|i| if i % w < w / 2 { [0.0, 0.0, 0.0, 1.0] } else { [12.5, 2.0, 0.5, 1.0] }).collect();
        let _com = Com::new();
        let path = wide(file);
        // SAFETY: COM objects of this thread only; the buffers outlive the calls that read them
        unsafe {
            let f = factory().unwrap();
            let s = f.CreateStream().unwrap();
            s.InitializeFromFilename(PCWSTR(path.as_ptr()), GENERIC_WRITE.0).unwrap();
            let e = f.CreateEncoder(&GUID_ContainerFormatWmp, std::ptr::null()).unwrap();
            e.Initialize(&s, WICBitmapEncoderNoCache).unwrap();
            let mut fr = None;
            e.CreateNewFrame(&mut fr, std::ptr::null_mut()).unwrap();
            let fr = fr.unwrap();
            fr.Initialize(None).unwrap();
            fr.SetSize(w, h).unwrap();
            let mut fmt = GUID_WICPixelFormat128bppRGBAFloat;
            fr.SetPixelFormat(&mut fmt).unwrap();
            assert_eq!(fmt, GUID_WICPixelFormat128bppRGBAFloat);
            fr.WritePixels(h, w * 16, std::slice::from_raw_parts(px.as_ptr().cast(), px.len() * 4)).unwrap();
            fr.Commit().unwrap();
            e.Commit().unwrap();
        }
    }

    /// `HEX_TEST_JXR=<file>` keeps the picture, as a fixture for other tests.
    #[test]
    fn a_jpeg_xr_of_windows_itself_is_read() {
        let d = dir("jxr");
        let file = std::env::var_os("HEX_TEST_JXR").map_or_else(|| d.join("a.jxr"), Into::into);
        write_jxr(&file, 64, 32);
        let p = Wic.read(&file, 4000).unwrap();
        assert_eq!((p.width, p.height, p.rgb.len()), (64, 32, 64 * 32 * 3));
        assert!(p.rgb[0] < 12 && p.rgb[63 * 3] > 240 && p.rgb[63 * 3 + 1] < p.rgb[63 * 3], "{:?} {:?}", &p.rgb[..3], &p.rgb[63 * 3..64 * 3]);
        let p = Wic.read(&file, 16).unwrap();
        assert_eq!((p.width, p.height), (16, 8));
        let bright = p.rgb[15 * 3];
        // one block is higher than this picture: as bright as the other
        let low = d.join("low.jxr");
        write_jxr(&low, 512, 2);
        let p = Wic.read(&low, 16).unwrap();
        assert_eq!((p.width, p.height), (16, 1));
        assert!(p.rgb[15 * 3].abs_diff(bright) < 6 && p.rgb[15 * 3 + 1] > 40, "{:?} {bright}", &p.rgb[15 * 3..]);
        let other = d.join("b.jxr");
        std::fs::write(&other, b"BM not a picture").unwrap();
        assert!(Wic.read(&other, 16).is_err() && Wic.read(&d.join("none.jxr"), 16).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Puts one empty file of the test into the bin of this user, so it runs only when asked: `HEX_TEST_TRASH=1`.
    #[test]
    fn the_bin_takes_a_file() {
        let d = dir("bin");
        assert!(RecycleBin.put(&d.join("none.png")).is_err() && RecycleBin.put(&d).is_err() && RecycleBin.put(Path::new("a.png")).is_err());
        if std::env::var_os("HEX_TEST_TRASH").is_some() {
            let f = d.join("hex-test.png");
            std::fs::write(&f, b"x").unwrap();
            RecycleBin.put(&f).unwrap();
            assert!(!f.exists());
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
