//! Icons and names through the Windows shell (the same machinery Explorer
//! uses), and PNG encoding through WIC, Windows' built-in image codecs.
//!
//! These are COM APIs: the calling thread must hold a [`ComApartment`].
//! COM objects in the `windows` crate are reference-counted smart pointers
//! that release themselves when dropped, like `std::shared_ptr` in C++.

use std::ffi::c_void;
use std::mem::size_of;
use std::path::Path;

use ::windows::Win32::Foundation::{E_FAIL, GENERIC_WRITE, SIZE};
use ::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use ::windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapEncoderNoCache,
};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use ::windows::Win32::UI::Shell::{
    ExtractIconExW, IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
    SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
};
use ::windows::core::{Error, HSTRING, Result};

/// Keeps COM initialized on this thread until dropped.
pub struct ComApartment(());

impl ComApartment {
    pub fn init() -> Result<Self> {
        // SAFETY: paired with CoUninitialize in Drop, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self(()))
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: matches the successful CoInitializeEx in `init`.
        unsafe { CoUninitialize() };
    }
}

/// A 32-bit image as Windows returns it: BGRA bytes, top row first, colors
/// premultiplied by alpha.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Whether the exe contains any icon of its own. Without one, the shell
/// would hand back the generic "application" icon, and a monogram looks better.
pub fn exe_has_icon(path: &str) -> bool {
    // SAFETY: index -1 with no output buffers just counts the icons.
    unsafe { ExtractIconExW(&HSTRING::from(path), -1, None, None, 0) > 0 }
}

/// The icon of a file path or shell item (e.g. `shell:AppsFolder\<app id>`),
/// at up to `size` pixels.
pub fn item_icon(parsing_name: &str, size: i32) -> Result<Bitmap> {
    // SAFETY: COM calls on objects we own; the bitmap is deleted after copying.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None)?;
        let hbitmap = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)?;
        let pixels = bitmap_pixels(hbitmap);
        let _ = DeleteObject(HGDIOBJ(hbitmap.0));
        pixels
    }
}

/// The name Explorer shows for a shell item, e.g. a Store app's real name.
pub fn item_display_name(parsing_name: &str) -> Result<String> {
    // SAFETY: the returned string is copied, then freed with the COM allocator.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None)?;
        let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY)?;
        let name = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        name.map_err(|_| Error::from(E_FAIL))
    }
}

/// Copies a bitmap's pixels out as top-down 32-bit BGRA.
fn bitmap_pixels(hbitmap: HBITMAP) -> Result<Bitmap> {
    // SAFETY: `info` and `bgra` are sized for `width × height` 32-bit pixels,
    // and the screen DC is released before returning.
    unsafe {
        let mut bm = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(hbitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut bm).cast()),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return Err(Error::from(E_FAIL));
        }
        let (width, height) = (bm.bmWidth, bm.bmHeight);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // negative = top row first
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; width as usize * height as usize * 4];
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            hbitmap,
            0,
            height as u32,
            Some(bgra.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        if lines != height {
            return Err(Error::from(E_FAIL));
        }
        Ok(Bitmap {
            width: width as u32,
            height: height as u32,
            bgra,
        })
    }
}

/// Writes straight (not premultiplied) BGRA pixels to a PNG file.
pub fn save_png(path: &Path, width: u32, height: u32, bgra: &[u8]) -> Result<()> {
    if bgra.len() != width as usize * height as usize * 4 {
        return Err(Error::from(E_FAIL));
    }
    // SAFETY: COM calls on objects we create here; buffer sizes are checked above.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(path.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;

        let mut frame = None;
        let mut options = None;
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
        frame.Initialize(options.as_ref())?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        if format != GUID_WICPixelFormat32bppBGRA {
            return Err(Error::from(E_FAIL)); // PNG always accepts BGRA; just in case
        }
        frame.WritePixels(height, width * 4, bgra)?;
        frame.Commit()?;
        encoder.Commit()?;
    }
    Ok(())
}
