//! Reads the name strings Windows shows in an exe's Properties → Details tab
//! (the "version resource"): `FileDescription` and `ProductName`.

use std::ffi::c_void;

use ::windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use ::windows::core::{HSTRING, w};

#[derive(Debug, Default)]
pub struct VersionNames {
    pub file_description: Option<String>,
    pub product_name: Option<String>,
}

/// Language/code-page pairs to try when the exe doesn't list its own:
/// US English (Unicode), US English (Windows-1252), language-neutral.
const FALLBACK_LANGS: [(u16, u16); 3] = [(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)];

pub fn read(path: &str) -> Option<VersionNames> {
    let wide = HSTRING::from(path);
    // SAFETY: `data` is sized by GetFileVersionInfoSizeW and outlives every
    // pointer VerQueryValueW hands back into it.
    let data = unsafe {
        let size = GetFileVersionInfoSizeW(&wide, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&wide, None, size, data.as_mut_ptr().cast()).ok()?;
        data
    };

    let mut langs = translations(&data);
    langs.extend(FALLBACK_LANGS);
    let get = |key: &str| {
        langs.iter().find_map(|(lang, codepage)| {
            query_string(
                &data,
                &format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\{key}"),
            )
        })
    };
    Some(VersionNames {
        file_description: get("FileDescription"),
        product_name: get("ProductName"),
    })
}

/// The language/code-page pairs the exe says its strings are in.
fn translations(data: &[u8]) -> Vec<(u16, u16)> {
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `data` is a version block from GetFileVersionInfoW; on success
    // `ptr` points at `len` bytes inside it.
    let found = unsafe {
        VerQueryValueW(
            data.as_ptr().cast(),
            w!("\\VarFileInfo\\Translation"),
            &mut ptr,
            &mut len,
        )
    };
    if !found.as_bool() || ptr.is_null() {
        return Vec::new();
    }
    // SAFETY: see above; each entry is two u16s.
    let words = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize / 2) };
    words
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[lang, codepage]| (lang, codepage))
        .collect()
}

fn query_string(data: &[u8], sub_block: &str) -> Option<String> {
    let key = HSTRING::from(sub_block);
    let mut ptr: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: as in `translations`; for strings `len` counts UTF-16 units.
    let found = unsafe { VerQueryValueW(data.as_ptr().cast(), &key, &mut ptr, &mut len) };
    if !found.as_bool() || ptr.is_null() || len == 0 {
        return None;
    }
    // SAFETY: `ptr` points at `len` UTF-16 units inside `data`.
    let units = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize) };
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(units.get(..end)?);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
